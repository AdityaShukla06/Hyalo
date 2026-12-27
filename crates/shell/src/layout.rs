//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island};
use smooth_core::island::{self as isle, Show};
use smooth_core::layout::{grow, row, Item, Placed};
use smooth_core::taskbar;
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

/// The screen as the island on its own sees it.
pub fn isle_screen(st: &State, ctx: Ctx) -> isle::Screen {
    let (left, right) = st.neighbours.get(&ctx.monitor).copied().unwrap_or_default();
    isle::Screen { w: ctx.w, h: ctx.h, bar: st.bar_edge(ctx.monitor).into(), strip: STRIP, left, right }
}
/// Where the island on its own rests on this screen, if it has one there.
pub fn isle(st: &State, sh: &Shared, ctx: Ctx) -> Option<isle::Placed> {
    if !st.alone() || !st.has_isle(ctx.monitor) {
        return None;
    }
    let screen = isle_screen(st, ctx);
    let wh = isle::Where::of(&st.cfg);
    // Upright on a side it is drawn differently, so first find out where it ends up.
    let upright = isle::place(wh, screen, 100.0, bar::PILL_H).edge.upright();
    let (len, thick) = if upright { bar::upright_size(st) } else { bar::size(st, sh, ctx, Island::Pill) };
    Some(isle::place(wh, screen, len, thick))
}

/// The parts of the bar in their order. With the island on its own, the song and the timer can take its place on
/// the taskbar (T13), when their switches are on and they have something to show. Minimal leaves Start and the
/// apps (T12).
pub fn bar_order(st: &State) -> Vec<Island> {
    let b = &st.cfg.bar;
    let want = taskbar::Want { alone: st.alone(), minimal: b.minimal, song: b.song && st.track.is_some(), timer: b.timer && st.timer.is_some() };
    taskbar::parts(&b.order, want)
}
/// Whether the bar has this part, as far as the settings go (it may still have no room for it).
pub fn on_bar(st: &State, i: Island) -> bool {
    bar_order(st).contains(&i)
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
/// On the left or right the parts run downwards; panels always grow away from the edge.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let alone = st.alone();
    let edge = st.bar_edge(ctx.monitor);
    let upright = edge.upright();
    let run = taskbar::run(edge, (ctx.w, ctx.h));
    let order = &bar_order(st);
    let mid = order.iter().position(|i| matches!(i, Island::Pill | Island::Song | Island::Timer)).unwrap_or(0);
    let mut items: Vec<(Island, f32)> = order.iter().filter(|i| !alone || **i != Island::Pill).map(|i| (*i, if *i == Island::Apps { 0.0 } else { bar::length(st, sh, *ctx, *i) })).collect();
    // A part with nothing to show keeps its place in the order but takes none on the bar: tray icons with none
    // chosen, one keyboard language, no widgets.
    items.retain(|i| i.0 == Island::Apps || i.1 > 0.0);
    // The apps take what the others leave; when that is too little, parts give way, widgets first (`taskbar::keeps`).
    // A part that has grown into a panel stays.
    let n = st.tasks_on(ctx.monitor).len();
    let held = grown.map(|g| g.0);
    let (kept, apps) = taskbar::fit(&items, order, mid, n, bar::SLOT, run - MARGIN * 2.0, GAP);
    ctx.apps = apps;
    let items: Vec<Item<Island>> =
        items.iter().filter(|i| kept.contains(&i.0) || Some(i.0) == held).map(|i| Item { kind: i.0, w: if i.0 == Island::Apps { bar::length(st, sh, *ctx, Island::Apps) } else { i.1 } }).collect();
    let mut placed = row(&items, run, GAP);
    // How long a grown panel is along the bar, and how deep it reaches away from the edge.
    let span = |s: (f32, f32)| if upright { (s.1, s.0) } else { s };
    if let Some((i, s)) = grown.filter(|g| !alone || g.0 != Island::Pill) {
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        placed = grow(&placed, i, span(s).0, hold, run, GAP, MARGIN);
    }
    let place = |p: Placed<Island>| {
        // Thick as the pill or a part at rest, centred on one line along the edge.
        let rest = match p.kind {
            _ if upright => bar::size(st, sh, *ctx, p.kind).0,
            Island::Pill => bar::PILL_H,
            _ => bar::H,
        };
        let deep = match grown {
            Some((i, s)) if i == p.kind => span(s).1,
            _ if upright => rest,
            _ if p.kind == Island::Pill => bar::pill_height(st),
            _ => bar::H,
        };
        let from = MARGIN + bar::PILL_H / 2.0 - rest / 2.0;
        (p.kind, taskbar::lay(edge, (ctx.w, ctx.h), p.x, p.w, from, deep))
    };
    let mut out: Vec<(Island, Rect)> = placed.into_iter().map(place).collect();
    if let Some(p) = isle(st, sh, *ctx) {
        let r = match grown {
            Some((Island::Pill, s)) => isle::open(p, isle_screen(st, *ctx), s),
            _ if st.isle(ctx.monitor) == Show::Line => isle::line(p),
            _ => p.rect,
        };
        out.push((Island::Pill, r));
    }
    out
}

