//! The settings window: an ordinary window with a frame, a place in Alt+Tab and on the taskbar. It
//! shows the same page the sheet used to show, painted by the same code, and is gone when closed.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::input::Grab;
use crate::overlay::Slot;
use crate::state::*;
use crate::surface::{Cx, Place, Surface};
use crate::ui::{Ctx, Role};
use crate::views::{self, topic};
use crate::win::{self, Button, Ev};
use smooth_compose::glass::{Backdrop, GlassStyle};
use smooth_compose::parts::Lens;
use smooth_compose::Gfx;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use std::rc::Rc;
use std::time::Instant;
use windows::core::{Interface, Result};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

/// How far one notch of the wheel scrolls.
const NOTCH: f32 = 92.0;

pub struct Prefs {
    pub hwnd: isize,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    style: GlassStyle,
    lens: Lens,
    surface: Surface,
    pub scale: f32,
    pub page: Page,
    hover: Option<Place>,
    /// It has the keyboard.
    pub front: bool,
}

impl Prefs {
    fn new(gfx: &Rc<Gfx>, st: &State, motion: Motion, page: Page) -> Result<Prefs> {
        let hwnd = win::page_window(&format!("{} – {}", smooth_core::APP, tr("Settings")), views::settings::W, views::settings::H)?;
        Self::inside(gfx, st, motion, page, hwnd).inspect_err(|_| win::destroy(hwnd))
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, motion: Motion, page: Page, hwnd: isize) -> Result<Prefs> {
        let scale = win::scale_of(hwnd);
        let c = &gfx.compositor;
        // SAFETY: the window is ours and alive; the target keeps no pointer to anything else.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(hwnd), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let style = GlassStyle::new(gfx, Backdrop::Solid, scale, 0.0)?;
        let lens = Lens::new(gfx)?;
        let (r, ctx, size) = Self::area(hwnd, scale, st);
        let cx = Cx { gfx, st, pal: st.pal, motion, ctx, scale, lens: &lens };
        let surface = Surface::new(&cx, &style, size, &What::Settings(page), r, (0.0, 0.0))?;
        root.Children()?.InsertAtTop(&surface.glass.root)?;
        surface.glass.show()?;
        win::dark_frame(hwnd, st.pal.dark);
        Ok(Prefs { hwnd, _target: target, root, style, lens, surface, scale, page, hover: None, front: false })
    }
    /// The inside of the window in units, what views are told about it, and its size in pixels.
    fn area(hwnd: isize, scale: f32, st: &State) -> (Rect, Ctx, (f32, f32)) {
        let (w, h) = win::client(hwnd);
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        let r = rect(0.0, 0.0, w / scale, h / scale);
        (r, Ctx { apps: 0, monitor: st.monitor, w: r.w, h: r.h }, (w, h))
    }
    fn with<R>(&mut self, gfx: &Rc<Gfx>, st: &State, motion: Motion, f: impl FnOnce(&Cx, &mut Surface) -> R) -> R {
        let (_, ctx, _) = Self::area(self.hwnd, self.scale, st);
        let cx = Cx { gfx, st, pal: st.pal, motion, ctx, scale: self.scale, lens: &self.lens };
        f(&cx, &mut self.surface)
    }
    fn refresh(&mut self, gfx: &Rc<Gfx>, st: &State, motion: Motion, dirty: u32) -> Result<()> {
        let (r, ctx, size) = Self::area(self.hwnd, self.scale, st);
        let cx = Cx { gfx, st, pal: st.pal, motion, ctx, scale: self.scale, lens: &self.lens };
        self.surface.glass.resize_overlay(size.0, size.1)?;
        self.surface.update(&cx, &What::Settings(self.page), r, dirty, None)
    }
    fn restyle(&mut self, gfx: &Rc<Gfx>, st: &State, motion: Motion) -> Result<()> {
        self.scale = win::scale_of(self.hwnd);
        self.style = GlassStyle::new(gfx, Backdrop::Solid, self.scale, 0.0)?;
        win::dark_frame(self.hwnd, st.pal.dark);
        let (_, ctx, _) = Self::area(self.hwnd, self.scale, st);
        let cx = Cx { gfx, st, pal: st.pal, motion, ctx, scale: self.scale, lens: &self.lens };
        self.surface.redo(&cx, &self.style)
    }
    /// Pixels of the window as units.
    fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }
    pub fn surface(&self) -> &Surface {
        &self.surface
    }
}

