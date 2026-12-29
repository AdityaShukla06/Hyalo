//! The Performance page: which mode, what it changes, Lite on battery, what the program uses now and what each
//! feature typically costs.
use super::settings::{extra, Extra, List, Pick};
use crate::state::*;
use smooth_core::config::Tier;
use smooth_core::costs::{self, Load};
use smooth_core::features::{self as reg, Feature, Kind as K, Value};
use smooth_core::i18n::{plural, tr};
use smooth_core::modes;

pub fn tier_name(t: Tier) -> &'static str {
    match t {
        Tier::Lite => tr("Lite"),
        Tier::Balanced => tr("Balanced"),
        Tier::Full => tr("Full"),
    }
}
/// A value in words, for the list of what a mode changes.
fn words(f: &Feature, v: &Value) -> String {
    let label = |o: &[(&'static str, &'static str)], k: &str| o.iter().find(|(i, _)| *i == k).map_or(k.to_string(), |(_, l)| tr(l).to_string());
    match (f.kind, v) {
        (_, Value::Bool(b)) => (if *b { tr("on") } else { tr("off") }).into(),
        (K::Choice(o), Value::Pick(k)) => label(o, k),
        (K::Many(o, _), Value::List(l)) if !l.is_empty() => l.iter().map(|k| label(o, k)).collect::<Vec<_>>().join(", "),
        (_, Value::List(_)) => tr("none").into(),
        (K::Slider { unit, .. }, Value::Num(n)) => format!("{n} {unit}").trim().into(),
        (_, Value::Text(s) | Value::Pick(s)) => s.clone(),
        _ => String::new(),
    }
}

/// The mode: which one, how far from it, and what choosing another changes.
pub(super) fn mode(l: &mut List, f: &'static Feature) {
    let st = l.ui.st;
    let cfg = st.mine();
    let cur = cfg.general.tier;
    let n = modes::custom(cfg);
    let ask = st.level;
    let items: Vec<Pick> = [Tier::Lite, Tier::Balanced, Tier::Full].map(|t| (tier_name(t), ask.unwrap_or(cur) == t, Act::Feature(f.id, f.default(t)))).to_vec();
    l.pick(tr(f.title), tr(f.desc), &items, &extra(st, f));
    l.note(match ask.unwrap_or(cur) {
        Tier::Lite => tr("Lite: for 8 GB of memory or less, or weak graphics. The island sits in the bar, nothing is blurred live, movements are calm."),
        Tier::Balanced => tr("Balanced: for most laptops. The island on its own, frosted glass, springy movements, all widgets."),
        Tier::Full => tr("Full: for strong PCs. Like Balanced, with every movement as made, and a live wallpaper once you chose a video."),
    });
    match ask {
        Some(t) => {
            let plan = modes::plan(cfg, t);
            let title = format!("{} {}?", tr("Change to"), tier_name(t));
            let sub = if plan.is_empty() {
                tr("No setting changes.").to_string()
            } else {
                format!("{} {}", plural(plan.len() as u64, "setting would change.", "settings would change."), tr("Your theme, places, lists and accounts stay as they are."))
            };
            l.buttons(&title, &sub, &[(tr("Change"), Act::Level(Some(t))), (tr("Cancel"), Act::Level(None))], &Extra::default());
            for s in &plan {
                let Some(f) = reg::find(s.id) else { continue };
                l.line(tr(f.title), &format!("{} → {}", words(f, &s.from), words(f, &s.to)));
            }
        }
        None if n > 0 => {
            let title = tr("Custom, based on {}").replace("{}", tier_name(cur));
            let sub = plural(n as u64, "setting differs from it.", "settings differ from it.");
            l.button(&title, &sub, &tr("Back to {}").replace("{}", tier_name(cur)), Act::Level(Some(cur)), &Extra::default());
        }
        None => {}
    }
}

