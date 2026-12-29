//! Windows and their messages. A window procedure only writes down what happened; the program
//! reads it later, so nothing is ever called back in the middle of something else.
use smooth_platform::util::{hwnd, id};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// What happened, in the order it happened. The first number is the window, points are its pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Move(isize, i32, i32),
    Leave(isize),
    Press(isize, Button, i32, i32),
    Release(isize, Button, i32, i32),
    /// The mouse was taken away in the middle of a drag.
    Lost,
    Wheel(isize, i32, i32, i32),
    Key(u16),
    Char(char),
    Active(isize, bool),
    /// The shell hook: code and window.
    Shell(u32, isize),
    Clipboard,
    Settings(u32),
    Display,
    /// The clock of the PC was set, or its time zone.
    Clock,
    /// Woke up from sleep.
    Resumed,
    /// The screen went on or off, or the session was locked or unlocked.
    Visible(bool),
    Power,
    Explorer,
    /// Explorer may have moved or dropped the strips kept free at the edges of the screens.
    Strip,
    /// Something went into the Recycle Bin or left it.
    Bin,
    /// The session ends; keep what must be kept.
    Ending,
    /// Another instance was started with this request.
    Call(Call),
    /// Files or text dragged over a window; `None` when it leaves.
    Drag(isize, Option<(i32, i32)>),
    Drop(isize, Vec<String>, Option<String>),
    /// A screen reader or another tool wants something from the place with this number.
    Ask(isize, usize, crate::uia::Ask),
    /// The settings window changed size, or was asked to close.
    Resized(isize),
    Closed(isize),
    /// Keys registered with Windows were pressed.
    Hotkey(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Show = 1,
    Quit = 2,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static TEXT_CURSOR: Cell<bool> = const { Cell::new(false) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    static CALLED: Cell<bool> = const { Cell::new(false) };
    static WATCHED: Cell<isize> = const { Cell::new(0) };
    static IDS: Cell<[u32; 3]> = const { Cell::new([0; 3]) };
}

pub const WAKE: u32 = WM_APP + 1;
/// Callback of the reserved strips.
pub const STRIP: u32 = WM_APP + 2;
/// The shell's word that the Recycle Bin changed (T19).
pub const BIN: u32 = WM_APP + 3;

pub fn push(e: Ev) {
    QUEUE.with_borrow_mut(|q| {
        if let (Ev::Move(a, ..), Some(Ev::Move(b, ..))) = (&e, q.back()) {
            if a == b {
                q.pop_back();
            }
        }
        q.push_back(e);
    });
    // Many messages are sent, not posted, and `GetMessageW` handles those without returning. A
    // posted one makes it return, so that the event is not left until something else happens.
    if !CALLED.replace(true) {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn next() -> Option<Ev> {
    let e = QUEUE.with_borrow_mut(|q| q.pop_front());
    if e.is_none() {
        CALLED.set(false);
    }
    e
}
/// The pointer over text: a text cursor.
pub fn text_cursor(on: bool) {
    if TEXT_CURSOR.replace(on) != on {
        unsafe {
            if let Ok(c) = LoadCursorW(None, if on { IDC_IBEAM } else { IDC_ARROW }) {
                SetCursor(Some(c));
            }
        }
    }
}

fn call_message() -> u32 {
    // SAFETY: registering a message name has no other effect.
    unsafe { RegisterWindowMessageW(w!("HyaloShellCall")) }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let me = id(h);
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let [shell, explorer, call] = IDS.get();
        match m {
            WM_MOUSEMOVE => {
                if WATCHED.replace(me) != me {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                push(Ev::Move(me, x, y));
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                WATCHED.set(0);
                push(Ev::Leave(me));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => push(Ev::Press(me, Button::Left, x, y)),
            WM_RBUTTONDOWN => push(Ev::Press(me, Button::Right, x, y)),
            WM_MBUTTONDOWN => push(Ev::Press(me, Button::Middle, x, y)),
            WM_LBUTTONUP => push(Ev::Release(me, Button::Left, x, y)),
            WM_RBUTTONUP => push(Ev::Release(me, Button::Right, x, y)),
            WM_MBUTTONUP => push(Ev::Release(me, Button::Middle, x, y)),
            WM_CAPTURECHANGED => push(Ev::Lost),
            WM_MOUSEWHEEL => {
                let mut p = POINT { x, y };
                let _ = ScreenToClient(h, &mut p);
                push(Ev::Wheel(me, (w.0 >> 16) as i16 as i32, p.x, p.y));
            }
            WM_SETCURSOR => {
                if let Ok(c) = LoadCursorW(None, if TEXT_CURSOR.get() { IDC_IBEAM } else { IDC_ARROW }) {
                    SetCursor(Some(c));
                }
                return LRESULT(1);
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                push(Ev::Key(w.0 as u16));
                // Alt+F4 must reach nobody, F10 must not open a menu.
                if m == WM_KEYDOWN {
                    return LRESULT(0);
                }
            }
            WM_SYSCOMMAND | WM_CLOSE => return LRESULT(0),
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        push(Ev::Char(c));
                    }
                }
            }
            WM_ACTIVATE => {
                push(Ev::Active(me, w.0 & 0xffff != WA_INACTIVE as usize));
                // This is what gives the window the keyboard.
                return DefWindowProcW(h, m, w, l);
            }
            WM_CLIPBOARDUPDATE => push(Ev::Clipboard),
            WM_HOTKEY => push(Ev::Hotkey(w.0 as i32)),
            WM_SETTINGCHANGE => push(Ev::Settings(w.0 as u32)),
            WM_DISPLAYCHANGE | WM_DPICHANGED => push(Ev::Display),
            WM_TIMECHANGE => push(Ev::Clock),
            WM_POWERBROADCAST => match w.0 as u32 {
                PBT_APMRESUMEAUTOMATIC => push(Ev::Resumed),
                PBT_POWERSETTINGCHANGE => {
                    let s = &*(l.0 as *const POWERBROADCAST_SETTING);
                    if s.PowerSetting == windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE {
                        push(Ev::Visible(s.Data[0] != 0));
                    }
                }
                _ => push(Ev::Power),
            },
            WM_WTSSESSION_CHANGE => match w.0 as u32 {
                WTS_SESSION_LOCK => push(Ev::Visible(false)),
                WTS_SESSION_UNLOCK => push(Ev::Visible(true)),
                // The live wallpaper pauses in a remote session.
                WTS_REMOTE_CONNECT | WTS_REMOTE_DISCONNECT | WTS_CONSOLE_CONNECT | WTS_CONSOLE_DISCONNECT => push(Ev::Power),
                _ => {}
            },
            WM_QUERYENDSESSION => {
                push(Ev::Ending);
                return LRESULT(1);
            }
            WM_ENDSESSION if w.0 != 0 => smooth_platform::taskbar::give_back(std::time::Duration::from_secs(2)),
            WM_GETOBJECT => {
                if let Some(r) = crate::uia::answer(h, w, l) {
                    return r;
                }
                return DefWindowProcW(h, m, w, l);
            }
            // ABN_FULLSCREENAPP and friends: look at the windows again.
            // ABN_POSCHANGED: Explorer has worked out anew what windows may use.
            STRIP if w.0 == 1 => push(Ev::Strip),
            STRIP => push(Ev::Shell(4, 0)),
            BIN => push(Ev::Bin),
            _ if m == shell && shell != 0 => push(Ev::Shell(w.0 as u32, l.0)),
            _ if m == explorer && explorer != 0 => push(Ev::Explorer),
            _ if m == call && call != 0 => push(Ev::Call(if w.0 == Call::Quit as usize { Call::Quit } else { Call::Show })),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

pub const CLASS: PCWSTR = w!("HyaloShell");
const PAGE: PCWSTR = w!("HyaloSettings");

/// The settings window: an ordinary one, with a frame, minimise and resize. Its mouse and keys go the way
/// of the others; what makes it a window goes to Windows.
unsafe extern "system" fn page_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: called by Windows on our thread with a window of ours; `proc` only writes events down.
    unsafe {
        match m {
            // The frame keeps its own cursors for resizing.
            WM_SETCURSOR if (l.0 & 0xffff) as u32 != HTCLIENT => DefWindowProcW(h, m, w, l),
            WM_MOUSEMOVE | 0x02A3 | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_CAPTURECHANGED | WM_MOUSEWHEEL
            | WM_SETCURSOR | WM_CHAR | WM_GETOBJECT => proc(h, m, w, l),
            WM_KEYDOWN => {
                push(Ev::Key(w.0 as u16));
                LRESULT(0)
            }
            // Alt with a key, so that it can be recorded; Alt+F4 and Alt+Space still work.
            WM_SYSKEYDOWN => {
                push(Ev::Key(w.0 as u16));
                DefWindowProcW(h, m, w, l)
            }
            // No menu: no beep for Alt with a letter.
            WM_SYSCHAR => LRESULT(0),
            WM_ACTIVATE => {
                push(Ev::Active(id(h), w.0 & 0xffff != WA_INACTIVE as usize));
                DefWindowProcW(h, m, w, l)
            }
            WM_SIZE => {
                push(Ev::Resized(id(h)));
                LRESULT(0)
            }
            WM_CLOSE => {
                push(Ev::Closed(id(h)));
                LRESULT(0)
            }
            WM_GETMINMAXINFO => {
                let i = &mut *(l.0 as *mut MINMAXINFO);
                let k = GetDpiForWindow(h).max(96) as i32;
                i.ptMinTrackSize = POINT { x: 640 * k / 96, y: 460 * k / 96 };
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                push(Ev::Resized(id(h)));
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

/// Make the settings window, `w`×`h` units, in the middle of the screen with the pointer. Not shown yet.
pub fn page_window(title: &str, w: f32, h: f32) -> Result<isize> {
    // SAFETY: plain window creation on our thread; every handle passed is ours or null.
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let icon = LoadIconW(Some(hi.into()), PCWSTR(1 as _)).ok();
        let wc = WNDCLASSW { lpfnWndProc: Some(page_proc), hInstance: hi.into(), lpszClassName: PAGE, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon.unwrap_or_default(), ..Default::default() };
        // A second registration fails, which is fine.
        RegisterClassW(&wc);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let mut dpi = (96u32, 96u32);
        let _ = windows::Win32::UI::HiDpi::GetDpiForMonitor(mon, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dpi.0, &mut dpi.1);
        let k = dpi.0.max(96) as f32 / 96.0;
        let a = mi.rcWork;
        let (pw, ph) = (((w * k) as i32).min(a.right - a.left - 40), ((h * k) as i32).min(a.bottom - a.top - 40));
        let mut r = RECT { left: 0, top: 0, right: pw, bottom: ph };
        let _ = windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, false, WS_EX_NOREDIRECTIONBITMAP, dpi.0);
        let (fw, fh) = (r.right - r.left, r.bottom - r.top);
        let (x, y) = (a.left + (a.right - a.left - fw) / 2, a.top + (a.bottom - a.top - fh) / 2);
        let hw = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, PAGE, &HSTRING::from(title), WS_OVERLAPPEDWINDOW, x, y, fw, fh, None, None, Some(hi.into()), None)?;
        let dark = BOOL(!smooth_platform::util::system_look().dark as i32 ^ 1);
        use windows::Win32::Graphics::Dwm::*;
        let _ = DwmSetWindowAttribute(hw, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        cloak(hw);
        Ok(id(hw))
    }
}
/// The inside of a window, in pixels.
pub fn client(h: isize) -> (i32, i32) {
    let mut r = RECT::default();
    // SAFETY: reads the size of a window of ours into a local.
    unsafe {
        let _ = GetClientRect(hwnd(h), &mut r);
    }
    (r.right - r.left, r.bottom - r.top)
}
/// How many pixels one unit is in that window.
pub fn scale_of(h: isize) -> f32 {
    // SAFETY: asks about a window of ours.
    unsafe { GetDpiForWindow(hwnd(h)).max(96) as f32 / 96.0 }
}
/// Show it and give it the keyboard; a minimised one comes back.
pub fn bring(h: isize) {
    // SAFETY: works on a window of ours.
    unsafe {
        if IsIconic(hwnd(h)).as_bool() {
            let _ = ShowWindow(hwnd(h), SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd(h), SW_SHOW);
        }
        smooth_platform::util::earn_foreground();
        let _ = SetForegroundWindow(hwnd(h));
    }
}
/// Ask Windows for keys; `false` when something else has them.
pub fn hotkey(host: isize, id: i32, mods: u32, vk: u32) -> bool {
    // SAFETY: registers keys for a window of ours on this thread.
    unsafe { RegisterHotKey(Some(hwnd(host)), id, HOT_KEY_MODIFIERS(mods), vk).is_ok() }
}
pub fn unhotkey(host: isize, id: i32) {
    // SAFETY: gives back keys this window registered.
    unsafe {
        let _ = UnregisterHotKey(Some(hwnd(host)), id);
    }
}
/// Keep a window of ours above the others, or let it go back among them.
pub fn topmost(h: isize, on: bool) {
    // SAFETY: changes only the z-order of a window of ours; it is not moved, sized or activated.
    unsafe {
        let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = SetWindowPos(hwnd(h), Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
/// The theme of the frame follows ours.
pub fn dark_frame(h: isize, dark: bool) {
    let on = BOOL(dark as i32);
    // SAFETY: sets one attribute of a window of ours from a local.
    unsafe {
        use windows::Win32::Graphics::Dwm::*;
        let _ = DwmSetWindowAttribute(hwnd(h), DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
    }
}
const HOST: PCWSTR = w!("HyaloShellHost");

pub fn register() -> Result<()> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        IDS.set([RegisterWindowMessageW(w!("SHELLHOOK")), RegisterWindowMessageW(w!("TaskbarCreated")), call_message()]);
        for name in [CLASS, HOST] {
            let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
        }
        Ok(())
    }
}

/// Instances with different data are different programs.
fn home() -> HSTRING {
    smooth_platform::util::data_dir().as_os_str().into()
}
/// Every window made from now on is cloaked: painted as always, but never seen and never in the way. For
/// measurements only.
pub static CLOAKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn cloak(h: HWND) {
    use windows::Win32::Graphics::Dwm::*;
    if CLOAKED.load(std::sync::atomic::Ordering::Relaxed) {
        let on = BOOL(1);
        // SAFETY: a window of our own and a value of the size given.
        let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_CLOAK, &on as *const _ as _, 4) };
    }
}
/// The processes of every running copy of the shell, this one included: each has a window that hears about the system.
pub fn copies() -> Vec<u32> {
    let mut out = vec![];
    let mut last = None;
    // SAFETY: looks windows up by their class; a window that goes meanwhile ends the walk.
    unsafe {
        while let Ok(h) = FindWindowExW(None, last, HOST, None) {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            out.push(pid);
            last = Some(h);
        }
    }
    out
}
/// The window that hears about the system. Never shown.
pub fn host() -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, HOST, &home(), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)?;
        let _ = RegisterShellHookWindow(h);
        let _ = RegisterPowerSettingNotification(h.into(), &windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        // Another instance may run without our rights, or with more, and Explorer always runs without those of an administrator.
        for m in IDS.get() {
            let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None);
        }
        Ok(id(h))
    }
}

/// A pair of windows covering one screen: one that shows things and lets every click through,
/// and one that is invisible and takes the clicks, but only where something is shown.
pub fn pair(x: i32, y: i32, w: i32, h: i32) -> Result<(isize, isize)> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let common = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let show = CreateWindowExW(common | WS_EX_TRANSPARENT | WS_EX_LAYERED, CLASS, w!(""), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
        let _ = SetLayeredWindowAttributes(show, COLORREF(0), 255, LWA_ALPHA);
        // From Explorer, see `host`.
        let _ = ChangeWindowMessageFilterEx(show, STRIP, MSGFLT_ALLOW, None);
        let input = CreateWindowExW(common, CLASS, &HSTRING::from(smooth_core::APP), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None).inspect_err(|_| destroy(id(show)))?;
        SetWindowRgn(input, Some(CreateRectRgn(0, 0, 0, 0)), false);
        for h in [show, input] {
            let on = BOOL(1);
            use windows::Win32::Graphics::Dwm::*;
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            // Neither shows up in Win+Tab, and "show desktop" leaves them alone.
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
            cloak(h);
        }
        Ok((id(show), id(input)))
    }
}
/// Leave a window out of screenshots, recordings and screen sharing, or put it back in (I23). It is still seen here.
pub fn hide_from_capture(h: isize, on: bool) {
    // SAFETY: an attribute of a window of our own.
    let _ = unsafe { SetWindowDisplayAffinity(hwnd(h), if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) };
}
/// Let the window take clicks in these rounded boxes (`left, top, right, bottom, radius`) only.
pub fn region(input: isize, boxes: &[(i32, i32, i32, i32, i32)]) {
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for (l, t, r, b, q) in boxes {
            let one = CreateRoundRectRgn(*l, *t, *r + 1, *b + 1, *q * 2, *q * 2);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        SetWindowRgn(hwnd(input), Some(all), false);
    }
}
pub fn visible(h: isize, on: bool) {
    unsafe {
        let _ = ShowWindow(hwnd(h), if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}
pub fn raise(h: isize) {
    unsafe {
        let _ = SetWindowPos(hwnd(h), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
}
pub fn destroy(h: isize) {
    unsafe {
        let _ = DestroyWindow(hwnd(h));
    }
}
/// Make the thread that owns a window look at the list of events.
pub fn nudge(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_NULL, WPARAM(0), LPARAM(0));
    }
}
/// Does one of our windows hold the mouse?
pub fn captured() -> bool {
    unsafe { !GetCapture().is_invalid() }
}
pub fn capture(h: Option<isize>) {
    unsafe {
        match h {
            Some(h) => {
                SetCapture(hwnd(h));
            }
            None => {
                let _ = ReleaseCapture();
            }
        }
    }
}
/// Take the keyboard.
pub fn focus(h: isize) {
    unsafe {
        smooth_platform::util::earn_foreground();
        let _ = SetForegroundWindow(hwnd(h));
        let _ = SetFocus(Some(hwnd(h)));
    }
}
pub fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}
/// Tell the input method where the caret is, so its window opens next to it.
pub fn caret(h: isize, x: i32, y: i32, height: i32) {
    use windows::Win32::UI::Input::Ime::*;
    unsafe {
        let c = ImmGetContext(hwnd(h));
        if !c.is_invalid() {
            let p = POINT { x, y };
            let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: p, rcArea: Default::default() });
            let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: p, rcArea: RECT { left: x, top: y, right: x + 1, bottom: y + height } });
            let _ = ImmReleaseContext(hwnd(h), c);
        }
    }
}