impl Drop for Prefs {
    fn drop(&mut self) {
        let _ = self.root.Children().and_then(|c| c.RemoveAll());
        crate::uia::forget(self.hwnd);
        crate::drop::refuse(self.hwnd);
        win::destroy(self.hwnd);
    }
}

impl App {
    /// Show the settings on page `p`: the window comes forward, or is made.
    pub fn show_settings(&mut self, p: Page) {
        if p == Page::Agents {
            // How the coding tools stand is looked at when the page is shown, never in between.
            crate::tiles::look_all(&self.link);
            self.st.tiles.in_path = crate::tiles::in_path();
        }
        if let Some(w) = &mut self.window {
            if w.page != p {
                w.page = p;
                self.dirty |= topic::VIEW;
            }
            if !self.run.hands_off {
                win::bring(w.hwnd);
            }
            return;
        }
        match Prefs::new(&self.gfx, &self.st, self.motion, p) {
            Ok(w) => {
                if self.run.hands_off {
                    win::visible(w.hwnd, true);
                } else {
                    win::bring(w.hwnd);
                }
                // Videos can be dropped on it, for the live wallpaper.
                crate::drop::accept(w.hwnd);
                self.window = Some(w);
                self.dirty |= topic::VIEW;
            }
            Err(e) => {
                let _ = std::fs::write(smooth_platform::util::data_dir().join("window-error.txt"), format!("{e:?}"));
            }
        }
    }
    /// Close the window and let what it held go.
    pub fn close_settings(&mut self) {
        let Some(w) = self.window.take() else { return };
        if matches!(self.grab, Grab::Text(..) | Grab::Slide(..)) || matches!(self.grab, Grab::Press { win, .. } if win == w.hwnd) {
            self.grab = Grab::None;
        }
        if matches!(self.st.field, Some(Field::Settings | Field::Name | Field::Font | Field::Accent | Field::Github | Field::Profile | Field::Town)) {
            self.commit_field();
            self.st.field = None;
        }
        (self.st.recording, self.st.restoring, self.st.mark) = (None, None, None);
        self.st.drafts.insert(Field::Settings, TextBox::default());
        drop(w);
        // Painted pages and their pictures go back to Windows soon after.
        self.later(Tick::Trim, 4000);
        self.dirty |= topic::VIEW;
    }
    pub fn settings_window(&self) -> Option<isize> {
        self.window.as_ref().map(|w| w.hwnd)
    }
    /// The settings window has the keyboard.
    pub fn settings_in_front(&self) -> bool {
        self.window.as_ref().is_some_and(|w| w.front)
    }

    /// Something done to the island of the preview.
    pub fn preview(&mut self, p: Pv) {
        let v = &mut self.st.preview;
        let pos = v.now();
        match p {
            Pv::Open(on) => v.open = on,
            Pv::Play => (v.playing, v.position, v.at) = (!v.playing, pos, Instant::now()),
            Pv::Next => (v.song, v.position, v.at) = ((v.song + 1) % SONGS.len(), 0.0, Instant::now()),
            // Back to the start, or to the song before when already there.
            Pv::Prev if pos > 3.0 => (v.position, v.at) = (0.0, Instant::now()),
            Pv::Prev => (v.song, v.position, v.at) = ((v.song + SONGS.len() - 1) % SONGS.len(), 0.0, Instant::now()),
        }
        self.dirty |= topic::VIEW;
    }
    /// The song of the preview moves on only while somebody can see it.
    fn preview_clock(&mut self) {
        let seen = self.window.as_ref().is_some_and(|w| w.front && crate::views::preview::shows(&self.st, w.page) && self.st.draft(Field::Settings).trim().is_empty());
        if seen && self.st.preview.playing {
            if !self.waiting(Tick::Preview) {
                self.after(Tick::Preview, 1000);
            }
        } else {
            self.cancel(Tick::Preview);
        }
    }

    pub fn refresh_window(&mut self, dirty: u32) {
        self.preview_clock();
        let Some(w) = &mut self.window else { return };
        if w.refresh(&self.gfx, &self.st, self.motion, dirty).is_err() && self.gfx.recover() {
            let _ = w.restyle(&self.gfx, &self.st, self.motion);
        }
        if std::mem::take(&mut self.reveal_window) {
            let page = What::Settings(w.page);
            let _ = w.with(&self.gfx, &self.st, self.motion, |cx, s| s.page.reveal(cx, &page));
        }
    }
    pub fn restyle_window(&mut self) {
        if let Some(w) = &mut self.window {
            let _ = w.restyle(&self.gfx, &self.st, self.motion);
        }
    }
    pub fn tick_window(&mut self, now: Instant) -> Option<Instant> {
        self.window.as_mut()?.surface.tick(now)
    }

