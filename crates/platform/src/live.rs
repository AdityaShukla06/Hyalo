//! The live wallpaper host: a process of its own (`hyalo --wallpaper-host`), the only one with a hardware
//! graphics device. It reads commands from its standard input, one JSON message per line, and answers on its
//! standard output (see `smooth_core::live`). When its input closes it ends, so it cannot outlive the shell;
//! when it is killed, Windows removes its windows from the desktop by itself.
//!
//! Nothing runs while nothing plays: it then sleeps in `MsgWaitForMultipleObjectsEx`. While a video plays it
//! wakes with the compositor's clock and presents only when the video has a new frame, at most `fps` a second.
use crate::desktop::{self, Layout};
use crate::util::hwnd;
use crate::video::{self, Device, Output, Player};
use smooth_core::live::{Answer, Cmd, Screen};
use smooth_core::rect;
use smooth_core::video::{Colours, Fit};
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    /// Set when the desktop layer has to be found again: its WorkerW went away, Explorer started again,
    /// or one of our windows was destroyed by someone else.
    static LOST: Cell<bool> = const { Cell::new(false) };
    static WORKER: Cell<isize> = const { Cell::new(0) };
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
    static CLOSING: Cell<bool> = const { Cell::new(false) };
}

fn say(a: &Answer) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{}", a.line());
    let _ = o.flush();
}

unsafe extern "system" fn window(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_DESTROY && !CLOSING.get() {
        LOST.set(true);
    }
    if m != 0 && m == TASKBAR.get() {
        LOST.set(true);
    }
    // SAFETY: everything else goes on as usual.
    unsafe { DefWindowProcW(h, m, w, l) }
}

unsafe extern "system" fn destroyed(_: HWINEVENTHOOK, _: u32, h: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj == OBJID_WINDOW.0 && h.0 as isize == WORKER.get() {
        LOST.set(true);
    }
}

const CLASS: PCWSTR = w!("HyaloWallpaper");
const QUIET: PCWSTR = w!("HyaloWallpaperHost");

fn register() {
    // SAFETY: registering our own window classes once.
    unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default();
        for c in [CLASS, QUIET] {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window), hInstance: inst.into(), lpszClassName: c, ..Default::default() });
        }
    }
}

/// Present with a blt-model swap chain instead of DirectComposition. Only for measuring the two against each other
/// (`HYALO_WALLPAPER_BLT=1`); see docs/wallpaper.md.
fn blt() -> bool {
    std::env::var_os("HYALO_WALLPAPER_BLT").is_some()
}

/// A window of ours on the desktop layer, covering one screen.
fn make_window(l: &Layout, r: [i32; 4]) -> Option<isize> {
    // SAFETY: an ordinary window of ours; destroyed in `Surface::drop` or by Windows with the process.
    unsafe {
        let inst = GetModuleHandleW(None).ok()?;
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | if blt() { WINDOW_EX_STYLE(0) } else { WS_EX_NOREDIRECTIONBITMAP },
            CLASS,
            w!("Hyalo live wallpaper"),
            WS_POPUP | WS_DISABLED,
            r[0],
            r[1],
            r[2],
            r[3],
            None,
            None,
            Some(inst.into()),
            None,
        )
        .ok()?;
        let id = h.0 as isize;
        if !desktop::attach(id, l, rect(r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32)) {
            let _ = DestroyWindow(h);
            return None;
        }
        Some(id)
    }
}

struct Surface {
    screen: Screen,
    hwnd: isize,
    out: Output,
    play: bool,
}

impl Drop for Surface {
    fn drop(&mut self) {
        CLOSING.set(true);
        // SAFETY: our own window.
        unsafe {
            let _ = DestroyWindow(hwnd(self.hwnd));
        }
        CLOSING.set(false);
    }
}

struct Slot {
    player: Player,
    ready: bool,
    failed: bool,
    drawn: Instant,
    /// Draw the current frame again, even without a new one: after a change of fit, colours or size.
    dirty: bool,
}

struct Host {
    dev: Device,
    layout: Option<Layout>,
    hook: Option<HWINEVENTHOOK>,
    surfaces: Vec<Surface>,
    slots: HashMap<String, Slot>,
    fit: Fit,
    matrix: Option<[f32; 20]>,
    fps: u32,
    /// The graphics card went away. Everything here was made on it, so the shell starts us afresh.
    gone: bool,
}