/// The glass behind the whole bar in the joined and attached styles, and its corner radius (T2). `parts` are the
/// places of the bar's parts, without the island on its own and without one that has grown into a panel.
pub fn backing(st: &State, ctx: Ctx, parts: &[Rect]) -> Option<(Rect, f32)> {
    use smooth_core::config::BarStyle;
    const PAD: f32 = 3.0;
    let style = st.cfg.bar.style;
    let r = taskbar::backing(style, parts, (ctx.w, ctx.h), st.bar_edge(ctx.monitor), PAD)?;
    let radius = if style == BarStyle::Attached { 0.0 } else { (bar::PILL_H / 2.0 + PAD).min(28.0) * st.cfg.look.corners };
    Some((r, radius))
}

/// Keep the whole row clear, even when a notification makes the pill taller. On the left or right the panel opens
/// beside the bar, level with what it came from.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let gap = if st.cfg.bar.magnify { 16.0 } else { 10.0 };
    let edge = st.bar_edge(ctx.monitor);
    let inset = MARGIN + if edge.upright() { bar::PILL_H } else { bar::pill_height(st) } + gap;
    if edge.upright() {
        let w = size.0.min((ctx.w - inset - MARGIN).max(1.0));
        let h = size.1.min((ctx.h - 2.0 * MARGIN).max(1.0));
        let y = (from.cy() - h / 2.0).clamp(MARGIN, (ctx.h - h - MARGIN).max(MARGIN));
        let x = if edge == Edge::Right { ctx.w - inset - w } else { inset };
        return rect(x, y, w, h);
    }
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge. Next to the island on its own at the top, it
/// opens downwards.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let edge = st.bar_edge(ctx.monitor);
    let near_isle = st.alone() && from.cy() < ctx.h * 0.3 && !(edge.upright() && from.cy() > STRIP && (from.cx() < STRIP || from.cx() > ctx.w - STRIP));
    if edge.upright() && !near_isle {
        // Beside the bar, level with what it came from.
        let y = (from.cy() - s.1 / 2.0).clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN));
        let x = if edge == Edge::Right { from.x.min(ctx.w - MARGIN - bar::PILL_H + 3.0) - gap - s.0 } else { from.right().max(MARGIN + bar::PILL_H - 3.0) + gap };
        return rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), y, s.0, s.1);
    }
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - MARGIN - bar::PILL_H;
    let up = edge == Edge::Bottom && !near_isle;
    let y = if up { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let near = match st.bar_edge(ctx.monitor) {
        Edge::Bottom => (y > ctx.h - STRIP).then(|| rect(x, ctx.h - STRIP, 0.0, 0.0)),
        Edge::Top => (y < STRIP).then(|| rect(x, STRIP, 0.0, 0.0)),
        Edge::Left => (x < STRIP).then(|| rect(STRIP, y, 0.0, 0.0)),
        Edge::Right => (x > ctx.w - STRIP).then(|| rect(ctx.w - STRIP, y, 0.0, 0.0)),
    };
    if let Some(from) = near {
        return above(st, ctx, from, s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    let left = if x + s.0 > ctx.w - MARGIN { x - s.0 } else { x };
    rect(left.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false };
        let mut st = State::new(Default::default(), look);
        // These tests are about the pill in the bar.
        st.cfg.island.alone = false;
        (Ctx { apps: 0, monitor: 0, w, h }, st)
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
        // None chosen: only the arrow to the rest. All: as many as fit, the rest behind the arrow.
        st.cfg.bar.tray_pins.clear();
        let arrow = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(arrow > 0.0 && arrow < 50.0, "{arrow}");
        st.cfg.bar.tray = smooth_core::config::TrayShows::All;
        let (on, rest) = st.tray_split(ctx.w);
        assert_eq!(on.len() + rest.len(), 30);
        assert!(!rest.is_empty() && bar::size(&st, &sh, ctx, Island::Tray).0 <= ctx.w * 0.2 + 40.0);
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    /// Whether `r` keeps `gap` clear of `part` on the side away from the edge.
    fn clear_of(edge: Edge, r: Rect, part: Rect, gap: f32) -> bool {
        match edge {
            Edge::Bottom => r.bottom() + gap <= part.y,
            Edge::Top => r.y >= part.bottom() + gap,
            Edge::Left => r.x >= part.right() + gap,
            Edge::Right => r.right() + gap <= part.x,
        }
    }
    const EDGES: [Edge; 4] = [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right];
    #[test]
    fn popovers_clear_the_bar_on_every_edge() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in EDGES {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h} {edge:?}");
                        for (_, island) in &row {
                            assert!(clear_of(edge, r, *island, 10.0), "{r:?} over {island:?} on {w}x{h} {edge:?}");
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn on_a_side_the_parts_run_downwards_and_start_opens_beside_its_button() {
        let sh = shared();
        for edge in [Edge::Left, Edge::Right] {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            everything(&mut st);
            st.cfg.bar.edge = edge;
            let v = islands(&st, &sh, &mut ctx, None);
            // One column: the same distance from the edge, one under the other.
            for (i, r) in &v {
                let gap = if edge == Edge::Left { r.x } else { ctx.w - r.right() };
                assert!((5.0..=12.0).contains(&gap), "{i:?} {r:?} {edge:?}");
            }
            let apps = v.iter().find(|i| i.0 == Island::Apps).unwrap().1;
            let start = rect(apps.x, apps.y, apps.w, apps.w);
            let r = popover(&st, ctx, start, (640.0, 615.0));
            assert!(clear_of(edge, r, apps, 10.0) && r.y <= start.cy() && r.bottom() >= start.cy(), "{r:?} beside {start:?} {edge:?}");
            // A grown panel reaches away from the edge, and the parts make room along it.
            let grown = islands(&st, &sh, &mut ctx, Some((Island::Quick, (384.0, 500.0))));
            let q = grown.iter().find(|i| i.0 == Island::Quick).unwrap().1;
            assert_eq!((q.w, q.h), (384.0, 500.0));
            assert!(if edge == Edge::Left { q.x < 20.0 } else { q.right() > ctx.w - 20.0 }, "{q:?}");
            // The reserved strip at the side is as thick as the bar's widest part, with the margin.
            assert!(v.iter().all(|(_, r)| if edge == Edge::Left { r.right() <= STRIP + 4.0 } else { r.x >= ctx.w - STRIP - 4.0 }));
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = Island::ALL.to_vec();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, mut st) = screen(1366.0, 768.0);
        for edge in EDGES {
            st.cfg.bar.edge = edge;
            for t in [0.0, 0.5, 1.0] {
                // A button on the bar, at the start, the middle and the end of it.
                let from = match edge {
                    Edge::Bottom => rect(t * 1326.0, 720.0, 40.0, 40.0),
                    Edge::Top => rect(t * 1326.0, 8.0, 40.0, 40.0),
                    Edge::Left => rect(8.0, t * 728.0, 40.0, 40.0),
                    Edge::Right => rect(1318.0, t * 728.0, 40.0, 40.0),
                };
                let r = above(&st, ctx, from, (400.0, 600.0), 10.0);
                assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() <= ctx.h - MARGIN, "{r:?} {edge:?}");
                assert!(clear_of(edge, r, from, 9.0), "the tip or preview goes away from the edge: {r:?} {from:?} {edge:?}");
                let r = at(&st, ctx, from.cx(), from.cy(), (200.0, 300.0));
                assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() <= ctx.h - MARGIN, "{r:?} {edge:?}");
                assert!(clear_of(edge, r, from, 3.0), "a menu on the bar opens away from it: {r:?} {edge:?}");
            }
        }
    }
    #[test]
    fn the_island_on_the_side_of_the_bar_goes_to_the_top() {
        let sh = shared();
        for (edge, spot) in [(Edge::Left, smooth_core::config::Spot::SideLeft), (Edge::Right, smooth_core::config::Spot::SideRight)] {
            let (mut ctx, mut st) = alone(1920.0, 1080.0);
            (st.cfg.bar.edge, st.cfg.island.position) = (edge, spot);
            let p = isle(&st, &sh, ctx).unwrap();
            assert_eq!((p.edge, p.moved), (smooth_core::island::Side4::Top, Some(smooth_core::island::Moved::Taskbar)));
            assert!(islands(&st, &sh, &mut ctx, None).iter().any(|i| i.0 == Island::Pill && i.1.y < 20.0));
        }
    }
    #[test]
    fn a_side_another_screen_touches_keeps_the_bar_at_the_bottom() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.edge = Edge::Left;
        st.neighbours.insert(ctx.monitor, (true, false));
        assert_eq!(st.bar_edge(ctx.monitor), Edge::Bottom);
        assert!(islands(&st, &sh, &mut ctx, None).iter().all(|(_, r)| r.bottom() > 1000.0));
        st.neighbours.insert(ctx.monitor, (false, true));
        assert_eq!(st.bar_edge(ctx.monitor), Edge::Left);
    }

    fn alone(w: f32, h: f32) -> (Ctx, State) {
        let (ctx, mut st) = screen(w, h);
        st.cfg.island.alone = true;
        (ctx, st)
    }
    #[test]
    fn the_island_on_its_own_stays_clear_of_the_bar_everywhere() {
        let sh = shared();
        for (w, h) in [(1366.0, 768.0), (1920.0, 1080.0), (2560.0, 1440.0), (1080.0, 1920.0)] {
            for edge in EDGES {
                for (spot, shape) in smooth_core::config::Spot::ALL.iter().copied().flat_map(|s| smooth_core::config::Shape::ALL.iter().map(move |h| (s, *h))) {
                    for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                        let (mut ctx, mut st) = alone(w, h);
                        st.cfg.bar.edge = edge;
                        st.cfg.island.position = spot;
                        st.cfg.island.shape = shape;
                        let v = islands(&st, &sh, &mut ctx, grown);
                        let pill = v.iter().find(|i| i.0 == Island::Pill).expect("the island is there").1;
                        for (i, r) in &v {
                            assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h} {edge:?} {spot:?}");
                            // A panel grown out of the bar lies above everything, the island too.
                            if *i != Island::Pill && grown.is_none_or(|g| g.0 != *i) {
                                let apart = pill.right() <= r.x || r.right() <= pill.x || pill.bottom() <= r.y || r.bottom() <= pill.y;
                                assert!(apart, "{i:?} {r:?} under the island {pill:?} on {w}x{h} {edge:?} {spot:?} {grown:?}");
                            }
                        }
                        // The bar keeps its row without the pill in the middle of it.
                        assert!(v.iter().any(|i| i.0 == Island::Apps));
                    }
                }
            }
        }
    }
    #[test]
    fn top_centre_is_centred_and_the_line_is_thin() {
        let sh = shared();
        let (mut ctx, mut st) = alone(1920.0, 1080.0);
        let r = islands(&st, &sh, &mut ctx, None).into_iter().find(|i| i.0 == Island::Pill).unwrap().1;
        assert_eq!((r.cx().round(), r.y), (960.0, 6.0));
        st.isles.insert(0, Show::Line);
        let line = islands(&st, &sh, &mut ctx, None).into_iter().find(|i| i.0 == Island::Pill).unwrap().1;
        assert!(line.h <= 6.0 && line.y <= 2.0 && (line.cx() - 960.0).abs() <= 1.0, "{line:?}");
        // A screen without an island leaves it out; the bar there keeps its row.
        st.isle_screens = vec![7];
        assert!(!islands(&st, &sh, &mut ctx, None).iter().any(|i| i.0 == Island::Pill));
    }
    #[test]
    fn stats_rest_beside_the_clock_and_make_way_for_music() {
        let sh = shared();
        let (_, mut st) = alone(1920.0, 1080.0);
        st.track = None;
        use smooth_core::config::Stat;
        assert_eq!(bar::resting_shown(&st, &sh), [Stat::Cpu, Stat::Memory, Stat::Disk]);
        st.track = Some(smooth_platform::media::Track {
            app: String::new(),
            title: "A title long enough to take most of the room".into(),
            artist: "Somebody".into(),
            album: String::new(),
            video: false,
            genres: vec![],
            rate: 1.0,
            cover: None,
            playing: true,
            position: 0.0,
            duration: 200.0,
            at: std::time::Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: true,
            sources: 1,
        });
        // With nothing but the cover and the bars, the stats still fit; with the title shown (I19) they make way.
        assert_eq!(bar::resting_shown(&st, &sh).len(), 3);
        st.cfg.music.song_title = true;
        let beside = bar::resting_shown(&st, &sh);
        assert!(beside.len() < 3, "{beside:?}");
        // While it says something else, no stats show, so none are measured.
        st.tell(smooth_core::notices::Notice::with(smooth_core::notices::Kind::Volume, "", "", Some(0.5), crate::state::Said::Plain));
        assert!(bar::resting_shown(&st, &sh).is_empty());
        let width = bar::size(&st, &sh, screen(1920.0, 1080.0).0, Island::Pill).0;
        assert!(width <= bar::REST_MAX + 40.0);
    }
    #[test]
    fn the_bar_shows_the_song_and_timer_only_when_asked() {
        let sh = shared();
        let (mut ctx, mut st) = alone(1920.0, 1080.0);
        st.track = Some(smooth_platform::media::Track {
            app: String::new(),
            title: "Song".into(),
            artist: String::new(),
            album: String::new(),
            video: false,
            genres: vec![],
            rate: 1.0,
            cover: None,
            playing: true,
            position: 0.0,
            duration: 200.0,
            at: std::time::Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: true,
            sources: 1,
        });
        st.timer = Some(crate::state::Timer { total: 300, ends: std::time::Instant::now() + std::time::Duration::from_secs(300), paused: None, focus: false });
        let on_bar = |st: &State, ctx: &mut Ctx| islands(st, &sh, ctx, None).iter().filter(|i| matches!(i.0, Island::Song | Island::Timer)).count();
        // Off by default while the island is on its own: the island shows them.
        assert_eq!(on_bar(&st, &mut ctx), 0);
        (st.cfg.bar.song, st.cfg.bar.timer) = (true, true);
        assert_eq!(on_bar(&st, &mut ctx), 2);
        // With nothing to show, they are not there.
        st.track = None;
        assert_eq!(on_bar(&st, &mut ctx), 1);
        // With the island in the bar, the pill shows them and the switches do nothing.
        st.cfg.island.alone = false;
        assert_eq!(on_bar(&st, &mut ctx), 0);
    }

    /// A bar with every part and three widgets, all of them with something to show.
    fn everything(st: &mut State) {
        use smooth_core::config::BarWidget as W;
        st.cfg.bar.order = smooth_core::taskbar::ORDER.to_vec();
        st.cfg.bar.widgets = vec![W::Bin, W::Mic, W::Views];
        st.barw.bin = Some((3 << 30, 12));
        st.barw.youtube = Some((None, 12_345));
        st.mic = smooth_platform::mic::Mic { present: true, muted: false, name: "Mic".into() };
        st.langs = vec![
            smooth_platform::lang::Layout { hkl: 1, short: "EN".into(), name: "English".into(), on: true },
            smooth_platform::lang::Layout { hkl: 2, short: "HI".into(), name: "Hindi".into(), on: false },
        ];
        st.tasks = (0..14).map(|i| smooth_core::tasks::Task { id: format!("app{i}"), windows: vec![], pinned: true }).collect();
    }
    #[test]
    fn every_style_width_and_text_size_keeps_the_bar_whole() {
        use smooth_core::config::{BarStyle, Edge};
        let sh = shared();
        // Five widths of screen, three sizes of text: larger text is fewer units on the same screen.
        for px in [1024.0, 1280.0, 1366.0, 1920.0, 2560.0] {
            for text in [1.0, 1.25, 1.5] {
                for style in BarStyle::ALL.iter().copied() {
                    for (minimal, alone, edge) in [
                        (false, true, Edge::Bottom),
                        (true, true, Edge::Bottom),
                        (false, false, Edge::Bottom),
                        (false, true, Edge::Top),
                        (false, true, Edge::Left),
                        (false, false, Edge::Left),
                        (true, true, Edge::Right),
                        (false, true, Edge::Right),
                    ] {
                        let (w, h) = (px / text, px * 9.0 / 16.0 / text);
                        let (mut ctx, mut st) = screen(w, h);
                        everything(&mut st);
                        (st.cfg.bar.style, st.cfg.bar.minimal, st.cfg.island.alone, st.cfg.bar.edge) = (style, minimal, alone, edge);
                        let v = islands(&st, &sh, &mut ctx, None);
                        let bar: Vec<_> = v.iter().filter(|(i, _)| !(alone && *i == Island::Pill)).collect();
                        let at = format!("{px}px at {text}x, {style:?}, minimal {minimal}, alone {alone}, {edge:?}");
                        assert!(bar.iter().any(|(i, _)| *i == Island::Apps), "{at}");
                        assert!(ctx.apps >= 4, "at least four apps on {at}: {}", ctx.apps);
                        let side = edge.upright();
                        for (k, (i, r)) in bar.iter().enumerate() {
                            let (from, to, run) = if side { (r.y, r.bottom(), h) } else { (r.x, r.right(), w) };
                            assert!(from >= MARGIN - 0.5 && to <= run - MARGIN + 0.5 && r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {at}");
                            for (j, q) in bar.iter().skip(k + 1) {
                                let apart = if side { r.bottom() <= q.y + 0.5 || q.bottom() <= r.y + 0.5 } else { r.right() <= q.x + 0.5 || q.right() <= r.x + 0.5 };
                                assert!(apart, "{i:?} and {j:?} overlap on {at}");
                            }
                        }
                        let has = |i: Island| bar.iter().any(|b| b.0 == i);
                        if minimal {
                            assert!(bar.iter().all(|(i, _)| matches!(i, Island::Apps | Island::Pill)), "{at}");
                        } else {
                            // Whatever had to go, the widgets went first and the clock last.
                            if has(Island::Status) || has(Island::Quick) || has(Island::Tray) {
                                assert!(!has(Island::Widgets) || has(Island::Status), "{at}");
                            }
                            if !has(Island::Status) {
                                assert!(!has(Island::Quick) && !has(Island::Widgets), "{at}");
                            }
                        }
                        // One bar or attached: its glass lies behind every part and stays on the screen.
                        let parts: Vec<Rect> = bar.iter().map(|b| b.1).collect();
                        match backing(&st, ctx, &parts) {
                            Some((g, _)) => {
                                assert!(style != BarStyle::Islands, "{at}");
                                assert!(parts.iter().all(|p| p.x >= g.x && p.right() <= g.right() && p.y >= g.y && p.bottom() <= g.bottom()), "{at}");
                                assert!(g.x >= 0.0 && g.right() <= w && g.y >= 0.0 && g.bottom() <= h, "{g:?} on {at}");
                            }
                            None => assert_eq!(style, BarStyle::Islands, "{at}"),
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn widgets_go_first_on_a_narrow_bar_and_minimal_changes_no_setting() {
        let sh = shared();
        let (mut ctx, mut st) = alone(1920.0, 1080.0);
        everything(&mut st);
        let wide = islands(&st, &sh, &mut ctx, None);
        assert!(wide.iter().any(|i| i.0 == Island::Widgets), "with room the widgets are there");
        let mut narrow = ctx;
        narrow.w = 640.0;
        let v = islands(&st, &sh, &mut narrow, None);
        assert!(!v.iter().any(|i| i.0 == Island::Widgets), "{:?}", v.iter().map(|i| i.0).collect::<Vec<_>>());
        assert!(v.iter().any(|i| i.0 == Island::Status), "the clock stays longer");
        let before = st.cfg.clone();
        st.cfg.bar.minimal = true;
        assert!(islands(&st, &sh, &mut ctx, None).iter().all(|i| matches!(i.0, Island::Apps | Island::Pill)));
        st.cfg.bar.minimal = false;
        assert_eq!(st.cfg, before);
        assert_eq!(islands(&st, &sh, &mut ctx, None), wide, "everything is back where it was");
    }
}
