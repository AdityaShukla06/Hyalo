//! The taskbar of prompt 09, without Windows: which parts it has and in which order, which leave first when it is
//! too narrow, the glass behind the whole bar in the joined and attached styles, and which apps a screen shows.
use crate::config::{AppsOn, BarStyle, Edge, Island};
use crate::layout::fit_apps;
use crate::{rect, Rect};

/// The usual order. Ours is Windows' taskbar mirrored, since Start and the apps sit right of the middle: the bell, the
/// clock, quick settings, the language and the tray icons on the left, then the widgets, the pill when it lives in
/// the bar, Start with the apps, and the AI limits.
pub const ORDER: &[Island] = &[Island::Bell, Island::Status, Island::Quick, Island::Lang, Island::Tray, Island::Widgets, Island::Pill, Island::Apps, Island::Ai];
/// At most this many widgets on the bar (T19).
pub const WIDGETS: usize = 3;

/// Where each part goes when it is switched on: after the nearest one before it here that is already there.
const USUAL: &[Island] = &[
    Island::Memory,
    Island::Cpu,
    Island::Disk,
    Island::Network,
    Island::Wallpaper,
    Island::Github,
    Island::ScreenTime,
    Island::Bell,
    Island::Status,
    Island::Quick,
    Island::Lang,
    Island::Tray,
    Island::Widgets,
    Island::Pill,
    Island::Apps,
    Island::Ai,
];

/// Put a part into the order at its usual place, keeping the user's order of the others.
pub fn put(order: &mut Vec<Island>, i: Island) {
    if order.contains(&i) || matches!(i, Island::Song | Island::Timer) {
        return;
    }
    let rank = |x: &Island| USUAL.iter().position(|u| u == x).unwrap_or(USUAL.len());
    let mine = rank(&i);
    // After the last one that usually comes before it; first if there is none.
    let at = order.iter().rposition(|o| rank(o) < mine).map_or(0, |p| p + 1);
    order.insert(at, i);
}

/// Files from before prompt 09 had one island for the clock and quick settings: give them the new parts once.
pub fn split_status(order: &mut Vec<Island>) {
    if order.contains(&Island::Status) {
        for i in [Island::Bell, Island::Quick, Island::Lang] {
            put(order, i);
        }
    }
    for i in [Island::Tray, Island::Widgets] {
        put(order, i);
    }
}

/// What decides which parts are on the bar besides the order.
#[derive(Clone, Copy, Debug, Default)]
pub struct Want {
    /// The island is on its own, so the pill is not part of the bar; it only marks the middle.
    pub alone: bool,
    /// Only Start and the apps (T12).
    pub minimal: bool,
    /// The song and the timer on the bar, when they have something to show (T13). Only while the island is alone.
    pub song: bool,
    pub timer: bool,
}

/// The parts of the bar in their order. The pill stays in it as the middle even while it is elsewhere.
pub fn parts(order: &[Island], w: Want) -> Vec<Island> {
    let mut v = Vec::with_capacity(order.len() + 2);
    for i in order {
        if w.minimal && !matches!(i, Island::Apps | Island::Pill) {
            continue;
        }
        if *i == Island::Pill && w.alone {
            if w.song && !w.minimal {
                v.push(Island::Song);
            }
            if w.timer && !w.minimal {
                v.push(Island::Timer);
            }
        }
        v.push(*i);
    }
    v
}

/// How soon a part gives up its place when the bar is too narrow: lower goes first. Widgets first, the clock last
/// of the parts, and the apps never: they only fold into "more".
pub fn keeps(i: Island) -> u8 {
    match i {
        Island::Widgets => 0,
        Island::Memory | Island::Cpu | Island::Disk | Island::Network => 1,
        Island::Wallpaper | Island::Github | Island::ScreenTime | Island::Ai => 2,
        Island::Song | Island::Timer => 3,
        Island::Lang => 4,
        Island::Tray => 5,
        Island::Bell => 6,
        Island::Quick => 7,
        Island::Status => 8,
        Island::Pill | Island::Apps => u8::MAX,
    }
}

