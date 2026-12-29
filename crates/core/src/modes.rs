//! Lite, Balanced and Full: what each sets, what is left alone, when the settings have become "Custom", what Lite
//! lowers while the PC is on battery, and which one to suggest at the first start.
//!
//! A mode decides how much the app does and what that costs. Taste and place are the user's: the theme, text size,
//! positions, lists, accounts and what was taken over from Windows never change with it, and nothing that goes
//! online is ever switched on by it.
use crate::config::{Config, Rate, Resting, Tier};
use crate::features::{self as reg, Def, Feature, Kind, Value};
use crate::surface::{self, Backdrop, Moves};
use crate::widgets::Kind as Wk;

/// Switches a mode never touches: what was taken over from Windows, where things are, and what is kept or shared.
const YOURS: &[&str] = &[
    "general.replace_taskbar",
    "general.win_key",
    "general.alt_tab",
    "general.media_keys",
    "general.clips_key",
    "general.preview",
    "games.step_aside",
    "bar.windows_only",
    "bar.side_hides",
    "bar.battery_percent",
    "island.autohide",
    "feeds.clipboard",
    "panels.phone",
    "mic.call_timer",
];
const SURFACES: [&str; 3] = ["look.surface", "look.surface_bar", "look.surface_panels"];

/// Whether a mode has a say in this setting.
pub fn governed(f: &Feature) -> bool {
    let fits = matches!(f.kind, Kind::Switch | Kind::Choice(_) | Kind::Slider { .. } | Kind::Many(..));
    let differs = f.def[0] != f.def[1] || f.def[2] != f.def[1];
    fits && !f.planned && !f.online && f.id != "general.tier" && !YOURS.contains(&f.id) && (f.is_feature() && f.off != Def::X || differs || SURFACES.contains(&f.id))
}

/// What a surface asks of the PC, from 0 (nothing) to 3 (a helper that draws all the time).
fn weight(id: &str) -> u8 {
    let s = surface::get(id);
    match s.backdrop {
        _ if s.moves == Moves::Snow => 2,
        Backdrop::Plain | Backdrop::Metal => 0,
        Backdrop::Picture => 1,
        Backdrop::Clear | Backdrop::Live => 2,
        Backdrop::Liquid => 3,
    }
}
fn most(t: Tier) -> u8 {
    match t {
        Tier::Lite => 1,
        Tier::Balanced => 2,
        Tier::Full => 3,
    }
}

/// The value a mode gives this setting, seen from the settings as they are: a surface the user chose stays when it
/// costs no more than the mode allows, and a live wallpaper needs a video.
pub fn wanted(f: &Feature, c: &Config, t: Tier) -> Value {
    match f.id {
        "wallpaper.video" => Value::Bool(t == Tier::Full && !(c.live.video.is_empty() && c.live.screens.is_empty())),
        id if SURFACES.contains(&id) => {
            let now = f.get(c);
            let Value::Pick(cur) = &now else { return f.default(t) };
            // What the last mode gave is not a choice of the user's.
            let given = c.general.tier != t && now == f.default(c.general.tier);
            if cur.is_empty() || weight(cur) <= most(t) && !given {
                now
            } else {
                f.default(t)
            }
        }
        _ => f.default(t),
    }
}

/// One setting a mode changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub id: &'static str,
    pub from: Value,
    pub to: Value,
}

/// What choosing this mode would change, in the order of the settings.
pub fn plan(c: &Config, t: Tier) -> Vec<Step> {
    reg::ALL
        .iter()
        .filter(|f| governed(f))
        .filter_map(|f| {
            let (from, to) = (f.get(c), wanted(f, c, t));
            (from != to).then_some(Step { id: f.id, from, to })
        })
        .collect()
}
pub fn choose(c: &mut Config, t: Tier) {
    for s in plan(c, t) {
        if let Some(f) = reg::find(s.id) {
            f.set(c, &s.to);
        }
    }
    c.general.tier = t;
    c.repair();
}
/// How many settings differ from the mode they are based on; 0 when it is the plain mode.
pub fn custom(c: &Config) -> usize {
    plan(c, c.general.tier).len()
}

