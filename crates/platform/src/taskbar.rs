//! Hiding the Windows taskbar, and always being able to bring it back.
//!
//! Before anything is hidden the original state is written to a file. As long as that file
//! exists the taskbar is ours to restore: on exit, by the guard process, or on the next start.
use crate::util::data_dir;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::{GetCurrentProcessId, CREATE_NO_WINDOW};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn note() -> PathBuf {
    data_dir().join("taskbar.txt")
}

/// Explorer's taskbars. The tray host of this app has the same class name and must not be touched.
pub fn explorer_bars() -> Vec<HWND> {
    let mut out = vec![];
    unsafe {
        for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            let mut after = None;
            while let Ok(h) = FindWindowExW(None, after, class, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if pid != GetCurrentProcessId() && crate::util::process_path(pid).is_some_and(|p| p.to_lowercase().ends_with("\\explorer.exe")) {
                    out.push(h);
                }
                after = Some(h);
            }
        }
    }
    out
}

/// The taskbar of the main screen, which is another window after Explorer has started again; 0 while there is none.
pub fn main_bar() -> isize {
    explorer_bars().first().map_or(0, |h| h.0 as isize)
}
/// The part of a monitor that windows may use: left, top, right, bottom.
pub fn work_area(monitor: isize) -> Option<[i32; 4]> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: only fills in `i`; a monitor that is gone makes it fail.
    unsafe { GetMonitorInfoW(HMONITOR(monitor as _), &mut i) }.as_bool().then_some([i.rcWork.left, i.rcWork.top, i.rcWork.right, i.rcWork.bottom])
}

fn data(h: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() }
}
fn set_state(state: u32) {
    if let Some(h) = explorer_bars().first() {
        let mut d = data(*h);
        d.lParam = LPARAM(state as isize);
        unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) };
    }
}

/// Whoever asks Explorer for something waits for its answer, and on some computers that takes very long. So a thread
/// of its own does the asking, one thing after the other, and the interface never stands still for it.
fn ask(what: impl FnOnce() + Send + 'static) {
    type Job = Box<dyn FnOnce() + Send>;
    static ASKER: OnceLock<Sender<Job>> = OnceLock::new();
    let asker = ASKER.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        crate::util::thread("taskbar", move || {
            for job in rx {
                job();
                let mut open = OPEN.lock().unwrap();
                *open = (open.0 - 1, Some(Instant::now()));
            }
        });
        tx
    });
    OPEN.lock().unwrap().0 += 1;
    let _ = asker.send(Box::new(what));
}
/// How many questions have no answer yet, and when the last answer came.
static OPEN: Mutex<(usize, Option<Instant>)> = Mutex::new((0, None));
/// Has Explorer done all it was asked for, and that long ago? Until then the room it keeps can still be the old one.
pub fn calm(time: Duration) -> bool {
    let open = OPEN.lock().unwrap();
    open.0 == 0 && open.1.is_none_or(|t| t.elapsed() >= time)
}
/// Wait until all that was asked so far is done, but not for longer than that.
pub fn finish(time: Duration) -> bool {
    let (tx, rx) = channel();
    ask(move || {
        let _ = tx.send(());
    });
    let since = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(()) => return true,
            Err(RecvTimeoutError::Timeout) if since.elapsed() < time => unsafe {
                // Explorer may be waiting for one of our windows itself. This lets them answer, and nothing else.
                let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
            },
            Err(_) => return false,
        }
    }
}

/// It is being given back, so nobody may hide it again.
static RETURNED: AtomicBool = AtomicBool::new(false);

pub fn hidden() -> bool {
    note().exists()
}
pub fn hide() {
    ask(|| {
        let state = (!hidden()).then(|| unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(HWND::default())) } as u32);
        if state.is_some_and(|s| smooth_core::store::write_atomic(&note(), s.to_string().as_bytes()).is_err()) {
            return;
        }
        RETURNED.store(false, SeqCst);
        // Out of sight first: that needs no answer.
        cover();
        set_state(ABS_AUTOHIDE);
        cover();
    });
}
/// Hide what Explorer has shown again.
pub fn cover() {
    if RETURNED.load(SeqCst) || !hidden() {
        return;
    }
    for h in explorer_bars() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                // Not waiting: if Explorer hangs, the bar must not hang with it.
                let _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
    }
}
/// After Explorer restarted: its new taskbar knows nothing of the old one.
pub fn cover_again() {
    cover();
    ask(|| {
        if !RETURNED.load(SeqCst) && hidden() {
            set_state(ABS_AUTOHIDE);
            cover();
        }
    });
}
/// Put everything back, without waiting for Explorer longer than that. The guard does what is not done by then.
pub fn give_back(time: Duration) {
    ask(restore);
    if !time.is_zero() {
        finish(time);
    }
}
/// Put everything back. Safe to call at any time, from any process, but it waits for Explorer.
pub fn restore() {
    let Ok(t) = std::fs::read_to_string(note()) else { return };
    let bars = explorer_bars();
    if bars.is_empty() {
        // Explorer is not running; it will start with a visible taskbar and the note stays for later.
        return;
    }
    RETURNED.store(true, SeqCst);
    let show = || {
        for h in &bars {
            unsafe {
                let _ = ShowWindowAsync(*h, SW_SHOWNA);
            }
        }
    };
    show();
    let state = t.trim().parse().unwrap_or(ABS_ALWAYSONTOP);
    set_state(state);
    unstick(state);
    // Not before Explorer has answered. If it never does, there still is something for the guard to go by.
    let _ = std::fs::remove_file(note());
    // Another copy that is still running may have hidden it in the meantime.
    show();
}

