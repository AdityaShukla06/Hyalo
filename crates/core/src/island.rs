//! The island on its own: where it goes, when it shows, shrinks or hides, what fits in it at rest, and which
//! tab it opens on. Everything here is decided without Windows, so it is tested here.
use crate::config::{CardTab, Config, Edge, FirstTab, Island, OverMax, Rule, Screens, Spot, Stat, Tier};
use crate::{rect, Rect};

/// An edge of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side4 {
    Top,
    Bottom,
    Left,
    Right,
}
impl From<Edge> for Side4 {
    fn from(e: Edge) -> Self {
        match e {
            Edge::Top => Side4::Top,
            Edge::Bottom => Side4::Bottom,
            Edge::Left => Side4::Left,
            Edge::Right => Side4::Right,
        }
    }
}
impl Side4 {
    pub fn upright(self) -> bool {
        matches!(self, Side4::Left | Side4::Right)
    }
}

/// Why the island is not where the setting says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    /// Another screen touches that side: the pointer would slide past it.
    Neighbour,
    /// The taskbar is on that edge.
    Taskbar,
}
impl Moved {
    /// English; the shell translates it.
    pub fn why(self) -> &'static str {
        match self {
            Moved::Neighbour => "Another screen touches that side, so the island is at the top.",
            Moved::Taskbar => "The taskbar is on that side, so the island is at the top.",
        }
    }
}

/// Where the island is on one screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// The resting island, in units of the interface.
    pub rect: Rect,
    /// The edge it belongs to: it comes out from there and goes back there.
    pub edge: Side4,
    pub moved: Option<Moved>,
}

/// What a screen looks like around the island.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub w: f32,
    pub h: f32,
    /// The edge of the bar, and how much of it the bar takes (0 when there is none on this screen).
    pub bar: Side4,
    pub strip: f32,
    /// Another screen touches the left, the right side.
    pub left: bool,
    pub right: bool,
}

/// The settings that place the island.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Where {
    pub spot: Spot,
    pub notch: bool,
    pub gap: f32,
    pub corner: f32,
    /// 0 – 100.
    pub height: f32,
}
impl Where {
    pub fn of(c: &Config) -> Where {
        let i = &c.island;
        Where { spot: i.position, notch: i.shape == crate::config::Shape::Notch, gap: i.gap, corner: i.corner_gap, height: i.side_height }
    }
}

/// The space kept free along every edge, so nothing touches the very border.
pub const MARGIN: f32 = 8.0;

/// The edge a spot asks for, before any fallback.
pub fn wanted_edge(spot: Spot) -> Side4 {
    match spot {
        Spot::SideLeft => Side4::Left,
        Spot::SideRight => Side4::Right,
        _ => Side4::Top,
    }
}

/// The part of the screen the bar leaves.
fn area(s: Screen) -> Rect {
    match s.bar {
        Side4::Top => rect(0.0, s.strip, s.w, s.h - s.strip),
        Side4::Bottom => rect(0.0, 0.0, s.w, s.h - s.strip),
        Side4::Left => rect(s.strip, 0.0, s.w - s.strip, s.h),
        Side4::Right => rect(0.0, 0.0, s.w - s.strip, s.h),
    }
}
fn fit(v: f32, lo: f32, hi: f32) -> f32 {
    v.clamp(lo, hi.max(lo)).round()
}

/// Place a resting island of `len` along its edge and `thick` across it. Upright on a side, `len` runs down.
pub fn place(w: Where, s: Screen, len: f32, thick: f32) -> Placed {
    let mut spot = w.spot;
    let mut moved = None;
    let edge = wanted_edge(spot);
    if edge.upright() {
        let neighbour = if edge == Side4::Left { s.left } else { s.right };
        if neighbour {
            moved = Some(Moved::Neighbour);
        } else if s.bar == edge && s.strip > 0.0 {
            moved = Some(Moved::Taskbar);
        }
        if moved.is_some() {
            spot = Spot::Centre;
        }
    }
    let gap = if w.notch { 0.0 } else { w.gap };
    let edge = wanted_edge(spot);
    let a = area(s);
    let r = match edge {
        Side4::Top | Side4::Bottom => {
            let len = len.min(a.w - 2.0 * MARGIN);
            let x = match spot {
                Spot::Left => a.x + w.corner,
                Spot::Right => a.right() - w.corner - len,
                _ => (s.w - len) / 2.0,
            };
            let edge_room = MARGIN.min(w.corner);
            rect(fit(x, a.x + edge_room, a.right() - len - edge_room), a.y + gap, len, thick)
        }
        Side4::Left | Side4::Right => {
            let len = len.min(a.h - 2.0 * MARGIN);
            let y = a.y + (a.h - len) * w.height.clamp(0.0, 100.0) / 100.0;
            let x = if edge == Side4::Left { a.x + gap } else { a.right() - gap - thick };
            rect(x, fit(y, a.y + MARGIN, a.bottom() - MARGIN - len), thick, len)
        }
    };
    Placed { rect: r, edge, moved }
}