    /// Something happened to the settings window; `false` when it was about another one.
    pub fn window_event(&mut self, e: &Ev) -> bool {
        let Some(me) = self.settings_window() else { return false };
        match *e {
            Ev::Resized(h) if h == me => {
                if let Some(w) = &mut self.window {
                    let k = win::scale_of(h);
                    if k != w.scale {
                        let _ = w.restyle(&self.gfx, &self.st, self.motion);
                    }
                }
                self.dirty |= topic::VIEW;
            }
            Ev::Closed(h) if h == me => self.close_settings(),
            Ev::Active(h, on) if h == me => {
                if let Some(w) = &mut self.window {
                    w.front = on;
                }
                self.preview_clock();
                if on && self.shown.panel.is_some() && !self.soft {
                    self.close(false);
                }
            }
            Ev::Move(h, x, y) if h == me => self.window_moved(x, y),
            Ev::Leave(h) if h == me => {
                if matches!(self.grab, Grab::None) {
                    self.window_hover(None);
                }
            }
            Ev::Press(h, b, x, y) if h == me => self.window_press(b, x, y),
            Ev::Release(h, b, x, y) if h == me => self.window_release(b, x, y),
            Ev::Wheel(h, d, _, _) if h == me => {
                let (gfx, motion) = (self.gfx.clone(), self.motion);
                let w = self.window.as_mut().unwrap();
                let what = What::Settings(w.page);
                // The highlight waits for the pointer to move instead of walking down the rows.
                let _ = w.with(&gfx, &self.st, motion, |cx, s| {
                    s.page.hover(cx, None)?;
                    s.page.scroll(cx, &what, -d as f32 / 120.0 * NOTCH)
                });
                w.hover = None;
            }
            Ev::Key(k) if self.settings_in_front() => self.window_key(VIRTUAL_KEY(k)),
            _ => return false,
        }
        true
    }