/// Lite on battery: its switch, and whether it is active right now.
pub(super) fn battery(l: &mut List, f: &'static Feature) {
    let st = l.ui.st;
    let mut x = extra(st, f);
    if st.battery.is_none() {
        x.why_not = Some(tr("This PC has no battery.").into());
    }
    let on = st.mine().general.lite_battery;
    l.switch(tr(f.title), tr(f.desc), on, Act::Feature(f.id, Value::Bool(!on)), &x);
    if st.saving.active {
        l.button(tr("Lite is active now"), tr("The PC runs on its battery. Rows here show your own settings, not the lowered ones."), tr("Not now"), Act::LiteOnBattery(false), &Extra::default());
    } else if st.saving.declined && on {
        l.button(tr("Lite is waiting"), tr("You said not now. It asks nothing more until the charger was in again."), tr("Use Lite"), Act::LiteOnBattery(true), &Extra::default());
    }
}

fn role(r: Proc) -> &'static str {
    match r {
        Proc::Shell => tr("Shell"),
        Proc::Wallpaper => tr("Live wallpaper"),
        Proc::Guard => tr("Guard"),
    }
}
fn about(r: Proc) -> &'static str {
    match r {
        Proc::Shell => tr("The bar, the island, the panels and this window."),
        Proc::Wallpaper => tr("Plays the video. It ends a minute after it was last seen."),
        Proc::Guard => tr("Waits to bring the Windows taskbar back, whatever happens."),
    }
}
fn cores() -> f32 {
    std::thread::available_parallelism().map_or(1, |n| n.get()) as f32
}
fn mega(b: u64) -> f32 {
    b as f32 / 1_048_576.0
}
/// Memory, processor (of the whole one, as Task Manager counts) and graphics.
fn numbers(mem: u64, core: f32, gpu: f32) -> String {
    format!("{:.1} MB · {} {:.1}% · {} {:.1}%", mega(mem), tr("processor"), core / cores(), tr("graphics"), gpu)
}
/// A measured cost in words, with nothing pretended about what is only noise.
pub fn typical(c: &Load) -> String {
    let mem = costs::mb(c.mem).map_or(tr("under 1 MB").to_string(), |m| format!("{} {m} MB", tr("about")));
    let mut out = mem;
    if let Some(p) = costs::percent(c.cpu) {
        out += &format!(", {p}% {}", tr("of one core"));
    }
    if let Some(p) = costs::percent(c.gpu) {
        out += &format!(", {p}% {}", tr("of the graphics card"));
    }
    out
}

/// What it uses now, what would help, and what each feature that is on typically costs.
pub(super) fn usage(l: &mut List, f: &'static Feature) {
    let st = l.ui.st;
    let x = Extra { lit: st.mark == Some(f.id), ..Default::default() };
    let total: u64 = st.usage.iter().map(|u| u.1.memory).sum();
    let (cpu, gpu) = st.usage.iter().fold((0.0, 0.0), |a, u| (a.0 + u.1.core(), a.1 + u.1.gpu));
    let now = if st.usage.is_empty() { tr("Looking…").to_string() } else { numbers(total, cpu, gpu) };
    let share = if st.pc.ram > 0 && total > 0 {
        let p = total as f32 / st.pc.ram as f32 * 100.0;
        let p = if p < 0.1 { tr("less than 0.1%").to_string() } else { format!("{p:.1}%") };
        tr("That is {} of the memory of this PC.").replace("{}", &p)
    } else {
        String::new()
    };
    l.button(&format!("{}: {now}", tr("Now")), &format!("{} {share}", tr(f.desc)), tr("Copy report"), Act::UsageReport, &x);
    for (r, u) in &st.usage {
        l.line_about(role(*r), about(*r), &numbers(u.memory, u.core(), u.gpu));
    }
    let hints = costs::hints(st.mine());
    if !hints.is_empty() {
        l.section(tr("What would help"));
        for h in hints {
            let Some(f) = reg::find(h.id) else { continue };
            let mut parts = vec![];
            if let Some(m) = costs::mb(h.cost.mem) {
                parts.push(tr("about {} MB less").replace("{}", &m.to_string()));
            }
            if let Some(p) = costs::percent(h.cost.cpu) {
                parts.push(tr("about {}% of one core less").replace("{}", &p.to_string()));
            }
            l.button(tr(f.title), &format!("{}: {}.", tr("Switched off"), parts.join(", ")), tr("Show"), Act::Mark(f.page, f.id), &Extra::default());
        }
    }
    l.section(tr("By feature"));
    let on = costs::on_now(st.mine());
    l.note(
        &tr("What is on now, dearest first, with what it typically costs at rest. Windows cannot say how much of one process belongs to one feature, so each was measured alone ({}).")
            .replace("{}", &format!("{}, {}", costs::note("machine").unwrap_or("-"), costs::note("date").unwrap_or("-"))),
    );
    let mut small = vec![];
    for (f, c) in on {
        let nothing = |l: &Load| costs::mb(l.mem).is_none() && costs::percent(l.cpu).is_none() && costs::percent(l.gpu).is_none();
        if nothing(&c.rest) && c.busy.is_none_or(|b| nothing(&b)) {
            small.push(tr(f.title));
            continue;
        }
        let mut sub = format!("{}: {}.", tr("Typical"), typical(&c.rest));
        if let Some(b) = c.busy.filter(|b| costs::weight(b) >= costs::weight(&c.rest) + 1.0) {
            sub += &format!(" {}: {}.", tr("In use"), typical(&b));
        }
        let off = match f.off.value() {
            Value::Bool(_) => Act::Feature(f.id, Value::Bool(false)),
            v => Act::Feature(f.id, v),
        };
        l.switch(tr(f.title), &sub, true, off, &Extra::default());
    }
    if !small.is_empty() {
        l.note(&format!("{} {}.", tr("On, and too small to measure (under 1 MB, no processor time at rest):"), small.join(", ")));
    }
}

