//! Widgets on the desktop. One pair of windows per screen holds all of them, as the bar does: one shows, one takes
//! the pointer with a region cut to the widgets, so clicks elsewhere reach the desktop. Both sit at the very bottom
//! of the window order, above the desktop icons and below every app, and never in Alt+Tab or Win+Tab.
//!
//! Show desktop (Win+D) raises the desktop above everything. Rainmeter notices that with a foreground hook and a
//! timer that looks four times a second, and lifts its windows into the topmost band meanwhile. Hyalo does the same
//! lifting but only on events: the shell hook and the foreground hook already say whenever the front window
//! changes, and the desktop is one of those windows.
//!
//! While a screen is covered by a window that fills it, the screen is off or the session is locked, nothing there
//! is painted. When it can be seen again it is painted first, so it never shows an old time.
//! Without a widget on a screen's desktop that screen has no windows at all.
use crate::acts::At;
use crate::app::App;
use crate::overlay::Slot;
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::Ctx;
use crate::views::topic;
use crate::win::{self, Button, Ev};
use smooth_compose::glass::GlassStyle;
use smooth_compose::parts::Lens;
use smooth_compose::{Backdrop, Gfx};
use smooth_core::widgets::{self as w, Look, Size};
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::util::Monitor;
use std::rc::Rc;
use std::time::Instant;
use windows::core::{Interface, Result};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// The widgets of one screen.
pub struct DeskScreen {
    pub m: Monitor,
    pub scale: f32,
    pub ctx: Ctx,
    pub show: isize,
    pub input: isize,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    grid: Option<ShapeVisual>,
    style: GlassStyle,
    lens: Lens,
    surfaces: Vec<(u32, Surface)>,
    bar: Option<Surface>,
    region: Vec<(i32, i32, i32, i32, i32)>,
    front: bool,
    /// Covered, so nothing is painted.
    pub paused: bool,
    /// Something changed while it was covered: paint everything once it shows.
    stale: bool,
}

/// A widget held by the pointer.
pub struct DeskGrab {
    input: isize,
    id: u32,
    /// Where the pointer went down, in units of the screen.
    at: (f32, f32),
    from: Rect,
    to: Rect,
    moved: bool,
    place: Option<Place>,
    label: String,
    button: Button,
    /// It may be dragged: not locked, and not pressed on a button.
    loose: bool,
}

/// Pointer travel that turns a press into a move.
const DRAG: f32 = 5.0;

fn backdrop(st: &State) -> Backdrop {
    use smooth_core::surface::{base, Backdrop as B, Now, Part};
    match base(st.cfg.look.surface_of(Part::Panels), &Now { transparency: st.look.transparency, ..Now::default() }) {
        B::Plain | B::Metal => Backdrop::Solid,
        B::Clear => Backdrop::Clear,
        B::Live | B::Liquid | B::Picture => Backdrop::Live,
    }
}

