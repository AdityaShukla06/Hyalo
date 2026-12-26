//! The layer between the wallpaper and the desktop icons, where a live wallpaper goes.
//!
//! Windows has no public way to put a window there. What follows is learned from Lively Wallpaper
//! (GPL-3.0, `WinDesktopCore.cs`), rewritten; see docs/wallpaper.md for what was found on a real PC.
//!
//! Message `0x052C` asks `Progman` to make a `WorkerW` that draws the wallpaper. Then there are two layouts,
//! told apart by looking, never by the Windows version:
//! - **Raised** (newer Windows 11): `Progman` has no redirection bitmap, and `SHELLDLL_DefView` (the icons) and
//!   `WorkerW` (the wallpaper) are its children. Our window becomes a layered child of `Progman`, between the two.
//! - **Classic**: a top-level window holds `SHELLDLL_DefView`, and the next top-level `WorkerW` after it draws the
//!   wallpaper. Our window becomes a child of that `WorkerW`.
use crate::util::hwnd;
use smooth_core::{rect, Rect};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Raised { progman: isize, icons: isize, worker: isize },
    Classic { worker: isize },
}

impl Layout {
    /// The window ours is a child of.
    pub fn parent(&self) -> isize {
        match *self {
            Layout::Raised { progman, .. } => progman,
            Layout::Classic { worker } => worker,
        }
    }
    /// The window that, when destroyed, means everything has to be found again.
    pub fn worker(&self) -> isize {
        match *self {
            Layout::Raised { worker, .. } | Layout::Classic { worker } => worker,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Layout::Raised { .. } => "raised",
            Layout::Classic { .. } => "classic",
        }
    }
}

fn find_child(parent: HWND, after: HWND, class: &str) -> HWND {
    // SAFETY: plain lookup; the strings outlive the call.
    unsafe { FindWindowExW(Some(parent), Some(after), &HSTRING::from(class), None).unwrap_or_default() }
}

/// Find the layer, asking Explorer to make it first. `None` while Explorer is not running.
pub fn find() -> Option<Layout> {
    // SAFETY: only lookups and one message with a timeout, so a hung Explorer cannot hold us.
    unsafe {
        let progman = FindWindowW(w!("Progman"), None).ok()?;
        let raised = GetWindowLongPtrW(progman, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0;
        let _ = SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        if raised {
            let icons = find_child(progman, HWND::default(), "SHELLDLL_DefView");
            let worker = find_child(progman, HWND::default(), "WorkerW");
            if icons.is_invalid() || worker.is_invalid() {
                return None;
            }
            return Some(Layout::Raised { progman: progman.0 as isize, icons: icons.0 as isize, worker: worker.0 as isize });
        }
        // The top-level window that holds the icons; the WorkerW after it draws the wallpaper.
        let mut top = HWND::default();
        loop {
            top = find_child(HWND::default(), top, "WorkerW");
            if top.is_invalid() {
                break;
            }
            if !find_child(top, HWND::default(), "SHELLDLL_DefView").is_invalid() {
                let worker = find_child(HWND::default(), top, "WorkerW");
                return (!worker.is_invalid()).then_some(Layout::Classic { worker: worker.0 as isize });
            }
        }
        // Before the message is answered the icons may still sit in Progman itself.
        if !find_child(progman, HWND::default(), "SHELLDLL_DefView").is_invalid() {
            let worker = find_child(HWND::default(), progman, "WorkerW");
            if !worker.is_invalid() {
                return Some(Layout::Classic { worker: worker.0 as isize });
            }
        }
        None
    }
}

/// Make `h` (a pop-up window of ours, not shown yet) part of the layer, covering `at` in screen pixels.
pub fn attach(h: isize, l: &Layout, at: Rect) -> bool {
    let w = hwnd(h);
    // SAFETY: `w` is our own window; the others are Explorer's and only used as parent and place in the order.
    unsafe {
        let style = (GetWindowLongPtrW(w, GWL_STYLE) as u32 & !(WS_POPUP.0 | WS_CAPTION.0 | WS_THICKFRAME.0)) | WS_CHILD.0;
        SetWindowLongPtrW(w, GWL_STYLE, style as isize);
        if let Layout::Raised { .. } = l {
            // Layered with full alpha, as Microsoft asks of a window there, so that blt presents stay cheap.
            // It has to be layered before it gets its parent.
            let ex = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 | WS_EX_LAYERED.0;
            SetWindowLongPtrW(w, GWL_EXSTYLE, ex as isize);
            let _ = SetLayeredWindowAttributes(w, COLORREF(0), 255, LWA_ALPHA);
        }
        if SetParent(w, Some(hwnd(l.parent()))).is_err() {
            return false;
        }
        place(h, l, at);
        let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
        true
    }
}

/// Move `h` to `at` (screen pixels) and put it back into its place in the order.
pub fn place(h: isize, l: &Layout, at: Rect) {
    let w = hwnd(h);
    // SAFETY: as in `attach`.
    unsafe {
        let mut p = [POINT { x: at.x as i32, y: at.y as i32 }];
        MapWindowPoints(None, Some(hwnd(l.parent())), &mut p);
        let flags = SWP_NOACTIVATE;
        match *l {
            Layout::Raised { icons, worker, progman } => {
                // Inserting after the icons puts it just below them.
                let _ = SetWindowPos(w, Some(hwnd(icons)), p[0].x, p[0].y, at.w as i32, at.h as i32, flags);
                // The wallpaper's own window must stay the lowest, or it would cover ours.
                if GetWindow(hwnd(progman), GW_CHILD).ok().and_then(|c| GetWindow(c, GW_HWNDLAST).ok()) != Some(hwnd(worker)) {
                    let _ = SetWindowPos(hwnd(worker), Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
            Layout::Classic { .. } => {
                let _ = SetWindowPos(w, None, p[0].x, p[0].y, at.w as i32, at.h as i32, flags | SWP_NOZORDER);
            }
        }
    }
}

/// Whether the layer found earlier is still there.
pub fn alive(l: &Layout) -> bool {
    // SAFETY: plain checks on window handles.
    unsafe {
        IsWindow(Some(hwnd(l.worker()))).as_bool()
            && match *l {
                Layout::Raised { progman, icons, .. } => IsWindow(Some(hwnd(progman))).as_bool() && IsWindow(Some(hwnd(icons))).as_bool(),
                Layout::Classic { .. } => true,
            }
    }
}

/// The message Explorer sends to every top-level window when its taskbar is made again, after a restart.
pub fn taskbar_created() -> u32 {
    // SAFETY: registering a message name has no other effect.
    unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }
}

/// Monitors as (handle, rectangle in screen pixels), the main one first.
pub fn screens() -> Vec<(isize, Rect)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, r: *mut RECT, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the vector passed below, `r` is given by Windows for this call.
        unsafe {
            let v = &mut *(out.0 as *mut Vec<(isize, Rect)>);
            let r = *r;
            v.push((m.0 as isize, rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)));
        }
        true.into()
    }
    let mut v: Vec<(isize, Rect)> = Vec::new();
    // SAFETY: the callback only runs during the call.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|(_, r)| (r.x != 0.0 || r.y != 0.0) as u8);
    v
}
