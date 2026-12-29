//! `--cost <what>` with `--try`, driven by `scripts/cost.ps1`: how much one feature costs. Everything is switched off
//! and measured, then the one feature is switched on in its normal state with made-up data and measured again, then
//! while it is used. Our windows are cloaked meanwhile, so nothing of it is seen on the screen, but everything is
//! painted as always. Nothing here runs otherwise.
use crate::app::{file, App, Tick};
use crate::jobs::Msg;
use crate::state::*;
use smooth_core::config::*;
use smooth_core::features::{self as reg, Value};
use smooth_core::modes;
use smooth_core::widgets::{Kind as Wk, SPECS};
use smooth_platform::own::{Meter, Usage};
use std::time::{Duration, Instant};

pub struct Cost {
    what: String,
    seconds: u64,
    step: u32,
    /// Changes of mode, or panels to open and close, still to come.
    turns: u32,
    meter: Meter,
    memory: Vec<(u64, u64)>,
    out: Vec<(&'static str, f64, f64, f64)>,
}

/// Memory is looked at this many times in each stretch.
const LOOKS: u64 = 6;
/// Between two pictures of the sound bars.
const BEAT: u64 = 33;

/// How often the mode is changed for `mode.*`, and how long each stays.
const TURNS: u32 = 20;
const TURN: u64 = 700;
/// Start, the open island and quick settings opened and closed in turn: what stays behind.
const OPEN: &str = "extra.open20";
fn opens(what: &str) -> bool {
    what == OPEN || what.starts_with("open.")
}
fn mode(what: &str) -> Option<Tier> {
    Some(match what {
        "mode.lite" => Tier::Lite,
        "mode.balanced" => Tier::Balanced,
        "mode.full" => Tier::Full,
        _ => return None,
    })
}

impl Cost {
    pub fn new(what: &str, seconds: u64) -> Cost {
        Cost { what: what.into(), seconds: seconds.max(6), step: 0, turns: 0, meter: Meter::new(), memory: vec![], out: vec![] }
    }
}

/// The settings nothing costs anything with: every feature off, a plain surface, and nothing that depends on what
/// else is on this screen.
fn bare(c: &mut Config) {
    reg::all_off(c);
    c.island.stats.clear();
    c.island.resting = Resting::Nothing;
    c.island.over_max = OverMax::Stay;
    c.bar.covered = Covered::Stay;
    c.bar.widgets.clear();
    c.look.surface = "black".into();
    (c.look.surface_bar, c.look.surface_panels) = Default::default();
    c.widgets.items.clear();
    c.widgets.island.clear();
    c.notices.dot = false;
}
/// This setting on, and what it needs.
fn turn_on(c: &mut Config, id: &'static str, depth: u8) {
    let Some(f) = reg::find(id).filter(|_| depth < 8) else { return };
    for n in f.needs {
        turn_on(c, n, depth + 1);
    }
    let v = match f.default(Tier::Balanced) {
        v if v != f.off.value() && !matches!(v, Value::Bool(false)) => v,
        _ => Value::Bool(true),
    };
    reg::set(c, id, &v);
}

/// Everything there is to measure: each feature, each surface, and a few things that are no switch of their own.
pub fn list() {
    let surfaces = reg::find("look.surface").map_or(&[][..], |f| if let reg::Kind::Choice(o) = f.kind { o } else { &[] });
    // The plain ones differ in colour only: one stands for all.
    for (id, title) in surfaces.iter().filter(|(id, _)| ["frosted", "wallpaper", "clear", "liquid", "black"].contains(id)) {
        println!("surface.{id}\tSurface: {title}");
    }
    for (id, title) in [("extra.stats", "Three stats in the resting island"), ("extra.pet", "The pet in the resting island"), ("extra.widgets8", "Eight widgets on the desktop")] {
        println!("{id}\t{title}");
    }
    for f in reg::ALL.iter().filter(|f| f.is_feature()) {
        println!("{}\t{}", f.id, f.title);
    }
}

impl App {
    pub fn cost_start(&mut self) {
        // A mode instead of a feature: "off" is a fresh start in it, "rest" the same after twenty changes of mode.
        if let Some(t) = self.cost.as_ref().and_then(|c| mode(&c.what)) {
            self.set(|c| {
                *c = Config::default();
                c.general.welcomed = true;
                // Whatever covers the screen just now must not decide the result.
                c.island.over_max = OverMax::Stay;
                c.bar.covered = Covered::Stay;
                modes::choose(c, t);
            });
            self.later(Tick::Trim, 15_000);
            return self.after(Tick::Cost, 18_000);
        }
        self.set(bare);
        // What only the island on its own shows is compared with that island, empty.
        if matches!(self.cost.as_ref().map(|c| c.what.as_str()), Some("extra.stats" | "extra.pet")) {
            self.set(|c| c.island.alone = true);
        }
        // As after a start: everything that came with it has arrived and what it left is gone.
        self.later(Tick::Trim, 15_000);
        self.after(Tick::Cost, 18_000);
    }
    fn cost_look(&mut self) -> Vec<Usage> {
        let mut pids = vec![std::process::id()];
        pids.extend(self.live.pid());
        self.cost.as_mut().map_or(vec![], |c| c.meter.read(&pids))
    }
    /// One stretch: begins, looks at the memory now and then, and ends.
    pub fn cost_step(&mut self) {
        let Some(c) = &self.cost else { return };
        let (step, seconds) = (c.step, c.seconds);
        // Three stretches of LOOKS + 1 steps each, with a change before each.
        let (part, n) = (step / (LOOKS as u32 + 2), step % (LOOKS as u32 + 2));
        let mut wait = 0;
        if n == 0 {
            // Change, and let it settle.
            wait = match part {
                0 => 0,
                1 if mode(&self.cost.as_ref().unwrap().what).is_some() || opens(&self.cost.as_ref().unwrap().what) => {
                    self.cost.as_mut().unwrap().turns = TURNS;
                    self.after(Tick::CostBeat, TURN);
                    TURN * TURNS as u64 + 15000
                }
                1 => {
                    self.cost_on();
                    8000
                }
                2 if self.cost_use() => 3000,
                _ => return self.cost_end(),
            };
        } else {
            let u = self.cost_look();
            let mem = u.iter().fold((0, 0), |a, u| (a.0 + u.memory, a.1 + u.asked));
            let c = self.cost.as_mut().unwrap();
            if n == 1 {
                // Processor and graphics count from here to the last look of this stretch.
                c.memory.clear();
            }
            c.memory.push(mem);
            c.out.push((["off", "rest", "busy"][part as usize], u.iter().map(|u| u.cpu_ms).sum(), u.iter().map(|u| u.over_ms).fold(0.0, f64::max), u.iter().map(|u| u.gpu as f64).sum()));
            if n == 1 {
                c.out.pop();
            }
            if n == LOOKS as u32 + 1 {
                c.memory.sort_unstable();
                let mid = c.memory[c.memory.len() / 2].0 as f64 / 1_048_576.0;
                c.memory.sort_unstable_by_key(|m| m.1);
                let asked = c.memory[c.memory.len() / 2].1 as f64 / 1_048_576.0;
                let name = ["off", "rest", "busy"][part as usize];
                let (cpu, over, gpu, k) = c.out.iter().filter(|o| o.0 == name).fold((0.0, 0.0, 0.0, 0.0), |a, o| (a.0 + o.1, a.1 + o.2, a.2 + o.3, a.3 + 1.0));
                c.out.retain(|o| o.0 != name);
                let line = format!("{}\t{name}\t{mid:.2}\t{:.3}\t{:.2}\t{asked:.2}\n", c.what, cpu / over.max(1.0) * 100.0, gpu / f64::max(k, 1.0));
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file("cost.txt")) {
                    let _ = f.write_all(line.as_bytes());
                }
            } else {
                wait = seconds * 1000 / LOOKS;
            }
        }
        self.cost.as_mut().unwrap().step += 1;
        self.after(Tick::Cost, wait);
    }
    fn cost_end(&mut self) {
        self.quit();
    }