/// Which parts stay on a bar `room` wide, and how many apps fit. `items` are the parts with their widths (the apps'
/// width is ignored); `mid` is the index in the order of the middle, from where distance is counted when two parts
/// are equally willing to go. At least four apps (or all of fewer) keep their place before anything else does.
pub fn fit(items: &[(Island, f32)], order: &[Island], mid: usize, apps: usize, slot: f32, room: f32, gap: f32) -> (Vec<Island>, usize) {
    let mut kept: Vec<(Island, f32)> = items.to_vec();
    loop {
        let others: f32 = kept.iter().filter(|i| i.0 != Island::Apps).map(|i| i.1 + gap).sum();
        let (least, left) = (10.0 + slot, room - others);
        let n = fit_apps(apps, slot, least, left);
        if n >= apps.min(4) && left >= least {
            return (kept.into_iter().map(|i| i.0).collect(), n);
        }
        let far = |i: Island| order.iter().position(|o| *o == i).unwrap_or(mid).abs_diff(mid);
        let out = kept.iter().map(|i| i.0).filter(|i| keeps(*i) != u8::MAX).min_by_key(|i| (keeps(*i), usize::MAX - far(*i)));
        match out {
            Some(o) => kept.retain(|i| i.0 != o),
            None => return (kept.into_iter().map(|i| i.0).collect(), n),
        }
    }
}

/// The glass behind the whole bar, for the joined and the attached style; none for islands apart. `parts` are the
/// rectangles of the parts, `screen` the size of the screen, `edge` where the bar is. The attached bar runs from
/// one end of the edge to the other and touches it; the joined one wraps the parts with `pad` around them.
pub fn backing(style: BarStyle, parts: &[Rect], screen: (f32, f32), edge: Edge, pad: f32) -> Option<Rect> {
    let left = parts.iter().map(|r| r.x).fold(f32::MAX, f32::min);
    let right = parts.iter().map(|r| r.right()).fold(f32::MIN, f32::max);
    let top = parts.iter().map(|r| r.y).fold(f32::MAX, f32::min);
    let low = parts.iter().map(|r| r.bottom()).fold(f32::MIN, f32::max);
    if parts.is_empty() {
        return None;
    }
    match (style, edge) {
        (BarStyle::Islands, _) => None,
        (BarStyle::Joined, _) => Some(rect(left - pad, top - pad, right - left + pad * 2.0, low - top + pad * 2.0)),
        (BarStyle::Attached, Edge::Bottom) => Some(rect(0.0, top - pad, screen.0, screen.1 - top + pad)),
        (BarStyle::Attached, Edge::Top) => Some(rect(0.0, 0.0, screen.0, low + pad)),
        (BarStyle::Attached, Edge::Left) => Some(rect(0.0, 0.0, right + pad, screen.1)),
        (BarStyle::Attached, Edge::Right) => Some(rect(left - pad, 0.0, screen.0 - left + pad, screen.1)),
    }
}

/// A place along the bar turned into a place on the screen. `along` and `len` run along the bar; `from` is how far
/// the near side is from the edge, `deep` how far it reaches away from it.
pub fn lay(edge: Edge, screen: (f32, f32), along: f32, len: f32, from: f32, deep: f32) -> Rect {
    match edge {
        Edge::Bottom => rect(along, screen.1 - from - deep, len, deep),
        Edge::Top => rect(along, from, len, deep),
        Edge::Left => rect(from, along, deep, len),
        Edge::Right => rect(screen.0 - from - deep, along, deep, len),
    }
}
/// How long the bar's edge is on a screen of `screen` size.
pub fn run(edge: Edge, screen: (f32, f32)) -> f32 {
    if edge.upright() {
        screen.1
    } else {
        screen.0
    }
}
/// Where along the bar a point is.
pub fn along(edge: Edge, x: f32, y: f32) -> f32 {
    if edge.upright() {
        y
    } else {
        x
    }
}

/// The edge the bar really takes on one screen. A side that another screen touches would let the pointer slide
/// past the bar and could not call it back from hiding, so the bar keeps to outer edges: on such a screen it sits
/// at the bottom. `left`, `right`: another screen touches that side.
pub fn edge_on(want: Edge, left: bool, right: bool) -> Edge {
    match want {
        Edge::Left if left => Edge::Bottom,
        Edge::Right if right => Edge::Bottom,
        e => e,
    }
}

impl AppsOn {
    /// What it means on this PC: "as Windows" is whatever Windows' own taskbar is set to.
    pub fn resolve(self, windows: AppsOn) -> AppsOn {
        match (self, windows) {
            (AppsOn::Windows, AppsOn::Windows) => AppsOn::Everywhere,
            (AppsOn::Windows, w) => w,
            (s, _) => s,
        }
    }
    /// Windows' `MMTaskbarMode`: 0 all taskbars, 1 the main one and where the window is, 2 only where it is.
    pub fn from_windows(mode: u32) -> AppsOn {
        match mode {
            1 => AppsOn::MainAndOwn,
            2 => AppsOn::Own,
            _ => AppsOn::Everywhere,
        }
    }
}