    fn window_hover(&mut self, at: Option<(f32, f32)>) {
        let (gfx, motion) = (self.gfx.clone(), self.motion);
        let Some(w) = &mut self.window else { return };
        let hit = at.and_then(|(x, y)| w.surface.page.hit(x, y));
        if hit == w.hover {
            return;
        }
        w.hover = hit;
        let _ = w.with(&gfx, &self.st, motion, |cx, s| s.page.hover(cx, hit));
        let field = hit.and_then(|p| w.surface.page.spot(p)).is_some_and(|s| s.role == Role::Field);
        win::text_cursor(field);
    }
    fn window_moved(&mut self, x: i32, y: i32) {
        let Some(w) = &self.window else { return };
        let (x, y) = w.point(x, y);
        match &self.grab {
            Grab::Slide(s, r, thick) => {
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x);
            }
            Grab::Text(f, Slot::Sheet) => {
                let f = *f;
                self.window_caret(f, x, true);
            }
            Grab::None => self.window_hover(Some((x, y))),
            _ => {}
        }
    }
    fn window_caret(&mut self, f: Field, x: f32, select: bool) {
        let Some(w) = &self.window else { return };
        let Some((r, size)) = w.surface.page.edit(f) else { return };
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let shown = t.text.clone();
        t.place(sh.char_at(&shown, size, 400, x - r.x), select);
        self.dirty |= topic::EDIT;
    }
    fn window_press(&mut self, button: Button, x: i32, y: i32) {
        let Some(w) = &self.window else { return };
        let (hwnd, (x, y)) = (w.hwnd, w.point(x, y));
        let Some(place) = w.surface.page.hit(x, y) else { return self.set_field(None) };
        let (Some(spot), Some(r)) = (w.surface.page.spot(place).cloned(), w.surface.page.place(place)) else { return self.set_field(None) };
        win::capture(Some(hwnd));
        self.grab = match (&spot.act, button) {
            (Act::Slide(s), Button::Left) => {
                let thick = spot.r.h > 26.0;
                self.slide(s, r, thick, x);
                Grab::Slide(s.clone(), r, thick)
            }
            (Act::Field(f), Button::Left) => {
                self.set_field(Some(*f));
                self.window_caret(*f, x, win::held(VK_SHIFT));
                Grab::Text(*f, Slot::Sheet)
            }
            _ => {
                let (gfx, motion) = (self.gfx.clone(), self.motion);
                let w = self.window.as_mut().unwrap();
                let _ = w.with(&gfx, &self.st, motion, |cx, s| s.page.press(cx, place, Some((x, y))));
                Grab::Press { win: hwnd, slot: Slot::Sheet, place, label: spot.label.clone(), button, x, y, drag: None, take: None }
            }
        };
    }
    fn window_release(&mut self, button: Button, x: i32, y: i32) {
        let Some(w) = &self.window else { return };
        let (hwnd, (x, y)) = (w.hwnd, w.point(x, y));
        let grab = std::mem::replace(&mut self.grab, Grab::None);
        win::capture(None);
        match grab {
            Grab::Press { win, place, label, button: b, .. } if win == hwnd => {
                self.unpress(place);
                let Some(w) = &self.window else { return };
                let (Some(spot), Some(from)) = (w.surface.page.spot(place).cloned(), w.surface.page.place(place)) else { return };
                if b != button || w.surface.page.hit(x, y) != Some(place) || spot.label != label {
                    return;
                }
                let act = match button {
                    Button::Left => spot.act,
                    Button::Right => spot.alt,
                    Button::Middle => return,
                };
                self.window_act(act, from, x, y);
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            _ => {}
        }
        self.window_hover(Some((x, y)));
    }
    /// What was pressed comes back up.
    pub fn unpress(&mut self, place: Place) {
        let (gfx, motion) = (self.gfx.clone(), self.motion);
        if let Some(w) = &mut self.window {
            let _ = w.with(&gfx, &self.st, motion, |cx, s| s.page.press(cx, place, None));
        }
    }
    pub fn window_act(&mut self, act: Act, from: Rect, x: f32, y: f32) {
        match act {
            Act::None => {}
            Act::Close => self.close_settings(),
            act => {
                let at = At { monitor: self.st.monitor, slot: Slot::Sheet, from, x, y };
                self.act(act, at);
            }
        }
    }
    /// A screen reader asked for something in the window.
    pub fn window_asked(&mut self, place: Place, what: crate::uia::Ask) {
        use crate::uia::Ask;
        let Some(w) = &self.window else { return };
        let (Some(s), Some(r)) = (w.surface.page.spot(place).cloned(), w.surface.page.place(place)) else { return };
        match (what, &s.act) {
            (Ask::Value(v), Act::Slide(x)) => {
                self.slide_to(x, v);
                self.slide_end(x);
            }
            (Ask::Text(t), Act::Field(f)) => {
                self.set_field(Some(*f));
                self.st.drafts.insert(*f, TextBox::new(&t));
                self.dirty |= topic::EDIT;
                self.edited(*f);
            }
            (Ask::Focus, Act::Field(f)) => self.set_field(Some(*f)),
            (Ask::Focus, _) => {}
            _ => self.window_act(s.act, r, r.x, r.bottom()),
        }
    }

    fn window_key(&mut self, k: VIRTUAL_KEY) {
        if self.record_key(k) {
            return;
        }
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        match k {
            VK_F if ctrl => return self.set_field(Some(Field::Settings)),
            VK_W if ctrl => return self.close_settings(),
            VK_ESCAPE => {
                match self.st.field {
                    Some(Field::Settings) if !self.st.draft(Field::Settings).is_empty() => {
                        self.st.drafts.insert(Field::Settings, TextBox::default());
                        self.dirty |= topic::EDIT;
                        self.edited(Field::Settings);
                    }
                    Some(_) => self.set_field(None),
                    None => {}
                }
                return;
            }
            VK_RETURN => {
                if let Some(f) = self.st.field {
                    self.submit(f);
                }
                return;
            }
            _ => {}
        }
        if let Some(f) = self.st.field {
            if self.edit_key(f, k, ctrl, shift) {
                self.edited(f);
            }
            return;
        }
        let by = match k {
            VK_UP => -NOTCH / 2.0,
            VK_DOWN => NOTCH / 2.0,
            VK_PRIOR => -400.0,
            VK_NEXT => 400.0,
            _ => return,
        };
        let (gfx, motion) = (self.gfx.clone(), self.motion);
        if let Some(w) = &mut self.window {
            let what = What::Settings(w.page);
            let _ = w.with(&gfx, &self.st, motion, |cx, s| s.page.scroll(cx, &what, by));
        }
    }
}