impl DeskScreen {
    fn new(gfx: &Rc<Gfx>, st: &State, m: &Monitor) -> Result<DeskScreen> {
        let (show, input) = win::desk_pair(m.x, m.y, m.w, m.h)?;
        Self::inside(gfx, st, m, show, input).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, show: isize, input: isize) -> Result<DeskScreen> {
        let scale = m.scale * st.cfg.general.scale;
        let c = &gfx.compositor;
        // SAFETY: the window is ours and alive; the target keeps no pointer to anything else.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let style = GlassStyle::new(gfx, backdrop(st), scale, if st.pal.dark { 0.8 } else { 0.45 })?;
        Ok(DeskScreen {
            ctx: Ctx { apps: 0, monitor: m.id, w: m.w as f32 / scale, h: m.h as f32 / scale },
            m: m.clone(),
            scale,
            show,
            input,
            _target: target,
            root,
            grid: None,
            style,
            lens: Lens::new(gfx)?,
            surfaces: vec![],
            bar: None,
            region: vec![],
            front: false,
            paused: false,
            stale: false,
        })
    }
    fn area(&self) -> (f32, f32) {
        (self.ctx.w, self.ctx.h)
    }
    fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }
    /// Where the arrange bar goes.
    fn bar_rect(&self) -> Rect {
        let (w, h) = crate::views::ARRANGE;
        rect(((self.ctx.w - w) / 2.0).round(), 28.0, w, h)
    }

    /// Bring the widgets in line with the settings. `held`: a widget under the pointer, drawn where it is held.
    fn refresh(&mut self, gfx: &Rc<Gfx>, st: &State, motion: Motion, dirty: u32, held: Option<(u32, Rect)>) -> Result<()> {
        let wanted = st.cfg.widgets.on_screen(&self.m.name, self.area());
        let size = (self.m.w as f32, self.m.h as f32);
        let k = self.scale;
        let cx = Cx { gfx, st, pal: st.pal_for(&What::Arrange), motion, ctx: self.ctx, scale: k, lens: &self.lens };
        let kids = self.root.Children()?;
        self.surfaces.retain(|(id, s)| {
            let keep = wanted.iter().any(|w| w.0 == *id);
            if !keep {
                let _ = kids.Remove(&s.glass.root);
            }
            keep
        });
        for (id, r) in &wanted {
            let r = held.filter(|h| h.0 == *id).map_or(*r, |h| h.1);
            let what = What::Desk(*id);
            let bare = st.cfg.widgets.get(*id).is_some_and(|c| c.look == Look::Bare);
            match self.surfaces.iter_mut().find(|s| s.0 == *id) {
                Some((_, s)) => {
                    s.update(&cx, &what, r, dirty, None)?;
                    s.glass.bare(bare)?;
                }
                None => {
                    let s = Surface::new(&cx, &self.style, size, &what, r, (0.5, 0.5))?;
                    s.glass.bare(bare)?;
                    kids.InsertAtTop(&s.glass.root)?;
                    s.glass.show()?;
                    self.surfaces.push((*id, s));
                }
            }
        }
        // Arrange mode: a light grid and a bar with undo and done.
        let arranging = st.gadgets.arranging;
        if arranging && self.grid.is_none() {
            let g = grid(gfx, size, k, st.pal.text)?;
            kids.InsertAtBottom(&g)?;
            self.grid = Some(g);
        } else if !arranging {
            if let Some(g) = self.grid.take() {
                kids.Remove(&g)?;
            }
        }
        let bar = self.bar_rect();
        match (&mut self.bar, arranging) {
            (Some(s), true) => s.update(&cx, &What::Arrange, bar, dirty, None)?,
            (None, true) => {
                let s = Surface::new(&cx, &self.style, size, &What::Arrange, bar, (0.5, 0.0))?;
                kids.InsertAtTop(&s.glass.root)?;
                s.glass.show()?;
                self.bar = Some(s);
            }
            (Some(s), false) => {
                kids.Remove(&s.glass.root)?;
                self.bar = None;
            }
            (None, false) => {}
        }
        // The pointer is taken only where something is.
        let boxes: Vec<_> = self
            .surfaces
            .iter()
            .map(|(_, s)| (s.rect, 12.0))
            .chain(self.bar.as_ref().map(|s| (s.rect, 26.0)))
            .map(|(r, q)| {
                let p = px(r, k);
                (p.x as i32, p.y as i32, p.right() as i32, p.bottom() as i32, (q * k) as i32)
            })
            .collect();
        if boxes != self.region {
            win::region(self.input, &boxes);
            self.region = boxes;
        }
        Ok(())
    }
    fn restyle(&mut self, gfx: &Rc<Gfx>, st: &State, motion: Motion) -> Result<()> {
        self.style = GlassStyle::new(gfx, backdrop(st), self.scale, if st.pal.dark { 0.8 } else { 0.45 })?;
        let cx = Cx { gfx, st, pal: st.pal_for(&What::Arrange), motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        for (_, s) in &mut self.surfaces {
            s.redo(&cx, &self.style)?;
        }
        if let Some(s) = &mut self.bar {
            s.redo(&cx, &self.style)?;
        }
        Ok(())
    }
    /// Which widget, and which place in it, is at a point.
    fn hit(&self, x: f32, y: f32) -> Option<(u32, Option<Place>, Rect)> {
        if let Some(s) = &self.bar {
            if let Some((lx, ly)) = s.local(x, y) {
                return Some((0, s.page.hit(lx, ly), s.rect));
            }
        }
        self.surfaces.iter().rev().find_map(|(id, s)| {
            let (lx, ly) = s.local(x, y)?;
            Some((*id, s.page.hit(lx, ly), s.rect))
        })
    }
    fn with<R>(&mut self, gfx: &Rc<Gfx>, st: &State, motion: Motion, id: u32, f: impl FnOnce(&Cx, &mut Surface) -> R) -> Option<R> {
        let cx = Cx { gfx, st, pal: st.pal_for(&What::Arrange), motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let s = if id == 0 { self.bar.as_mut() } else { self.surfaces.iter_mut().find(|s| s.0 == id).map(|s| &mut s.1) }?;
        Some(f(&cx, s))
    }
    fn surface(&self, id: u32) -> Option<&Surface> {
        if id == 0 {
            return self.bar.as_ref();
        }
        self.surfaces.iter().find(|s| s.0 == id).map(|s| &s.1)
    }
    pub fn levels(&self, v: &[f32], time: std::time::Duration) {
        if self.paused {
            return;
        }
        for (_, s) in &self.surfaces {
            s.page.levels(v, time);
        }
    }
    fn tick(&mut self, now: Instant) -> Option<Instant> {
        self.surfaces.iter_mut().map(|s| &mut s.1).chain(self.bar.as_mut()).filter_map(|s| s.tick(now)).min()
    }
    fn put_front(&mut self, front: bool) {
        if self.front != front {
            self.front = front;
            win::desk_front(self.show, self.input, front);
        }
    }
}

impl Drop for DeskScreen {
    fn drop(&mut self) {
        let _ = self.root.Children().and_then(|c| c.RemoveAll());
        crate::uia::forget(self.input);
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

/// Lines every grid step over the whole screen, faint.
fn grid(gfx: &Gfx, (w, h): (f32, f32), k: f32, ink: smooth_core::color::Color) -> Result<ShapeVisual> {
    let c = &gfx.compositor;
    let v = c.CreateShapeVisual()?;
    v.SetSize(Vector2 { X: w, Y: h })?;
    let brush = c.CreateColorBrushWithColor(smooth_compose::glass::ui_color(ink.alpha(0.10)))?;
    let step = w::GRID * k;
    let add = |x0: f32, y0: f32, x1: f32, y1: f32| -> Result<()> {
        let g = c.CreateLineGeometry()?;
        g.SetStart(Vector2 { X: x0, Y: y0 })?;
        g.SetEnd(Vector2 { X: x1, Y: y1 })?;
        let s = c.CreateSpriteShapeWithGeometry(&g)?;
        s.SetStrokeBrush(&brush)?;
        s.SetStrokeThickness(1.0)?;
        v.Shapes()?.Append(&s)
    };
    let mut x = step;
    while x < w {
        add(x.round() + 0.5, 0.0, x.round() + 0.5, h)?;
        x += step;
    }
    let mut y = step;
    while y < h {
        add(0.0, y.round() + 0.5, w, y.round() + 0.5)?;
        y += step;
    }
    v.SetOffset(Vector3::default())?;
    Ok(v)
}

impl App {
    /// The screens that have widgets on their desktop get their windows; the others lose them.
    pub fn desk_sync(&mut self) {
        let all = smooth_platform::util::monitors();
        let names: Vec<&str> = all.iter().map(|m| m.name.as_str()).collect();
        let any = self.st.cfg.widgets.any_desk(&names);
        let wanted: Vec<&Monitor> = all.iter().filter(|m| any && self.st.cfg.widgets.items.iter().any(|c| c.desk.as_ref().is_some_and(|s| s.screen == m.name))).collect();
        let before = self.desks.len();
        self.desks.retain(|d| wanted.iter().any(|m| m.id == d.m.id && m.w == d.m.w && m.h == d.m.h && m.scale == d.m.scale && m.x == d.m.x && m.y == d.m.y));
        for m in wanted {
            if self.desks.iter().any(|d| d.m.id == m.id) {
                continue;
            }
            match DeskScreen::new(&self.gfx, &self.st, m) {
                Ok(d) => self.desks.push(d),
                Err(e) => {
                    let _ = std::fs::write(smooth_platform::util::data_dir().join("window-error.txt"), format!("desk: {e:?}"));
                }
            }
        }
        if self.desks.len() != before || !self.desks.is_empty() {
            self.desk_look();
            self.desk_front();
            self.dirty |= topic::VIEW;
        }
        if self.desks.is_empty() {
            self.desk_grab = None;
            self.desk_keys = None;
            if self.st.gadgets.arranging {
                self.st.gadgets.arranging = false;
            }
        }
    }
    /// Is anything covering each screen with widgets? Asked whenever the windows change, never on a timer.
    pub fn desk_look(&mut self) {
        let visible = self.visible;
        // For measuring: paint as if nothing covered the desktop (`HYALO_DESK_SEEN=1`).
        let front = self.st.gadgets.desktop_front || self.st.gadgets.arranging || std::env::var_os("HYALO_DESK_SEEN").is_some() || self.cost.is_some();
        let mut changed = false;
        for d in &mut self.desks {
            let top = self.st.wins.iter().find(|w| w.monitor == d.m.id && !w.minimized);
            let covered = top.is_some_and(|w| smooth_platform::wins::covers(w.hwnd, d.m.id));
            let paused = !visible || covered && !front;
            if paused != d.paused {
                d.paused = paused;
                if !paused {
                    d.stale = true;
                }
                changed = true;
            }
        }
        if changed {
            self.dirty |= topic::CLOCK;
        }
    }
    /// The front window changed: if it is the desktop, show desktop is on and the widgets go up with it.
    pub fn desk_front(&mut self) {
        if self.desks.is_empty() {
            return;
        }
        let fg = smooth_platform::wins::foreground();
        let desktop = smooth_platform::gadgets::is_desktop(fg);
        // Our own windows having the keyboard change nothing.
        let ours = self.desks.iter().any(|d| d.input == fg) || self.screens.iter().any(|s| s.input == fg);
        if !ours && desktop != self.st.gadgets.desktop_front {
            self.st.gadgets.desktop_front = desktop;
            self.desk_look();
        }
        let up = self.st.gadgets.desktop_front || self.st.gadgets.arranging;
        for d in &mut self.desks {
            d.put_front(up);
        }
    }
    pub fn refresh_desk(&mut self, dirty: u32) {
        let held = self.desk_grab.as_ref().filter(|g| g.moved).map(|g| (g.input, g.id, g.to));
        let mut failed = false;
        for d in &mut self.desks {
            if d.paused {
                continue;
            }
            let all = if std::mem::take(&mut d.stale) { topic::ALL } else { dirty };
            let h = held.filter(|h| h.0 == d.input).map(|h| (h.1, h.2));
            failed |= d.refresh(&self.gfx, &self.st, self.motion, all, h).is_err();
        }
        if failed {
            self.gfx.recover();
        }
    }
    pub fn restyle_desk(&mut self) {
        for d in &mut self.desks {
            let _ = d.restyle(&self.gfx, &self.st, self.motion);
        }
    }
    pub fn tick_desk(&mut self, now: Instant) -> Option<Instant> {
        self.desks.iter_mut().filter_map(|d| d.tick(now)).min()
    }
    /// The copies that can be seen now, on the desktop and on the open island card.
    pub fn seen_widgets(&self) -> Vec<w::Widget> {
        let mut v: Vec<w::Widget> = vec![];
        if self.visible {
            for d in self.desks.iter().filter(|d| !d.paused) {
                for (id, _) in self.st.cfg.widgets.on_screen(&d.m.name, d.area()) {
                    if let Some(c) = self.st.cfg.widgets.get(id) {
                        v.push(c.clone());
                    }
                }
            }
        }
        let card = self.shown.panel.as_ref().is_some_and(|p| p.what == What::Home) && self.st.alone() && crate::views::home::card_tab(&self.st) == Some(smooth_core::config::CardTab::Widgets);
        if card {
            v.extend(self.st.cfg.widgets.island_copies().into_iter().cloned());
        }
        v
    }

    // The pointer and the keyboard on the desktop.

    fn desk_index(&self, h: isize) -> Option<usize> {
        self.desks.iter().position(|d| d.input == h)
    }
    /// Something happened to a window of the desktop widgets; `false` when it was about another one.
    pub fn desk_event(&mut self, e: &Ev) -> bool {
        match *e {
            Ev::Move(h, x, y) => {
                let Some(n) = self.desk_index(h) else { return false };
                let p = self.desks[n].point(x, y);
                self.desk_moved(n, p);
            }
            Ev::Leave(h) => {
                let Some(n) = self.desk_index(h) else { return false };
                if self.desk_grab.is_none() {
                    self.desk_hover(n, None);
                }
            }
            Ev::Press(h, b, x, y) => {
                let Some(n) = self.desk_index(h) else { return false };
                let p = self.desks[n].point(x, y);
                self.desk_press(n, b, p);
            }
            Ev::Release(h, b, x, y) => {
                let Some(n) = self.desk_index(h) else { return false };
                let p = self.desks[n].point(x, y);
                self.desk_release(n, b, p);
            }
            Ev::Lost if self.desk_grab.is_some() && !win::captured() => {
                if let Some(g) = self.desk_grab.take() {
                    if g.moved {
                        self.dirty |= topic::VIEW;
                    }
                }
            }
            Ev::Wheel(h, d, x, y) => {
                let Some(n) = self.desk_index(h) else { return false };
                let p = self.desks[n].point(x, y);
                self.desk_wheel(n, d, p);
            }
            Ev::Active(h, on) => {
                if self.desk_index(h).is_none() {
                    return false;
                }
                if !on && self.desk_keys == Some(h) {
                    self.desk_keys = None;
                    self.set_field(None);
                    let front = self.st.gadgets.desktop_front || self.st.gadgets.arranging;
                    if let Some(d) = self.desks.iter_mut().find(|d| d.input == h) {
                        // Back below every app.
                        d.front = !front;
                        d.put_front(front);
                    }
                }
            }
            _ => return false,
        }
        true
    }
    fn desk_hover(&mut self, n: usize, at: Option<(f32, f32)>) {
        let (gfx, motion) = (self.gfx.clone(), self.motion);
        let hit = at.and_then(|(x, y)| self.desks[n].hit(x, y)).and_then(|(id, p, _)| Some((id, p?)));
        if self.desk_hover == hit.map(|h| (self.desks[n].input, h.0, h.1)) {
            return;
        }
        if let Some((input, id, _)) = self.desk_hover.take() {
            if let Some(d) = self.desks.iter_mut().find(|d| d.input == input) {
                let _ = d.with(&gfx, &self.st, motion, id, |cx, s| s.page.hover(cx, None));
            }
        }
        if let Some((id, p)) = hit {
            let d = &mut self.desks[n];
            let _ = d.with(&gfx, &self.st, motion, id, |cx, s| {
                let _ = s.page.hover(cx, Some(p));
            });
            self.desk_hover = Some((d.input, id, p));
        }
    }
    fn desk_moved(&mut self, n: usize, (x, y): (f32, f32)) {
        let Some(g) = &mut self.desk_grab else { return self.desk_hover(n, Some((x, y))) };
        if !g.loose || g.input != self.desks[n].input {
            return;
        }
        let (dx, dy) = (x - g.at.0, y - g.at.1);
        if !g.moved && dx.hypot(dy) < DRAG {
            return;
        }
        g.moved = true;
        let id = g.id;
        let d = &self.desks[n];
        let others: Vec<Rect> = self.st.cfg.widgets.on_screen(&d.m.name, d.area()).into_iter().filter(|o| o.0 != id).map(|o| o.1).collect();
        let to = w::snap(g.from.offset(dx, dy), &others, d.area(), self.st.gadgets.arranging);
        g.to = to;
        let (gfx, motion) = (self.gfx.clone(), self.motion);
        let d = &mut self.desks[n];
        let _ = d.with(&gfx, &self.st, motion, id, |cx, s| {
            // It follows the pointer without a spring; the region follows after the drop.
            let _ = s.update(cx, &What::Desk(id), to, 0, None);
        });
    }
    fn desk_press(&mut self, n: usize, b: Button, (x, y): (f32, f32)) {
        let Some((id, place, r)) = self.desks[n].hit(x, y) else { return };
        let input = self.desks[n].input;
        if b == Button::Right && id != 0 {
            // The menu opens on the bar's own window of this screen, at the same place.
            let m = self.desks[n].m.id;
            self.open_menu(What::Menu(Menu::Desk(id)), m, x, y);
            return;
        }
        if b != Button::Left {
            return;
        }
        let spot = place.and_then(|p| self.desks[n].surface(id)?.page.spot(p).cloned());
        let button = spot.as_ref().is_some_and(|s| !matches!(s.act, Act::None));
        let loose = id != 0 && !self.st.cfg.widgets.lock && !button;
        win::capture(Some(input));
        if let (Some(p), true) = (place, button) {
            let (gfx, motion) = (self.gfx.clone(), self.motion);
            let d = &mut self.desks[n];
            let _ = d.with(&gfx, &self.st, motion, id, |cx, s| {
                let (lx, ly) = s.local(x, y).unwrap_or_default();
                let _ = s.page.press(cx, p, Some((lx, ly)));
            });
        }
        self.desk_grab = Some(DeskGrab { input, id, at: (x, y), from: r, to: r, moved: false, place: place.filter(|_| button), label: spot.map(|s| s.label).unwrap_or_default(), button: b, loose });
    }
    fn desk_release(&mut self, n: usize, b: Button, (x, y): (f32, f32)) {
        win::capture(None);
        let Some(g) = self.desk_grab.take() else { return };
        if g.button != b {
            return;
        }
        let (gfx, motion) = (self.gfx.clone(), self.motion);
        if let Some(p) = g.place {
            let d = &mut self.desks[n];
            let _ = d.with(&gfx, &self.st, motion, g.id, |cx, s| {
                let _ = s.page.press(cx, p, None);
            });
        }
        if g.moved {
            let d = &self.desks[n];
            let spot = w::spot_of(g.to, &d.m.name, d.area());
            self.remember_desk();
            let id = g.id;
            self.set(move |c| {
                if let Some(x) = c.widgets.get_mut(id) {
                    x.desk = Some(spot.clone());
                }
            });
            return;
        }
        // A click: the place pressed, if the pointer is still on it.
        let Some(p) = g.place else { return };
        let d = &self.desks[n];
        let Some(s) = d.surface(g.id) else { return };
        let Some((lx, ly)) = s.local(x, y) else { return };
        if s.page.hit(lx, ly) != Some(p) {
            return;
        }
        let Some(spot) = s.page.spot(p).cloned() else { return };
        if spot.label != g.label {
            return;
        }
        let from = s.page.place(p).unwrap_or_default().offset(s.rect.x, s.rect.y);
        let at = At { monitor: d.m.id, slot: Slot::Sheet, from, x, y };
        let typing = matches!(spot.act, Act::Field(_));
        let input = d.input;
        self.act(spot.act, at);
        if typing && !self.run.hands_off {
            // The keyboard comes here for as long as the user writes; the windows stay at the bottom.
            self.desk_keys = Some(input);
            win::focus(input);
            let front = self.st.gadgets.desktop_front || self.st.gadgets.arranging;
            if let Some(d) = self.desks.iter_mut().find(|d| d.input == input) {
                d.front = !front;
                d.put_front(front);
            }
        }
    }
    fn desk_wheel(&mut self, n: usize, delta: i32, (x, y): (f32, f32)) {
        if self.st.cfg.widgets.lock {
            return;
        }
        let Some((id, _, _)) = self.desks[n].hit(x, y).filter(|h| h.0 != 0) else { return };
        let up = delta > 0;
        let Some(size) = self.st.cfg.widgets.get(id).map(|c| c.size) else { return };
        let next = size.step(up);
        if next == size {
            return;
        }
        self.remember_desk();
        self.set(move |c| {
            if let Some(x) = c.widgets.get_mut(id) {
                x.size = next;
            }
        });
    }
    /// Keep where everything is, to be taken back.
    fn remember_desk(&mut self) {
        let snap: Vec<(u32, Option<w::Spot>, Size)> = self.st.cfg.widgets.items.iter().map(|c| (c.id, c.desk.clone(), c.size)).collect();
        let u = &mut self.st.gadgets.undo;
        u.push(snap);
        if u.len() > 30 {
            u.remove(0);
        }
    }
    pub fn desk_undo(&mut self) {
        let Some(snap) = self.st.gadgets.undo.pop() else { return };
        self.set(move |c| {
            for (id, spot, size) in &snap {
                if let Some(x) = c.widgets.get_mut(*id) {
                    x.desk = spot.clone();
                    x.size = *size;
                }
            }
        });
    }
    /// Put a widget on the desktop of the screen an action came from.
    pub fn desk_add(&mut self, kind: w::Kind, monitor: isize) {
        let all = smooth_platform::util::monitors();
        let (cx, cy) = smooth_platform::util::cursor();
        let m = all.iter().find(|m| m.id == monitor).or_else(|| all.iter().find(|m| cx >= m.x && cx < m.x + m.w && cy >= m.y && cy < m.y + m.h)).or_else(|| all.iter().find(|m| m.primary)).cloned();
        let Some(m) = m else { return };
        let k = m.scale * self.st.cfg.general.scale;
        let area = (m.w as f32 / k, m.h as f32 / k);
        self.set(move |c| {
            c.widgets.add_desk(kind, &m.name, area);
        });
    }
    pub fn arrange(&mut self, on: bool) {
        self.st.gadgets.arranging = on && !self.desks.is_empty();
        if !on {
            self.st.gadgets.undo.clear();
        }
        self.desk_look();
        self.desk_front();
        self.dirty |= topic::VIEW;
    }
    /// The bands a visualizer that can be seen wants; 0 when none can be seen.
    pub fn desk_bands(&self) -> usize {
        self.desks.iter().filter(|d| !d.paused).flat_map(|d| d.surfaces.iter()).map(|s| s.1.page.bands()).max().unwrap_or(0)
    }
    pub fn desk_levels(&self, v: &[f32], time: std::time::Duration) {
        for d in &self.desks {
            d.levels(v, time);
        }
    }
    /// The widget windows hold the keyboard for a note or a field.
    pub fn desk_typing(&self) -> bool {
        self.desk_keys.is_some()
    }
}
