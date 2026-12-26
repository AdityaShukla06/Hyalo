//! The lyrics window (I20): an ordinary window that can stay open, be resized and be kept on top. It is made
//! when asked for and gone when closed; while it is closed nothing of it exists.
use crate::acts::At;
use crate::app::App;
use crate::input::Grab;
use crate::overlay::Slot;
use crate::state::*;
use crate::surface::{Cx, Place, Surface};
use crate::ui::Ctx;
use crate::views::{self, topic};
use crate::win::{self, Button, Ev};
use smooth_compose::glass::{Backdrop, GlassStyle};
use smooth_compose::parts::Lens;
use smooth_compose::Gfx;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use std::rc::Rc;
use std::time::Instant;
use windows::core::{Interface, Result};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

const NOTCH: f32 = 80.0;

pub struct LyricsWin {
    pub hwnd: isize,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    _style: GlassStyle,
    lens: Lens,
    surface: Surface,
    pub scale: f32,
    hover: Option<Place>,
    /// The line it was last scrolled to.
    line: Option<usize>,
    /// The user scrolled by hand: leave the list alone for a while.
    own_scroll: Option<Instant>,
    pinned: bool,
}

impl LyricsWin {
    fn new(gfx: &Rc<Gfx>, st: &State, motion: Motion) -> Result<LyricsWin> {
        let hwnd = win::page_window(&format!("{} – {}", smooth_core::APP, tr("Lyrics")), views::lyrics::W, views::lyrics::H)?;
        Self::inside(gfx, st, motion, hwnd).inspect_err(|_| win::destroy(hwnd))
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, motion: Motion, hwnd: isize) -> Result<LyricsWin> {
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
        let surface = Surface::new(&cx, &style, size, &What::Lyrics, r, (0.0, 0.0))?;
        root.Children()?.InsertAtTop(&surface.glass.root)?;
        surface.glass.show()?;
        win::dark_frame(hwnd, st.pal.dark);
        Ok(LyricsWin { hwnd, _target: target, root, _style: style, lens, surface, scale, hover: None, line: None, own_scroll: None, pinned: false })
    }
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
        if self.pinned != st.cfg.music.lyrics_pinned {
            self.pinned = st.cfg.music.lyrics_pinned;
            win::topmost(self.hwnd, self.pinned);
        }
        let (r, ctx, size) = Self::area(self.hwnd, self.scale, st);
        let cx = Cx { gfx, st, pal: st.pal, motion, ctx, scale: self.scale, lens: &self.lens };
        self.surface.glass.resize_overlay(size.0, size.1)?;
        self.surface.update(&cx, &What::Lyrics, r, dirty, None)?;
        // Follow the song, unless the list was just scrolled by hand.
        let line = views::lyrics::current(st);
        let free = self.own_scroll.is_none_or(|t| t.elapsed().as_secs() >= 4);
        if line != self.line && free {
            self.line = line;
            let view = views::lyrics::list_area(st, ctx);
            if let Some(y) = views::lyrics::focus_y(st, &gfx.shared, view) {
                self.surface.page.scroll_to(&cx, &What::Lyrics, y)?;
            }
        }
        Ok(())
    }
    fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }
    pub fn surface(&self) -> &Surface {
        &self.surface
    }
}

impl Drop for LyricsWin {
    fn drop(&mut self) {
        let _ = self.root.Children().and_then(|c| c.RemoveAll());
        crate::uia::forget(self.hwnd);
        win::destroy(self.hwnd);
    }
}

impl App {
    /// Open the lyrics window, or bring it forward.
    pub fn show_lyrics(&mut self) {
        if let Some(w) = &self.lyrics_win {
            if !self.run.hands_off {
                win::bring(w.hwnd);
            }
            return;
        }
        match LyricsWin::new(&self.gfx, &self.st, self.motion) {
            Ok(w) => {
                if self.run.hands_off {
                    win::visible(w.hwnd, true);
                } else {
                    win::bring(w.hwnd);
                }
                self.lyrics_win = Some(w);
                self.st.lyrics_open = true;
                self.dirty |= topic::VIEW;
            }
            Err(e) => {
                let _ = std::fs::write(smooth_platform::util::data_dir().join("window-error.txt"), format!("{e:?}"));
            }
        }
    }
    pub fn close_lyrics(&mut self) {
        let Some(w) = self.lyrics_win.take() else { return };
        self.st.lyrics_open = false;
        self.dirty |= topic::VIEW;
        if matches!(self.grab, Grab::Press { win, .. } if win == w.hwnd) {
            self.grab = Grab::None;
        }
        drop(w);
        self.later(crate::app::Tick::Trim, 4000);
        self.dirty |= topic::VIEW;
    }
    pub fn toggle_lyrics(&mut self) {
        if self.lyrics_win.is_some() {
            self.close_lyrics()
        } else {
            self.show_lyrics()
        }
    }
    pub fn lyrics_window(&self) -> Option<isize> {
        self.lyrics_win.as_ref().map(|w| w.hwnd)
    }
    pub fn refresh_lyrics(&mut self, dirty: u32) {
        let Some(w) = &mut self.lyrics_win else { return };
        if w.refresh(&self.gfx, &self.st, self.motion, dirty).is_err() {
            self.gfx.recover();
        }
    }
    pub fn tick_lyrics(&mut self, now: Instant) -> Option<Instant> {
        self.lyrics_win.as_mut()?.surface.tick(now)
    }

