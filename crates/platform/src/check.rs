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