/// Whether an instance is running and has come far enough to be spoken to.
pub fn there() -> bool {
    unsafe { FindWindowW(HOST, &home()).is_ok() }
}
/// Send a request to the instance that is already running.
pub fn call(c: Call) -> Option<u32> {
    unsafe {
        let h = FindWindowW(HOST, &home()).ok()?;
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        PostMessageW(Some(h), call_message(), WPARAM(c as usize), LPARAM(0)).ok().map(|_| pid)
    }
}

/// The pair of windows of the widgets on one screen's desktop: like `pair`, but at the very bottom of the window
/// order instead of on top. They are ordinary windows of ours, not children of the desktop, so they stay
/// clickable whatever Explorer does with its own windows.
pub fn desk_pair(x: i32, y: i32, w: i32, h: i32) -> Result<(isize, isize)> {
    // SAFETY: window creation and attributes on our own thread with handles we just made; on failure the first
    // window is destroyed again.
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let common = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let show = CreateWindowExW(common | WS_EX_TRANSPARENT | WS_EX_LAYERED, CLASS, w!(""), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
        let _ = SetLayeredWindowAttributes(show, COLORREF(0), 255, LWA_ALPHA);
        let input =
            CreateWindowExW(common, CLASS, &HSTRING::from(format!("{} widgets", smooth_core::APP)), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None).inspect_err(|_| destroy(id(show)))?;
        SetWindowRgn(input, Some(CreateRectRgn(0, 0, 0, 0)), false);
        for h in [show, input] {
            let on = BOOL(1);
            use windows::Win32::Graphics::Dwm::*;
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            // Not in Win+Tab, and Peek leaves them alone.
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
            cloak(h);
        }
        // The input window first, so that the one that shows stays under it.
        for h in [input, show] {
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        Ok((id(show), id(input)))
    }
}
/// Put the widgets' windows in the band of topmost windows, just while show desktop has the desktop in front; or
/// back at the very bottom.
pub fn desk_front(show: isize, input: isize, front: bool) {
    // SAFETY: changes only the place in the window order of two windows of ours; nothing is moved or activated.
    unsafe {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        if front {
            for h in [show, input] {
                let _ = SetWindowPos(hwnd(h), Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
        } else {
            for h in [show, input] {
                let _ = SetWindowPos(hwnd(h), Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
            }
            for h in [input, show] {
                let _ = SetWindowPos(hwnd(h), Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
            }
        }
    }
}