/// Where the open island goes: out of its resting place, away from its edge, all of it on the screen.
pub fn open(p: Placed, s: Screen, size: (f32, f32)) -> Rect {
    let a = area(s);
    let r = p.rect;
    match p.edge {
        Side4::Top | Side4::Bottom => {
            let w = size.0.min(a.w - 2.0 * MARGIN);
            let x = fit(r.cx() - w / 2.0, a.x + MARGIN, a.right() - w - MARGIN);
            if p.edge == Side4::Top {
                rect(x, r.y, w, size.1.min(a.bottom() - r.y - MARGIN))
            } else {
                let h = size.1.min(r.bottom() - a.y - MARGIN);
                rect(x, r.bottom() - h, w, h)
            }
        }
        Side4::Left | Side4::Right => {
            let h = size.1.min(a.h - 2.0 * MARGIN);
            let y = fit(r.cy() - h / 2.0, a.y + MARGIN, a.bottom() - h - MARGIN);
            if p.edge == Side4::Left {
                rect(r.x, y, size.0.min(a.right() - r.x - MARGIN), h)
            } else {
                let w = size.0.min(r.right() - a.x - MARGIN);
                rect(r.right() - w, y, w, h)
            }
        }
    }
}

/// The thin line the island shrinks to over a maximised window.
pub fn line(p: Placed) -> Rect {
    const LONG: f32 = 120.0;
    const THIN: f32 = 6.0;
    let r = p.rect;
    match p.edge {
        Side4::Top => rect((r.cx() - LONG / 2.0).round(), 2.0, LONG, THIN),
        Side4::Bottom => rect((r.cx() - LONG / 2.0).round(), r.bottom() - THIN, LONG, THIN),
        Side4::Left => rect(2.0, (r.cy() - LONG / 2.0).round(), THIN, LONG),
        Side4::Right => rect(r.right() - THIN, (r.cy() - LONG / 2.0).round(), THIN, LONG),
    }
}

/// How the island shows on one screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Full,
    /// A thin line that opens when the pointer rests on it.
    Line,
    /// Out of sight; resting the pointer on the edge brings it.
    Edge,
    /// Out of sight until something happens.
    Hidden,
    /// Gone, not even the edge: something is full screen.
    Gone,
}
impl Show {
    pub fn visible(self) -> bool {
        matches!(self, Show::Full | Show::Line)
    }
}

/// What decides about that.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scene {
    /// It is open, or something grows out of it.
    pub open: bool,
    /// The pointer rests on it, its line or its edge.
    pub pointed: bool,
    /// It has something to say: a notice, a timer that ends, the volume. Over full screen only the volume counts.
    pub news: bool,
    pub full_screen: bool,
    /// A window is maximised on this screen.
    pub maximised: bool,
    /// The rule for the app in front on this screen.
    pub rule: Option<Rule>,
    /// Hidden until the pointer rests on the edge (I5).
    pub autohide: bool,
    /// Music or a video plays, and the island is to stay in sight for it.
    pub playing: bool,
}

/// The one place that decides between full screen, rules for one app, maximised windows (G3) and I5.
pub fn show(s: Scene, over_max: OverMax) -> Show {
    if s.full_screen {
        return if s.news { Show::Full } else { Show::Gone };
    }
    if s.open || s.news || s.pointed {
        return Show::Full;
    }
    match s.rule {
        Some(Rule::Hide) => return Show::Hidden,
        Some(Rule::Line) => return Show::Line,
        _ => {}
    }
    // Something plays: the resting island stays, the way a phone shows it.
    if s.playing {
        return Show::Full;
    }
    if s.maximised {
        match over_max {
            OverMax::Line => return Show::Line,
            OverMax::Hide => return Show::Hidden,
            OverMax::Stay => {}
        }
    }
    if s.autohide {
        Show::Edge
    } else {
        Show::Full
    }
}

