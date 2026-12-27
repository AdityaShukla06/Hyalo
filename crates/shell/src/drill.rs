//! Drills for automatic checks, `hyalo --try --drill <name>` with `HYALO_TEST=1`: the program does something on a
//! timetable, looks at the screen and at its own visuals while it happens, writes `drill.txt` and pictures into
//! the folder `drill`, and ends. Nothing here runs otherwise.
use crate::app::{App, Tick};
use crate::state::*;
use smooth_core::config::{Island, SwitchStyle};
use smooth_core::Rect;
use smooth_platform::check::{self, Pacer};
use smooth_platform::keys;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Start and a menu rising out of the bar, looked at while they move, then interrupted twenty times (T10).
    Drop,
    /// Alt+Tab in every style over plain windows of a helper process: time to the first picture, frames, memory, and
    /// the next window chosen twenty times while the pictures still travel (T20).
    Switcher,
    /// A window put away from the bar pouring into it, with Windows' own animation off for that window: time to the
    /// first movement, pictures, frames, and twenty pours cut short by the next (T11).
    Pour,
}
impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "drop" => Some(Kind::Drop),
            "switcher" => Some(Kind::Switcher),
            "pour" => Some(Kind::Pour),
            _ => None,
        }
    }
}

pub struct Drill {
    pub kind: Kind,
    step: u32,
    log: Vec<String>,
    /// Visuals and memory before anything happened.
    base: (usize, (u64, u64)),
    pacer: Option<Pacer>,
    /// When the current movement started.
    t0: Instant,
    seed: u64,
    /// Where to look on the screen, in pixels of the desktop.
    look: Option<(i32, i32, i32, i32)>,
    /// The bar has been asked to come and rest first.
    ready: bool,
    /// The helper process with windows to switch between.
    helper: Option<std::process::Child>,
}
impl Drill {
    pub fn new(kind: Kind) -> Drill {
        Drill { kind, step: 0, log: vec![], base: (0, (0, 0)), pacer: None, t0: Instant::now(), seed: 0x9E37_79B9_7F4A_7C15, look: None, ready: false, helper: None }
    }
    /// The same "random" waits every run, between `lo` and `hi` milliseconds.
    fn wait(&mut self, lo: u64, hi: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        lo + self.seed % (hi - lo + 1)
    }
}

/// The moments after a start at which the screen is looked at, in milliseconds.
const OPENING: [u64; 7] = [16, 50, 90, 140, 200, 300, 500];
const CLOSING: [u64; 6] = [16, 50, 100, 160, 240, 400];
/// How often each movement is interrupted.
const ROUNDS: u32 = 20;

impl App {
    pub fn drill_step(&mut self) {
        let Some(mut d) = self.drill.take() else { return };
        let next = match d.kind {
            Kind::Drop => self.drop_drill(&mut d),
            Kind::Switcher => self.switcher_drill(&mut d),
            Kind::Pour => self.pour_drill(&mut d),
        };
        match next {
            Some(ms) => {
                self.drill = Some(d);
                self.after(Tick::Drill, ms);
            }
            None => {
                let text = d.log.join("\n") + "\n";
                let _ = std::fs::write(crate::app::file("drill.txt"), &text);
                println!("{text}");
                self.quit();
            }
        }
    }