/// The settings while the PC runs on battery: everything that costs is lowered to what Lite allows, nothing is moved
/// or switched on, and what is cheaper already stays. The saved settings are not touched.
pub fn on_battery(c: &Config) -> Config {
    let mut l = c.clone();
    for (n, s) in [&mut l.look.surface, &mut l.look.surface_bar, &mut l.look.surface_panels].into_iter().enumerate() {
        if !s.is_empty() && weight(s) > most(Tier::Lite) {
            *s = if n == 0 { "wallpaper".into() } else { String::new() };
        }
    }
    l.look.rate = Rate::Saver;
    l.look.style = crate::config::MotionStyle::Calm;
    l.music.visualizer = crate::config::Visualizer::Off;
    l.bar.drop = false;
    l.bar.pour = false;
    l.island.stats.clear();
    if l.island.resting == Resting::Pet {
        l.island.resting = Resting::Clock;
    }
    for k in [Wk::Record, Wk::Visualizer] {
        if !l.widgets.off.contains(&k) {
            l.widgets.off.push(k);
        }
    }
    l.live.battery = true;
    l.live.fps = l.live.fps.min(30);
    l
}

/// Whether Lite has taken over because of the battery.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Saving {
    pub active: bool,
    /// The user said no; that holds until the charger was plugged in again.
    pub declined: bool,
}
impl Saving {
    /// `plugged` is `None` on a PC without a battery.
    pub fn step(self, allowed: bool, plugged: Option<bool>) -> Saving {
        let on_battery = plugged == Some(false);
        let declined = self.declined && on_battery;
        Saving { active: allowed && on_battery && !declined, declined }
    }
}