/// The rule for a program, from lines such as `code.exe=hide`. A full path matches by its file name.
pub fn rule_for(rules: &[String], exe: &str) -> Option<Rule> {
    let name = |p: &str| p.rsplit(['\\', '/']).next().unwrap_or(p).trim().to_lowercase();
    let exe = name(exe);
    if exe.is_empty() {
        return None;
    }
    rules.iter().filter_map(|l| l.rsplit_once('=')).find(|(k, _)| name(k) == exe).and_then(|(_, v)| match v.trim() {
        "hide" => Some(Rule::Hide),
        "line" => Some(Rule::Line),
        "usual" => Some(Rule::Usual),
        _ => None,
    })
}
/// Set or clear (with `None`) the rule for one program.
pub fn set_rule(rules: &mut Vec<String>, exe: &str, r: Option<Rule>) {
    let name = |p: &str| p.rsplit(['\\', '/']).next().unwrap_or(p).trim().to_lowercase();
    let key = name(exe);
    rules.retain(|l| l.rsplit_once('=').is_none_or(|(k, _)| name(k) != key));
    if let Some(r) = r {
        let v = match r {
            Rule::Hide => "hide",
            Rule::Line => "line",
            Rule::Usual => "usual",
        };
        rules.push(format!("{key}={v}"));
    }
}

/// The stats that show at rest. While something plays the cover and the bars come first, and a stat shows only if
/// it fits into `room`, what is left of the most the resting island may take.
pub fn resting_stats(chosen: &[Stat], playing: bool, room: f32, width: impl Fn(Stat) -> f32) -> Vec<Stat> {
    let mut out: Vec<Stat> = vec![];
    let mut left = room;
    for s in chosen {
        if out.len() == 3 || out.contains(s) {
            continue;
        }
        let w = width(*s);
        if playing {
            if w > left {
                break;
            }
            left -= w;
        }
        out.push(*s);
    }
    out
}

/// The tab the open island starts on (G5). `on`: the tabs that are on and built, in order.
pub fn first_tab(mode: FirstTab, last: CardTab, on: &[CardTab], has_music: bool) -> Option<CardTab> {
    let has = |t: CardTab| on.contains(&t);
    match mode {
        FirstTab::Last if has(last) => Some(last),
        FirstTab::Music if has_music && has(CardTab::Music) => Some(CardTab::Music),
        FirstTab::Music if has(CardTab::Widgets) => Some(CardTab::Widgets),
        _ => on.first().copied(),
    }
}

/// The screens with an island (I4), by id. `screens`: id, device name and whether it is the main one.
/// A chosen screen that is unplugged hands the island to the main one until it is back.
pub fn screens(mode: Screens, chosen: &str, all: &[(isize, &str, bool)]) -> Vec<isize> {
    let main = || all.iter().find(|s| s.2).or(all.first()).map(|s| s.0).into_iter().collect();
    match mode {
        Screens::All => all.iter().map(|s| s.0).collect(),
        Screens::Chosen => match all.iter().find(|s| !chosen.is_empty() && s.1 == chosen) {
            Some(s) => vec![s.0],
            None => main(),
        },
        Screens::Main => main(),
    }
}

/// Where the island goes when it is let go with the pointer at `x`, `y` on a screen of `w`×`h`: upright on a side
/// when the pointer is near that side and away from the top, else the third of the top it is over.
pub fn spot_at(w: f32, h: f32, x: f32, y: f32) -> Spot {
    let near = (w * 0.08).max(40.0);
    let low = y > (h * 0.15).max(80.0);
    if low && x < near {
        Spot::SideLeft
    } else if low && x > w - near {
        Spot::SideRight
    } else if x < w / 3.0 {
        Spot::Left
    } else if x > w * 2.0 / 3.0 {
        Spot::Right
    } else {
        Spot::Centre
    }
}

