//! Two long drills, `HYALO_TEST=1 hyalo --try --drill soak` and `--drill toggles`: the app is used by itself for as long
//! as `HYALO_SOAK` says (seconds), or every switch is turned on and off fifty times. Our windows are cloaked meanwhile,
//! so the person at the PC sees nothing of it. `scripts/soak.py` starts them and looks at memory, handles and threads
//! from outside; what was done is in `soak.txt`, line by line, so that the last line says where it stopped.
use crate::app::{file, App};
use crate::drill::{Drill, Kind};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use smooth_core::config::{CardTab, Tier};
use smooth_core::features::{self as reg, Value};
use smooth_core::modes;
use smooth_core::stash::StashKind;
use smooth_core::tiles::{Msg as M, Progress, Status};
use smooth_platform::check;
use smooth_platform::image::Pixels;
use smooth_platform::media::Track;
use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often each switch is turned on and off again.
const TIMES: u32 = 50;
/// The settings changed while it runs. Nothing here goes online or touches Windows.
const TURN: [&str; 32] = [
    "look.theme",
    "look.surface",
    "look.surface_bar",
    "look.surface_panels",
    "look.corners",
    "look.style",
    "look.speed",
    "look.shape",
    "look.gap",
    "look.resting",
    "look.pet",
    "look.open_size",
    "look.visualizer",
    "look.progress",
    "look.music_back",
    "look.blur",
    "look.tint",
    "access.text",
    "access.contrast",
    "access.motion",
    "general.scale",
    "general.clock",
    "island.alone",
    "island.position",
    "island.side_height",
    "island.stats",
    "bar.edge",
    "bar.style",
    "bar.icon_size",
    "bar.grow",
    "bar.minimal",
    "bar.widgets",
];
/// Never turned on by a drill: they reach out of the program.
const NOT: [&str; 4] = ["general.autostart", "weather.auto", "wallpaper.video", "wallpaper.replace"];

/// Texts that are hard to show: very long, from right to left, made of several signs each, or no text at all.
fn odd(n: u64) -> String {
    match n % 9 {
        0 => "مرحبا بالعالم: ملف مهم جدا (النسخة 2).docx".into(),
        1 => "שלום עולם - mixed left עם ימין 123".into(),
        2 => "\u{1f469}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}\u{1f3f3}\u{fe0f}\u{200d}\u{1f308}\u{1f1ee}\u{1f1f3} emoji \u{1f44d}\u{1f3fd} 家族".into(),
        3 => "W".repeat(5000),
        4 => "नमस्ते दुनिया क्षत्रिय ज्ञान ".repeat(40),
        5 => "\u{202e}gnp.exe\u{202c} \u{200b}\u{feff}\u{0301}\u{0301}\u{0301}".into(),
        6 => String::new(),
        7 => "line one\nline two\r\n\ttab \0 nul".into(),
        _ => "ปีใหม่ สวัสดี กำลัง Ünïcödé ".repeat(9),
    }
}