    /// Something happened to the lyrics window; `false` when it was about another one.
    pub fn lyrics_event(&mut self, e: &Ev) -> bool {
        let Some(me) = self.lyrics_window() else { return false };
        match *e {
            Ev::Resized(h) if h == me => {
                if let Some(w) = &mut self.lyrics_win {
                    w.scale = win::scale_of(h);
                    w.line = None;
                }
                self.dirty |= topic::VIEW;
            }
            Ev::Closed(h) if h == me => self.close_lyrics(),
            Ev::Move(h, x, y) if h == me => {
                if matches!(self.grab, Grab::None) {
                    let p = self.lyrics_win.as_ref().unwrap().point(x, y);
                    self.lyrics_hover(Some(p));
                }
            }
            Ev::Leave(h) if h == me => self.lyrics_hover(None),
            Ev::Press(h, b, x, y) if h == me => {
                let w = self.lyrics_win.as_ref().unwrap();
                let (x, y) = w.point(x, y);
                let Some(place) = w.surface.page.hit(x, y) else { return true };
                let Some(spot) = w.surface.page.spot(place).cloned() else { return true };
                win::capture(Some(h));
                let (gfx, motion) = (self.gfx.clone(), self.motion);
                let w = self.lyrics_win.as_mut().unwrap();
                let _ = w.with(&gfx, &self.st, motion, |cx, s| s.page.press(cx, place, Some((x, y))));
                self.grab = Grab::Press { win: h, slot: Slot::Sheet, place, label: spot.label.clone(), button: b, x, y, drag: None, take: None };
            }
            Ev::Release(h, b, x, y) if h == me => {
                let (x, y) = self.lyrics_win.as_ref().unwrap().point(x, y);
                win::capture(None);
                if let Grab::Press { win, place, label, button, .. } = std::mem::replace(&mut self.grab, Grab::None) {
                    let (gfx, motion) = (self.gfx.clone(), self.motion);
                    let w = self.lyrics_win.as_mut().unwrap();
                    let _ = w.with(&gfx, &self.st, motion, |cx, s| s.page.press(cx, place, None));
                    let (Some(spot), Some(from)) = (w.surface.page.spot(place).cloned(), w.surface.page.place(place)) else { return true };
                    if win == h && button == b && b == Button::Left && w.surface.page.hit(x, y) == Some(place) && spot.label == label {
                        let at = At { monitor: self.st.monitor, slot: Slot::Sheet, from, x, y };
                        if let Act::Media(smooth_platform::media::Cmd::Seek(_)) = spot.act {
                            // A jump: follow the song again at once.
                            self.lyrics_win.as_mut().unwrap().own_scroll = None;
                        }
                        self.act(spot.act, at);
                    }
                }
            }
            Ev::Wheel(h, d, x, y) if h == me => {
                let (gfx, motion) = (self.gfx.clone(), self.motion);
                let w = self.lyrics_win.as_mut().unwrap();
                let p = w.point(x, y);
                w.own_scroll = Some(Instant::now());
                let _ = w.with(&gfx, &self.st, motion, |cx, s| s.page.scroll(cx, &What::Lyrics, -d as f32 / 120.0 * NOTCH));
                w.hover = None;
                self.lyrics_hover(Some(p));
            }
            _ => return false,
        }
        true
    }
    fn lyrics_hover(&mut self, at: Option<(f32, f32)>) {
        let (gfx, motion) = (self.gfx.clone(), self.motion);
        let Some(w) = &mut self.lyrics_win else { return };
        let hit = at.and_then(|(x, y)| w.surface.page.hit(x, y));
        if hit == w.hover {
            return;
        }
        w.hover = hit;
        let _ = w.with(&gfx, &self.st, motion, |cx, s| s.page.hover(cx, hit));
    }
    /// A screen reader asked for something in the window.
    pub fn lyrics_asked(&mut self, place: Place) {
        let Some(w) = &self.lyrics_win else { return };
        let (Some(s), Some(r)) = (w.surface.page.spot(place).cloned(), w.surface.page.place(place)) else { return };
        let at = At { monitor: self.st.monitor, slot: Slot::Sheet, from: r, x: r.x, y: r.bottom() };
        self.act(s.act, at);
    }
}
