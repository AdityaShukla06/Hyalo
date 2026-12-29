//! One screen: its two windows, the islands and whatever is open above them.
use crate::clips::Flight;
use crate::layout;
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::{Ctx, Spot};
use crate::views;
use crate::win;
use smooth_compose::parts::{Frame, Lens};
use smooth_compose::play::{Away, Carrier, Held, Touch};
use smooth_compose::{Backdrop, Bitmap, Gfx, GlassStyle, Layer, Thumb, Thumbs, Tilt, Towards};
use smooth_core::config::{Edge, Island};
use smooth_core::island::{Show, Side4};
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::taskbar::Strip;
use smooth_platform::util::Monitor;
use smooth_platform::wins::Landing;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

/// Something open on a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub what: What,
    pub monitor: isize,
    /// What it belongs to: an island, a button, the point of a click.
    pub from: Rect,
}

/// A window taken from the bar by its picture, on its way to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cargo {
    pub win: isize,
    /// The pointer, on the desktop, and where on the picture it holds it, in units of the interface.
    pub at: (i32, i32),
    pub grip: (f32, f32),
    /// The part of the desktop where letting go puts it back.
    pub home: Rect,
    /// Where it goes when it is let go now, if anywhere.
    pub to: Option<Landing>,
}

/// The point of a surface that stays where it is while it grows: the middle of its side towards the edge.
pub fn edge_anchor(e: Edge) -> (f32, f32) {
    match e {
        Edge::Bottom => (0.5, 1.0),
        Edge::Top => (0.5, 0.0),
        Edge::Left => (0.0, 0.5),
        Edge::Right => (1.0, 0.5),
    }
}

/// Which island a panel grows out of, if it does.
pub fn grows_from(st: &State, w: &What) -> Option<Island> {
    if st.cfg.bar.floating_panels {
        None
    } else {
        panel_owner(st, w)
    }
}

/// The island that normally expands, even when the panel is set to float. With the island on its own, Start and
/// search open at the taskbar, and the details of a stat grow out of the island unless its pill is on the bar.
pub fn panel_owner(st: &State, w: &What) -> Option<Island> {
    let alone = st.alone();
    match w {
        What::Start if alone => None,
        What::Home | What::Start | What::Code | What::Clips | What::Shot | What::Update | What::Phone => Some(Island::Pill),
        What::Quick(_) if crate::layout::on_bar(st, Island::Quick) => Some(Island::Quick),
        What::Widget(i) if alone && smooth_core::island::pill_stat(*i) && !st.cfg.bar.order.contains(i) => Some(Island::Pill),
        _ => None,
    }
}
pub fn in_the_middle(w: &What) -> bool {
    matches!(w, What::Settings(_) | What::Welcome(_) | What::Switcher)
}

/// How much of the bar a screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Here,
    /// Only the pill, because it has something to say.
    Pill,
    /// Nothing of it, but there is a panel in the middle of the screen.
    Panel,
    /// Nothing at all, and the window is gone too.
    Gone,
}

/// What decides about that.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// The bar is not wanted right now.
    pub away: bool,
    /// The pointer called it back.
    pub revealed: bool,
    /// Something belonging to the bar is open.
    pub used: bool,
    pub middle: bool,
    pub news: bool,
}
impl Side {
    pub fn of(s: Scene) -> Side {
        match s {
            _ if !s.away || s.revealed || s.used => Side::Here,
            _ if s.news => Side::Pill,
            _ if s.middle => Side::Panel,
            _ => Side::Gone,
        }
    }
    pub fn shows(self, i: Island) -> bool {
        match self {
            Side::Here => true,
            Side::Pill => i == Island::Pill,
            Side::Panel | Side::Gone => false,
        }
    }
}

#[derive(Default, Clone)]
pub struct Shown {
    pub panel: Option<Panel>,
    pub menu: Option<Panel>,
    pub tip: Option<Panel>,
    /// The colour preview outlives hover and the bar itself.
    pub picker: Option<Panel>,
    /// An island under the pointer while it is being dragged, and the pointer's place.
    pub held: Option<(Island, f32)>,
    pub cargo: Option<Cargo>,
}

/// The layers of a screen, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Menu,
    Sheet,
    Pop,
    Bar(Island),
}

/// How much larger than Windows' own scale things are drawn on this screen.
pub fn growth(st: &State, m: &Monitor) -> f32 {
    smooth_core::config::growth(st.cfg.general.scale, crate::views::settings::text_scale(st), m.h as f32 / m.scale)
}

pub struct Overlay {
    pub m: Monitor,
    pub scale: f32,
    pub ctx: Ctx,
    pub show: isize,
    pub input: isize,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    /// The islands, and what opens above them.
    bars: ContainerVisual,
    panels: ContainerVisual,
    touch: Touch,
    /// The glass of the island, the bar and the panels.
    styles: [GlassStyle; 3],
    wall: Option<Layer>,
    /// Painted metal, kept while a metal surface is shown.
    metal: Vec<Layer>,
    /// The bar is nearly solid: a maximised window touches it.
    pub solid: bool,
    lens: Lens,
    thumbs: Thumbs,
    thumbs_at: Option<Instant>,
    strip: Option<Strip>,
    strip_tries: u8,
    pub bar: Vec<(Island, Surface)>,
    /// What takes each of them over the edge and back.
    carriers: Vec<(Island, Carrier)>,
    /// The glass behind the whole bar in the joined and attached styles (T2); the parts on it are bare.
    backing: Option<(smooth_compose::glass::Glass, Carrier)>,
    pop: Option<Surface>,
    sheet: Option<Surface>,
    menu: Option<Surface>,
    tip: Option<Surface>,
    /// The picture under the pointer, and the outline and the shade of the place the window goes to.
    cargo: Option<Surface>,
    target: Option<[Frame; 2]>,
    leaving: Vec<(Surface, Option<Carrier>)>,
    /// Drag previews fading out after a drop, and when to remove them.
    fading_drags: Vec<(ContainerVisual, Instant)>,
    /// Only one screenshot can own the pill. Fading clipboard drags are independent.
    shot_flight: Option<ContainerVisual>,
    /// What is being dragged out of the stash.
    held: Option<Held>,
    region: Vec<(i32, i32, i32, i32, i32)>,
    pub side: Side,
    /// The pill is out without the others, so it takes the middle of the screen.
    alone: bool,
    /// The island is on its own on this screen: it comes and goes by `isle`, not with the bar.
    own: bool,
    /// Whether the bar is on this screen. A screen can have only the island on its own (I4).
    pub bar_here: bool,
    pub isle: Show,
    /// The edge the island on its own belongs to.
    isle_edge: Side4,
    /// What was out of sight goes to its new place unseen.
    unseen: bool,
    /// Something is full screen here, and the edge belongs to it.
    kept_off: bool,
    hide_at: Option<Instant>,
    /// When the bar last came back on this screen: a drop waits until it rests there (T10).
    back_at: Option<Instant>,
}

