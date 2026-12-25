//! Native Win32 COM drag-out (`DoDragDrop`) so clipboard items can be dragged
//! directly out of the WebView2 panel into Explorer, WeChat, browsers, or editors.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

pub fn drag_temp_dir() -> PathBuf {
    std::env::temp_dir().join("clipmaster-drag")
}

/// Sweep temporary decrypted image files exported for native drag-out older than 2 minutes.
pub fn cleanup_expired_drag_temp_files() {
    let dir = drag_temp_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let age = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .unwrap_or(Duration::ZERO);
        if age >= Duration::from_secs(120) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Immediately remove all temporary decrypted drag-out files (called when locking app/vault).
pub fn purge_all_drag_temp_files() {
    let dir = drag_temp_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(windows)]
mod win_impl {
    use std::ffi::c_void;
    use windows::core::{implement, HRESULT, PCWSTR};
    use windows::Win32::Foundation::{
        GlobalFree, BOOL, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
        DV_E_DVASPECT, DV_E_FORMATETC, DV_E_TYMED, E_NOTIMPL, E_POINTER, HANDLE, HGLOBAL, POINT,
        S_OK,
    };
    use windows::Win32::System::Com::{
        IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, DATADIR_GET,
        DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::{
        DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize, OleUninitialize, CF_HDROP,
        CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY,
    };
    use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows::Win32::UI::Shell::DROPFILES;

    #[implement(IDropSource)]
    struct SimpleDropSource;

    impl IDropSource_Impl for SimpleDropSource_Impl {
        fn QueryContinueDrag(
            &self,
            fescapepressed: BOOL,
            grfkeystate: MODIFIERKEYS_FLAGS,
        ) -> HRESULT {
            if fescapepressed.as_bool() {
                return DRAGDROP_S_CANCEL;
            }
            // MK_LBUTTON = 0x0001
            if (grfkeystate.0 & 0x0001) == 0 {
                return DRAGDROP_S_DROP;
            }
            S_OK
        }

        fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    #[implement(IDataObject)]
    struct DragDataObject {
        text_utf16: Option<Vec<u8>>,
        hdrop_bytes: Option<Vec<u8>>,
    }

    unsafe fn alloc_hglobal(bytes: &[u8]) -> Result<HGLOBAL, HRESULT> {
        let hg =
            GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|_| HRESULT(0x8007000E_u32 as i32))?;
        let ptr = GlobalLock(hg);
        if ptr.is_null() {
            let _ = GlobalFree(hg);
            return Err(HRESULT(0x8007000E_u32 as i32));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
        let _ = GlobalUnlock(hg);
        Ok(hg)
    }

    impl IDataObject_Impl for DragDataObject_Impl {
        fn GetData(&self, pformatetcin: *const FORMATETC) -> windows::core::Result<STGMEDIUM> {
            unsafe {
                if pformatetcin.is_null() {
                    return Err(E_POINTER.into());
                }
                let fmt = &*pformatetcin;
                if fmt.dwAspect != DVASPECT_CONTENT.0 {
                    return Err(DV_E_DVASPECT.into());
                }
                if (fmt.tymed & TYMED_HGLOBAL.0 as u32) == 0 {
                    return Err(DV_E_TYMED.into());
                }
                let payload = if fmt.cfFormat == CF_HDROP.0 {
                    self.hdrop_bytes.as_deref()
                } else if fmt.cfFormat == CF_UNICODETEXT.0 {
                    self.text_utf16.as_deref()
                } else {
                    None
                };
                let Some(bytes) = payload else {
                    return Err(DV_E_FORMATETC.into());
                };
                let hg = alloc_hglobal(bytes).map_err(windows::core::Error::from)?;
                Ok(STGMEDIUM {
                    tymed: TYMED_HGLOBAL.0 as u32,
                    u: STGMEDIUM_0 { hGlobal: hg },
                    pUnkForRelease: std::mem::ManuallyDrop::new(None),
                })
            }
        }

        fn GetDataHere(
            &self,
            _pformatetc: *const FORMATETC,
            _pmedium: *mut STGMEDIUM,
        ) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
            unsafe {
                if pformatetc.is_null() {
                    return E_POINTER;
                }
                let fmt = &*pformatetc;
                if fmt.dwAspect != DVASPECT_CONTENT.0 {
                    return DV_E_DVASPECT;
                }
                if (fmt.tymed & TYMED_HGLOBAL.0 as u32) == 0 {
                    return DV_E_TYMED;
                }
                if (fmt.cfFormat == CF_HDROP.0 && self.hdrop_bytes.is_some())
                    || (fmt.cfFormat == CF_UNICODETEXT.0 && self.text_utf16.is_some())
                {
                    S_OK
                } else {
                    DV_E_FORMATETC
                }
            }
        }

        fn GetCanonicalFormatEtc(
            &self,
            _pformatectin: *const FORMATETC,
            pformatetcout: *mut FORMATETC,
        ) -> HRESULT {
            unsafe {
                if !pformatetcout.is_null() {
                    (*pformatetcout).ptd = std::ptr::null_mut();
                }
                E_NOTIMPL
            }
        }

        fn SetData(
            &self,
            _pformatetc: *const FORMATETC,
            _pmedium: *const STGMEDIUM,
            _frelease: BOOL,
        ) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn EnumFormatEtc(&self, _dwdirection: u32) -> windows::core::Result<IEnumFORMATETC> {
            let _ = DATADIR_GET;
            Err(E_NOTIMPL.into())
        }

        fn DAdvise(
            &self,
            _pformatetc: *const FORMATETC,
            _advf: u32,
            _padvsink: Option<&IAdviseSink>,
        ) -> windows::core::Result<u32> {
            Err(E_NOTIMPL.into())
        }

        fn DUnadvise(&self, _dwconnection: u32) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn EnumDAdvise(&self) -> windows::core::Result<IEnumSTATDATA> {
            Err(E_NOTIMPL.into())
        }
    }

    fn build_unicode_bytes(text: &str) -> Vec<u8> {
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let mut out = Vec::with_capacity(wide.len() * 2);
        for unit in wide {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out
    }

    fn build_hdrop_bytes(paths: &[String]) -> Option<Vec<u8>> {
        let valid: Vec<&str> = paths
            .iter()
            .map(String::as_str)
            .filter(|p| !p.trim().is_empty() && std::path::Path::new(p).exists())
            .collect();
        if valid.is_empty() {
            return None;
        }
        let header = DROPFILES {
            pFiles: std::mem::size_of::<DROPFILES>() as u32,
            pt: POINT { x: 0, y: 0 },
            fNC: BOOL(0),
            fWide: BOOL(1),
        };
        let mut payload = Vec::with_capacity(std::mem::size_of::<DROPFILES>() + 256);
        unsafe {
            let header_bytes = std::slice::from_raw_parts(
                (&header as *const DROPFILES) as *const u8,
                std::mem::size_of::<DROPFILES>(),
            );
            payload.extend_from_slice(header_bytes);
        }
        for path in valid {
            for unit in path.encode_utf16() {
                payload.extend_from_slice(&unit.to_le_bytes());
            }
            payload.extend_from_slice(&0u16.to_le_bytes());
        }
        payload.extend_from_slice(&0u16.to_le_bytes());
        let _ = (
            HANDLE(std::ptr::null_mut()),
            PCWSTR::null(),
            std::ptr::null::<c_void>(),
        );
        Some(payload)
    }

    fn spawn_drag(text: Option<String>, paths: Option<Vec<String>>) {
        std::thread::Builder::new()
            .name("clipmaster-native-drag".to_string())
            .spawn(move || unsafe {
                // Abort if the user already released the left mouse button.
                if (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) == 0 {
                    return;
                }
                if OleInitialize(None).is_err() {
                    return;
                }
                let text_utf16 = text.as_deref().map(build_unicode_bytes);
                let hdrop_bytes = paths.as_deref().and_then(build_hdrop_bytes);
                if text_utf16.is_some() || hdrop_bytes.is_some() {
                    let data_obj: IDataObject = DragDataObject {
                        text_utf16,
                        hdrop_bytes,
                    }
                    .into();
                    let drop_src: IDropSource = SimpleDropSource.into();
                    let mut effect = DROPEFFECT(0);
                    let _ = DoDragDrop(&data_obj, &drop_src, DROPEFFECT_COPY, &mut effect);
                }
                OleUninitialize();
            })
            .ok();
    }

    pub fn start_text(text: String) {
        spawn_drag(Some(text), None);
    }

    pub fn start_files(paths: Vec<String>) {
        let fallback = if paths.is_empty() {
            None
        } else {
            Some(paths.join("\n"))
        };
        spawn_drag(fallback, Some(paths));
    }
}

pub fn start_native_drag_text(text: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_impl::start_text(text);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        Err("Native drag is only supported on Windows".to_string())
    }
}

pub fn start_native_drag_files(paths: Vec<String>) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_impl::start_files(paths);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = paths;
        Err("Native drag is only supported on Windows".to_string())
    }
}