/// Whether the island on its own needs the stats measured: only while they can be seen, resting beside the clock on
/// a screen where the island is whole, or as rings in the open card. Never while a game runs or nothing is shown.
pub fn measure(alone: bool, seen: bool, rings_open: bool, shows: &[Show], resting_stats: usize) -> bool {
    alone && seen && (rings_open || (resting_stats > 0 && shows.contains(&Show::Full)))
}

/// Bring a file written before the layout decision up to it, once: in Balanced and Full the island goes on its own
/// at the top centre, and the stat pills and the bar's song and timer go off. Lite keeps the island in the bar.
pub fn migrate(c: &mut Config) {
    let from = c.island.layout;
    if from >= crate::config::IslandCfg::LAYOUT {
        return;
    }
    c.island.layout = crate::config::IslandCfg::LAYOUT;
    if from < 1 {
        let lite = c.general.tier == Tier::Lite;
        c.island.alone = !lite;
        if !lite {
            c.island.position = Spot::Centre;
        }
        c.bar.order.retain(|i| !pill_stat(*i));
        c.bar.song = false;
        c.bar.timer = false;
    }
    if from < 2 {
        // Prompt 09: the clock island became the bell, the clock, quick settings and the language, each on its own.
        crate::taskbar::split_status(&mut c.bar.order);
    }
}

