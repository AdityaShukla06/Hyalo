//! What automatic checks ask of Windows: a picture of part of the screen, the compositor's count of frames, and the
//! memory of this process. Used only by the drills (`--drill`), never while the shell runs normally.
use crate::image::Pixels;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::GetCurrentProcess;

/// What the screen shows in a rectangle of the desktop, as the compositor has put it together.
pub fn grab(x: i32, y: i32, w: i32, h: i32) -> Option<Pixels> {
    if w <= 0 || h <= 0 {
        return None;
    }
    // SAFETY: two device contexts and a bitmap, made, used and freed here; the bitmap is selected out again before
    // it is read and deleted.
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp.into());
        let ok = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY).is_ok();
        SelectObject(mem, old);
        let px = if ok { crate::image::from_hbitmap(bmp) } else { None };
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        // The screen has no transparency; GDI leaves the alpha at nought.
        px.map(|mut p| {
            for q in p.bgra.chunks_mut(4) {
                q[3] = 255;
            }
            p
        })
    }
}

/// Times the compositor's frames while something moves: a thread waits for every frame it presents
/// (`DwmFlush`) and notes how long each took. Stopped with `end`.
pub struct Pacer {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: std::thread::JoinHandle<Vec<f32>>,
}
pub fn pace() -> Pacer {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let s = stop.clone();
    let thread = std::thread::spawn(move || {
        let mut out = vec![];
        let mut last = std::time::Instant::now();
        while !s.load(std::sync::atomic::Ordering::Relaxed) && out.len() < 100_000 {
            // SAFETY: no arguments; it only waits.
            if unsafe { DwmFlush() }.is_err() {
                break;
            }
            let now = std::time::Instant::now();
            out.push((now - last).as_secs_f32() * 1000.0);
            last = now;
        }
        out
    });
    Pacer { stop, thread }
}
impl Pacer {
    /// The time of each frame, in milliseconds.
    pub fn end(self) -> Vec<f32> {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        self.thread.join().unwrap_or_default()
    }
}

/// Private bytes and working set of this process.
pub fn memory() -> (u64, u64) {
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: the structure and its size are passed together.
    unsafe {
        let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
    }
    (m.PrivateUsage as u64, m.WorkingSetSize as u64)
}

/// How many handles, drawing objects and windows and menus this process holds.
pub fn counts() -> (u32, u32, u32) {
    use windows::Win32::System::Threading::{GetGuiResources, GetProcessHandleCount, GR_GDIOBJECTS, GR_USEROBJECTS};
    let mut n = 0;
    // SAFETY: plain questions about our own process.
    unsafe {
        let me = GetCurrentProcess();
        let _ = GetProcessHandleCount(me, &mut n);
        (n, GetGuiResources(me, GR_GDIOBJECTS), GetGuiResources(me, GR_USEROBJECTS))
    }
}

/// Bytes this process has asked its heaps for and not given back, and bytes the heaps hold for that. The first one tells
/// a leak from a heap with holes in it.
pub fn heaps() -> (u64, u64) {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Memory::{GetProcessHeaps, HeapSummary, HEAP_SUMMARY};
    let mut all = [HANDLE::default(); 64];
    // SAFETY: the list has the length that is given; a heap that is gone by now makes its question fail.
    unsafe {
        let n = (GetProcessHeaps(&mut all) as usize).min(all.len());
        all[..n].iter().fold((0, 0), |sum, h| {
            let mut s = HEAP_SUMMARY { cb: size_of::<HEAP_SUMMARY>() as u32, ..Default::default() };
            let ok = HeapSummary(*h, 0, &mut s).as_bool();
            if ok {
                (sum.0 + s.cbAllocated as u64, sum.1 + s.cbCommitted as u64)
            } else {
                sum
            }
        })
    }
}

/// Opens `n` plain windows, each its own colour with its number, cascaded over the main screen, for the switcher drill
/// to switch between. Returns after `secs` seconds or when they are all closed; the process should end then. `still`:
/// Windows does not animate them when they are minimised, as if its own animation were turned off.
pub fn plain_windows(n: usize, secs: u64, still: bool) {
    use windows::core::w;
    use windows::Win32::Foundation::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // SAFETY: a window procedure of this thread's own windows; painting uses only the device context it is given.
        unsafe {
            match m {
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let dc = BeginPaint(h, &mut ps);
                    let mut r = RECT::default();
                    let _ = GetClientRect(h, &mut r);
                    let i = GetWindowLongPtrW(h, GWLP_USERDATA) as u32;
                    let hue = [0x00c06030u32, 0x0030a0c0, 0x0060c030, 0x00c03090, 0x003070e0, 0x0080c0c0][i as usize % 6];
                    let b = CreateSolidBrush(COLORREF(hue));
                    FillRect(dc, &r, b);
                    let _ = DeleteObject(b.into());
                    SetBkMode(dc, TRANSPARENT);
                    SetTextColor(dc, COLORREF(0x00ffffff));
                    let mut text: Vec<u16> = format!("Window {}", i + 1).encode_utf16().collect();
                    DrawTextW(dc, &mut text, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    let _ = EndPaint(h, &ps);
                    LRESULT(0)
                }
                _ => DefWindowProcW(h, m, wp, lp),
            }
        }
    }
    // SAFETY: a window class and windows of this thread, pumped here until the time is up; nothing outlives the call
    // but the windows, which end with the process.
    unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: w!("HyaloDrillWindow"), ..Default::default() };
        RegisterClassW(&wc);
        let mut all = vec![];
        for i in 0..n {
            let (x, y) = (80 + (i as i32 % 12) * 40, 60 + (i as i32 % 12) * 30);
            let title: Vec<u16> = format!("Drill window {}\0", i + 1).encode_utf16().collect();
            if let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("HyaloDrillWindow"), windows::core::PCWSTR(title.as_ptr()), WS_OVERLAPPEDWINDOW, x, y, 720, 460, None, None, Some(inst.into()), None)
            {
                SetWindowLongPtrW(h, GWLP_USERDATA, i as isize);
                if still {
                    let on = windows::core::BOOL::from(true);
                    let _ = DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as _, size_of::<windows::core::BOOL>() as u32);
                }
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                all.push(h);
            }
        }
        let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        let mut m = MSG::default();
        while std::time::Instant::now() < end && all.iter().any(|h| IsWindow(Some(*h)).as_bool()) {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            let _ = MsgWaitForMultipleObjects(None, false, 200, QS_ALLINPUT);
        }
    }
}