/// Where a bar is, and the screen it is on.
fn place_of(h: HWND) -> Option<(smooth_core::Rect, smooth_core::Rect)> {
    let r = |r: RECT| smooth_core::rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let mut w = RECT::default();
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: plain queries on a window handle; a handle that has gone away only makes them fail.
    let ok = unsafe { IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut w).is_ok() && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() };
    ok.then(|| (r(w), r(m.rcMonitor)))
}

/// A bar that should stay in view can be left at the place where it hid, a line at the screen edge, after its hiding was
/// switched off. Switching it on and off again makes Explorer put it back.
fn unstick(state: u32) {
    let lost = || explorer_bars().into_iter().filter_map(place_of).any(|(w, s)| smooth_core::layout::mostly_off(w, s));
    if state & ABS_AUTOHIDE == 0 && lost() {
        set_state(state | ABS_AUTOHIDE);
        set_state(state);
    }
}

/// A taskbar that hides itself can come back stuck in view, until the pointer passes over it. One that should stay in
/// view can come back out of sight. Called once things have calmed down after `restore`.
pub fn settle() {
    if hidden() {
        return;
    }
    let stuck = || {
        let mut p = POINT::default();
        // SAFETY: writes only into `p`.
        let _ = unsafe { GetCursorPos(&mut p) };
        // In use, or meant to be there: not stuck.
        explorer_bars().into_iter().filter_map(place_of).any(|(w, s)| !smooth_core::layout::mostly_off(w, s) && !w.contains(p.x as f32, p.y as f32))
    };
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(HWND::default())) } as u32;
    if state & ABS_AUTOHIDE != 0 && stuck() {
        set_state(ABS_ALWAYSONTOP);
        set_state(state);
    }
    unstick(state);
}

/// Reserves a strip along the screen edge, so maximised windows do not go under the bar.
pub struct Strip {
    hwnd: isize,
}
impl Strip {
    pub fn new(hwnd: isize, message: u32) -> Strip {
        ask(move || {
            let mut d = data(crate::util::hwnd(hwnd));
            d.uCallbackMessage = message;
            unsafe { SHAppBarMessage(ABM_NEW, &mut d) };
        });
        Strip { hwnd }
    }
    /// Keep `depth` pixels along `edge` of the monitor.
    pub fn set(&self, m: &crate::util::Monitor, edge: smooth_core::config::Edge, depth: i32) {
        use smooth_core::config::Edge;
        let (ab, left, top, right, bottom) = match edge {
            Edge::Top => (ABE_TOP, m.x, m.y, m.x + m.w, m.y + depth),
            Edge::Bottom => (ABE_BOTTOM, m.x, m.y + m.h - depth, m.x + m.w, m.y + m.h),
            Edge::Left => (ABE_LEFT, m.x, m.y, m.x + depth, m.y + m.h),
            Edge::Right => (ABE_RIGHT, m.x + m.w - depth, m.y, m.x + m.w, m.y + m.h),
        };
        let strip = [self.hwnd as i64, ab as i64, left as i64, top as i64, right as i64, bottom as i64];
        ask(move || send_out(strip));
    }
}
impl Drop for Strip {
    fn drop(&mut self) {
        let h = self.hwnd;
        ask(move || {
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(crate::util::hwnd(h))) };
        });
    }
}

/// How a second copy of the program is told to place a strip, see `place`.
pub const PLACE: &str = "--strip";

/// Windows gives the rectangle of a strip to the process that owns `Shell_TrayWnd`, in shared memory. But where our tray
/// host is in front that is ourselves, and to its own process it gives a mere address, which means nothing to Explorer when
/// the host passes it on. So another process has to ask.
fn send_out(strip: [i64; 6]) {
    let Ok(exe) = std::env::current_exe() else { return };
    let Ok(mut child) = Command::new(exe).arg(PLACE).args(strip.map(|n| n.to_string())).creation_flags(CREATE_NO_WINDOW.0).spawn() else { return };
    // If Explorer hangs, so does whoever asks it, and the next request must not wait for that.
    let since = Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if since.elapsed() > Duration::from_secs(3) {
            let _ = child.kill();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
/// The other process: window, edge, left, top, right, bottom. The window must have its `Strip` already.
pub fn place(args: &[String]) {
    let n: Vec<i64> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let [h, edge, left, top, right, bottom] = n[..] else { return };
    let mut d = data(crate::util::hwnd(h as isize));
    d.uEdge = edge as u32;
    d.rc = RECT { left: left as i32, top: top as i32, right: right as i32, bottom: bottom as i32 };
    // No ABM_QUERYPOS: the bar's place is fixed, only the reservation matters.
    unsafe { SHAppBarMessage(ABM_SETPOS, &mut d) };
}

/// Which open apps Windows' own taskbars show on each screen (T5): `MMTaskbarMode` under Explorer\Advanced.
pub fn apps_mode() -> smooth_core::config::AppsOn {
    let mode = crate::util::reg_u32(windows::Win32::System::Registry::HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "MMTaskbarMode");
    smooth_core::config::AppsOn::from_windows(mode.unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nobody_waits_for_an_explorer_that_does_not_answer() {
        let (tx, rx) = channel::<()>();
        let (done, order) = channel();
        let first = done.clone();
        ask(move || {
            let _ = rx.recv();
            let _ = first.send(1);
        });
        ask(move || {
            let _ = done.send(2);
        });
        assert!(!finish(Duration::from_millis(30)), "it is still busy, and we go on");
        drop(tx);
        assert!(finish(Duration::from_secs(5)));
        assert_eq!(order.iter().collect::<Vec<_>>(), [1, 2]);
    }
}