impl App {
    fn soak_say(&self, d: &mut Drill, what: &str) {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file("soak.txt")) {
            let _ = writeln!(f, "{}\t{what}", d.since().as_secs());
        }
    }
    /// One thing after another, half a second apart, with a pause of twenty seconds after every hundred: then
    /// everything is closed, and what is left is what stays.
    pub fn soak(&mut self, d: &mut Drill) -> Option<u64> {
        let long = std::env::var("HYALO_SOAK").ok().and_then(|s| s.parse().ok()).unwrap_or(7200);
        let step = d.next();
        if step == 0 {
            self.set(|c| {
                c.general.welcomed = true;
                modes::choose(c, Tier::Full);
                // What the person at the PC copies meanwhile is none of our business; copies are made up below.
                c.feeds.clipboard = false;
                c.live.on = false;
            });
            self.soak_say(d, "start");
            return Some(3000);
        }
        if d.since() > Duration::from_secs(long) {
            self.close(false);
            self.close_settings();
            self.soak_say(d, "end");
            return None;
        }
        // Checks can run it faster, and with only some of the things below (their numbers), to find what stays.
        let var = |k: &str| std::env::var(k).ok();
        let pace = var("HYALO_SOAK_PACE").and_then(|s| s.parse::<u64>().ok()).unwrap_or(1).max(1);
        let only: Vec<u64> = var("HYALO_SOAK_ONLY").map_or(vec![], |s| s.split(',').filter_map(|n| n.parse().ok()).collect());
        if step % 100 == 1 && step > 1 {
            let (heap, own) = (check::heaps(), check::memory());
            let mb = |n: u64| n as f64 / 1e6;
            self.soak_say(d, &format!("rested\t{step}\t{:.2}\t{:.2}\t{:.2}\t{}", mb(heap.0), mb(heap.1), mb(own.0), check::counts().0));
        }
        if step % 100 == 0 {
            self.close(false);
            self.close_settings();
            self.message(Msg::Track(None));
            // The same settings every time, so that one rest can be compared with another.
            self.set(|c| {
                *c = Default::default();
                c.general.welcomed = true;
                c.feeds.clipboard = false;
                modes::choose(c, Tier::Balanced);
            });
            self.st.stash.clear_all();
            self.soak_say(d, "rest");
            return Some((20_000 / pace).max(8000));
        }
        let (mut what, n) = (d.wait(0, 23), d.wait(0, 1 << 30));
        if !only.is_empty() {
            what = only[what as usize % only.len()];
        }
        let name = match what {
            0..=6 => {
                let all = [
                    What::Start,
                    What::Home,
                    What::Clips,
                    What::Weather,
                    What::Switcher,
                    What::Quick(Quick::Main),
                    What::Quick(Quick::Tray),
                    What::Quick(Quick::Sound),
                    What::Quick(Quick::Power),
                    What::Widget(smooth_core::config::Island::Cpu),
                    What::Widget(smooth_core::config::Island::Memory),
                    What::Widget(smooth_core::config::Island::Disk),
                    What::Widget(smooth_core::config::Island::Network),
                ];
                let w = all[n as usize % all.len()].clone();
                if w == What::Switcher {
                    // Sixty windows with odd titles; the next real look at the windows puts the list right.
                    self.st.wins = (0..60)
                        .map(|i| smooth_platform::wins::Win { hwnd: 0x7f00_0000 + i, title: odd(n + i as u64), aumid: String::new(), exe: "odd.exe".into(), pid: 0, minimized: i % 3 == 0, monitor: 0 })
                        .collect();
                    self.st.switch = self.st.wins.iter().map(|w| w.hwnd).collect();
                    self.st.selected = n as usize % 60;
                    self.dirty = topic::ALL;
                }
                let name = format!("open {w:?}");
                self.open(w, None, None);
                name
            }
            7 | 8 => {
                self.close(false);
                "close".into()
            }
            9 => {
                let m = [Menu::Bar, Menu::Power, Menu::Lang, Menu::Bin][n as usize % 4].clone();
                let name = format!("menu {m:?}");
                if let Some(id) = self.screens.first().map(|s| s.m.id) {
                    self.open_menu(What::Menu(m), id, (n % 1500) as f32, 500.0);
                }
                name
            }
            10 => {
                let p = Page::ALL[n as usize % Page::ALL.len()];
                self.show_settings(p);
                format!("settings {p:?}")
            }
            11 => {
                self.close_settings();
                "settings closed".into()
            }
            12 | 13 => {
                let side = 300u32;
                let bgra = (0..side * side).flat_map(|i| [(i as u64 ^ n) as u8, (i >> 8) as u8, (n >> 7) as u8, 255]).collect();
                let cover = (!n.is_multiple_of(5)).then(|| Arc::new(Pixels { w: side, h: side, bgra }));
                self.message(Msg::Track(Some(Track {
                    app: "made.up".into(),
                    title: odd(n),
                    artist: odd(n / 9),
                    album: odd(n / 81),
                    video: n.is_multiple_of(7),
                    genres: vec![],
                    cover,
                    playing: !n.is_multiple_of(3),
                    position: (n % 300) as f64,
                    duration: [0.0, 200.0, f64::MAX][n as usize % 3],
                    rate: [1.0, 0.0, 2.0][n as usize / 3 % 3],
                    at: Instant::now(),
                    can_next: true,
                    can_prev: false,
                    can_seek: true,
                    sources: 2,
                })));
                "song".into()
            }
            14 => {
                self.message(Msg::Track(None));
                "no song".into()
            }
            15 => {
                self.keep(if n.is_multiple_of(2) { StashKind::Text(odd(n)) } else { StashKind::Text(format!("copy {n}")) });
                self.dirty |= topic::ALL;
                "copy".into()
            }
            16 | 17 => {
                let id = format!("t{}", n % 12);
                let m = match n % 5 {
                    0 => M::Ask { id, title: Some(odd(n)), detail: Some(odd(n / 9)) },
                    1 => M::Done { id, status: [Status::Ok, Status::Failed, Status::Stopped][n as usize % 3], detail: None },
                    2 => M::Clear { id },
                    _ => M::Push { id, title: Some(odd(n)), detail: Some(odd(n / 9)), progress: Some(Progress::At((n % 100) as f32 / 100.0)), link: None },
                };
                self.tile_event(crate::tiles::Ev::Line(n % 5, None, m));
                "tile".into()
            }
            18 => {
                self.say(&odd(n), &odd(n / 9));
                "notice".into()
            }
            19 => {
                let t = [Tier::Lite, Tier::Balanced, Tier::Full][n as usize % 3];
                self.set(|c| modes::choose(c, t));
                format!("mode {t:?}")
            }
            20 => {
                let t = CardTab::ALL[n as usize % CardTab::ALL.len()];
                self.card_to(t);
                format!("tab {t:?}")
            }
            _ => {
                let id = TURN[n as usize % TURN.len()];
                let Some(f) = reg::find(id) else { return Some(1) };
                let n = n / 64;
                let v = match f.kind {
                    reg::Kind::Switch => Value::Bool(n.is_multiple_of(2)),
                    reg::Kind::Choice(o) => Value::Pick(o[n as usize % o.len()].0.into()),
                    reg::Kind::Slider { min, max, .. } => Value::Num(min + (max - min) * (n % 101) as f32 / 100.0),
                    reg::Kind::Many(o, max) => Value::List((0..n as usize % (max + 1)).map(|i| o[(n as usize / 7 + i) % o.len()].0.to_string()).collect()),
                    _ => Value::Nothing,
                };
                self.set(|c| f.set(c, &v));
                format!("{id} = {v:?}")
            }
        };
        self.soak_say(d, &name);
        Some(d.wait(150, 650) / pace)
    }

    /// Every switch fifty times, then a look at what stayed: memory, handles, drawing objects.
    pub fn toggles(&mut self, d: &mut Drill) -> Option<u64> {
        let all: Vec<_> = reg::ALL.iter().filter(|f| f.kind == reg::Kind::Switch && !f.planned && !NOT.contains(&f.id)).collect();
        // Fifty times on and off, a rest, a look.
        let step = d.next();
        if step == 0 {
            self.set(|c| c.general.welcomed = true);
            return Some(8000);
        }
        let (which, n) = ((step - 1) / (TIMES * 2 + 1), (step - 1) % (TIMES * 2 + 1));
        let Some(f) = all.get(which as usize) else {
            self.soak_say(d, "end");
            return None;
        };
        if step == 1 {
            let c = check::counts();
            self.soak_say(d, &format!("before\t{:.2}\t{}\t{}\t{}", check::memory().0 as f64 / 1e6, c.0, c.1, c.2));
        }
        if n == TIMES * 2 {
            let c = check::counts();
            self.soak_say(d, &format!("{}\t{:.2}\t{}\t{}\t{}", f.id, check::memory().0 as f64 / 1e6, c.0, c.1, c.2));
            return Some(1);
        }
        let was = f.get(&self.st.cfg) == Value::Bool(true);
        self.set(|c| f.set(c, &Value::Bool(!was)));
        // The last change is given time to end what it started.
        Some(if n == TIMES * 2 - 1 { 700 } else { 6 })
    }
}

/// Is this one of the drills nobody should see?
pub fn unseen(k: Option<Kind>) -> bool {
    matches!(k, Some(Kind::Soak | Kind::Toggles))
}