/// What is known about the graphics card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gpu {
    #[default]
    Unknown,
    /// Windows draws with the processor.
    Missing,
    /// Hardly any memory to draw with.
    Weak,
    /// Part of the processor.
    Shared,
    /// A card with memory of its own.
    Strong,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pc {
    /// Bytes; 0 when not known.
    pub ram: u64,
    pub gpu: Gpu,
    pub battery: bool,
}
/// Why a mode is suggested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Memory,
    Graphics,
    Battery,
    Strong,
    Usual,
}
/// The mode to suggest at the first start, and why. The user decides.
pub fn suggest(pc: &Pc) -> (Tier, Why) {
    const GB: u64 = 1 << 30;
    // Windows reports a little less than what is built in.
    if pc.ram != 0 && pc.ram <= 8 * GB + GB / 2 {
        (Tier::Lite, Why::Memory)
    } else if matches!(pc.gpu, Gpu::Missing | Gpu::Weak) {
        (Tier::Lite, Why::Graphics)
    } else if pc.ram >= 15 * GB && pc.gpu == Gpu::Strong {
        if pc.battery {
            (Tier::Balanced, Why::Battery)
        } else {
            (Tier::Full, Why::Strong)
        }
    } else {
        (Tier::Balanced, Why::Usual)
    }
}
/// From what Windows says of the best card: memory of its own and memory it may borrow, in bytes; `None` without one.
pub fn gpu(best: Option<(u64, u64)>) -> Gpu {
    const MB: u64 = 1 << 20;
    match best {
        None => Gpu::Missing,
        Some((own, _)) if own >= 3500 * MB => Gpu::Strong,
        Some((own, shared)) if own + shared < 1024 * MB => Gpu::Weak,
        Some(_) => Gpu::Shared,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [Tier; 3] = [Tier::Lite, Tier::Balanced, Tier::Full];
    const GB: u64 = 1 << 30;

    fn starts() -> Vec<Config> {
        let mut off = Config::default();
        reg::all_off(&mut off);
        let mut own = Config::default();
        own.look.surface = "liquid".into();
        own.look.surface_bar = "clear".into();
        own.live.video = "a.mp4".into();
        own.island.stats.clear();
        own.bar.pour = true;
        vec![Config::default(), off, own]
    }

    #[test]
    fn a_mode_is_plain_right_after_choosing_it() {
        for c in starts() {
            for a in ALL {
                for b in ALL {
                    let mut c = c.clone();
                    choose(&mut c, a);
                    assert_eq!((c.general.tier, custom(&c)), (a, 0), "{:?}", plan(&c, a));
                    choose(&mut c, b);
                    assert_eq!((c.general.tier, custom(&c)), (b, 0), "{:?}", plan(&c, b));
                }
            }
        }
        assert_eq!(custom(&Config::default()), 0, "a new start is Balanced");
    }

    #[test]
    fn the_modes_are_as_agreed() {
        let at = |t| {
            let mut c = Config::default();
            choose(&mut c, t);
            c
        };
        let (l, b, f) = (at(Tier::Lite), at(Tier::Balanced), at(Tier::Full));
        assert_eq!((l.look.surface.as_str(), b.look.surface.as_str(), f.look.surface.as_str()), ("wallpaper", "frosted", "frosted"));
        assert_eq!((l.island.alone, b.island.alone, f.island.alone), (false, true, true));
        assert_eq!((l.bar.all_screens, b.bar.all_screens, f.bar.all_screens), (false, true, true));
        assert!(l.look.style == crate::config::MotionStyle::Calm && b.look.style == crate::config::MotionStyle::Springy);
        assert!(l.island.stats.is_empty() && !b.island.stats.is_empty());
        assert!(!l.widgets.desktop && b.widgets.desktop && f.widgets.desktop);
        assert!(!l.widgets.allowed(Wk::Record) && !l.widgets.allowed(Wk::Visualizer) && l.widgets.allowed(Wk::Today));
        assert_eq!((b.live.fps, f.live.fps), (30, 60));
        // No video was chosen, so there is none to show.
        assert!(!l.live.on && !b.live.on && !f.live.on);
        for c in [&l, &b, &f] {
            assert!(!c.bar.song && !c.bar.timer && !c.bar.order.iter().any(|i| crate::island::pill_stat(*i)));
        }
    }

    #[test]
    fn a_chosen_video_plays_in_full_only() {
        let mut c = Config::default();
        c.live.video = "a.mp4".into();
        for (t, on) in [(Tier::Full, true), (Tier::Balanced, false), (Tier::Full, true), (Tier::Lite, false)] {
            choose(&mut c, t);
            assert_eq!(c.live.on, on, "{t:?}");
            assert_eq!(c.live.video, "a.mp4");
        }
    }

    #[test]
    fn surfaces_the_user_chose_stay_when_they_cost_no_more() {
        let to = |start: &str, from: Tier, t: Tier| {
            let mut c = Config::default();
            choose(&mut c, from);
            c.look.surface = start.into();
            choose(&mut c, t);
            c.look.surface
        };
        assert_eq!(to("liquid", Tier::Full, Tier::Balanced), "frosted");
        assert_eq!(to("liquid", Tier::Balanced, Tier::Full), "liquid");
        assert_eq!(to("black", Tier::Balanced, Tier::Lite), "black");
        assert_eq!(to("clear", Tier::Balanced, Tier::Lite), "wallpaper");
        assert_eq!(to("snowfall", Tier::Balanced, Tier::Lite), "wallpaper");
        // Lite gave the wallpaper glass; Balanced goes back to frosted.
        assert_eq!(to("wallpaper", Tier::Lite, Tier::Balanced), "frosted");
        assert_eq!(to("wallpaper", Tier::Balanced, Tier::Full), "wallpaper");
    }

    #[test]
    fn nothing_personal_changes_and_nothing_goes_online() {
        let mut c = Config::default();
        c.general.replace_taskbar = false;
        c.general.win_key = false;
        c.feeds.clipboard = false;
        c.access.text = 150;
        c.look.theme = crate::config::Theme::Light;
        c.bar.edge = crate::config::Edge::Left;
        c.bar.pins = Some(vec!["a".into()]);
        c.weather.town = None;
        c.feeds.github = "ada".into();
        c.widgets.off = vec![Wk::Website, Wk::Ping];
        let id = c.widgets.add_desk(Wk::Clock, "D1", (1000.0, 800.0));
        let desk = c.widgets.get(id).unwrap().desk.clone();
        let was = c.clone();
        for t in ALL {
            choose(&mut c, t);
            assert_eq!((c.general.replace_taskbar, c.general.win_key, c.feeds.clipboard), (false, false, false));
            assert_eq!((&c.access, c.look.theme, c.bar.edge, &c.bar.pins, &c.weather, &c.feeds), (&was.access, was.look.theme, was.bar.edge, &was.bar.pins, &was.weather, &was.feeds));
            assert_eq!(c.widgets.get(id).unwrap().desk, desk, "{t:?}: a widget keeps its place");
            for f in reg::ALL.iter().filter(|f| f.online) {
                assert_eq!(f.get(&c), f.get(&was), "{t:?} changed {}, which goes online", f.id);
            }
        }
    }

    #[test]
    fn one_switch_makes_it_custom_and_one_click_goes_back() {
        for t in ALL {
            let mut c = Config::default();
            choose(&mut c, t);
            let plain = c.clone();
            for f in reg::ALL.iter().filter(|f| governed(f) && f.kind == Kind::Switch && f.id != "wallpaper.video") {
                let mut c = plain.clone();
                let Value::Bool(on) = f.get(&c) else { unreachable!() };
                assert!(reg::set(&mut c, f.id, &Value::Bool(!on)));
                assert!(custom(&c) >= 1, "{} in {t:?}", f.id);
                assert_eq!(c.general.tier, t, "still based on it");
                choose(&mut c, t);
                assert_eq!(custom(&c), 0);
                assert!(reg::changes(&c, &plain).is_empty(), "{} in {t:?}: {:?}", f.id, reg::changes(&c, &plain));
            }
            // Taste is not a matter of the mode.
            let mut c = plain.clone();
            c.look.theme = crate::config::Theme::Light;
            c.access.text = 125;
            assert_eq!(custom(&c), 0);
        }
    }

    #[test]
    fn the_battery_lowers_and_never_raises() {
        for mut c in starts() {
            for t in ALL {
                choose(&mut c, t);
                c.look.surface = "liquid".into();
                let l = on_battery(&c);
                assert!(weight(&l.look.surface) <= 1 && l.look.rate == Rate::Saver && l.island.stats.is_empty());
                assert!(l.live.battery && l.live.on == c.live.on && l.live.fps <= 30);
                assert_eq!(
                    (l.island.alone, l.bar.edge, l.bar.all_screens, l.general.tier, &l.bar.order),
                    (c.island.alone, c.bar.edge, c.bar.all_screens, c.general.tier, &c.bar.order),
                    "nothing moves"
                );
                for f in reg::ALL.iter().filter(|f| f.is_feature() && f.on(&l)) {
                    assert!(f.on(&c), "{} was switched on by the battery", f.id);
                }
                assert_eq!(on_battery(&l), l, "twice is the same as once");
            }
        }
        let mut c = Config::default();
        c.look.surface = "black".into();
        assert_eq!(on_battery(&c).look.surface, "black", "what is cheaper stays");
    }

    #[test]
    fn lite_on_battery_can_be_declined_until_the_next_time() {
        let s = Saving::default();
        assert!(!s.step(true, None).active, "no battery");
        assert!(!s.step(true, Some(true)).active);
        assert!(!s.step(false, Some(false)).active, "switched off");
        let on = s.step(true, Some(false));
        assert!(on.active);
        let no = Saving { declined: true, ..on }.step(true, Some(false));
        assert!(!no.active && no.declined);
        assert!(!no.step(true, Some(false)).active, "still no");
        let back = no.step(true, Some(true));
        assert!(!back.active && !back.declined);
        assert!(back.step(true, Some(false)).active, "asked again the next time");
    }

    #[test]
    fn the_suggestion_fits_the_pc() {
        let pc = |gb: f32, gpu, battery| suggest(&Pc { ram: (gb * GB as f32) as u64, gpu, battery });
        assert_eq!(pc(4.0, Gpu::Strong, false), (Tier::Lite, Why::Memory));
        assert_eq!(pc(7.7, Gpu::Shared, true), (Tier::Lite, Why::Memory));
        assert_eq!(pc(16.0, Gpu::Missing, false), (Tier::Lite, Why::Graphics));
        assert_eq!(pc(16.0, Gpu::Weak, true), (Tier::Lite, Why::Graphics));
        assert_eq!(pc(15.7, Gpu::Shared, true), (Tier::Balanced, Why::Usual));
        assert_eq!(pc(31.7, Gpu::Strong, true), (Tier::Balanced, Why::Battery));
        assert_eq!(pc(31.7, Gpu::Strong, false), (Tier::Full, Why::Strong));
        assert_eq!(pc(12.0, Gpu::Strong, false), (Tier::Balanced, Why::Usual));
        // Nothing known: nothing special.
        assert_eq!(suggest(&Pc::default()), (Tier::Balanced, Why::Usual));
        assert_eq!([gpu(None), gpu(Some((128 << 20, 8 << 30))), gpu(Some((8 << 30, 8 << 30))), gpu(Some((64 << 20, 256 << 20)))], [Gpu::Missing, Gpu::Shared, Gpu::Strong, Gpu::Weak]);
    }
}