    /// Every visual on every screen.
    fn visuals(&self) -> usize {
        self.screens.iter().map(|s| s.visuals()).sum()
    }
    /// Start timing frames.
    fn frames_from(&self, d: &mut Drill) {
        d.pacer = Some(check::pace());
    }
    /// How evenly the compositor presented frames since `frames_from`.
    fn frames_say(&self, d: &mut Drill, what: &str) {
        let Some(p) = d.pacer.take() else { return };
        let mut t = p.end();
        if t.len() < 3 {
            d.log.push(format!("{what}: too few frames timed"));
            return;
        }
        t.remove(0);
        let total: f32 = t.iter().sum();
        let mut s = t.clone();
        s.sort_by(f32::total_cmp);
        let q = |f: f32| s[((s.len() - 1) as f32 * f) as usize];
        let long = t.iter().filter(|x| **x > q(0.5) * 1.6).count();
        d.log.push(format!(
            "{what}: {} frames in {:.0} ms; frame time median {:.2} ms, 95% {:.2} ms, longest {:.2} ms; {long} took over 1.6 times the median",
            t.len(),
            total,
            q(0.5),
            q(0.95),
            s[s.len() - 1]
        ));
    }
    /// A picture of where things happen, saved as `drill/<name>.png`.
    fn picture(&self, d: &Drill, name: &str) {
        let Some((x, y, w, h)) = d.look else { return };
        let Some(p) = check::grab(x, y, w, h) else { return };
        let dir = crate::app::file("drill");
        let _ = std::fs::create_dir_all(&dir);
        let _ = smooth_platform::image::save_png(&dir.join(format!("{name}.png")), &p);
    }
    /// The part of the first screen around `r` and the bar, in pixels of the desktop.
    fn around(&self, r: Rect) -> Option<(i32, i32, i32, i32)> {
        let s = self.screens.first()?;
        let k = s.scale;
        let apps = s.island(Island::Apps).unwrap_or(r);
        let (x0, y0) = (r.x.min(apps.x), r.y.min(apps.y));
        let u = smooth_core::rect(x0, y0, r.right().max(apps.right()) - x0, r.bottom().max(apps.bottom()) - y0).inset(-24.0, -24.0);
        let x = (s.m.x as f32 + u.x * k).max(s.m.x as f32) as i32;
        let y = (s.m.y as f32 + u.y * k).max(s.m.y as f32) as i32;
        let right = (s.m.x as f32 + u.right() * k).min((s.m.x + s.m.w) as f32) as i32;
        let bottom = (s.m.y as f32 + u.bottom() * k).min((s.m.y + s.m.h) as f32) as i32;
        Some((x, y, right - x, bottom - y))
    }
    fn memory_say(&self, d: &mut Drill, what: &str) {
        let (private, set) = check::memory();
        d.log.push(format!("{what}: private bytes {:.1} MB, working set {:.1} MB", private as f64 / 1048576.0, set as f64 / 1048576.0));
    }

