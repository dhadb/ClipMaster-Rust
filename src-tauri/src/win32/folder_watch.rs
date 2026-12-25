//! Lightweight Windows `ReadDirectoryChangesW` folder watcher with 500ms debounce
//! for low-latency, low-wakeup `.cmsync` directory synchronization.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

#[cfg(windows)]
#[derive(Clone, Copy)]
struct SendHandle(windows::Win32::Foundation::HANDLE);
#[cfg(windows)]
unsafe impl Send for SendHandle {}

#[cfg(windows)]
impl SendHandle {
    fn raw(self) -> windows::Win32::Foundation::HANDLE {
        self.0
    }
}

pub struct FolderWatcherHandle {
    stop_flag: Arc<AtomicBool>,
    #[cfg(windows)]
    stop_event: SendHandle,
    join: Option<JoinHandle<()>>,
}

impl FolderWatcherHandle {
    pub fn start(dir: PathBuf, on_change: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        #[cfg(windows)]
        {
            use std::time::{Duration, Instant};
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::{
                CloseHandle, ERROR_IO_PENDING, WAIT_OBJECT_0, WAIT_TIMEOUT,
            };
            use windows::Win32::Storage::FileSystem::{
                CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS,
                FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME,
                FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE,
                FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
            };
            use windows::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects};
            use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

            let stop_event = unsafe { CreateEventW(None, true, false, None) }
                .map_err(|e| format!("CreateEventW(stop) failed: {e}"))?;
            let io_event = unsafe { CreateEventW(None, true, false, None) }.map_err(|e| {
                unsafe {
                    let _ = CloseHandle(stop_event);
                }
                format!("CreateEventW(io) failed: {e}")
            })?;

            let wide_dir: Vec<u16> = dir
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let dir_handle = unsafe {
                CreateFileW(
                    PCWSTR(wide_dir.as_ptr()),
                    FILE_LIST_DIRECTORY.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                    None,
                )
            }
            .map_err(|e| {
                unsafe {
                    let _ = CloseHandle(io_event);
                    let _ = CloseHandle(stop_event);
                }
                format!("CreateFileW(watch dir) failed: {e}")
            })?;

            let stop_flag = Arc::new(AtomicBool::new(false));
            let stop_flag_bg = stop_flag.clone();
            let stop_bg = SendHandle(stop_event);
            let io_bg = SendHandle(io_event);
            let dir_bg = SendHandle(dir_handle);

            let join = std::thread::Builder::new()
                .name("clipmaster-cmsync-watcher".to_string())
                .spawn(move || {
                    unsafe fn cancel_and_wait(
                        dir_h: windows::Win32::Foundation::HANDLE,
                        overlapped: &OVERLAPPED,
                    ) {
                        if CancelIoEx(dir_h, Some(overlapped)).is_ok() {
                            let mut transferred = 0u32;
                            let _ = GetOverlappedResult(dir_h, overlapped, &mut transferred, true);
                        }
                    }

                    let dir_h = dir_bg.raw();
                    let io_h = io_bg.raw();
                    let stop_h = stop_bg.raw();
                    let mut buf = vec![0u8; 8192];
                    let filter = FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_LAST_WRITE
                        | FILE_NOTIFY_CHANGE_SIZE;
                    let mut first_dirty: Option<Instant> = None;
                    let mut pending_fire: Option<Instant> = None;

                    while !stop_flag_bg.load(Ordering::SeqCst) {
                        let mut overlapped = OVERLAPPED {
                            hEvent: io_h,
                            ..Default::default()
                        };
                        let mut bytes_ret = 0u32;
                        let issue = unsafe {
                            ReadDirectoryChangesW(
                                dir_h,
                                buf.as_mut_ptr() as *mut _,
                                buf.len() as u32,
                                true,
                                filter,
                                Some(&mut bytes_ret),
                                Some(&mut overlapped),
                                None,
                            )
                        };
                        if let Err(err) = issue {
                            if err.code() != ERROR_IO_PENDING.to_hresult() {
                                break;
                            }
                        }

                        loop {
                            let wait_ms = match pending_fire {
                                Some(deadline) => {
                                    let now = Instant::now();
                                    if now >= deadline {
                                        first_dirty = None;
                                        pending_fire = None;
                                        on_change();
                                        1000
                                    } else {
                                        deadline.duration_since(now).as_millis().clamp(1, 500)
                                            as u32
                                    }
                                }
                                None => 1000,
                            };
                            let handles = [stop_h, io_h];
                            let status =
                                unsafe { WaitForMultipleObjects(&handles, false, wait_ms) };
                            if status == WAIT_OBJECT_0 {
                                unsafe { cancel_and_wait(dir_h, &overlapped) };
                                break;
                            } else if status.0 == WAIT_OBJECT_0.0 + 1 {
                                let mut transferred = 0u32;
                                let _ = unsafe {
                                    GetOverlappedResult(dir_h, &overlapped, &mut transferred, false)
                                };
                                let now = Instant::now();
                                let first = *first_dirty.get_or_insert(now);
                                let cap = first + Duration::from_millis(2000);
                                pending_fire = Some((now + Duration::from_millis(500)).min(cap));
                                break;
                            } else if status == WAIT_TIMEOUT {
                                if let Some(deadline) = pending_fire {
                                    if Instant::now() >= deadline {
                                        first_dirty = None;
                                        pending_fire = None;
                                        on_change();
                                    }
                                }
                                if stop_flag_bg.load(Ordering::SeqCst) {
                                    unsafe { cancel_and_wait(dir_h, &overlapped) };
                                    break;
                                }
                            } else {
                                unsafe { cancel_and_wait(dir_h, &overlapped) };
                                break;
                            }
                        }
                    }

                    // Close dir & io handles here; stop_event is closed in Drop
                    // after `join()` completes so SetEvent can never race with close.
                    unsafe {
                        let _ = CloseHandle(dir_h);
                        let _ = CloseHandle(io_h);
                    }
                })
                .map_err(|e| {
                    unsafe {
                        let _ = CloseHandle(dir_handle);
                        let _ = CloseHandle(io_event);
                        let _ = CloseHandle(stop_event);
                    }
                    format!("Failed to spawn watcher thread: {e}")
                })?;

            Ok(Self {
                stop_flag,
                stop_event: SendHandle(stop_event),
                join: Some(join),
            })
        }
        #[cfg(not(windows))]
        {
            let _ = (dir, on_change);
            Ok(Self {
                stop_flag: Arc::new(AtomicBool::new(false)),
                join: None,
            })
        }
    }
}

impl Drop for FolderWatcherHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        #[cfg(windows)]
        unsafe {
            let _ = windows::Win32::System::Threading::SetEvent(self.stop_event.raw());
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        #[cfg(windows)]
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.stop_event.raw());
        }
    }
}