/// A short report for a bug report: no names, no paths, no window titles.
pub fn report(st: &State) -> String {
    let c = st.mine();
    let mut out = format!(
        "{} {}\nMode: {:?}{}{}\nMemory of the PC: {:.1} GB, {} logical processors, battery: {}\n",
        smooth_core::APP,
        env!("CARGO_PKG_VERSION"),
        c.general.tier,
        match modes::custom(c) {
            0 => String::new(),
            n => format!(", {n} changed"),
        },
        if st.saving.active { ", Lite on battery is active" } else { "" },
        st.pc.ram as f32 / (1u64 << 30) as f32,
        cores(),
        if st.battery.is_some() { "yes" } else { "no" },
    );
    for (r, u) in &st.usage {
        // The names of the parts in English, whatever the language: the report is for the people who fix things.
        out += &format!("{r:?}: {:.1} MB, {:.2}% of one core, graphics {:.1}%\n", mega(u.memory), u.core(), u.gpu);
    }
    let on: Vec<&str> = reg::ALL.iter().filter(|f| f.is_feature() && reg::effective(c, f.id)).map(|f| f.id).collect();
    out + &format!("On: {}\n", on.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_report_names_nobody() {
        let mut c = smooth_core::config::Config::default();
        c.general.name = "Ada".into();
        c.feeds.github = "ada-secret".into();
        c.live.video = r"C:\Users\ada\clip.mp4".into();
        c.look.font = "PrivateFont".into();
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false };
        let mut st = State::new(c, look);
        st.user = "Ada".into();
        st.usage = vec![(Proc::Shell, smooth_platform::own::Usage { pid: 4711, memory: 25 << 20, asked: 0, cpu_ms: 5.0, over_ms: 1000.0, gpu: 0.0 })];
        let r = report(&st);
        assert!(r.contains("Shell: 25.0 MB, 0.50% of one core"), "{r}");
        for bad in ["Ada", "ada", "\\", "clip.mp4", "PrivateFont", "4711"] {
            assert!(!r.contains(bad), "{bad} in {r}");
        }
    }
    #[test]
    fn every_change_of_a_mode_has_words() {
        for from in [Tier::Lite, Tier::Balanced, Tier::Full] {
            for to in [Tier::Lite, Tier::Balanced, Tier::Full] {
                let mut c = smooth_core::config::Config::default();
                c.live.video = "a".into();
                modes::choose(&mut c, from);
                for s in modes::plan(&c, to) {
                    let f = reg::find(s.id).unwrap();
                    assert!(!words(f, &s.from).is_empty() && !words(f, &s.to).is_empty() && words(f, &s.from) != words(f, &s.to), "{}", s.id);
                }
            }
        }
    }
}