    fn drop_drill(&mut self, d: &mut Drill) -> Option<u64> {
        // The bar comes back first, if a window had sent it away, and rests.
        if !d.ready {
            d.ready = true;
            self.aside();
            self.paint_now();
            return Some(1200);
        }
        let step = d.step;
        d.step += 1;
        let menu_at = || -> Option<(isize, f32, f32)> {
            let s = self.screens.first()?;
            let a = s.island(Island::Apps)?;
            Some((s.m.id, a.x + a.w * 0.6, a.cy()))
        };
        match step {
            0 => {
                d.base = (self.visuals(), check::memory());
                d.log.push(format!(
                    "{} {}, drill: drop; bar on the {:?} edge, drop {}",
                    smooth_core::APP,
                    env!("CARGO_PKG_VERSION"),
                    self.st.cfg.bar.edge,
                    if self.st.cfg.bar.drop { "on" } else { "off" }
                ));
                d.log.push(format!("visuals before: {}", d.base.0));
                self.memory_say(d, "memory before");
                d.log.push(format!("bar before: {:?}; {}", self.screens.first().map(|s| s.side), self.away_why()));
                self.frames_from(d);
                d.t0 = Instant::now();
                self.open(What::Start, None, None);
                self.paint_now();
                d.log.push(format!("bar after opening: {:?}", self.screens.first().map(|s| s.side)));
                d.look = self.screens.first().and_then(|s| s.surface(crate::overlay::Slot::Pop)).map(|p| p.rect).and_then(|r| self.around(r));
                Some(OPENING[0])
            }
            n @ 1..=7 => {
                self.picture(d, &format!("start-open-{:03}ms", d.t0.elapsed().as_millis()));
                if n == 3 {
                    d.log.push(format!("visuals while Start rises: {}", self.visuals()));
                    d.log.push(format!("looked at {:?}", d.look));
                    if let Some(s) = self.screens.first() {
                        let whole = Drill { look: Some((s.m.x, s.m.y, s.m.w, s.m.h)), ..Drill::new(d.kind) };
                        self.picture(&whole, "screen");
                    }
                }
                match OPENING.get(n as usize) {
                    Some(t) => Some(t.saturating_sub(d.t0.elapsed().as_millis() as u64).max(1)),
                    None => Some(100),
                }
            }
            8 => {
                self.frames_say(d, "Start rising");
                self.memory_say(d, "memory while Start is open");
                self.frames_from(d);
                d.t0 = Instant::now();
                self.close(false);
                self.paint_now();
                Some(CLOSING[0])
            }
            n @ 9..=14 => {
                self.picture(d, &format!("start-close-{:03}ms", d.t0.elapsed().as_millis()));
                match CLOSING.get((n - 8) as usize) {
                    Some(t) => Some(t.saturating_sub(d.t0.elapsed().as_millis() as u64).max(1)),
                    None => Some(400),
                }
            }
            15 => {
                self.frames_say(d, "Start pulled back");
                d.log.push(format!("visuals after closing once: {} (before {})", self.visuals(), d.base.0));
                // A menu on the bar.
                if let Some((m, x, y)) = menu_at() {
                    self.frames_from(d);
                    d.t0 = Instant::now();
                    self.open_menu(What::Menu(Menu::Bar), m, x, y);
                    self.paint_now();
                    d.look = self.screens.first().and_then(|s| s.surface(crate::overlay::Slot::Menu)).map(|p| p.rect).and_then(|r| self.around(r));
                }
                Some(90)
            }
            16 => {
                self.picture(d, "menu-open-090ms");
                Some(410)
            }
            17 => {
                self.frames_say(d, "menu rising");
                self.close_menu();
                self.paint_now();
                Some(600)
            }
            // Twenty times Start, then twenty times the menu, each closed and opened again at odd moments.
            n if n < 18 + ROUNDS * 4 => {
                let k = n - 18;
                let start = k < ROUNDS * 2;
                if k == 0 || k == ROUNDS * 2 {
                    self.frames_from(d);
                }
                if k % 2 == 0 {
                    if start {
                        self.open(What::Start, None, None);
                    } else if let Some((m, x, y)) = menu_at() {
                        self.open_menu(What::Menu(Menu::Bar), m, x, y);
                    }
                } else if start {
                    self.close(false);
                } else {
                    self.close_menu();
                }
                self.paint_now();
                if k == ROUNDS * 2 - 1 {
                    self.frames_say(d, "Start interrupted twenty times");
                }
                Some(d.wait(8, 220))
            }
            n if n == 18 + ROUNDS * 4 => {
                self.close_menu();
                self.close(false);
                self.paint_now();
                self.frames_say(d, "menu interrupted twenty times");
                Some(1500)
            }
            _ => {
                let now = self.visuals();
                d.log.push(format!("visuals after interrupting each forty times: {now} (before {}): {}", d.base.0, if now == d.base.0 { "none left behind" } else { "LEFT BEHIND" }));
                self.memory_say(d, "memory after");
                None
            }
        }
    }
}

/// How long the drill waits for the program to settle before it starts.
pub const SETTLE: Duration = Duration::from_secs(3);

/// `hyalo --drill-windows <n>`: the switcher drill's helper. Its windows close after two minutes at the latest.
pub fn windows(n: usize, still: bool) {
    check::plain_windows(n, 120, still);
}