/// Why a setting of the bar cannot be used right now, beyond the settings it needs; English, the shell translates it.
pub fn why_not(c: &crate::config::Config, id: &str) -> Option<&'static str> {
    let b = &c.bar;
    let only = crate::features::effective(c, "bar.windows_only");
    match id {
        "bar.covered" if b.autohide => Some("The bar hides anyway while “Hide when not in use” is on."),
        "bar.reserve_space" if b.hide() != crate::config::Hide::Never => Some("Only while the bar does not hide."),
        "bar.minimal" | "bar.style" | "bar.autohide" | "bar.covered" | "bar.speed" if only => Some("None of our taskbar is shown while only the Windows taskbar is hidden."),
        "bar.island.widgets" | "bar.widgets" | "bar.island.quick" | "bar.island.clock" | "bar.island.bell" | "bar.island.lang" | "bar.island.tray" if b.minimal => {
            Some("Minimal shows only Start and the apps. The switch keeps its place for when minimal is off.")
        }
        _ => None,
    }
}

/// The most the frames of the GIF widget may take in memory: 4 MB, and as much again for the strip the compositor
/// shows (T19).
pub const GIF_BUDGET: usize = 4 << 20;
/// The frames stand side by side in one strip, at most this many pixels long.
pub const GIF_ROW: u32 = 8192;
/// At most this many frames are looked at, however long the GIF is.
pub const GIF_FRAMES: usize = 600;

/// How a GIF of `w`×`h` with `frames` frames is kept for the bar: its size at `height` pixels (never wider than three
/// times that), and which frames: every `step`-th, so that all of them fit into `budget` bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GifPlan {
    pub w: u32,
    pub h: u32,
    pub step: usize,
    pub kept: usize,
}
pub fn gif_plan(w: u32, h: u32, frames: usize, height: u32, budget: usize) -> GifPlan {
    let (w, h, frames) = (w.max(1), h.max(1), frames.clamp(1, GIF_FRAMES));
    let th = height.clamp(1, h.max(1));
    let tw = ((w as f32 * th as f32 / h as f32).round() as u32).clamp(1, th * 3);
    let th = th.min(((tw as f32 * h as f32 / w as f32).round() as u32).max(1));
    let each = tw as usize * th as usize * 4;
    let fit = (budget / each).min((GIF_ROW / tw) as usize).max(1);
    let step = frames.div_ceil(fit);
    GifPlan { w: tw, h: th, step, kept: frames.div_ceil(step) }
}

/// Days in a row with contributions up to today; today without any yet does not break the row (T19).
pub fn streak(days: &[(crate::date::Date, u8, u32)], today: crate::date::Date) -> u32 {
    let count = |d: crate::date::Date| days.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    let mut d = if count(today) > 0 { today } else { today.add(-1) };
    let mut n = 0;
    while count(d) > 0 && n < 4000 {
        n += 1;
        d = d.add(-1);
    }
    n
}

/// A count in a few letters: 999, 1.2K, 34K, 1.2M.
pub fn short_count(n: u64) -> String {
    let f = |v: f64, unit: &str| if v < 10.0 { format!("{:.1}{unit}", (v * 10.0).floor() / 10.0) } else { format!("{}{unit}", v.floor()) };
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => f(n as f64 / 1e3, "K"),
        1_000_000..=999_999_999 => f(n as f64 / 1e6, "M"),
        _ => f(n as f64 / 1e9, "B"),
    }
}

/// A tray icon as the bar sees it (T21).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrayIcon {
    pub key: String,
    /// Windows itself shows it on its taskbar.
    pub promoted: bool,
    /// It blinks or shows a balloon: it comes out for a moment.
    pub calling: bool,
}

/// Which tray icons stand on the bar, in their order, and which wait behind the arrow. At most `slots` stand on
/// the bar; the rest go behind the arrow too. Calling icons come out whatever the choice is.
pub fn tray_split(icons: &[TrayIcon], pins: &[String], mode: crate::config::TrayShows, slots: usize) -> (Vec<usize>, Vec<usize>) {
    use crate::config::TrayShows;
    let mut bar: Vec<usize> = match mode {
        TrayShows::All => (0..icons.len()).collect(),
        TrayShows::Chosen => pins.iter().filter_map(|k| icons.iter().position(|i| i.key == *k)).collect(),
        TrayShows::Windows => (0..icons.len()).filter(|i| icons[*i].promoted).collect(),
    };
    for (i, t) in icons.iter().enumerate() {
        if t.calling && !bar.contains(&i) {
            bar.push(i);
        }
    }
    if bar.len() > slots {
        // Calling ones keep their place; the last chosen give way.
        let mut keep: Vec<usize> = bar.iter().copied().filter(|i| icons[*i].calling).take(slots).collect();
        for i in bar.iter().copied().filter(|i| !icons[*i].calling) {
            if keep.len() < slots {
                keep.push(i);
            }
        }
        bar.retain(|i| keep.contains(i));
    }
    let rest = (0..icons.len()).filter(|i| !bar.contains(i)).collect();
    (bar, rest)
}