/// The islands of the bar that are stats the island now shows.
pub fn pill_stat(i: Island) -> bool {
    matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network)
}
/// The detail panel of a stat: the island of the bar it belongs to.
pub fn stat_island(s: Stat) -> Island {
    match s {
        Stat::Cpu => Island::Cpu,
        Stat::Memory => Island::Memory,
        Stat::Disk => Island::Disk,
        Stat::Network => Island::Network,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn something_playing_keeps_the_resting_island_in_sight() {
        let max = Scene { maximised: true, ..Default::default() };
        assert_eq!(show(max, OverMax::Line), Show::Line);
        assert_eq!(show(Scene { playing: true, ..max }, OverMax::Line), Show::Full);
        assert_eq!(show(Scene { playing: true, autohide: true, ..Default::default() }, OverMax::Line), Show::Full);
        // Full screen and an app's own rule still win.
        assert_eq!(show(Scene { playing: true, full_screen: true, ..Default::default() }, OverMax::Stay), Show::Gone);
        assert_eq!(show(Scene { playing: true, rule: Some(Rule::Hide), ..Default::default() }, OverMax::Stay), Show::Hidden);
    }

    #[test]
    fn stats_are_measured_only_while_seen() {
        use Show::*;
        // Resting with stats on a whole island: yes. As a thin line, hidden or gone: no.
        assert!(measure(true, true, false, &[Full], 2));
        for s in [Line, Edge, Hidden, Gone] {
            assert!(!measure(true, true, false, &[s], 2), "{s:?}");
        }
        // No stats chosen: nothing to measure, unless the open card shows its rings.
        assert!(!measure(true, true, false, &[Full], 0));
        assert!(measure(true, true, true, &[Line], 0));
        // A game, or the island in the bar (the bar's own pills decide then).
        assert!(!measure(true, false, true, &[Full], 3));
        assert!(!measure(false, true, true, &[Full], 3));
    }

    #[test]
    fn dragging_picks_the_nearest_place() {
        let (w, h) = (1920.0, 1080.0);
        assert_eq!(spot_at(w, h, 960.0, 10.0), Spot::Centre);
        assert_eq!(spot_at(w, h, 200.0, 10.0), Spot::Left);
        assert_eq!(spot_at(w, h, 1800.0, 30.0), Spot::Right);
        // Near a side but still at the top: the top corner, not the side.
        assert_eq!(spot_at(w, h, 10.0, 20.0), Spot::Left);
        assert_eq!(spot_at(w, h, 10.0, 500.0), Spot::SideLeft);
        assert_eq!(spot_at(w, h, 1910.0, 500.0), Spot::SideRight);
        // Upright screen.
        assert_eq!(spot_at(1080.0, 1920.0, 540.0, 900.0), Spot::Centre);
    }

    use super::*;
    use crate::config::Shape;

    const SIZES: [(f32, f32); 4] = [(1366.0, 768.0), (1920.0, 1080.0), (2560.0, 1440.0), (1080.0, 1920.0)];
    fn inside(r: Rect, w: f32, h: f32) -> bool {
        r.x >= 0.0 && r.y >= 0.0 && r.right() <= w + 0.01 && r.bottom() <= h + 0.01
    }
    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
    }
    fn bar_rect(s: Screen) -> Rect {
        match s.bar {
            Side4::Top => rect(0.0, 0.0, s.w, s.strip),
            Side4::Bottom => rect(0.0, s.h - s.strip, s.w, s.strip),
            Side4::Left => rect(0.0, 0.0, s.strip, s.h),
            Side4::Right => rect(s.w - s.strip, 0.0, s.strip, s.h),
        }
    }

    #[test]
    fn every_position_with_every_taskbar_stays_on_the_screen_and_off_the_bar() {
        for (w, h) in SIZES {
            for bar in [Side4::Bottom, Side4::Top, Side4::Left, Side4::Right] {
                for spot in Spot::ALL.iter().copied() {
                    for notch in [false, true] {
                        let s = Screen { w, h, bar, strip: 58.0, left: false, right: false };
                        let wh = Where { spot, notch, gap: 6.0, corner: 24.0, height: 50.0 };
                        let p = place(wh, s, 260.0, 46.0);
                        let r = p.rect;
                        assert!(inside(r, w, h), "{spot:?} {bar:?} {r:?} on {w}x{h}");
                        assert!(!overlap(r, bar_rect(s)), "{spot:?} over the bar at {bar:?}: {r:?}");
                        assert_eq!((r.w, r.h), if p.edge.upright() { (46.0, 260.0) } else { (260.0, 46.0) });
                        for size in [(456.0, 700.0), (384.0, 500.0), (900.0, 2400.0)] {
                            let o = open(p, s, size);
                            assert!(inside(o, w, h), "open {spot:?} {bar:?} {o:?} on {w}x{h}");
                            assert!(!overlap(o, bar_rect(s)), "open {spot:?} over the bar at {bar:?}: {o:?}");
                        }
                        assert!(inside(line(p), w, h));
                    }
                }
            }
        }
    }
    #[test]
    fn the_top_centre_is_the_middle_of_the_screen() {
        let s = Screen { w: 1920.0, h: 1080.0, bar: Side4::Bottom, strip: 58.0, left: false, right: false };
        let p = place(Where { spot: Spot::Centre, notch: false, gap: 6.0, corner: 24.0, height: 50.0 }, s, 300.0, 46.0);
        assert_eq!((p.rect, p.edge, p.moved), (rect(810.0, 6.0, 300.0, 46.0), Side4::Top, None));
        // A notch touches the edge, and opening keeps it there.
        let n = place(Where { notch: true, ..Where { spot: Spot::Centre, notch: false, gap: 6.0, corner: 24.0, height: 50.0 } }, s, 300.0, 46.0);
        assert_eq!(n.rect.y, 0.0);
        assert_eq!(open(n, s, (456.0, 600.0)), rect(732.0, 0.0, 456.0, 600.0));
        // Left and right keep their distance from the corner.
        let l = place(Where { spot: Spot::Left, notch: false, gap: 6.0, corner: 40.0, height: 50.0 }, s, 300.0, 46.0);
        let r = place(Where { spot: Spot::Right, notch: false, gap: 6.0, corner: 40.0, height: 50.0 }, s, 300.0, 46.0);
        assert_eq!((l.rect.x, 1920.0 - r.rect.right()), (40.0, 40.0));
    }
    #[test]
    fn a_side_goes_to_the_top_when_it_is_taken_and_says_why() {
        let wh = Where { spot: Spot::SideLeft, notch: false, gap: 6.0, corner: 24.0, height: 50.0 };
        let free = Screen { w: 1920.0, h: 1080.0, bar: Side4::Bottom, strip: 58.0, left: false, right: false };
        assert_eq!(place(wh, free, 200.0, 46.0).edge, Side4::Left);
        let p = place(wh, Screen { left: true, ..free }, 200.0, 46.0);
        assert_eq!((p.edge, p.moved), (Side4::Top, Some(Moved::Neighbour)));
        let p = place(wh, Screen { bar: Side4::Left, ..free }, 200.0, 46.0);
        assert_eq!((p.edge, p.moved), (Side4::Top, Some(Moved::Taskbar)));
        // The other side is free.
        let p = place(Where { spot: Spot::SideRight, ..wh }, Screen { left: true, ..free }, 200.0, 46.0);
        assert_eq!((p.edge, p.moved), (Side4::Right, None));
        // Height on the side: 0 is the top, 100 the bottom, the bar never covered.
        let top = place(Where { height: 0.0, ..wh }, free, 200.0, 46.0).rect;
        let low = place(Where { height: 100.0, ..wh }, free, 200.0, 46.0).rect;
        assert_eq!((top.y, low.bottom()), (MARGIN, 1080.0 - 58.0 - MARGIN));
        // It opens sideways.
        let p = place(wh, free, 200.0, 46.0);
        let o = open(p, free, (456.0, 600.0));
        assert_eq!((o.x, o.cy().round()), (p.rect.x, p.rect.cy().round()));
    }

    #[test]
    fn when_to_show_shrink_or_hide() {
        use OverMax as O;
        use Show as S;
        let none = Scene::default();
        let max = Scene { maximised: true, ..none };
        let full = Scene { full_screen: true, maximised: true, ..none };
        #[rustfmt::skip]
        let table: &[(Scene, OverMax, Show)] = &[
            (none, O::Line, S::Full),
            (max, O::Line, S::Line),
            (max, O::Hide, S::Hidden),
            (max, O::Stay, S::Full),
            (Scene { pointed: true, ..max }, O::Line, S::Full),
            (Scene { news: true, ..max }, O::Hide, S::Full),
            (Scene { open: true, ..max }, O::Line, S::Full),
            (full, O::Stay, S::Gone),
            (Scene { pointed: true, ..full }, O::Line, S::Gone),
            (Scene { news: true, ..full }, O::Line, S::Full),
            (Scene { autohide: true, ..none }, O::Line, S::Edge),
            (Scene { autohide: true, pointed: true, ..none }, O::Line, S::Full),
            (Scene { autohide: true, news: true, ..none }, O::Line, S::Full),
            (Scene { autohide: true, ..max }, O::Line, S::Line),
            (Scene { autohide: true, ..max }, O::Stay, S::Edge),
            (Scene { rule: Some(Rule::Hide), ..none }, O::Stay, S::Hidden),
            (Scene { rule: Some(Rule::Line), ..none }, O::Stay, S::Line),
            (Scene { rule: Some(Rule::Usual), ..max }, O::Line, S::Line),
            (Scene { rule: Some(Rule::Usual), ..none }, O::Hide, S::Full),
            (Scene { rule: Some(Rule::Hide), news: true, ..max }, O::Line, S::Full),
            (Scene { rule: Some(Rule::Line), ..full }, O::Line, S::Gone),
            (Scene { rule: Some(Rule::Hide), ..max }, O::Stay, S::Hidden),
        ];
        for (n, (scene, over, want)) in table.iter().enumerate() {
            assert_eq!(show(*scene, *over), *want, "row {n}: {scene:?} {over:?}");
        }
        assert!(S::Full.visible() && S::Line.visible() && !S::Edge.visible() && !S::Hidden.visible() && !S::Gone.visible());
    }
    #[test]
    fn rules_match_by_program_name() {
        let mut rules = vec![];
        set_rule(&mut rules, "C:\\Program Files\\Microsoft VS Code\\Code.exe", Some(Rule::Hide));
        set_rule(&mut rules, "vlc.exe", Some(Rule::Line));
        assert_eq!(rules, ["code.exe=hide", "vlc.exe=line"]);
        assert_eq!(rule_for(&rules, "D:\\Tools\\code.EXE"), Some(Rule::Hide));
        assert_eq!(rule_for(&rules, "C:\\vlc\\vlc.exe"), Some(Rule::Line));
        assert_eq!(rule_for(&rules, "notepad.exe"), None);
        assert_eq!(rule_for(&rules, ""), None);
        set_rule(&mut rules, "code.exe", Some(Rule::Usual));
        assert_eq!(rule_for(&rules, "code.exe"), Some(Rule::Usual));
        set_rule(&mut rules, "CODE.exe", None);
        assert_eq!(rules, ["vlc.exe=line"]);
        assert_eq!(rule_for(&["broken".into(), "x.exe=what".into()], "x.exe"), None);
    }

    #[test]
    fn music_comes_first_and_stats_only_if_there_is_room() {
        let all = [Stat::Cpu, Stat::Memory, Stat::Disk, Stat::Network];
        let w = |_: Stat| 70.0;
        assert_eq!(resting_stats(&all, false, 0.0, w), [Stat::Cpu, Stat::Memory, Stat::Disk], "at most three");
        assert_eq!(resting_stats(&all[1..2], false, 0.0, w), [Stat::Memory]);
        assert_eq!(resting_stats(&all, true, 150.0, w), [Stat::Cpu, Stat::Memory]);
        assert_eq!(resting_stats(&all, true, 69.0, w), []);
        assert_eq!(resting_stats(&[], true, 999.0, w), []);
        assert_eq!(resting_stats(&[Stat::Cpu, Stat::Cpu, Stat::Disk], false, 0.0, w), [Stat::Cpu, Stat::Disk]);
    }
    #[test]
    fn the_open_island_starts_on_the_right_tab() {
        use CardTab::*;
        let on = [Music, Widgets, Notes, Clips];
        assert_eq!(first_tab(FirstTab::Last, Notes, &on, false), Some(Notes));
        assert_eq!(first_tab(FirstTab::Last, Todo, &on, true), Some(Music), "a tab that is off is skipped");
        assert_eq!(first_tab(FirstTab::Music, Notes, &on, true), Some(Music));
        assert_eq!(first_tab(FirstTab::Music, Notes, &on, false), Some(Widgets));
        assert_eq!(first_tab(FirstTab::Music, Notes, &[Notes, Clips], true), Some(Notes));
        assert_eq!(first_tab(FirstTab::Last, Music, &[], true), None);
    }
    #[test]
    fn an_unplugged_screen_hands_its_island_to_the_main_one() {
        let all = [(10, "\\\\.\\DISPLAY1", false), (20, "\\\\.\\DISPLAY2", true)];
        assert_eq!(screens(Screens::Main, "", &all), [20]);
        assert_eq!(screens(Screens::All, "", &all), [10, 20]);
        assert_eq!(screens(Screens::Chosen, "\\\\.\\DISPLAY1", &all), [10]);
        assert_eq!(screens(Screens::Chosen, "\\\\.\\DISPLAY3", &all), [20], "until it is back");
        assert_eq!(screens(Screens::Chosen, "", &all), [20]);
        assert_eq!(screens(Screens::Main, "", &all[..1]), [10], "no main one reported: the first");
        assert!(screens(Screens::Main, "", &[]).is_empty());
    }

    #[test]
    fn older_files_take_the_layout_decision_once() {
        let old = "[general]\ntier = \"balanced\"\n[bar]\norder = [\"disk\", \"memory\", \"cpu\", \"network\", \"status\", \"pill\", \"apps\", \"ai\"]\n";
        let c = Config::parse(old);
        assert!(c.island.alone);
        assert_eq!(c.island.position, Spot::Centre);
        assert_eq!(c.bar.order, crate::taskbar::ORDER);
        assert!(!c.bar.song && !c.bar.timer);
        assert_eq!(c.island.layout, crate::config::IslandCfg::LAYOUT);
        // Once moved, a pill switched back on stays on.
        let mut again = c.clone();
        again.bar.order.insert(0, Island::Cpu);
        let saved = Config::parse(&toml::to_string_pretty(&again).unwrap());
        assert!(saved.bar.order.contains(&Island::Cpu));
        // Lite keeps the island in the bar.
        let lite = Config::parse("[general]\ntier = \"lite\"\n[bar]\norder = [\"cpu\", \"status\", \"pill\", \"apps\"]\n");
        assert!(!lite.island.alone);
        assert!(!lite.bar.order.contains(&Island::Cpu));
        // A new file starts with the decision taken.
        let new = Config::parse("");
        assert!(new.island.alone && !new.bar.order.iter().any(|i| pill_stat(*i)));
        assert_eq!(new.island.stats, [Stat::Cpu, Stat::Memory, Stat::Disk]);
        let _ = Shape::Notch;
    }
}