impl Overlay {
    pub fn new(gfx: &Rc<Gfx>, st: &State, m: &Monitor) -> Result<Overlay> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h)?;
        Self::inside(gfx, st, m, show, input).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, show: isize, input: isize) -> Result<Overlay> {
        let scale = m.scale * growth(st, m);
        let c = &gfx.compositor;
        // Not the topmost layer: live pictures of windows go above it.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (bars, panels) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let glow = st.pal.accent;
        let touch = Touch::new(gfx, (620.0 * scale, 150.0 * scale), glow.alpha(0.55))?;
        root.Children()?.InsertAtTop(&touch.visual)?;
        root.Children()?.InsertAtTop(&bars)?;
        root.Children()?.InsertAtTop(&panels)?;
        let o = Overlay {
            ctx: Ctx { apps: 0, monitor: m.id, w: m.w as f32 / scale, h: m.h as f32 / scale },
            m: m.clone(),
            scale,
            show,
            input,
            gfx: gfx.clone(),
            _target: target,
            bars,
            panels,
            touch,
            styles: [
                GlassStyle::new(gfx, Backdrop::Solid, scale, Self::shadow(st))?,
                GlassStyle::new(gfx, Backdrop::Solid, scale, Self::shadow(st))?,
                GlassStyle::new(gfx, Backdrop::Solid, scale, Self::shadow(st))?,
            ],
            wall: None,
            metal: vec![],
            solid: false,
            lens: Lens::new(gfx)?,
            thumbs: Thumbs::new(show),
            thumbs_at: None,
            strip: None,
            strip_tries: 0,
            bar: vec![],
            carriers: vec![],
            backing: None,
            pop: None,
            sheet: None,
            menu: None,
            tip: None,
            cargo: None,
            target: None,
            leaving: vec![],
            fading_drags: vec![],
            shot_flight: None,
            held: None,
            region: vec![],
            side: Side::Here,
            alone: false,
            own: false,
            bar_here: true,
            isle: Show::Full,
            isle_edge: Side4::Top,
            unseen: false,
            kept_off: false,
            hide_at: None,
            back_at: None,
        };
        win::visible(show, true);
        win::visible(input, true);
        Ok(o)
    }
    fn shadow(st: &State) -> f32 {
        if st.pal.dark {
            1.0
        } else {
            0.55
        }
    }
    /// Pixels of the window as units of the interface.
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }
    /// Is this island on show? The island on its own decides for itself.
    pub fn shows(&self, i: Island) -> bool {
        if i == Island::Pill && self.own {
            self.isle.visible()
        } else {
            self.side.shows(i)
        }
    }
    /// The island on its own, and where it rests, if it is on this screen.
    pub fn own_isle(&self) -> Option<(Rect, Side4)> {
        self.own.then(|| self.island(Island::Pill).map(|r| (r, self.isle_edge))).flatten()
    }
    /// Where a surface comes out from: the island on its own from its edge, the rest from the bar's.
    fn anchor(&self, st: &State, i: Island) -> (f32, f32) {
        if i == Island::Pill && self.own {
            return match self.isle_edge {
                Side4::Top => (0.5, 0.0),
                Side4::Bottom => (0.5, 1.0),
                Side4::Left => (0.0, 0.5),
                Side4::Right => (1.0, 0.5),
            };
        }
        edge_anchor(self.edge(st))
    }
    /// The edge of the bar on this screen.
    pub fn edge(&self, st: &State) -> Edge {
        st.bar_edge(self.m.id)
    }

    /// Make the glass of each part as its surface says. `bases`: what each part's backdrop is now (from
    /// `surface::base`); `wall`: the blurred wallpaper, for picture glass.
    pub fn restyle(&mut self, st: &State, motion: Motion, bases: [smooth_core::surface::Backdrop; 3], wall: Option<&Rc<Bitmap>>) -> Result<()> {
        use smooth_core::surface::{Backdrop as B, Part};
        self.wall = None;
        self.metal.clear();
        let mut picture: Option<CompositionBrush> = None;
        let parts = [Part::Island, Part::Bar, Part::Panels];
        for (n, part) in parts.into_iter().enumerate() {
            let pal = st.pals[n];
            let backdrop = match bases[n] {
                B::Plain => Backdrop::Solid,
                B::Clear => Backdrop::Clear,
                B::Live | B::Liquid => Backdrop::Live,
                B::Picture => match (wall, &picture) {
                    (_, Some(b)) => Backdrop::Wallpaper(b.clone()),
                    (Some(b), None) => {
                        let l = self.gfx.layer()?;
                        l.paint(b.w as f32, b.h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
                        l.stretch()?;
                        let brush: CompositionBrush = l.brush().cast()?;
                        self.wall = Some(l);
                        picture = Some(brush.clone());
                        Backdrop::Wallpaper(brush)
                    }
                    // The picture is still being made: frosted glass until then.
                    (None, None) => Backdrop::Live,
                },
                B::Metal => {
                    let l = self.gfx.layer()?;
                    metal(&l, &pal)?;
                    let brush: CompositionBrush = l.brush().cast()?;
                    self.metal.push(l);
                    Backdrop::Painted(brush)
                }
            };
            let _ = part;
            let mut g = GlassStyle::new(&self.gfx, backdrop, self.scale, Self::shadow(st))?;
            g.saturation = st.cfg.look.saturation;
            // Windows' blur stays; more adds a blur of its own on top.
            g.more_blur = (st.cfg.look.blur - 1.0).max(0.0) * 12.0 * self.scale;
            self.styles[n] = g;
        }
        let cx = Cx { gfx: &self.gfx, st, pal: st.pal, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let styles = &self.styles;
        let mut done = Ok(());
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo].into_iter().flatten()) {
            // As in `refresh`, one that fails does not keep the others from it.
            done = done.and(s.redo(&cx, &styles[crate::state::part(&s.what) as usize]));
        }
        if let Some((g, _)) = &self.backing {
            done = done.and(g.style(&styles[Part::Bar as usize], &st.pals[1]));
        }
        self.target = None;
        done
    }
    /// Turn the bar nearly solid, or back. Returns when to call `solid_tick`.
    pub fn solidify(&mut self, on: bool, time: Duration) -> Option<Instant> {
        self.solid = on;
        let mut when = None;
        let glasses = self.bar.iter().filter(|b| crate::state::part(&b.1.what) != smooth_core::surface::Part::Panels).map(|b| &b.1.glass);
        for g in glasses.chain(self.backing.as_ref().map(|b| &b.0)) {
            if let Ok(Some(t)) = g.solid(on, time) {
                when = Some(t);
            }
        }
        when
    }
    pub fn solid_tick(&self) {
        for g in self.bar.iter().map(|b| &b.1.glass).chain(self.backing.as_ref().map(|b| &b.0)) {
            let _ = g.solid_tick();
        }
    }
    fn style(&self, w: &What) -> &GlassStyle {
        &self.styles[crate::state::part(w) as usize]
    }

    /// Keep maximised windows off the bar.
    pub fn reserve(&mut self, st: &State, on: bool) {
        if !on || !self.bar_here {
            self.forget_strip();
            return;
        }
        let height = (layout::STRIP * self.scale).round() as i32;
        let edge = self.edge(st);
        self.strip.get_or_insert_with(|| Strip::new(self.show, win::STRIP)).set(&self.m, edge, height);
    }
    /// The part of the monitor the bar needs, down to the edge: `left, top, right, bottom`.
    pub fn area(&self, st: &State) -> (i32, i32, i32, i32) {
        let (m, h) = (&self.m, ((layout::STRIP + 4.0 - layout::MARGIN) * self.scale).round() as i32);
        match self.edge(st) {
            Edge::Bottom => (m.x, m.y + m.h - h, m.x + m.w, m.y + m.h),
            Edge::Top => (m.x, m.y, m.x + m.w, m.y + h),
            Edge::Left => (m.x, m.y, m.x + h, m.y + m.h),
            Edge::Right => (m.x + m.w - h, m.y, m.x + m.w, m.y + m.h),
        }
    }
    /// Reserve the strip again if Explorer dropped it, as a new one: the old one may still be on its list without counting. Is
    /// there anything to look at again?
    pub fn check_strip(&mut self, st: &State) -> bool {
        if self.strip.is_none() {
            return false;
        }
        // With several screens Explorer takes seconds for all of them. A strip it has not come to yet is not lost.
        if !smooth_platform::taskbar::calm(Duration::from_secs(1)) {
            return true;
        }
        let depth = (layout::STRIP * self.scale).round() as i32;
        let Some(work) = smooth_platform::taskbar::work_area(self.m.id) else { return false };
        let lost = smooth_core::taskbar::strip_lost(work, [self.m.x, self.m.y, self.m.x + self.m.w, self.m.y + self.m.h], self.edge(st), depth);
        let again = smooth_core::taskbar::ask_again(&mut self.strip_tries, lost);
        if again {
            self.strip = None;
            self.reserve(st, true);
        }
        again
    }
    pub fn forget_strip(&mut self) {
        self.strip = None;
        self.strip_tries = 0;
    }

    /// Bring everything on this screen in line with the state.
    pub fn refresh(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let sh = self.gfx.shared.clone();
        let mine = |p: &Option<Panel>| p.clone().filter(|p| p.monitor == self.m.id);
        let (panel, menu, tip) = (mine(&shown.panel), mine(&shown.menu), mine(&shown.picker).or_else(|| mine(&shown.tip)));
        let grown = panel.as_ref().and_then(|p| Some((grows_from(st, &p.what)?, views::size(st, &sh, self.ctx, &p.what))));
        let mut places = layout::islands(st, &sh, &mut self.ctx, grown);
        let placed = layout::isle(st, &sh, self.ctx);
        self.own = placed.is_some();
        if let Some(p) = placed {
            self.isle_edge = p.edge;
        }
        // Adding a pin changes the width of the whole bar. Keep the switches under the pointer.
        if matches!(panel.as_ref().map(|p| &p.what), Some(What::Quick(Quick::Tray))) {
            let old = self.surface(Slot::Bar(Island::Quick)).filter(|s| s.what == What::Quick(Quick::Tray));
            if let (Some(old), Some((_, new))) = (old, places.iter().find(|p| p.0 == Island::Quick)) {
                let (dx, dy) = if self.edge(st).upright() { (0.0, old.rect.y - new.y) } else { (old.rect.x - new.x, 0.0) };
                places.retain_mut(|(i, r)| {
                    (r.x, r.y) = (r.x + dx, r.y + dy);
                    *i == Island::Quick || (r.x >= layout::MARGIN && r.right() <= self.ctx.w - layout::MARGIN && r.y >= 0.0 && r.bottom() <= self.ctx.h)
                });
            }
        }
        // A screen with only the island shows nothing of the bar.
        if !self.bar_here {
            places.retain(|p| p.0 == Island::Pill && self.own);
        }
        let bar_edge = self.edge(st);
        let upright = bar_edge.upright();
        if self.alone && !self.own {
            if let Some(p) = places.iter_mut().find(|p| p.0 == Island::Pill) {
                if upright {
                    p.1.y = ((self.ctx.h - p.1.h) / 2.0).round();
                } else {
                    p.1.x = ((self.ctx.w - p.1.w) / 2.0).round();
                }
            }
        }
        if let Some((i, x)) = shown.held {
            if let Some(p) = places.iter_mut().find(|p| p.0 == i) {
                if upright {
                    p.1.y = x - p.1.h / 2.0;
                } else {
                    p.1.x = x - p.1.w / 2.0;
                }
            }
        }
        let edge = edge_anchor(bar_edge);
        let cx = Cx { gfx: &self.gfx, st, pal: st.pal, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let first = self.bar.is_empty();
        let unseen = std::mem::take(&mut self.unseen);

        // One that fails does not take the others with it: each is kept, and the first thing that went wrong is told.
        let mut done: Result<()> = Ok(());
        let mut note = |r: Result<()>| {
            if done.is_ok() {
                done = r;
            }
        };
        let mut old = std::mem::take(&mut self.bar);
        for (i, r) in &places {
            let what = panel.as_ref().map(|p| &p.what).filter(|_| grown.is_some_and(|(owner, _)| owner == *i)).cloned().unwrap_or(What::Island(*i));
            match old.iter().position(|b| b.0 == *i) {
                Some(k) => {
                    let (_, mut s) = old.remove(k);
                    let held = shown.held.is_some_and(|h| h.0 == *i);
                    let opens = matches!(s.what, What::Island(_)) && !matches!(what, What::Island(_));
                    // Growing swings a little, going back does not.
                    let spring = match panel {
                        _ if held || unseen => None,
                        None if r.w <= s.rect.w && r.h <= s.rect.h => motion.retreat(),
                        _ => motion.panel(),
                    };
                    let was = crate::state::part(&s.what);
                    let mut update = || -> Result<()> {
                        // It is raised in any case: when painting is tried again, it counts as open already.
                        let painted = s.update(&cx, &what, *r, dirty, spring);
                        // An island that grows into a panel takes the panel's glass, and gives it back.
                        let now = crate::state::part(&what);
                        if now != was {
                            s.glass.style(&self.styles[now as usize], &st.pal_for(&what))?;
                            let solid = self.solid && now != smooth_core::surface::Part::Panels;
                            s.glass.solid(solid, Duration::ZERO)?;
                            s.glass.solid_tick()?;
                        }
                        if opens || held {
                            s.glass.lift_by(0.0, 0.0, motion.feedback())?;
                            // Panels lie above the other islands.
                            if let Some((_, c)) = self.carriers.iter().find(|c| c.0 == *i) {
                                self.bars.Children()?.Remove(&c.visual)?;
                                self.bars.Children()?.InsertAtTop(&c.visual)?;
                            }
                        }
                        if *i == Island::Apps {
                            s.page.turn(&cx, panel.as_ref().is_some_and(|p| p.what == What::Start))?;
                        }
                        painted
                    };
                    note(update());
                    self.bar.push((*i, s));
                }
                None => {
                    let make = || -> Result<(Surface, Carrier)> {
                        let s = Surface::new(&cx, self.style(&what), size, &what, *r, self.anchor(st, *i))?;
                        if self.solid {
                            s.glass.solid(true, Duration::ZERO)?;
                            s.glass.solid_tick()?;
                        }
                        let c = Carrier::new(&self.gfx, &s.glass)?;
                        self.bars.Children()?.InsertAtTop(&c.visual)?;
                        Ok((s, c))
                    };
                    match make() {
                        Ok((s, c)) => {
                            note(if first || !self.shows(*i) { c.stow().and_then(|_| s.glass.show()) } else { s.glass.pop_in(px(*r, self.scale).center_point(), motion.popover()) });
                            self.carriers.push((*i, c));
                            self.bar.push((*i, s));
                        }
                        Err(e) => note(Err(e)),
                    }
                }
            }
        }
        // The island on its own as a notch is attached to its edge, the thin line too.
        let notch = (self.own && st.cfg.island.shape == smooth_core::config::Shape::Notch).then_some(match self.isle_edge {
            Side4::Top => (0.0, -1.0),
            Side4::Bottom => (0.0, 1.0),
            Side4::Left => (-1.0, 0.0),
            Side4::Right => (1.0, 0.0),
        });
        // On one bar or an attached one, the parts at rest are only their content on the glass behind them all.
        let joined = st.cfg.bar.style != smooth_core::config::BarStyle::Islands && self.bar_here;
        for (i, s) in &self.bar {
            note(s.glass.notch(notch.filter(|_| *i == Island::Pill)));
            let bare = joined && matches!(s.what, What::Island(_)) && !(*i == Island::Pill && self.own);
            if s.glass.is_bare() != bare {
                note(s.glass.bare(bare));
            }
        }
        note(self.back(st, motion, &places, grown.map(|g| g.0)));
        for (i, s) in old {
            note(s.glass.pop_out(motion.popover()));
            let c = self.carriers.iter().position(|c| c.0 == i).map(|k| self.carriers.remove(k).1);
            self.leaving.push((s, c));
        }

        if first {
            self.carry(st, motion, None, |i| self.shows(i).then_some(true));
        }
        let cx = Cx { gfx: &self.gfx, st, pal: st.pal, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };

        // What floats: at most one popover, one sheet, one menu, one tooltip.
        let floating = |p: &Option<Panel>, sheet: bool| p.clone().filter(|p| grown.is_none() && in_the_middle(&p.what) == sheet);
        let apps = places.iter().find(|i| i.0 == Island::Apps && st.cfg.bar.magnify).map(|i| i.1);
        let rect_of = |p: &Panel| {
            let s = views::size(st, &sh, cx.ctx, &p.what);
            match &p.what {
                w if in_the_middle(w) => layout::middle(cx.ctx, s),
                What::Menu(_) => layout::at(st, cx.ctx, p.from.x, p.from.y, s),
                // Magnified apps reach above the bar.
                What::Tip(_) => layout::above(st, cx.ctx, p.from, s, if apps.is_some_and(|a| a.contains(p.from.cx(), p.from.cy())) { 19.0 } else { 9.0 }),
                w if st.cfg.bar.floating_panels && panel_owner(st, w).is_some() => layout::popover(st, cx.ctx, p.from, s),
                // With the island on its own, Start always rests on the bar, over its button, wherever it was asked for.
                What::Start if st.alone() && p.from.cy() < cx.ctx.h * 0.5 && !(upright && p.from.cx() < layout::STRIP || upright && p.from.cx() > cx.ctx.w - layout::STRIP) => {
                    let first = |a: Rect| if upright { rect(a.x, a.y, a.w, a.w) } else { rect(a.x, a.y, a.h, a.h) };
                    let from = places.iter().find(|i| i.0 == Island::Apps).map_or(rect(cx.ctx.w / 2.0, cx.ctx.h - layout::STRIP, 0.0, 0.0), |a| first(a.1));
                    layout::above(st, cx.ctx, from, s, 10.0)
                }
                _ => layout::above(st, cx.ctx, p.from, s, 10.0),
            }
        };
        // Start, menus and what else opens from a part of the bar rise out of it like a drop (T10).
        let k = self.scale;
        let bar_parts: Vec<(Island, Rect)> = places.iter().filter(|(i, _)| !(*i == Island::Pill && self.own) && self.side.shows(*i)).copied().collect();
        // A bar still on its way back is not there to rise out of.
        let resting = self.side == Side::Here && self.back_at.is_none_or(|t| t.elapsed() > motion.popover() * 3);
        let drop_from = |p: &Panel, r: Rect| -> Option<(smooth_compose::glass::Join, f32)> {
            use smooth_compose::glass::{Join, Side as S};
            if !st.cfg.bar.drop || motion.reduced || !resting || in_the_middle(&p.what) || matches!(p.what, What::Tip(_)) {
                return None;
            }
            // With the island on its own, Start rises from its button on the bar wherever it was asked for.
            let from = match (&p.what, bar_parts.iter().find(|b| b.0 == Island::Apps)) {
                (What::Start, Some((_, a))) if st.alone() => {
                    if upright {
                        rect(a.x, a.y, a.w, a.w)
                    } else {
                        rect(a.x, a.y, a.h, a.h)
                    }
                }
                _ => p.from,
            };
            let (_, part) = bar_parts.iter().find(|b| b.1.inset(-1.0, -1.0).contains(from.cx(), from.cy()))?;
            let (side, line, along, wide) = match bar_edge {
                Edge::Bottom => (S::Bottom, part.y, from.cx(), from.w),
                Edge::Top => (S::Top, part.bottom(), from.cx(), from.w),
                Edge::Left => (S::Left, part.right(), from.cy(), from.h),
                Edge::Right => (S::Right, part.x, from.cy(), from.h),
            };
            // Only what opens away from the bar is joined to it.
            let away = match bar_edge {
                Edge::Bottom => r.bottom() <= line + 1.0,
                Edge::Top => r.y >= line - 1.0,
                Edge::Left => r.x >= line - 1.0,
                Edge::Right => r.right() <= line + 1.0,
            };
            if !away {
                return None;
            }
            let width = (wide * 0.8).clamp(18.0, 34.0);
            Some((Join { side, along: along * k, line: line * k, width: width * k }, width * 1.15 * k))
        };
        let slots = [(&mut self.pop, floating(&panel, false), edge), (&mut self.sheet, floating(&panel, true), (0.5, 0.5)), (&mut self.menu, menu, (0.0, 0.0)), (&mut self.tip, tip, edge)];
        for (slot, want, anchor) in slots {
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = rect_of(&p);
                    let jump = matches!(p.what, What::Menu(_)) && s.what != p.what;
                    note(s.update(&cx, &p.what, r, dirty, if jump { None } else { motion.follow().filter(|_| s.what == p.what).or(motion.panel()) }));
                }
                (None, Some(p)) => {
                    let r = rect_of(&p);
                    let drop = drop_from(&p, r);
                    // A drop on its way back turns round where it is.
                    if let Some(at) = drop.and(self.leaving.iter().position(|(s, c)| c.is_none() && s.what == p.what && s.glass.draining())) {
                        let (mut s, _) = self.leaving.remove(at);
                        let (j, blob) = drop.unwrap();
                        note(s.update(&cx, &p.what, r, dirty, motion.drop()));
                        note(s.glass.drop_in(j, blob, false, motion.drop(), motion.neck(), motion.popover() * 2));
                        s.drop = drop;
                        *slot = Some(s);
                        continue;
                    }
                    let make = || -> Result<Surface> {
                        let s = Surface::new(&cx, &self.styles[crate::state::part(&p.what) as usize], size, &p.what, r, anchor)?;
                        self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                        Ok(s)
                    };
                    let mut s = match make() {
                        Ok(s) => s,
                        Err(e) => {
                            note(Err(e));
                            continue;
                        }
                    };
                    let at = match &p.what {
                        What::Menu(_) => (p.from.x, p.from.y),
                        _ if anchor == (0.5, 0.5) => (r.cx(), r.cy()),
                        _ => match bar_edge {
                            Edge::Bottom => (p.from.cx(), r.bottom()),
                            Edge::Top => (p.from.cx(), r.y),
                            Edge::Left => (r.x, p.from.cy()),
                            Edge::Right => (r.right(), p.from.cy()),
                        },
                    };
                    let time = if p.what == What::Switcher { motion.popover().mul_f32(0.6) } else { motion.popover() };
                    note(match drop {
                        Some((j, blob)) => s.glass.drop_in(j, blob, true, motion.drop(), motion.neck(), motion.popover() * 2),
                        None => s.glass.pop_in((at.0 * self.scale, at.1 * self.scale), time),
                    });
                    s.drop = drop;
                    *slot = Some(s);
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    // Into the bar only while the bar stays; one that goes away takes no drop with it.
                    note(match s.drop.filter(|_| !motion.reduced && self.side == Side::Here) {
                        Some((j, blob)) => {
                            let (shape, neck) = motion.drop_back();
                            s.glass.drop_out(j, blob, shape, neck, motion.drop_out())
                        }
                        None => s.glass.pop_out(motion.popover().mul_f32(0.8)),
                    });
                    self.leaving.push((s, None));
                }
                (None, None) => {}
            }
        }
        note(self.haul(st, motion, shown.cargo.as_ref(), dirty));
        if self.cargo.is_none() {
            self.pictures(motion);
        }
        self.mask(st);
        done
    }

    /// The glass behind the whole bar (T2): around the parts at rest, or from one side of the screen to the other.
    fn back(&mut self, st: &State, motion: Motion, places: &[(Island, Rect)], grown: Option<Island>) -> Result<()> {
        let parts: Vec<Rect> = places.iter().filter(|(i, _)| !(*i == Island::Pill && self.own) && Some(*i) != grown).map(|p| p.1).collect();
        let edge = self.edge(st);
        let k = self.scale;
        let want = if self.bar_here { layout::backing(st, self.ctx, &parts) } else { None };
        let want = want.map(|(r, radius)| smooth_compose::glass::Shape { rect: px(r, k), radius: radius * k });
        match (want, &self.backing) {
            (Some(shape), Some((g, _))) => g.move_to(shape, motion.panel())?,
            (Some(shape), None) => {
                let g = smooth_compose::glass::Glass::new(&self.gfx, (self.m.w as f32, self.m.h as f32))?;
                g.style(&self.styles[smooth_core::surface::Part::Bar as usize], &st.pals[1])?;
                let (ax, ay) = edge_anchor(edge);
                g.set_anchor(ax, ay)?;
                g.move_to(shape, None)?;
                if self.solid {
                    g.solid(true, Duration::ZERO)?;
                    g.solid_tick()?;
                }
                let c = Carrier::new(&self.gfx, &g)?;
                self.bars.Children()?.InsertAtBottom(&c.visual)?;
                if !self.shows(Island::Apps) {
                    c.stow()?;
                }
                g.show()?;
                self.backing = Some((g, c));
            }
            (None, Some(_)) => {
                if let Some((_, c)) = self.backing.take() {
                    self.bars.Children()?.Remove(&c.visual)?;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }

    /// The picture of a carried window, if any of it is on this screen.
    fn card(&self, c: &Cargo) -> Option<Rect> {
        let (x, y) = self.point(c.at.0 - self.m.x, c.at.1 - self.m.y);
        let (w, h) = views::widgets::PREVIEW;
        let r = rect(x - c.grip.0, y - c.grip.1, w, h);
        (r.right() > 0.0 && r.x < self.ctx.w && r.bottom() > 0.0 && r.y < self.ctx.h).then_some(r)
    }
    pub fn concerns(&self, c: &Cargo) -> bool {
        c.to.is_some_and(|l| l.monitor == self.m.id) || self.card(c).is_some()
    }
    /// The pointer moves with a window, or without one again. Screens next to each other each show
    /// their part of the picture.
    pub fn haul(&mut self, st: &State, motion: Motion, cargo: Option<&Cargo>, dirty: u32) -> Result<()> {
        if cargo.is_none() && self.cargo.is_none() && self.target.is_none() {
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, pal: st.pal, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let card = cargo.and_then(|c| Some((What::Carried(c.win), self.card(c)?)));
        match (self.cargo.as_mut(), &card) {
            (Some(s), Some((what, r))) => s.update(&cx, what, *r, dirty, None)?,
            (None, Some((what, r))) => {
                // At once: it takes the place of what the pointer was on.
                let s = Surface::new(&cx, self.style(what), size, what, *r, (0.0, 0.0))?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                s.glass.show()?;
                self.cargo = Some(s);
            }
            (Some(_), None) => {
                let s = self.cargo.take().unwrap();
                s.glass.pop_out(motion.popover())?;
                self.leaving.push((s, None));
                self.thumbs.clear();
            }
            (None, None) => {}
        }
        if self.cargo.is_some() {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.arrange(&list, 9.0 * self.scale, None);
        }

        let k = self.scale;
        let to = cargo.and_then(|c| c.to).filter(|l| l.monitor == self.m.id).map(|l| l.seen.offset(-self.m.x as f32, -self.m.y as f32).inset(3.0 * k, 3.0 * k));
        match (to, &self.target) {
            (Some(to), t) => {
                if t.is_none() {
                    let accent = st.pal.accent;
                    let f = [Frame::new(&self.gfx, size, (2.0 * k).round(), accent)?, Frame::new(&self.gfx, size, 0.0, accent.alpha(0.12))?];
                    for f in &f {
                        self.panels.Children()?.InsertAtBottom(&f.visual)?;
                    }
                    self.target = Some(f);
                }
                for f in self.target.iter().flatten() {
                    // It opens out of the picture.
                    if let (None, Some((_, r))) = (f.at(), &card) {
                        f.go(px(*r, k), 15.0 * k, None, motion.popover())?;
                    }
                    f.go(to, 11.0 * k, motion.follow(), motion.popover())?;
                }
            }
            (None, Some(t)) => {
                for f in t {
                    f.hide(motion.popover())?;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }
    /// The open popover and what is between it and the edge, on the desktop.
    pub fn nest(&self, st: &State) -> Option<Rect> {
        let r = self.pop.as_ref()?.rect;
        let r = match self.edge(st) {
            Edge::Bottom => rect(r.x, r.y, r.w, self.ctx.h - r.y),
            Edge::Top => rect(r.x, 0.0, r.w, r.bottom()),
            Edge::Left => rect(0.0, r.y, r.right(), r.h),
            Edge::Right => rect(r.x, r.y, self.ctx.w - r.x, r.h),
        };
        Some(px(r, self.scale).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Live pictures of windows belong to the compositor, not to our glass, so they are placed by hand.
    fn pictures(&mut self, motion: Motion) {
        let list = self.wanted_pictures();
        if list.is_empty() {
            self.thumbs.clear();
            self.thumbs_at = None;
        } else if self.thumbs_at.is_none() && self.thumbs.showing(list.iter().map(|s| s.source)) {
            // The same windows in new places, as when another is chosen in the ring: they travel there now.
            let glide = self.gliding().then(|| motion.panel()).flatten();
            self.thumbs.arrange(&list, 9.0 * self.scale, glide);
        } else {
            self.thumbs_at = Some(Instant::now() + if self.sheet.is_some() { motion.content_out() / 2 } else { motion.popover() });
        }
    }
    /// After the screen was off: nothing may be left halfway.
    pub fn put_right(&self) {
        let floating = [&self.pop, &self.sheet, &self.menu, &self.tip, &self.cargo].into_iter().flatten().map(|s| &s.glass);
        for g in self.bar.iter().map(|b| &b.1.glass).chain(self.backing.as_ref().map(|b| &b.0)).chain(floating) {
            let _ = g.settle();
        }
    }
    /// The graphics device was lost: a new one for the pictures, and what is on show gets its pictures back.
    pub fn recover_thumbs(&mut self) {
        self.thumbs.recover();
        let list = self.wanted_pictures();
        self.thumbs_at = (!list.is_empty()).then(Instant::now);
    }
    /// The same, but only when it was lost.
    pub fn check_thumbs(&mut self) {
        if !self.thumbs.healthy() {
            self.recover_thumbs();
        }
    }
    fn wanted_pictures(&self) -> Vec<Thumb> {
        let k = self.scale;
        let surfaces = [&self.sheet, &self.pop, &self.cargo].into_iter().flatten();
        surfaces.flat_map(|s| s.page.out.thumbs.iter().map(move |t| Thumb { source: t.source, at: px(t.at.offset(s.rect.x, s.rect.y), k), tilt: Tilt { lens: t.tilt.lens * k, ..t.tilt } })).collect()
    }
    fn gliding(&self) -> bool {
        [&self.sheet, &self.pop, &self.cargo].into_iter().flatten().any(|s| s.page.out.glide)
    }

    /// Take clicks exactly where there is glass.
    fn mask(&mut self, st: &State) {
        let k = self.scale;
        let mut v: Vec<_> = vec![];
        if self.side != Side::Here && !self.kept_off && self.bar_here {
            // A thread at the edge brings the bar back.
            let strip = (4.0 * k).round().max(4.0) as i32;
            let (w, h) = (self.m.w, self.m.h);
            v.push(match self.edge(st) {
                Edge::Bottom => (0, h - strip, w, h, 0),
                Edge::Top => (0, 0, w, strip, 0),
                Edge::Left => (0, 0, strip, h, 0),
                Edge::Right => (w - strip, 0, w, h, 0),
            });
        }
        if let (Some((r, edge)), true) = (self.own_isle(), !self.kept_off) {
            // Hidden until the pointer rests on the edge: a thread there, as long as the island.
            if self.isle == Show::Edge {
                let t = 2.0 / k.max(1.0);
                let r = match edge {
                    Side4::Top => rect(r.x, 0.0, r.w, t),
                    Side4::Bottom => rect(r.x, self.ctx.h - t, r.w, t),
                    Side4::Left => rect(0.0, r.y, t, r.h),
                    Side4::Right => rect(self.ctx.w - t, r.y, t, r.h),
                };
                let r = px(r, k);
                v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
            }
        }
        let resting: Vec<(Island, Rect)> = self.bar.iter().filter(|b| self.shows(b.0) && self.edge_band(b.0, &b.1.what)).map(|b| (b.0, b.1.rect)).collect();
        for (i, r) in resting {
            let r = px(self.to_the_edge(st, i, r), k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        for s in self.bar.iter().filter(|b| self.shows(b.0)).map(|b| &b.1).chain([&self.pop, &self.sheet, &self.menu].into_iter().flatten()) {
            let r = px(s.rect, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::radius(st, &s.what, s.rect.h) * k) as i32));
        }
        if v != self.region {
            win::region(self.input, &v);
            self.region = v;
        }
    }

    /// The part between the middle of an island and the edge of the screen. It belongs to the island
    /// too: the edge is easy to hit, and the pointer is there when it has called the bar.
    /// Whether the way from a part to the edge of the screen belongs to it: for a resting island, and for the
    /// island on its own when it has grown, so that the gap above it does not close what it opened.
    fn edge_band(&self, i: Island, what: &What) -> bool {
        matches!(what, What::Island(_)) || (i == Island::Pill && self.own)
    }
    fn to_the_edge(&self, st: &State, i: Island, r: Rect) -> Rect {
        let edge = if i == Island::Pill && self.own { self.isle_edge } else { self.edge(st).into() };
        // The thin line is easy to hit: a band along the edge.
        let r = if i == Island::Pill && self.own && self.isle == Show::Line { r.inset(-10.0, -6.0) } else { r };
        match edge {
            Side4::Bottom => rect(r.x, r.cy(), r.w, self.ctx.h - r.cy()),
            Side4::Top => rect(r.x, 0.0, r.w, r.cy().max(0.0)),
            Side4::Left => rect(0.0, r.y, r.cx().max(0.0), r.h),
            Side4::Right => rect(r.cx(), r.y, self.ctx.w - r.cx(), r.h),
        }
    }

    /// The places whose list changed under its chrome since anyone asked.
    pub fn swapped(&mut self) -> Vec<Slot> {
        let mut out = vec![];
        for (i, s) in &mut self.bar {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Bar(*i));
            }
        }
        for (slot, s) in [(Slot::Pop, &mut self.pop), (Slot::Sheet, &mut self.sheet), (Slot::Menu, &mut self.menu)] {
            if let Some(s) = s {
                if std::mem::take(&mut s.swapped) {
                    out.push(slot);
                }
            }
        }
        for s in [&mut self.tip, &mut self.cargo].into_iter().flatten() {
            s.swapped = false;
        }
        out
    }
    pub fn surface(&self, s: Slot) -> Option<&Surface> {
        match s {
            Slot::Menu => self.menu.as_ref(),
            Slot::Sheet => self.sheet.as_ref(),
            Slot::Pop => self.pop.as_ref(),
            Slot::Bar(i) => self.bar.iter().find(|b| b.0 == i).map(|b| &b.1),
        }
    }
    /// Do something to a surface that may paint.
    pub fn with<R>(&mut self, st: &State, motion: Motion, s: Slot, f: impl FnOnce(&Cx, &mut Surface) -> R) -> Option<R> {
        let surface = match s {
            Slot::Menu => self.menu.as_mut(),
            Slot::Sheet => self.sheet.as_mut(),
            Slot::Pop => self.pop.as_mut(),
            Slot::Bar(i) => self.bar.iter_mut().find(|b| b.0 == i).map(|b| &mut b.1),
        }?;
        let cx = Cx { gfx: &self.gfx, st, pal: st.pal_for(&surface.what), motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        Some(f(&cx, surface))
    }
    /// What is at a point, from the top layer down.
    pub fn hit(&self, st: &State, x: f32, y: f32) -> Option<(Slot, Option<Place>)> {
        let mut slots = vec![Slot::Menu, Slot::Sheet, Slot::Pop];
        // An open panel covers its neighbours.
        let (open, rest): (Vec<_>, Vec<_>) = self.bar.iter().filter(|b| self.shows(b.0)).partition(|b| !matches!(b.1.what, What::Island(_)));
        slots.extend(open.into_iter().chain(rest).map(|b| Slot::Bar(b.0)));
        slots.into_iter().find_map(|s| {
            let f = self.surface(s)?;
            let i = match s {
                Slot::Bar(i) => i,
                _ => Island::Apps,
            };
            let below = || {
                matches!(s, Slot::Bar(_))
                    .then_some(())
                    .filter(|_| self.edge_band(i, &f.what))
                    .map(|_| self.to_the_edge(st, i, f.rect))
                    .filter(|e| e.contains(x, y))
                    .map(|_| ((x - f.rect.x).clamp(0.0, f.rect.w - 0.5), (y - f.rect.y).clamp(0.0, f.rect.h - 0.5)))
            };
            let (lx, ly) = f.local(x, y).or_else(below)?;
            Some((s, f.page.hit(lx, ly)))
        })
    }
    pub fn spot(&self, s: Slot, p: Place) -> Option<(&Spot, Rect)> {
        let f = self.surface(s)?;
        Some((f.page.spot(p)?, f.page.place(p)?.offset(f.rect.x, f.rect.y)))
    }
    /// Pour the window `h` into the button at `button` on this screen's bar (T11). Returns how many strips it took,
    /// 0 when it could not start.
    pub fn pour(&mut self, st: &State, h: isize, button: Rect) -> usize {
        let Some((seen, inset)) = smooth_platform::wins::seen_place(h) else { return 0 };
        let seen = seen.offset(-self.m.x as f32, -self.m.y as f32);
        let towards = match self.edge(st) {
            Edge::Bottom => Towards::Down,
            Edge::Top => Towards::Up,
            Edge::Left => Towards::Left,
            Edge::Right => Towards::Right,
        };
        self.thumbs.pour(h, seen, inset, px(button, self.scale), towards)
    }
    /// Take away what a pour left behind.
    pub fn poured(&mut self) {
        self.thumbs.poured();
    }
    /// How many thumbnails a pour still holds, for the drills.
    pub fn pouring(&self) -> usize {
        self.thumbs.pouring()
    }
    /// How many live pictures of windows this screen shows, for the drills.
    pub fn pictures_shown(&self) -> usize {
        self.thumbs.count()
    }
    /// How many visuals this screen holds, for the drills.
    pub fn visuals(&self) -> usize {
        fn count(v: &Visual) -> usize {
            let kids = v.cast::<ContainerVisual>().ok().and_then(|c| c.Children().ok());
            1 + kids.map_or(0, |k| (&k).into_iter().map(|c| count(&c)).sum())
        }
        [&self.bars, &self.panels].into_iter().filter_map(|c| c.cast::<Visual>().ok()).map(|v| count(&v)).sum()
    }
    pub fn island(&self, i: Island) -> Option<Rect> {
        self.bar.iter().find(|b| b.0 == i).map(|b| b.1.rect)
    }

    /// The pointer is over the apps, at `x` in units of the interface, or no longer there.
    /// `at`: the pointer, in units of the interface, or `None` once it has left. The lens follows it along the bar.
    pub fn magnify(&self, st: &State, at: Option<(f32, f32)>, motion: Motion) {
        if let Some(at) = at {
            self.lens_to(st, at);
        }
        let _ = self.lens.strength(at.is_some() as u8 as f32, motion.popover());
    }
    pub fn lens_to(&self, st: &State, (x, y): (f32, f32)) {
        let r = self.island(Island::Apps).unwrap_or_default();
        let along = if self.edge(st).upright() { y - r.y } else { x - r.x };
        let _ = self.lens.follow(along * self.scale);
    }

    pub fn levels(&self, v: &[f32], time: Duration) {
        for (_, s) in &self.bar {
            s.page.levels(v, time);
        }
    }
    pub fn has_wave(&self) -> bool {
        self.bar.iter().any(|b| self.shows(b.0) && b.1.page.has_wave())
    }

    /// Send islands over the edge (`false`) or bring them back (`true`), in a wave that starts at
    /// `from`, a place along the bar, or ends there. Returns how long the last one is on its way.
    fn carry(&self, st: &State, motion: Motion, from: Option<f32>, which: impl Fn(Island) -> Option<bool>) -> Duration {
        let cx = Cx { gfx: &self.gfx, st, pal: st.pal, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let bar_edge = self.edge(st);
        let upright = bar_edge.upright();
        let x = from.unwrap_or(if upright { self.ctx.h } else { self.ctx.w } / 2.0);
        // Over the bar's edge, and across along it.
        let over = match bar_edge {
            Edge::Bottom => (0.0, 76.0),
            Edge::Top => (0.0, -76.0),
            Edge::Left => (-76.0, 0.0),
            Edge::Right => (76.0, 0.0),
        };
        let over = (over.0 * self.scale, over.1 * self.scale);
        let aside = |pull: f32, scale: f32| if upright { Away { x: over.0, y: pull, scale } } else { Away { x: pull, y: over.1, scale } };
        let span = |r: Rect| if upright { (r.y, r.bottom(), r.cy()) } else { (r.x, r.right(), r.cx()) };
        // The island on its own goes over its own edge, straight out.
        let own = |i: Island| i == Island::Pill && self.own;
        let away = 76.0 * self.scale;
        let out = match self.isle_edge {
            Side4::Top => (0.0, -away),
            Side4::Bottom => (0.0, away),
            Side4::Left => (-away, 0.0),
            Side4::Right => (away, 0.0),
        };
        // The pill alone comes out from below itself.
        let far = |r: Rect| if self.alone { 0.0 } else { (span(r).0 - x).max(x - span(r).1).max(0.0) };
        let list: Vec<_> = self.bar.iter().filter_map(|(i, s)| Some((*i, s, &self.carriers.iter().find(|c| c.0 == *i)?.1, which(*i)?))).collect();
        let (first, last) = list.iter().map(|l| far(l.1.rect)).fold((f32::MAX, 0.0f32), |a, f| (a.0.min(f), a.1.max(f)));
        let mut longest = Duration::ZERO;
        for (i, s, c, on) in list {
            if own(i) {
                let _ = if on {
                    c.enter(Away { x: out.0, y: out.1, scale: 0.7 }, motion.emerge(1.0), Duration::ZERO, motion.content_out())
                } else {
                    c.leave(Away { x: out.0, y: out.1, scale: 0.72 }, motion.sink(), Duration::ZERO, motion.popover())
                };
                continue;
            }
            let f = far(s.rect);
            // Gathered under the pointer, from where they spread out.
            let pull = if self.alone { 0.0 } else { ((x - span(s.rect).2) * 0.24).clamp(-150.0, 150.0) * self.scale };
            let _ = if on {
                let after = motion.wave(f - first);
                if i == Island::Apps {
                    let _ = s.page.emerge(&cx, x - span(s.rect).0, after);
                }
                // What grows from less swings further, so the place of the pointer stands out.
                let near = (1.0 - f / 600.0).max(0.0);
                c.enter(aside(pull, 0.66 - 0.36 * near), motion.emerge(near), after, motion.content_out())
            } else {
                // The furthest go first, the last one is where the pointer was.
                let after = motion.wave((last - f) * 0.4);
                longest = longest.max(after);
                c.leave(aside(pull * 0.6, 0.72), motion.sink(), after, motion.popover())
            };
        }
        // The glass behind the bar goes with the apps.
        if let (Some((_, c)), Some(on)) = (&self.backing, which(Island::Apps)) {
            let _ = if on { c.enter(aside(0.0, 0.96), motion.emerge(0.0), Duration::ZERO, motion.content_out()) } else { c.leave(aside(0.0, 0.96), motion.sink(), Duration::ZERO, motion.popover()) };
        }
        longest + motion.popover()
    }

    /// Step aside, or come back. `from`: where along the bar the pointer is, if it is on this screen.
    pub fn step_aside(&mut self, st: &State, motion: Motion, side: Side, from: Option<f32>) {
        let gone = self.nothing();
        let was = std::mem::replace(&mut self.side, side);
        if was == side {
            return;
        }
        if side == Side::Here {
            self.back_at = Some(Instant::now());
        }
        if side.shows(Island::Pill) && !self.own {
            let alone = side == Side::Pill;
            self.unseen |= !was.shows(Island::Pill) && self.alone != alone;
            self.alone = alone;
        }
        let own = self.own;
        let time = self.carry(st, motion, from, |i| Some(side.shows(i)).filter(|on| *on != was.shows(i) && !(own && i == Island::Pill)));
        self.settle(gone, time);
        self.mask(st);
    }
    /// The island on its own shows fully, as a thin line, or not, on this screen.
    pub fn isle_to(&mut self, st: &State, motion: Motion, show: Show) {
        let gone = self.nothing();
        let was = std::mem::replace(&mut self.isle, show);
        if was == show {
            return;
        }
        let time = if self.own && was.visible() != show.visible() { self.carry(st, motion, None, |i| (i == Island::Pill).then_some(show.visible())) } else { Duration::ZERO };
        self.settle(gone, time);
        self.mask(st);
    }
    /// Nothing at all is on this screen.
    fn nothing(&self) -> bool {
        self.side == Side::Gone && !(self.own && self.isle.visible())
    }
    /// With nothing left on the screen, the window goes too, so the system can hand it to a video or a game.
    fn settle(&mut self, was_gone: bool, time: Duration) {
        let gone = self.nothing();
        if gone && !was_gone {
            self.hide_at = Some(Instant::now() + time + Duration::from_millis(60));
            if !self.kept_off {
                win::raise(self.input);
            }
        } else if !gone && was_gone {
            self.wake();
        }
    }
    fn wake(&mut self) {
        self.hide_at = None;
        win::visible(self.show, true);
        win::raise(self.show);
        win::raise(self.input);
    }
    /// Leave the edge to what is full screen: neither the pointer nor clicks end up with us there.
    pub fn keep_off(&mut self, st: &State, on: bool) {
        if std::mem::replace(&mut self.kept_off, on) != on {
            self.mask(st);
        }
    }
    /// The pointer touches the edge where the bar is hidden: answer at once.
    pub fn touched(&mut self, st: &State, motion: Motion, x: f32) {
        let time = motion.bloom();
        if time.is_zero() || self.side == Side::Here {
            return;
        }
        if self.side == Side::Gone {
            self.wake();
            self.hide_at = Some(Instant::now() + time);
        }
        let (w, h, a) = (self.m.w as f32, self.m.h as f32, x * self.scale);
        let at = match self.edge(st) {
            Edge::Bottom => (a, h),
            Edge::Top => (a, 0.0),
            Edge::Left => (0.0, a),
            Edge::Right => (w, a),
        };
        let _ = self.touch.at(at.0, at.1, time);
    }
    /// An island rises to meet the pointer.
    pub fn lift(&self, st: &State, i: Island, up: bool, motion: Motion) {
        let Some(s) = self.surface(Slot::Bar(i)).filter(|s| i != Island::Apps && (!up || matches!(s.what, What::Island(_)))) else { return };
        let toward = if i == Island::Pill && self.own { self.isle_edge } else { self.edge(st).into() };
        let d = match toward {
            Side4::Bottom => (0.0, -3.0),
            Side4::Top => (0.0, 3.0),
            Side4::Left => (3.0, 0.0),
            Side4::Right => (-3.0, 0.0),
        };
        let (dx, dy) = if up && !motion.reduced { ((d.0 * self.scale).round(), (d.1 * self.scale).round()) } else { (0.0, 0.0) };
        let _ = s.glass.lift_by(dx, dy, motion.follow());
    }
    /// Would something of this size show here, with the pointer there on the desktop?
    pub fn touches(&self, (w, h): (f32, f32), at: (i32, i32)) -> bool {
        // As it leans, it takes a little more.
        let (x, y, r) = (at.0 - self.m.x, at.1 - self.m.y, (w.max(h) * self.scale) as i32 + 40);
        x > -r && x < self.m.w + r && y > -r && y < self.m.h + r
    }
    /// Something of the stash hangs on the pointer. Screens next to each other show their part of it.
    pub fn hold(&mut self, motion: Motion, b: &Bitmap, size: (f32, f32), at: (i32, i32), lean: f32) -> Result<()> {
        let k = self.scale;
        if self.held.is_none() {
            if !self.touches(size, at) {
                return Ok(());
            }
            let (w, h) = ((size.0 * k).round(), (size.1 * k).round());
            // By its lower part, so that the place it goes to can be seen.
            let v = Held::new(&self.gfx, b, (w, h), (w / 2.0, h * 0.86), k, motion.follow())?;
            self.panels.Children()?.InsertAtTop(&v.root)?;
            self.held = Some(v);
            // Over windows that stay on top as well.
            self.raise();
        }
        let v = self.held.as_ref().unwrap();
        v.at((at.0 - self.m.x) as f32, (at.1 - self.m.y) as f32)?;
        v.lean(lean, motion.swing())
    }
    /// The button is up. What was held goes into the program below, or is gone at once.
    pub fn let_go(&mut self, motion: Motion, gently: bool) {
        let Some(v) = self.held.take() else { return };
        let time = if gently { motion.popover() } else { Duration::ZERO };
        if !time.is_zero() {
            let _ = v.leave(motion.retreat(), time);
        }
        self.fading_drags.push((v.root, Instant::now() + time));
    }
    pub fn end_flight(&mut self) -> bool {
        let Some(v) = self.shot_flight.take() else { return false };
        let _ = self.panels.Children().and_then(|c| c.Remove(&v));
        true
    }
    /// The picture of a screenshot flies from the pointer into the pill. Says when it is there; `None`
    /// if it cannot go.
    pub fn fly(&mut self, st: &State, motion: Motion, f: &Flight) -> Option<Duration> {
        if st.pill() != Pill::Shot {
            return None;
        }
        let (b, at) = (&f.picture, f.at);
        let time = motion.flight();
        let k = self.scale;
        let pill = self.surface(Slot::Bar(Island::Pill)).filter(|s| !time.is_zero() && self.shows(Island::Pill) && matches!(s.what, What::Island(_)))?.rect;
        let to = px(views::bar::shot_place(st)?.offset(pill.x, pill.y), k);
        // As large as the pointer can hold, and all of it on the screen.
        let w = (f.width * k).min(self.m.w as f32 / 3.0);
        let h = w * to.h / to.w;
        let on = |at: i32, size: f32, all: i32| (at as f32 - size / 2.0).clamp(12.0 * k, (all as f32 - size - 12.0 * k).max(12.0 * k));
        let from = rect(on(at.0 - self.m.x, w, self.m.w), on(at.1 - self.m.y, h, self.m.h), w, h);
        let v = smooth_compose::play::fly(&self.gfx, b, k, from, to, views::bar::SHOT_ROUND * k, f.fresh, time).ok()?;
        self.panels.Children().and_then(|c| c.InsertAtTop(&v)).ok()?;
        self.shot_flight = Some(v);
        Some(time)
    }
    /// Something has landed in an island: it gives way for a moment.
    pub fn land(&self, i: Island, motion: Motion) {
        if let Some(s) = self.surface(Slot::Bar(i)).filter(|_| !motion.reduced && self.shows(i)) {
            let _ = s.glass.press(true, None).and_then(|_| s.glass.press(false, motion.bounce()));
        }
    }
    /// For games: not even the thread at the edge stays.
    pub fn vanish(&self, gone: bool) {
        win::visible(self.input, !gone);
    }

    /// Finish what was scheduled. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo].into_iter().flatten()) {
            soon(s.tick(now));
        }
        self.leaving.retain_mut(|(s, c)| {
            let t = s.tick(now);
            soon(t);
            // A surface on its way out lives until its glass is hidden.
            let keep = s.glass.leaving();
            if !keep {
                let _ = match c {
                    Some(c) => self.bars.Children().and_then(|k| k.Remove(&c.visual)),
                    None => self.panels.Children().and_then(|k| k.Remove(&s.glass.root)),
                };
            }
            keep
        });
        if self.thumbs_at.is_some_and(|t| now >= t) {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.arrange(&list, 9.0 * self.scale, None);
        }
        soon(self.thumbs_at);
        let panels = &self.panels;
        self.fading_drags.retain(|(v, t)| {
            if now >= *t {
                let _ = panels.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        soon(self.fading_drags.iter().map(|f| f.1).min());
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            win::visible(self.show, false);
        }
        soon(self.hide_at);
        next
    }
    pub fn raise(&self) {
        if !self.nothing() {
            win::raise(self.show);
            win::raise(self.input);
        } else if !self.kept_off {
            win::raise(self.input);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.thumbs.clear();
        self.strip = None;
        crate::uia::forget(self.input);
        crate::drop::refuse(self.input);
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

/// Brushed metal: a slow vertical gradient between the surface's two colours with a soft band of light, painted
/// once into a small picture that is stretched over the glass.
fn metal(l: &Layer, pal: &smooth_core::color::Palette) -> Result<()> {
    let (w, h) = (64u32, 64u32);
    let (top, bottom) = (pal.tint.0.alpha(1.0), pal.tint.1.alpha(1.0));
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let t = y as f32 / (h - 1) as f32;
        // A band of light a third of the way down, as on a polished bar.
        let band = (-((t - 0.32) / 0.16).powi(2)).exp() * 0.22;
        for x in 0..w {
            // Fine brushed lines.
            let grain = (((x * 7919 + y * 104_729) % 13) as f32 / 13.0 - 0.5) * 0.025;
            let c = top.mix(bottom, t).mix(smooth_core::color::Color::WHITE, (band + grain).clamp(0.0, 1.0));
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            px.extend_from_slice(&[q(c.b), q(c.g), q(c.r), 255]);
        }
    }
    l.paint(w as f32, h as f32, 1.0, |p| p.raw(w, h, &px))?;
    l.stretch()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn floating_panels_leave_their_islands_in_place() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false };
        let mut st = State::new(Default::default(), look);
        // This one is about the pill in the bar.
        st.cfg.island.alone = false;
        for floating in [false, true, false] {
            st.cfg.bar.floating_panels = floating;
            for what in [What::Start, What::Home, What::Clips, What::Code, What::Shot, What::Update] {
                assert_eq!(grows_from(&st, &what), (!floating).then_some(Island::Pill));
            }
            assert_eq!(grows_from(&st, &What::Quick(Quick::Main)), (!floating).then_some(Island::Quick));
            assert_eq!(grows_from(&st, &What::Widget(Island::Github)), None);
        }
    }
    #[test]
    fn the_bar_leaves_only_when_nobody_needs_it() {
        let away = Scene { away: true, ..Default::default() };
        assert_eq!(Side::of(Scene { news: true, middle: true, ..Default::default() }), Side::Here);
        assert_eq!(Side::of(away), Side::Gone);
        assert_eq!(Side::of(Scene { revealed: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { used: true, news: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { news: true, middle: true, ..away }), Side::Pill);
        assert_eq!(Side::of(Scene { middle: true, ..away }), Side::Panel);
        assert!(Side::Pill.shows(Island::Pill) && !Side::Pill.shows(Island::Apps));
    }
    #[test]
    fn who_grows_out_of_what_in_both_placements() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false };
        let mut st = State::new(Default::default(), look);
        for alone in [false, true] {
            st.cfg.island.alone = alone;
            // Start and search open at the taskbar once the island is on its own.
            assert_eq!(panel_owner(&st, &What::Start), (!alone).then_some(Island::Pill));
            for what in [What::Home, What::Clips, What::Code, What::Shot, What::Update] {
                assert_eq!(panel_owner(&st, &what), Some(Island::Pill), "{what:?}");
            }
            assert_eq!(panel_owner(&st, &What::Quick(Quick::Main)), Some(Island::Quick));
            // Without its part on the bar, quick settings float; minimal is the same.
            st.cfg.bar.minimal = true;
            assert_eq!(panel_owner(&st, &What::Quick(Quick::Main)), None);
            st.cfg.bar.minimal = false;
            // The details of a stat grow out of the island, unless its pill is on the bar.
            for i in [Island::Cpu, Island::Memory, Island::Disk, Island::Network] {
                st.cfg.bar.order.retain(|x| *x != i);
                assert_eq!(panel_owner(&st, &What::Widget(i)), alone.then_some(Island::Pill), "{i:?}");
                st.cfg.bar.order.push(i);
                assert_eq!(panel_owner(&st, &What::Widget(i)), None, "{i:?} with its pill on the bar");
            }
            assert_eq!(panel_owner(&st, &What::Widget(Island::Github)), None);
        }
    }
    #[test]
    fn the_rings_show_only_on_the_music_tab() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false };
        let mut st = State::new(Default::default(), look);
        use smooth_core::config::CardTab;
        assert!(views::home::rings_shown(&st));
        st.cfg.island.last_tab = CardTab::Notes;
        assert!(!views::home::rings_shown(&st));
        // A tab that is off is skipped.
        assert!(views::home::card_tabs(&st).contains(&CardTab::Files) && views::home::card_tabs(&st).contains(&CardTab::Agents));
        st.cfg.tiles.tab = false;
        assert!(!views::home::card_tabs(&st).contains(&CardTab::Agents), "the Agents tab switched off");
        st.cfg.shelf.on = false;
        assert!(!views::home::card_tabs(&st).contains(&CardTab::Files), "the shelf switched off");
        st.cfg.home.notifications = false;
        assert_eq!(views::home::card_tab(&st), Some(CardTab::Music));
        st.cfg.island.alone = false;
        st.cfg.island.last_tab = CardTab::Music;
        assert!(!views::home::rings_shown(&st), "the pill in the bar has its own home panel");
    }
}