/// Tray icons that call for attention: one that changes its picture again and again, or shows a balloon, comes out
/// of the arrow for a while (T21). Times in milliseconds.
#[derive(Clone, Debug, Default)]
pub struct Calls {
    /// When each icon last changed its picture, the last few times.
    flips: std::collections::BTreeMap<String, Vec<u64>>,
    /// Until when each one is out.
    out: std::collections::BTreeMap<String, u64>,
}
impl Calls {
    /// Three changes within this long are blinking.
    pub const WINDOW: u64 = 4000;
    /// How long a calling icon stays out after it last called.
    pub const OUT: u64 = 10_000;
    /// The picture of an icon changed.
    pub fn flipped(&mut self, key: &str, now: u64) {
        let v = self.flips.entry(key.to_owned()).or_default();
        v.retain(|t| now.saturating_sub(*t) < Self::WINDOW);
        v.push(now);
        if v.len() >= 3 {
            self.out.insert(key.to_owned(), now + Self::OUT);
        }
    }
    /// It showed a balloon.
    pub fn called(&mut self, key: &str, now: u64) {
        self.out.insert(key.to_owned(), now + Self::OUT);
    }
    pub fn calling(&self, key: &str, now: u64) -> bool {
        self.out.get(key).is_some_and(|t| *t > now)
    }
    /// When the next one goes back behind the arrow, to look again then and not before.
    pub fn next(&self, now: u64) -> Option<u64> {
        self.out.values().filter(|t| **t > now).min().map(|t| t - now)
    }
    /// Forget icons that are gone and calls that are over.
    pub fn tidy(&mut self, keys: &[&str], now: u64) {
        self.flips.retain(|k, v| keys.contains(&k.as_str()) && v.iter().any(|t| now.saturating_sub(*t) < Self::WINDOW));
        self.out.retain(|k, t| keys.contains(&k.as_str()) && *t > now);
    }
}

/// What a click on an app button does (T14).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// No window: start it.
    Launch,
    /// Its only window is in front: put it away.
    Minimize,
    /// Bring the window at this index forward.
    Activate(usize),
    /// Several windows and live previews: show them to choose from, or close the choice when it is open already.
    Choose,
}

/// `windows` front to back; `front`: the index of the one in front, if it is one of them; `minimized`: that one is
/// minimised; `choosing`: the choice of this app is open already.
pub fn click(windows: usize, front: Option<usize>, minimized: bool, previews: bool, choosing: bool) -> Click {
    let front = front.filter(|_| !minimized);
    match (windows, front) {
        (0, _) => Click::Launch,
        (1, Some(_)) => Click::Minimize,
        (1, None) => Click::Activate(0),
        _ if previews && !choosing => Click::Choose,
        // Without previews, the next window: the one at the very back comes next, so clicking again goes through all.
        (n, Some(_)) => Click::Activate(n - 1),
        (_, None) => Click::Activate(0),
    }
}

/// What the bar shows for each keyboard language, from tags such as `en-GB`: the language in two letters, with
/// the region when two share a language.
pub fn lang_short(tags: &[String]) -> Vec<String> {
    let lang = |t: &str| t.split('-').next().unwrap_or("").to_uppercase();
    tags.iter()
        .map(|t| {
            let shared = tags.iter().filter(|o| lang(o) == lang(t)).count() > 1;
            match t.rsplit('-').next().filter(|r| shared && t.contains('-') && r.len() == 2) {
                Some(region) => format!("{} {}", lang(t), region.to_uppercase()),
                None => lang(t),
            }
        })
        .collect()
}

/// The layout `step` places after the current one, round the list (T17: a click goes one on, the wheel either way).
pub fn next_lang(hkls: &[isize], now: isize, step: i32) -> Option<isize> {
    if hkls.len() < 2 {
        return None;
    }
    let at = hkls.iter().position(|h| *h == now).unwrap_or(0) as i64;
    let n = hkls.len() as i64;
    Some(hkls[(at + step as i64).rem_euclid(n) as usize])
}

/// Whether windows may use the strip kept for the bar, although it was asked for: the working area of the screen reaches into it.
/// Both are left, top, right, bottom.
pub fn strip_lost(work: [i32; 4], screen: [i32; 4], edge: Edge, depth: i32) -> bool {
    depth > 0
        && match edge {
            Edge::Left => work[0] < screen[0] + depth,
            Edge::Top => work[1] < screen[1] + depth,
            Edge::Right => work[2] > screen[2] - depth,
            Edge::Bottom => work[3] > screen[3] - depth,
        }
}