const STYLES: [SwitchStyle; 4] = [SwitchStyle::Grid, SwitchStyle::Ring, SwitchStyle::Fan, SwitchStyle::Flip];

impl App {
    fn pictures(&self) -> usize {
        self.screens.iter().map(|s| s.pictures_shown()).sum()
    }

    fn switcher_drill(&mut self, d: &mut Drill) -> Option<u64> {
        if !d.ready {
            d.ready = true;
            let n: usize = std::env::var("HYALO_DRILL_WINDOWS").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
            d.helper = std::env::current_exe().ok().and_then(|exe| std::process::Command::new(exe).args(["--drill-windows", &n.to_string()]).spawn().ok());
            d.log.push(format!("{} {}, drill: switcher; {n} windows of a helper asked for", smooth_core::APP, env!("CARGO_PKG_VERSION")));
            return Some(2500);
        }
        let (si, k) = ((d.step / 100) as usize, d.step % 100);
        d.step += 1;
        let Some(style) = STYLES.get(si).copied() else {
            if let Some(mut c) = d.helper.take() {
                let _ = c.kill();
            }
            return None;
        };
        let name = format!("{style:?}").to_lowercase();
        let last = 3 + ROUNDS;
        match k {
            0 => {
                self.st.cfg.general.alt_tab_style = style;
                if si == 0 {
                    d.base = (self.visuals(), check::memory());
                    d.log.push(format!("visuals before: {}", d.base.0));
                }
                d.log.push(format!("-- {name}"));
                self.memory_say(d, "memory before");
                self.frames_from(d);
                d.t0 = Instant::now();
                keys::SWITCHING.store(true, Relaxed);
                self.key(keys::Key::Switch(false));
                self.paint_now();
                Some(4)
            }
            1 => {
                let ms = d.t0.elapsed().as_millis() as u64;
                if self.pictures() == 0 && ms < 2000 {
                    // Not yet: look again soon.
                    d.step -= 1;
                    return Some(4);
                }
                d.log.push(format!("{} windows listed; first picture {ms} ms after the key ({} pictures)", self.st.switch.len(), self.pictures()));
                let sheet = |slot| self.screens.first().and_then(|s| s.surface(slot)).map(|p| p.rect);
                d.look = sheet(crate::overlay::Slot::Sheet).or_else(|| sheet(crate::overlay::Slot::Pop)).and_then(|r| self.around(r));
                self.picture(d, &format!("{name}-first"));
                Some(400)
            }
            2 => {
                self.picture(d, &format!("{name}-open"));
                self.frames_say(d, "opening");
                self.memory_say(d, "memory while open");
                self.frames_from(d);
                Some(50)
            }
            n if n < last => {
                self.key(keys::Key::Switch(false));
                self.paint_now();
                if n == 3 + ROUNDS / 2 {
                    d.t0 = Instant::now();
                    return Some(70);
                }
                if n == 4 + ROUNDS / 2 {
                    self.picture(d, &format!("{name}-moving-{}ms", d.t0.elapsed().as_millis()));
                }
                Some(d.wait(8, 220))
            }
            n if n == last => {
                self.key(keys::Key::Switch(false));
                self.paint_now();
                Some(1200)
            }
            n if n == last + 1 => {
                self.frames_say(d, "next window chosen twenty times, then settled");
                self.picture(d, &format!("{name}-settled"));
                self.memory_say(d, "memory while open, after");
                self.key(keys::Key::SwitchKey(windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE.0));
                self.paint_now();
                Some(900)
            }
            _ => {
                let now = self.visuals();
                d.log.push(format!("visuals after closing: {now} (before {}); pictures left: {}", d.base.0, self.pictures()));
                self.memory_say(d, "memory after");
                d.step = (si as u32 + 1) * 100;
                Some(600)
            }
        }
    }
}

/// When pictures of a pour are taken, in milliseconds after it starts.
const POURING: [u64; 6] = [16, 60, 120, 200, 300, 450];

