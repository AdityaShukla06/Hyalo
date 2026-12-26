//! Proof that a window can live between the wallpaper and the desktop icons.
//!
//! `cargo run -p smooth-platform --example wallpaper_spike -- [video.mp4] [seconds]`
//!
//! Shows a solid colour for three seconds, then the video in a loop, on the main screen. Ends after the given
//! seconds (default 20) or with Ctrl+C. Windows removes the window by itself if the process is killed.
use smooth_core::video::Fit;
use smooth_platform::desktop;
use smooth_platform::video::{self, Device, Output, Player};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: standard window procedure; painting uses only the DC Windows gives us.
    unsafe {
        if m == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let b = CreateSolidBrush(COLORREF(0x00a05020));
            FillRect(dc, &ps.rcPaint, b);
            let _ = DeleteObject(b.into());
            let _ = EndPaint(h, &ps);
            return LRESULT(0);
        }
        DefWindowProcW(h, m, w, l)
    }
}

fn pump() {
    let mut m = MSG::default();
    // SAFETY: plain message pump of this thread.
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    }
}

/// Show what the compositor draws for the desktop in a small window at the bottom right for a moment, and save
/// it as a picture. Only for checking with the desktop covered by other windows.
fn peek(source: isize, screen: smooth_core::Rect, file: &str) {
    use windows::Win32::Graphics::Dwm::*;
    let (w, h) = (480, 270);
    let (x, y) = (screen.right() as i32 - w - 10, screen.bottom() as i32 - h - 60);
    // SAFETY: our own short-lived window and GDI objects, all released before returning.
    unsafe {
        let inst = GetModuleHandleW(None).unwrap();
        let class = w!("HyaloWallpaperPeek");
        let black = GetStockObject(BLACK_BRUSH);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: inst.into(), lpszClassName: class, hbrBackground: HBRUSH(black.0), ..Default::default() });
        let Ok(win) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!("peek"), WS_POPUP, x, y, w, h, None, None, Some(inst.into()), None) else {
            return;
        };
        let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
        if let Ok(t) = DwmRegisterThumbnail(win, desktop_hwnd(source)) {
            let props = DWM_THUMBNAIL_PROPERTIES { dwFlags: 0x1 | 0x8, rcDestination: RECT { left: 0, top: 0, right: w, bottom: h }, fVisible: true.into(), ..Default::default() };
            let _ = DwmUpdateThumbnailProperties(t, &props);
            for _ in 0..20 {
                pump();
                std::thread::sleep(Duration::from_millis(25));
            }
            let sdc = GetDC(None);
            let mdc = CreateCompatibleDC(Some(sdc));
            let bmp = CreateCompatibleBitmap(sdc, w, h);
            let old = SelectObject(mdc, bmp.into());
            let _ = BitBlt(mdc, 0, 0, w, h, Some(sdc), x, y, SRCCOPY);
            let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut px = vec![0u8; (w * h * 4) as usize];
            GetDIBits(mdc, bmp, 0, h as u32, Some(px.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
            SelectObject(mdc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mdc);
            ReleaseDC(None, sdc);
            let _ = DwmUnregisterThumbnail(t);
            let mut f = Vec::with_capacity(54 + px.len());
            f.extend_from_slice(b"BM");
            f.extend_from_slice(&(54 + px.len() as u32).to_le_bytes());
            f.extend_from_slice(&[0; 4]);
            f.extend_from_slice(&54u32.to_le_bytes());
            f.extend_from_slice(&40u32.to_le_bytes());
            f.extend_from_slice(&w.to_le_bytes());
            f.extend_from_slice(&h.to_le_bytes());
            f.extend_from_slice(&1u16.to_le_bytes());
            f.extend_from_slice(&32u16.to_le_bytes());
            f.extend_from_slice(&[0; 24]);
            f.extend_from_slice(&px);
            let _ = std::fs::write(file, f);
            println!("peek saved to {file}");
        }
        let _ = DestroyWindow(win);
    }
}

unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: passes everything on.
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn desktop_hwnd(h: isize) -> HWND {
    HWND(h as _)
}

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let path = a.get(1).cloned();
    let secs: u64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(20);
    let peeking = a.iter().any(|s| s == "--peek");
    let composed = a.iter().any(|s| s == "--dcomp");

    let t = Instant::now();
    let Some(layout) = desktop::find() else {
        println!("no desktop layer found");
        return Ok(());
    };
    println!("layout: {layout:?} ({} ms)", t.elapsed().as_millis());
    let (_, screen) = desktop::screens()[0];
    println!("main screen: {screen:?}");

    // SAFETY: an ordinary window of ours; it is destroyed below, or by Windows when the process ends.
    let hwnd = unsafe {
        let inst = GetModuleHandleW(None)?;
        let class = w!("HyaloWallpaperSpike");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: class, ..Default::default() });
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | if composed { WS_EX_NOREDIRECTIONBITMAP } else { WINDOW_EX_STYLE(0) },
            class,
            w!("Hyalo wallpaper"),
            WS_POPUP | WS_DISABLED,
            0,
            0,
            screen.w as i32,
            screen.h as i32,
            None,
            None,
            Some(inst.into()),
            None,
        )?
    };
    let h = hwnd.0 as isize;
    println!("attach: {}", desktop::attach(h, &layout, screen));
    // SAFETY: plain query.
    let pt = POINT { x: (screen.x + screen.w / 2.0) as i32, y: (screen.y + screen.h / 2.0) as i32 };
    // Which child of the desktop gets a click there: it must be the icons' window, never ours.
    let top = unsafe {
        let mut p = pt;
        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(desktop_hwnd(layout.parent()), &mut p);
        ChildWindowFromPointEx(desktop_hwnd(layout.parent()), p, CWP_SKIPINVISIBLE | CWP_SKIPDISABLED)
    };
    let icons = match layout {
        desktop::Layout::Raised { icons, .. } => icons,
        desktop::Layout::Classic { .. } => 0,
    };
    println!(
        "a click in the middle goes to {:?}: {}",
        top.0,
        if top.0 as isize == icons {
            "the icons"
        } else if top == hwnd {
            "OURS (wrong)"
        } else {
            "another window"
        }
    );
    let end = Instant::now() + Duration::from_secs(secs);
    let colour_until = Instant::now() + Duration::from_secs(3);
    let colour_until = if composed { Instant::now() } else { colour_until };
    while Instant::now() < colour_until.min(end) {
        pump();
        std::thread::sleep(Duration::from_millis(30));
    }
    if peeking {
        peek(layout.parent(), screen, "target/clips/peek-colour.bmp");
    }
    let mut peeked = !peeking;

    if let Some(path) = path {
        video::start()?;
        let dev = Device::new()?;
        println!("device: hardware {}", dev.hardware);
        let out = Output::new(&dev, h, (screen.w as u32, screen.h as u32), Fit::Fill, composed)?;
        out.clear(&dev, [0.12, 0.31, 0.63])?;
        let mut p = Player::open(&dev, &path)?;
        let mut frames = 0u32;
        let mut started = false;
        let mut since = Instant::now();
        while Instant::now() < end {
            pump();
            for e in p.events() {
                match e {
                    video::Event::Ready => {
                        println!("video {}x{}", p.size.0, p.size.1);
                        p.play();
                        started = true;
                    }
                    video::Event::Failed => {
                        println!("cannot play {path}");
                        return Ok(());
                    }
                    video::Event::Other => {}
                }
            }
            if !out.wait() {
                std::thread::sleep(Duration::from_millis(16));
            }
            if started && p.tick() {
                p.draw(&out)?;
                frames += 1;
            }
            if !peeked && frames > 60 {
                peeked = true;
                peek(layout.parent(), screen, "target/clips/peek-video.bmp");
            }
            if since.elapsed() >= Duration::from_secs(5) {
                println!("{:.1} frames a second, video memory {} MB", frames as f32 / since.elapsed().as_secs_f32(), dev.video_memory() >> 20);
                frames = 0;
                since = Instant::now();
            }
        }
        drop(p);
        drop(out);
        drop(dev);
        video::stop();
    }
    // SAFETY: our own window.
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    println!("cleaned up");
    Ok(())
}
