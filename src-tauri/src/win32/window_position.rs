//! Smart positioning helpers for the Quick Paste window.
//!
//! Pure geometry helpers (`clamp_window_to_work_area`, `center_in_work_area`,
//! `is_rect_visible_on_monitors`) are kept platform-independent and unit-tested
//! directly. Win32 caret/cursor/monitor queries compile only on Windows.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl WorkRect {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }
}

/// Clamp a window whose top-left is anchored at `(anchor_x, anchor_y)` so it
/// stays completely inside `work`. If the window is larger than the work area
/// on an axis, it aligns to `work.left` / `work.top`.
pub fn clamp_window_to_work_area(
    anchor_x: i32,
    anchor_y: i32,
    win_w: i32,
    win_h: i32,
    work: WorkRect,
) -> (i32, i32) {
    let max_x = (work.right - win_w).max(work.left);
    let max_y = (work.bottom - win_h).max(work.top);
    let x = anchor_x.clamp(work.left, max_x);
    let y = anchor_y.clamp(work.top, max_y);
    (x, y)
}

/// Center a window of size `(win_w, win_h)` inside `work`.
pub fn center_in_work_area(win_w: i32, win_h: i32, work: WorkRect) -> (i32, i32) {
    let x = work.left + (work.width() - win_w) / 2;
    let y = work.top + (work.height() - win_h) / 2;
    clamp_window_to_work_area(x, y, win_w, win_h, work)
}

/// Ensure at least a 64×64 region of the window overlaps an active monitor work
/// area so disconnecting an external display never strands the window off-screen.
pub fn is_rect_visible_on_monitors(
    x: i32,
    y: i32,
    win_w: i32,
    win_h: i32,
    monitors: &[WorkRect],
) -> bool {
    const MIN_VISIBLE: i32 = 64;
    let right = x.saturating_add(win_w);
    let bottom = y.saturating_add(win_h);
    monitors.iter().any(|m| {
        let overlap_w = right.min(m.right) - x.max(m.left);
        let overlap_h = bottom.min(m.bottom) - y.max(m.top);
        overlap_w >= MIN_VISIBLE.min(win_w) && overlap_h >= MIN_VISIBLE.min(win_h)
    })
}

#[cfg(windows)]
mod platform {
    use super::WorkRect;
    use windows::Win32::Foundation::{BOOL, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, HDC, HMONITOR,
        MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
        GUITHREADINFO,
    };

    pub fn query_caret_screen_point() -> Option<(i32, i32)> {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return None;
            }
            let thread_id = GetWindowThreadProcessId(fg, None);
            if thread_id == 0 {
                return None;
            }
            let mut info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(thread_id, &mut info).is_err() {
                return None;
            }
            if info.hwndCaret.0.is_null() {
                return None;
            }
            let rc = info.rcCaret;
            if rc.left == 0 && rc.top == 0 && rc.right == 0 && rc.bottom == 0 {
                return None;
            }
            let mut pt = POINT {
                x: rc.left,
                y: rc.bottom,
            };
            if !ClientToScreen(info.hwndCaret, &mut pt).as_bool() {
                return None;
            }
            Some((pt.x, pt.y))
        }
    }

    pub fn query_cursor_point() -> Option<(i32, i32)> {
        unsafe {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt).ok()?;
            Some((pt.x, pt.y))
        }
    }

    pub fn monitor_work_area_for_point(x: i32, y: i32) -> Option<WorkRect> {
        unsafe {
            let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            if hmon.0.is_null() {
                return None;
            }
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
                return None;
            }
            let r = mi.rcWork;
            Some(WorkRect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            })
        }
    }

    unsafe extern "system" fn enum_monitor_cb(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let out = &mut *(data.0 as *mut Vec<WorkRect>);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let r = mi.rcWork;
            out.push(WorkRect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            });
        }
        BOOL(1)
    }

    pub fn enumerate_monitor_work_areas() -> Vec<WorkRect> {
        let mut out: Vec<WorkRect> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(enum_monitor_cb),
                LPARAM((&mut out as *mut Vec<WorkRect>) as isize),
            );
        }
        out
    }
}

#[cfg(not(windows))]
mod platform {
    use super::WorkRect;

    pub fn query_caret_screen_point() -> Option<(i32, i32)> {
        None
    }

    pub fn query_cursor_point() -> Option<(i32, i32)> {
        None
    }

    pub fn monitor_work_area_for_point(_x: i32, _y: i32) -> Option<WorkRect> {
        None
    }