impl App {
    fn pour_drill(&mut self, d: &mut Drill) -> Option<u64> {
        if !d.ready {
            d.ready = true;
            d.helper = std::env::current_exe().ok().and_then(|exe| std::process::Command::new(exe).args(["--drill-windows", "1", "still"]).spawn().ok());
            d.log.push(format!("{} {}, drill: pour; Windows animates minimising: {}", smooth_core::APP, env!("CARGO_PKG_VERSION"), smooth_platform::wins::minimise_animated()));
            self.aside();
            return Some(2500);
        }
        let step = d.step;
        d.step += 1;
        fn target(app: &mut App) -> Option<(isize, isize, Rect)> {
            app.windows();
            let s = app.screens.first()?;
            let a = s.island(Island::Apps)?;
            let w = app.st.wins.iter().find(|w| w.title == "Drill window 1")?;
            Some((w.hwnd, s.m.id, smooth_core::rect(a.cx() - 20.0, a.cy() - 20.0, 40.0, 40.0)))
        }
        // The pour as a click on the bar starts it, without asking whether Windows animates: the helper's window has
        // that turned off for itself. Says how many strips and how long it took to hand them over.
        fn pour(app: &mut App) -> Option<(usize, f32)> {
            let (h, m, button) = target(app)?;
            let t = Instant::now();
            let n = app.screens.iter_mut().find(|s| s.m.id == m)?.pour(&app.st, h, button);
            let ms = t.elapsed().as_secs_f32() * 1000.0;
            smooth_platform::wins::minimize(h);
            app.after(Tick::Pour, 700);
            Some((n, ms))
        }
        match step {
            0 => {
                let Some((h, _, button)) = target(self) else {
                    d.log.push("the helper's window was not found".into());
                    d.step = 1000;
                    return Some(10);
                };
                d.base = (self.visuals(), check::memory());
                self.memory_say(d, "memory before");
                smooth_platform::wins::activate(h);
                d.look = self.around(button.inset(-420.0, -420.0));
                Some(800)
            }
            1 => {
                self.picture(d, "pour-before");
                self.frames_from(d);
                d.t0 = Instant::now();
                match pour(self) {
                    Some((n, ms)) => d.log.push(format!("{n} strips handed to the compositor {ms:.1} ms after the click, before the window went")),
                    None => d.log.push("the pour did not start".into()),
                }
                Some(POURING[0])
            }
            n @ 2..=7 => {
                self.picture(d, &format!("pour-{:03}ms", d.t0.elapsed().as_millis()));
                match POURING.get((n - 1) as usize) {
                    Some(t) => Some(t.saturating_sub(d.t0.elapsed().as_millis() as u64).max(1)),
                    None => Some(800),
                }
            }
            8 => {
                self.frames_say(d, "pouring");
                self.memory_say(d, "memory after one pour");
                d.log.push(format!("thumbnails left after it: {}", self.screens.iter().map(|s| s.pouring()).sum::<usize>()));
                self.frames_from(d);
                Some(10)
            }
            // Twenty times: back, and put away again before the last pour has finished.
            n if n < 9 + ROUNDS * 2 => {
                let Some((h, _, _)) = target(self) else { return Some(50) };
                if n % 2 == 1 {
                    smooth_platform::wins::activate(h);
                    Some(120)
                } else {
                    pour(self);
                    Some(d.wait(8, 220))
                }
            }
            n if n == 9 + ROUNDS * 2 => {
                self.frames_say(d, "twenty pours, each cut short by the next");
                Some(1200)
            }
            _ => {
                d.log.push(format!("thumbnails left after twenty: {}", self.screens.iter().map(|s| s.pouring()).sum::<usize>()));
                self.memory_say(d, "memory after");
                if let Some(mut c) = d.helper.take() {
                    let _ = c.kill();
                }
                None
            }
        }
    }
}