impl Host {
    fn find_layer(&mut self) -> bool {
        // SAFETY: unhooking our own hook; the new one listens to Explorer's thread only.
        unsafe {
            if let Some(h) = self.hook.take() {
                let _ = UnhookWinEvent(h);
            }
            self.layout = desktop::find();
            let Some(l) = self.layout else { return false };
            WORKER.set(l.worker());
            let mut pid = 0;
            let thread = GetWindowThreadProcessId(hwnd(l.worker()), Some(&mut pid));
            if thread != 0 {
                let h = SetWinEventHook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_DESTROY, None, Some(destroyed), pid, thread, WINEVENT_OUTOFCONTEXT);
                self.hook = (!h.is_invalid()).then_some(h);
            }
        }
        true
    }

    /// After the layer changed: put our windows back, or make them again if they went with it.
    fn recover(&mut self) {
        LOST.set(false);
        if !self.find_layer() {
            say(&Answer::Lost);
            return;
        }
        let l = self.layout.unwrap();
        // SAFETY: plain check on our own windows.
        let alive = self.surfaces.iter().all(|s| unsafe { IsWindow(Some(hwnd(s.hwnd))).as_bool() && GetParent(hwnd(s.hwnd)).ok() == Some(hwnd(l.parent())) });
        if alive {
            for s in &self.surfaces {
                let r = s.screen.rect;
                desktop::place(s.hwnd, &l, rect(r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32));
            }
            return;
        }
        let screens: Vec<(Screen, bool)> = self.surfaces.drain(..).map(|s| (s.screen.clone(), s.play)).collect();
        for (screen, play) in screens {
            self.add(screen, play);
        }
        for s in self.slots.values_mut() {
            s.dirty = true;
        }
    }

    fn add(&mut self, screen: Screen, play: bool) {
        let Some(l) = self.layout else { return };
        let r = screen.rect;
        let Some(h) = make_window(&l, r) else { return };
        match Output::new(&self.dev, h, (r[2] as u32, r[3] as u32), self.fit, !blt()) {
            Ok(out) => self.surfaces.push(Surface { screen, hwnd: h, out, play }),
            Err(_) => {
                CLOSING.set(true);
                // SAFETY: our own window.
                unsafe {
                    let _ = DestroyWindow(hwnd(h));
                }
                CLOSING.set(false);
            }
        }
    }

    fn show(&mut self, screens: Vec<Screen>, fit: Fit, colours: Colours, fps: u32, at: std::collections::BTreeMap<String, f64>) {
        if self.layout.is_none_or(|l| !desktop::alive(&l)) && !self.find_layer() {
            say(&Answer::Lost);
        }
        self.fit = fit;
        self.fps = fps.clamp(1, 240);
        let m = (!colours.as_made()).then(|| colours.matrix());
        if m.is_none() {
            self.dev.plain_colours();
        }
        self.matrix = m;
        // Screens that are gone, or now show another video, go; the others are moved and resized.
        self.surfaces.retain(|s| screens.iter().any(|n| n.id == s.screen.id && n.video == s.screen.video));
        let l = self.layout;
        for n in &screens {
            if let Some(s) = self.surfaces.iter_mut().find(|s| s.screen.id == n.id) {
                if s.screen.rect != n.rect {
                    let r = n.rect;
                    if let Some(l) = &l {
                        desktop::place(s.hwnd, l, rect(r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32));
                    }
                    let _ = s.out.resize((r[2] as u32, r[3] as u32));
                    s.screen.rect = r;
                }
                s.out.fit = fit;
            } else {
                self.add(n.clone(), false);
            }
        }
        // One player per video, however many screens show it.
        self.slots.retain(|v, _| screens.iter().any(|n| &n.video == v));
        for n in &screens {
            if !self.slots.contains_key(&n.video) && !n.video.is_empty() {
                match Player::open(&self.dev, &n.video) {
                    Ok(player) => {
                        let slot = Slot { player, ready: false, failed: false, drawn: Instant::now() - Duration::from_secs(1), dirty: false };
                        self.slots.insert(n.video.clone(), slot);
                    }
                    Err(_) => say(&Answer::Failed { video: n.video.clone(), why: why(&n.video) }),
                }
            }
        }
        for (v, s) in &mut self.slots {
            if let Some(t) = at.get(v) {
                s.player.seek(*t);
            }
            s.dirty = true;
        }
        self.run_players();
    }

    fn run_players(&mut self) {
        for (v, slot) in &mut self.slots {
            let wanted = self.surfaces.iter().any(|s| &s.screen.video == v && s.play);
            if wanted && slot.ready {
                slot.player.play();
            } else {
                slot.player.pause();
            }
        }
    }

    fn command(&mut self, c: Cmd) {
        match c {
            Cmd::Show { screens, fit, colours, fps, at } => self.show(screens, fit, colours, fps, at),
            Cmd::Run { play } => {
                for s in &mut self.surfaces {
                    if let Some(p) = play.get(&s.screen.id) {
                        s.play = *p;
                    }
                }
                self.run_players();
            }
            Cmd::Still { screen, to } => {
                let found = self.surfaces.iter().find(|s| s.screen.id == screen).and_then(|s| self.slots.get(&s.screen.video).map(|slot| (s, slot)));
                let Some((s, slot)) = found.filter(|(_, slot)| slot.player.has_frame()) else {
                    say(&Answer::Failed { video: String::new(), why: "No frame to keep yet.".into() });
                    return;
                };
                let size = (s.screen.rect[2] as u32, s.screen.rect[3] as u32);
                let saved = slot.player.frame(&self.dev, size, self.fit, self.matrix.as_ref()).ok().filter(|p| crate::image::save_png(std::path::Path::new(&to), p).is_ok());
                match saved {
                    Some(_) => say(&Answer::Still { screen, to, at: slot.player.position(), video: s.screen.video.clone() }),
                    None => say(&Answer::Failed { video: s.screen.video.clone(), why: "The picture could not be saved.".into() }),
                }
            }
            Cmd::Check { video, thumb, width } => say(&self.check(&video, &thumb, width)),
            Cmd::Stats => say(&Answer::Stats { memory: memory(), video_memory: self.dev.video_memory() }),
        }
    }

    /// Open a file without showing it: can it be played, how large is it, and a small picture of it.
    fn check(&self, path: &str, thumb: &str, width: u32) -> Answer {
        let c = video::codec(path);
        let no = |why: String| Answer::Checked { video: path.into(), ok: false, size: [0, 0], hardware: false, why };
        if !std::path::Path::new(path).is_file() {
            return no("The file is not there any more.".into());
        }
        if !c.decoder {
            return no(video::why_not(&c));
        }
        let Ok(mut p) = Player::open(&self.dev, path) else { return no(video::why_not(&c)) };
        let until = Instant::now() + Duration::from_secs(5);
        // Played without being shown until a frame from about a second in arrives.
        let mut target = None;
        let mut shown = 0;
        while Instant::now() < until {
            for e in p.events() {
                match e {
                    video::Event::Failed => return no(video::why_not(&Codec { decoder: false, ..c.clone() })),
                    video::Event::Ready if target.is_none() => {
                        let d = p.duration();
                        let t = if d.is_finite() && d > 0.0 { (d / 3.0).min(1.0) } else { 0.0 };
                        p.seek(t);
                        p.play();
                        target = Some(t);
                    }
                    _ => {}
                }
            }
            // The first frames after a seek can still be empty: wait a few more, and take a black one only near the end.
            if target.is_some_and(|t| p.tick() && p.position() + 0.05 >= t) {
                shown += 1;
            }
            if shown >= 3 {
                let (vw, vh) = p.size;
                let w = width.clamp(16, 1024);
                let h = ((w as u64 * vh.max(1) as u64) / vw.max(1) as u64).clamp(9, 1024) as u32;
                let Ok(px) = p.frame(&self.dev, (w, h), Fit::Stretch, None) else { continue };
                let dark = px.bgra.as_chunks::<4>().0.iter().all(|c| c[0] < 8 && c[1] < 8 && c[2] < 8);
                if dark && Instant::now() + Duration::from_millis(1500) < until {
                    std::thread::sleep(Duration::from_millis(15));
                    continue;
                }
                let _ = crate::image::save_png(std::path::Path::new(thumb), &px);
                return Answer::Checked { video: path.into(), ok: true, size: [vw, vh], hardware: self.dev.hardware && self.dev.decodes(&c.name), why: String::new() };
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        no("Windows took too long to open this video.".into())
    }

    /// New frames to the screens that show them. `true` while anything plays.
    fn frame(&mut self) -> bool {
        let gap = Duration::from_micros(1_000_000 / self.fps.max(1) as u64).saturating_sub(Duration::from_millis(3));
        let mut any = false;
        let mut news: Vec<(String, video::Event, (u32, u32))> = vec![];
        for (v, slot) in &mut self.slots {
            for e in slot.player.events() {
                match e {
                    video::Event::Ready => {
                        slot.ready = true;
                        news.push((v.clone(), e, slot.player.size));
                    }
                    video::Event::Failed => {
                        slot.failed = true;
                        news.push((v.clone(), e, (0, 0)));
                    }
                    _ => {}
                }
            }
            if slot.failed || !slot.ready {
                continue;
            }
            any |= slot.player.playing;
            let new = slot.player.tick();
            if !(new || slot.dirty) || !slot.player.has_frame() {
                continue;
            }
            // Never faster than the limit; a frame that comes too soon is skipped, the next one shown.
            if new && !slot.dirty && slot.drawn.elapsed() < gap {
                continue;
            }
            for s in self.surfaces.iter_mut().filter(|s| &s.screen.video == v) {
                if s.play || slot.dirty || !s.out.shown() {
                    self.gone |= slot.player.draw(&self.dev, &mut s.out, self.matrix.as_ref()).is_err() && self.dev.lost();
                }
            }
            slot.drawn = Instant::now();
            slot.dirty = false;
        }
        let started = news.iter().any(|(_, e, _)| *e == video::Event::Ready);
        for (v, e, size) in news {
            let screens: Vec<String> = self.surfaces.iter().filter(|s| s.screen.video == v).map(|s| s.screen.id.clone()).collect();
            match e {
                video::Event::Ready => say(&Answer::Playing { video: v, size: [size.0, size.1], screens }),
                _ => {
                    let why = why(&v);
                    self.slots.remove(&v);
                    say(&Answer::Failed { video: v, why });
                }
            }
        }
        if started {
            self.run_players();
        }
        any
    }
}

use video::Codec;

fn why(path: &str) -> String {
    if !std::path::Path::new(path).is_file() {
        return "The file is not there any more.".into();
    }
    let c = video::codec(path);
    if c.decoder {
        "Windows could not play this file.".into()
    } else {
        video::why_not(&c)
    }
}

fn memory() -> u64 {
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: the structure and its size are passed together.
    unsafe {
        let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
    }
    m.PrivateUsage as u64
}

/// The host's whole life. Returns the exit code.
pub fn host() -> i32 {
    if video::start().is_err() {
        return 2;
    }
    register();
    // SAFETY: an auto-reset event shared with the reader thread for the life of the process.
    let wake = unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default();
    let queue: Arc<Mutex<VecDeque<Option<Cmd>>>> = Arc::default();
    {
        let (q, w) = (queue.clone(), wake.0 as isize);
        crate::util::thread("wallpaper-input", move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if let Some(c) = Cmd::parse(&line) {
                    q.lock().unwrap().push_back(Some(c));
                    // SAFETY: the event lives as long as the process.
                    unsafe {
                        let _ = SetEvent(HANDLE(w as _));
                    }
                }
            }
            // The shell is gone or let go of us.
            q.lock().unwrap().push_back(None);
            // SAFETY: as above.
            unsafe {
                let _ = SetEvent(HANDLE(w as _));
            }
        });
    }
    let dev = match Device::new() {
        Ok(d) => d,
        Err(e) => {
            say(&Answer::Failed { video: String::new(), why: format!("No graphics device: {e}") });
            return 3;
        }
    };
    TASKBAR.set(desktop::taskbar_created());
    // A hidden top-level window: only those hear that Explorer has started again.
    // SAFETY: our own window, never shown.
    let quiet = unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default();
        CreateWindowExW(WS_EX_TOOLWINDOW, QUIET, w!("Hyalo live wallpaper host"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None).ok()
    };
    let mut h = Host { dev, layout: None, hook: None, surfaces: vec![], slots: HashMap::new(), fit: Fit::Fill, matrix: None, fps: 30, gone: false };
    h.find_layer();
    say(&Answer::Ready { hardware: h.dev.hardware, layout: h.layout.map_or("none", |l| l.name()).into() });
    let mut playing = false;
    'life: loop {
        // Wait: with the compositor while a video plays, otherwise until something happens.
        // SAFETY: plain waits on our own event and message queue.
        unsafe {
            if playing {
                video::wait_frame(Some(wake), 250);
            } else {
                MsgWaitForMultipleObjectsEx(Some(&[wake]), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        loop {
            let next = queue.lock().unwrap().pop_front();
            match next {
                Some(Some(c)) => h.command(c),
                Some(None) => break 'life,
                None => break,
            }
        }
        if LOST.get() {
            h.recover();
        }
        h.frame();
        // A paused video hears of it with the next word from the shell.
        if h.gone || h.dev.lost() {
            return 4;
        }
        // Wake with the compositor while a video plays, and while a player still has a first frame to show.
        playing = h.slots.values().any(|s| s.player.playing || (!s.ready && !s.failed) || s.dirty);
    }
    h.surfaces.clear();
    h.slots.clear();
    // SAFETY: our own hidden window and hook.
    unsafe {
        if let Some(q) = quiet {
            let _ = DestroyWindow(q);
        }
        if let Some(k) = h.hook.take() {
            let _ = UnhookWinEvent(k);
        }
    }
    drop(h);
    video::stop();
    0
}