    /// The feature on, as it is most of the time.
    fn cost_on(&mut self) {
        let what = self.cost.as_ref().unwrap().what.clone();
        // Made-up music, weather and the like.
        let demo = crate::render::gallery_state(self.st.pal.dark, self.st.accent);
        let music = ["home.media", "look.visualizer", "island.song_title", "bar.song", "widgets.cover", "widgets.record", "widgets.visualizer"].contains(&what.as_str());
        if music {
            (self.st.track, self.st.cover) = (demo.track, demo.cover);
        }
        self.st.weather = demo.weather;
        let screen = self.screens.first().map(|s| (s.m.name.clone(), (s.m.w as f32 / s.m.scale, s.m.h as f32 / s.m.scale)));
        let desk = |c: &mut Config, k: Wk| {
            c.widgets.desktop = true;
            c.widgets.off.retain(|x| *x != k);
            if let Some((name, area)) = &screen {
                c.widgets.add_desk(k, name, *area);
            }
        };
        if let Some(s) = what.strip_prefix("surface.") {
            let s = s.to_string();
            self.set(|c| c.look.surface = s);
        } else if what == "extra.pet" {
            self.set(|c| c.island.resting = Resting::Pet);
        } else if what == "extra.stats" {
            self.set(|c| c.island.stats = vec![Stat::Cpu, Stat::Memory, Stat::Disk]);
        } else if what == "extra.widgets8" {
            self.set(|c| {
                for k in [Wk::DayClock, Wk::Today, Wk::Weather, Wk::Stats, Wk::Clock, Wk::Todo, Wk::Note, Wk::Progress] {
                    desk(c, k);
                }
            });
        } else if let Some(f) = reg::find(&what) {
            let kind = SPECS.iter().find(|s| s.id == what).map(|s| s.kind);
            self.set(|c| {
                turn_on(c, f.id, 0);
                if music {
                    c.home.media = true;
                }
                if let Some(k) = kind {
                    desk(c, k);
                }
                if f.id == "widgets.desktop" {
                    desk(c, Wk::Today);
                }
                if f.id == "bar.island.widgets" {
                    c.bar.widgets = vec![BarWidget::Storage, BarWidget::Bin];
                }
            });
        }
        self.dirty = crate::views::topic::ALL;
    }
    /// The feature being used; `false` when there is nothing to do with it.
    fn cost_use(&mut self) -> bool {
        let what = self.cost.as_ref().unwrap().what.clone();
        let tab = match what.as_str() {
            "home.media" | "extra.stats" => CardTab::Music,
            "home.todo" => CardTab::Todo,
            "home.notifications" => CardTab::Notes,
            "home.calendar" => CardTab::Widgets,
            "home.stash" | "feeds.clipboard" => CardTab::Clips,
            "island.controls" => CardTab::Controls,
            "panels.files" => CardTab::Files,
            "agents.tab" | "alerts.agents" => CardTab::Agents,
            "look.visualizer" | "widgets.visualizer" => {
                self.after(Tick::CostBeat, BEAT);
                return true;
            }
            "home.timer" => {
                self.st.timer = Some(Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1500), paused: None, focus: false });
                self.dirty = crate::views::topic::ALL;
                return true;
            }
            "alerts.in_pill" | "agents.finished" => {
                self.say("Ada", "A made-up message for the measurement");
                return true;
            }
            _ => return false,
        };
        self.st.cfg.island.alone = true;
        self.st.cfg.island.last_tab = tab;
        self.open(What::Home, None, None);
        true
    }
    /// The sound bars as music moves them, or the next change of mode.
    pub fn cost_beat(&mut self) {
        let Some(c) = self.cost.as_mut() else { return };
        if let Some(own) = mode(&c.what) {
            c.turns -= 1;
            let next = if c.turns == 0 { own } else { [Tier::Full, Tier::Lite, Tier::Balanced][c.turns as usize % 3] };
            if c.turns > 0 {
                self.after(Tick::CostBeat, TURN);
            }
            return self.set(|c| modes::choose(c, next));
        }
        if opens(&c.what) {
            let only = c.what.clone();
            c.turns -= 1;
            let n = c.turns;
            if n > 0 {
                self.after(Tick::CostBeat, TURN);
            }
            if n % 2 == 0 {
                return self.close(false);
            }
            let what = [What::Start, What::Home, What::Quick(Quick::Main)][match only.as_str() {
                "open.start" => 0,
                "open.home" => 1,
                "open.quick" => 2,
                _ => n as usize / 2 % 3,
            }]
            .clone();
            return self.open(what, None, None);
        }
        let t = smooth_platform::util::now_ms() as f32 / 1000.0;
        let v: Vec<f32> = (0..5).map(|i| 0.5 + 0.45 * (t * (3.0 + i as f32) + i as f32).sin()).collect();
        self.message(Msg::Levels(v));
        self.after(Tick::CostBeat, BEAT);
    }
}