/// How often to ask again for the same strip. Explorer may have its reasons, and asking moves maximised windows.
pub const STRIP_TRIES: u8 = 5;

/// Whether to ask Explorer for the strip once more. It gets a few tries, and all of them again once the strip has held.
pub fn ask_again(tries: &mut u8, lost: bool) -> bool {
    *tries = if lost { tries.saturating_add(1) } else { 0 };
    lost && *tries <= STRIP_TRIES
}

#[cfg(test)]
mod tests {
    use super::*;
    use Island::*;

    #[test]
    fn a_part_switched_on_goes_back_to_its_usual_place() {
        let mut o = vec![Status, Pill, Apps];
        put(&mut o, Quick);
        put(&mut o, Bell);
        put(&mut o, Cpu);
        put(&mut o, Ai);
        assert_eq!(o, [Cpu, Bell, Status, Quick, Pill, Apps, Ai]);
        // Moved by the user, it stays where it was put; a second time changes nothing.
        let mut o = vec![Apps, Status, Pill];
        put(&mut o, Widgets);
        put(&mut o, Widgets);
        assert_eq!(o, [Apps, Status, Widgets, Pill]);
        put(&mut o, Song);
        assert!(!o.contains(&Song), "the song comes and goes by itself");
    }
    #[test]
    fn old_orders_get_the_new_parts_once() {
        let mut o = vec![Status, Pill, Apps, Ai];
        split_status(&mut o);
        assert_eq!(o, ORDER);
        split_status(&mut o);
        assert_eq!(o, ORDER);
        // Without the clock, the bell and quick settings stay away too.
        let mut o = vec![Pill, Apps];
        split_status(&mut o);
        assert_eq!(o, [Tray, Widgets, Pill, Apps]);
    }
    #[test]
    fn minimal_keeps_start_and_the_apps_and_changes_no_setting() {
        let order = ORDER.to_vec();
        assert_eq!(parts(&order, Want { minimal: true, ..Default::default() }), [Pill, Apps]);
        assert_eq!(parts(&order, Want { minimal: true, alone: true, song: true, timer: true }), [Pill, Apps]);
        assert_eq!(parts(&order, Want::default()), order, "the order itself is untouched");
    }
    #[test]
    fn the_song_and_timer_take_the_middle_only_beside_the_island_on_its_own() {
        let order = ORDER.to_vec();
        let v = parts(&order, Want { alone: true, song: true, timer: true, ..Default::default() });
        let p = v.iter().position(|i| *i == Pill).unwrap();
        assert_eq!(&v[p - 2..=p], [Song, Timer, Pill]);
        assert_eq!(parts(&order, Want { song: true, timer: true, ..Default::default() }), order);
    }
    #[test]
    fn widgets_leave_first_and_the_apps_never() {
        let order = [Cpu, Bell, Status, Quick, Lang, Tray, Widgets, Pill, Apps, Ai];
        let items: Vec<_> = order.iter().map(|i| (*i, if *i == Apps { 0.0 } else { 100.0 })).collect();
        let mid = 7;
        let mut gone = vec![];
        // Shrinking the room step by step, parts leave one at a time in this order.
        for room in (300..2000).rev().step_by(20) {
            let (kept, _) = fit(&items, &order, mid, 12, 42.0, room as f32, 8.0);
            for i in order {
                if !kept.contains(&i) && !gone.contains(&i) {
                    gone.push(i);
                }
            }
            assert!(kept.contains(&Apps) && kept.contains(&Pill));
        }
        assert_eq!(gone, [Widgets, Cpu, Ai, Lang, Tray, Bell, Quick, Status]);
    }
    #[test]
    fn four_apps_keep_their_place_before_any_part() {
        let order = [Status, Quick, Apps];
        let items = [(Status, 150.0), (Quick, 120.0), (Apps, 0.0)];
        let (kept, n) = fit(&items, &order, 2, 20, 42.0, 1000.0, 8.0);
        assert_eq!((kept.len(), n), (3, 14));
        let (kept, n) = fit(&items, &order, 2, 20, 42.0, 480.0, 8.0);
        assert_eq!((kept, n), (vec![Status, Apps], 5));
        // Nothing left to give: the apps fold into "more" as far as they must.
        let (kept, n) = fit(&items, &order, 2, 20, 42.0, 60.0, 8.0);
        assert_eq!((kept, n), (vec![Apps], 0));
    }
    #[test]
    fn the_joined_bar_wraps_its_parts_and_the_attached_one_reaches_the_edges() {
        let parts = [rect(500.0, 1032.0, 200.0, 40.0), rect(708.0, 1029.0, 300.0, 46.0)];
        assert_eq!(backing(BarStyle::Islands, &parts, (1920.0, 1080.0), Edge::Bottom, 4.0), None);
        assert_eq!(backing(BarStyle::Joined, &parts, (1920.0, 1080.0), Edge::Bottom, 4.0), Some(rect(496.0, 1025.0, 516.0, 54.0)));
        assert_eq!(backing(BarStyle::Attached, &parts, (1920.0, 1080.0), Edge::Bottom, 4.0), Some(rect(0.0, 1025.0, 1920.0, 55.0)));
        let top = [rect(500.0, 8.0, 200.0, 40.0)];
        assert_eq!(backing(BarStyle::Attached, &top, (1920.0, 1080.0), Edge::Top, 4.0), Some(rect(0.0, 0.0, 1920.0, 52.0)));
        assert_eq!(backing(BarStyle::Joined, &[], (1920.0, 1080.0), Edge::Top, 4.0), None);
    }
    #[test]
    fn the_attached_bar_on_a_side_runs_from_top_to_bottom() {
        let left = [rect(9.0, 300.0, 44.0, 200.0), rect(6.0, 520.0, 46.0, 300.0)];
        assert_eq!(backing(BarStyle::Attached, &left, (1920.0, 1080.0), Edge::Left, 4.0), Some(rect(0.0, 0.0, 57.0, 1080.0)));
        assert_eq!(backing(BarStyle::Joined, &left, (1920.0, 1080.0), Edge::Left, 4.0), Some(rect(2.0, 296.0, 55.0, 528.0)));
        let right = [rect(1867.0, 300.0, 44.0, 200.0)];
        assert_eq!(backing(BarStyle::Attached, &right, (1920.0, 1080.0), Edge::Right, 4.0), Some(rect(1863.0, 0.0, 57.0, 1080.0)));
    }
    #[test]
    fn a_place_along_the_bar_lands_on_every_edge() {
        let s = (1920.0, 1080.0);
        assert_eq!(lay(Edge::Bottom, s, 100.0, 50.0, 8.0, 40.0), rect(100.0, 1032.0, 50.0, 40.0));
        assert_eq!(lay(Edge::Top, s, 100.0, 50.0, 8.0, 40.0), rect(100.0, 8.0, 50.0, 40.0));
        assert_eq!(lay(Edge::Left, s, 100.0, 50.0, 8.0, 40.0), rect(8.0, 100.0, 40.0, 50.0));
        assert_eq!(lay(Edge::Right, s, 100.0, 50.0, 8.0, 40.0), rect(1872.0, 100.0, 40.0, 50.0));
        assert_eq!((run(Edge::Left, s), run(Edge::Top, s)), (1080.0, 1920.0));
        assert_eq!((along(Edge::Right, 3.0, 7.0), along(Edge::Bottom, 3.0, 7.0)), (7.0, 3.0));
    }
    #[test]
    fn the_bar_keeps_to_outer_edges() {
        assert_eq!(edge_on(Edge::Left, false, true), Edge::Left);
        assert_eq!(edge_on(Edge::Left, true, false), Edge::Bottom);
        assert_eq!(edge_on(Edge::Right, false, true), Edge::Bottom);
        assert_eq!(edge_on(Edge::Top, true, true), Edge::Top);
    }
    #[test]
    fn old_hiding_settings_become_the_new_ones() {
        use crate::config::{Config, Covered, Hide};
        let c = |s: &str| Config::parse(s).bar;
        let b = c("[bar]\nhide = \"always\"\n");
        assert!(b.autohide && b.hide() == Hide::Always && !b.solid());
        let b = c("[bar]\nhide = \"covered\"\n");
        assert_eq!((b.autohide, b.covered, b.hide()), (false, Covered::Hide, Hide::Covered));
        let b = c("[bar]\nhide = \"never\"\n[look]\nbar_solid = false\n");
        assert_eq!((b.covered, b.hide()), (Covered::Stay, Hide::Never));
        let b = c("");
        assert!(b.solid() && b.hide() == Hide::Never);
        // Written back, only the new names are there.
        let text = toml::to_string_pretty(&Config::parse("[bar]\nhide = \"covered\"\n")).unwrap();
        assert!(
            !text.contains(
                "
hide = "
            ) && !text.contains("bar_solid")
                && text.contains("covered = \"hide\"")
        );
    }
    #[test]
    fn every_bar_widget_has_a_name_in_the_settings() {
        let v = crate::features::find("bar.widgets").unwrap();
        let crate::features::Kind::Many(opts, max) = v.kind else { panic!() };
        assert_eq!(max, WIDGETS);
        let ids: Vec<String> = crate::config::BarWidget::ALL.iter().map(|w| toml::Value::try_from(w).unwrap().as_str().unwrap().to_owned()).collect();
        assert_eq!(opts.iter().map(|o| o.0).collect::<Vec<_>>(), ids);
    }
    #[test]
    fn the_number_keys_switch_clears_and_restores_both_shortcuts() {
        let mut c = crate::config::Config::default();
        assert!(crate::features::effective(&c, "bar.number_keys"));
        crate::features::set(&mut c, "bar.number_keys", &crate::features::Value::Bool(false));
        assert_eq!((c.keys["apps"].as_str(), c.keys["new_window"].as_str()), ("", ""));
        crate::features::set(&mut c, "bar.number_keys", &crate::features::Value::Bool(true));
        assert!(c.keys.is_empty());
    }
    #[test]
    fn a_click_chooses_among_several_windows_or_goes_to_the_next() {
        assert_eq!(click(0, None, false, true, false), Click::Launch);
        assert_eq!(click(1, Some(0), false, true, false), Click::Minimize);
        assert_eq!(click(1, Some(0), true, true, false), Click::Activate(0), "a minimised one comes back");
        assert_eq!(click(3, None, false, true, false), Click::Choose);
        assert_eq!(click(3, Some(0), false, true, false), Click::Choose);
        assert_eq!(click(3, None, false, true, true), Click::Activate(0), "a second click while choosing takes the first");
        // Previews off: the next one, round all of them.
        assert_eq!(click(3, None, false, false, false), Click::Activate(0));
        assert_eq!(click(3, Some(0), false, false, false), Click::Activate(2));
    }
    #[test]
    fn settings_say_why_they_cannot_be_used() {
        let mut c = crate::config::Config::default();
        assert_eq!(why_not(&c, "bar.covered"), None);
        c.bar.autohide = true;
        assert!(why_not(&c, "bar.covered").is_some() && why_not(&c, "bar.reserve_space").is_some());
        c.bar.minimal = true;
        assert!(why_not(&c, "bar.widgets").is_some());
        c.bar.windows_only = true;
        assert!(why_not(&c, "bar.style").is_some());
        c.island.alone = false;
        assert!(why_not(&c, "bar.style").is_none(), "without the island on its own, our taskbar is there");
    }
    #[test]
    fn tray_icons_stand_on_the_bar_as_chosen_and_calling_ones_come_out() {
        use crate::config::TrayShows;
        let t = |k: &str, promoted: bool, calling: bool| TrayIcon { key: k.into(), promoted, calling };
        let icons = [t("a", false, false), t("b", true, false), t("c", false, false), t("d", true, true)];
        let pins = vec!["c".to_string(), "a".to_string()];
        assert_eq!(tray_split(&icons, &pins, TrayShows::Chosen, 9), (vec![2, 0, 3], vec![1]));
        assert_eq!(tray_split(&icons, &pins, TrayShows::All, 9), (vec![0, 1, 2, 3], vec![]));
        assert_eq!(tray_split(&icons, &pins, TrayShows::Windows, 9), (vec![1, 3], vec![0, 2]));
        // Too many: the calling one keeps its place, the last chosen go behind the arrow.
        assert_eq!(tray_split(&icons, &pins, TrayShows::All, 2), (vec![0, 3], vec![1, 2]));
        // A pin of an icon that is not there takes no place.
        assert_eq!(tray_split(&icons[..1], &["zz".to_string()], TrayShows::Chosen, 9), (vec![], vec![0]));
    }
    #[test]
    fn a_blinking_icon_comes_out_for_a_while() {
        let mut c = Calls::default();
        c.flipped("chat", 0);
        c.flipped("chat", 1000);
        assert!(!c.calling("chat", 1500), "two changes are an update, not a blink");
        c.flipped("chat", 2000);
        assert!(c.calling("chat", 2500));
        assert_eq!(c.next(2500), Some(Calls::OUT - 500));
        assert!(!c.calling("chat", 2000 + Calls::OUT));
        // Slow changes never add up.
        let mut c = Calls::default();
        for t in [0, 5000, 10_000, 15_000] {
            c.flipped("clock", t);
        }
        assert!(!c.calling("clock", 15_001));
        c.called("mail", 100);
        assert!(c.calling("mail", 200));
        c.tidy(&[], 200);
        assert!(!c.calling("mail", 200) && c.next(200).is_none());
    }
    #[test]
    fn a_gif_stays_within_its_memory() {
        let p = gif_plan(480, 270, 120, 30, GIF_BUDGET);
        assert_eq!((p.w, p.h, p.step, p.kept), (53, 30, 1, 120));
        // The strip stays short enough for one surface.
        let p = gif_plan(480, 270, 600, 45, GIF_BUDGET);
        assert!(p.kept as u32 * p.w <= GIF_ROW, "{p:?}");
        // Many large frames: every second one, and still within the limit.
        let p = gif_plan(1920, 1080, 600, 45, GIF_BUDGET);
        assert!(p.w <= 45 * 3 && p.kept * p.w as usize * p.h as usize * 4 <= GIF_BUDGET, "{p:?}");
        let p = gif_plan(100, 100, 600, 1000, 1 << 20);
        assert!(p.step > 1 && p.kept * 100 * 100 * 4 <= 1 << 20, "{p:?}");
        // A wide banner is cut to three times the height.
        let p = gif_plan(1000, 50, 1, 30, GIF_BUDGET);
        assert_eq!((p.w, p.h), (90, 5));
        assert_eq!(gif_plan(0, 0, 0, 30, GIF_BUDGET).kept, 1);
    }
    #[test]
    fn days_in_a_row_and_short_numbers() {
        use crate::date::Date;
        let t = Date::new(2026, 12, 27);
        let days = [(t.add(-3), 1, 2), (t.add(-2), 1, 1), (t.add(-1), 1, 5)];
        assert_eq!(streak(&days, t), 3, "today has nothing yet");
        let mut more = days.to_vec();
        more.push((t, 1, 1));
        assert_eq!(streak(&more, t), 4);
        assert_eq!(streak(&days[..2], t), 0);
        assert_eq!([short_count(999), short_count(1234), short_count(34_567), short_count(1_250_000), short_count(9_999)], ["999", "1.2K", "34K", "1.2M", "9.9K"]);
    }
    #[test]
    fn keyboard_languages_are_short_and_go_round() {
        let t = |v: &[&str]| lang_short(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(t(&["en-US", "de-DE"]), ["EN", "DE"]);
        assert_eq!(t(&["en-US", "en-GB", "hi-IN"]), ["EN US", "EN GB", "HI"]);
        assert_eq!(t(&["sr-Latn-RS", "sr-Cyrl-RS"]), ["SR RS", "SR RS"]);
        assert_eq!(next_lang(&[1, 2, 3], 3, 1), Some(1));
        assert_eq!(next_lang(&[1, 2, 3], 1, -1), Some(3));
        assert_eq!(next_lang(&[1, 2, 3], 9, 1), Some(2), "unknown: as if the first");
        assert_eq!(next_lang(&[1], 1, 1), None);
    }
    #[test]
    fn apps_follow_windows_when_asked() {
        assert_eq!(AppsOn::Windows.resolve(AppsOn::from_windows(2)), AppsOn::Own);
        assert_eq!(AppsOn::Windows.resolve(AppsOn::from_windows(1)), AppsOn::MainAndOwn);
        assert_eq!(AppsOn::Windows.resolve(AppsOn::from_windows(0)), AppsOn::Everywhere);
        assert_eq!(AppsOn::Windows.resolve(AppsOn::Windows), AppsOn::Everywhere);
        assert_eq!(AppsOn::Own.resolve(AppsOn::Everywhere), AppsOn::Own);
    }

    #[test]
    fn a_strip_is_lost_when_windows_may_use_it() {
        let screen = [-1920, 120, 0, 1320];
        let held = [(Edge::Left, [-1860, 120, 0, 1320]), (Edge::Top, [-1920, 180, 0, 1320]), (Edge::Right, [-1920, 120, -60, 1320]), (Edge::Bottom, [-1920, 120, 0, 1260])];
        for (edge, work) in held {
            assert!(strip_lost(screen, screen, edge, 60), "{edge:?}: nothing is kept free");
            assert!(!strip_lost(work, screen, edge, 60), "{edge:?}");
            assert!(strip_lost(work, screen, edge, 61), "{edge:?}: not enough");
            assert!(!strip_lost(screen, screen, edge, 0));
        }
    }
    #[test]
    fn a_lost_strip_is_asked_for_a_few_times_only() {
        let mut tries = 0;
        assert!(!ask_again(&mut tries, false));
        assert_eq!((0..600).filter(|_| ask_again(&mut tries, true)).count(), STRIP_TRIES as usize);
        // It is back, so the next loss is a new one.
        assert!(!ask_again(&mut tries, false) && ask_again(&mut tries, true));
    }
}