    pub fn enumerate_monitor_work_areas() -> Vec<WorkRect> {
        Vec::new()
    }
}

/// Resolve the anchor point that determines which monitor will host the Quick
/// Paste window so callers can pick that monitor's DPI scale factor before
/// computing physical window dimensions.
pub fn anchor_point_for_mode(mode: &str, saved_xy: Option<(i32, i32)>) -> Option<(i32, i32)> {
    match mode {
        "caret-or-cursor" => {
            platform::query_caret_screen_point().or_else(platform::query_cursor_point)
        }
        "remember-last" => {
            if let Some((sx, sy)) = saved_xy {
                let monitors = platform::enumerate_monitor_work_areas();
                if is_rect_visible_on_monitors(sx, sy, 64, 64, &monitors) {
                    return Some((sx, sy));
                }
            }
            platform::query_cursor_point()
        }
        _ => platform::query_cursor_point(),
    }
}

/// Compute the target physical `(x, y)` position for the Quick Paste window
/// according to `mode`. Returns `None` when the caller should fall back to
/// `window.center()`.
pub fn compute_quick_paste_position(
    mode: &str,
    win_w_phys: i32,
    win_h_phys: i32,
    saved_xy: Option<(i32, i32)>,
) -> Option<(i32, i32)> {
    match mode {
        "center" => None,
        "caret-or-cursor" => {
            let (px, py) =
                platform::query_caret_screen_point().or_else(platform::query_cursor_point)?;
            let work = platform::monitor_work_area_for_point(px, py)?;
            Some(clamp_window_to_work_area(
                px + 12,
                py + 12,
                win_w_phys,
                win_h_phys,
                work,
            ))
        }
        "remember-last" => {
            if let Some((sx, sy)) = saved_xy {
                let monitors = platform::enumerate_monitor_work_areas();
                if is_rect_visible_on_monitors(sx, sy, win_w_phys, win_h_phys, &monitors) {
                    if let Some(work) = platform::monitor_work_area_for_point(
                        sx + win_w_phys / 2,
                        sy + win_h_phys / 2,
                    ) {
                        return Some(clamp_window_to_work_area(
                            sx, sy, win_w_phys, win_h_phys, work,
                        ));
                    }
                    return Some((sx, sy));
                }
            }
            // Fall back to cursor monitor center when no valid saved position exists.
            let (px, py) = platform::query_cursor_point()?;
            let work = platform::monitor_work_area_for_point(px, py)?;
            Some(center_in_work_area(win_w_phys, win_h_phys, work))
        }
        _ => {
            // "cursor-monitor" (default)
            let (px, py) = platform::query_cursor_point()?;
            let work = platform::monitor_work_area_for_point(px, py)?;
            Some(center_in_work_area(win_w_phys, win_h_phys, work))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_right_bottom_and_negative_monitor_edges() {
        let primary = WorkRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert_eq!(
            clamp_window_to_work_area(1800, 900, 480, 640, primary),
            (1440, 400)
        );
        assert_eq!(
            clamp_window_to_work_area(-50, -20, 480, 640, primary),
            (0, 0)
        );

        // Secondary display positioned to the left of primary (negative X).
        let left_monitor = WorkRect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        assert_eq!(center_in_work_area(480, 640, left_monitor), (-1200, 220));
        assert_eq!(
            clamp_window_to_work_area(-200, 900, 480, 640, left_monitor),
            (-480, 440)
        );
    }

    #[test]
    fn handles_window_larger_than_work_area() {
        let tiny = WorkRect {
            left: 10,
            top: 20,
            right: 310,
            bottom: 220,
        };
        assert_eq!(
            clamp_window_to_work_area(100, 100, 500, 600, tiny),
            (10, 20)
        );
        assert_eq!(center_in_work_area(500, 600, tiny), (10, 20));
    }

    #[test]
    fn validates_saved_rect_visibility_on_monitors() {
        let monitors = vec![
            WorkRect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            },
            WorkRect {
                left: 1920,
                top: 0,
                right: 3840,
                bottom: 1040,
            },
        ];
        assert!(is_rect_visible_on_monitors(2000, 100, 480, 640, &monitors));
        // Unplugged third monitor off to the right.
        assert!(!is_rect_visible_on_monitors(4000, 100, 480, 640, &monitors));
        // Barely grazing edge (< 64px visible) counts as off-screen.
        assert!(!is_rect_visible_on_monitors(3820, 100, 480, 640, &monitors));
    }
}
