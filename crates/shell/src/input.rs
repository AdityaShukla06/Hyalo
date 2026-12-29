//! The mouse and the keyboard.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::overlay::{Cargo, Panel, Side, Slot};
use crate::state::*;
use crate::surface::{Place, Poke};
use crate::ui::Role;
use crate::uia::Ask;
use crate::views::topic;
use crate::win::{self, Button, Ev};
use smooth_core::config::{Island, SwitchStyle};
use smooth_core::edit::{Move, TextBox};
use smooth_core::i18n::tr;
use smooth_core::layout::{drop_index, move_item};
use smooth_core::{rect, Rect};
use smooth_platform::{audio, clipboard, keys, util, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// What the held mouse button is doing. Screens are given by their input window.
pub enum Grab {
    None,
    /// Pressed on a place; it counts when released on the same one.
    Press {
        win: isize,
        slot: Slot,
        place: Place,
        label: String,
        button: Button,
        x: f32,
        y: f32,
        drag: Option<String>,
        take: Option<u64>,
    },
    /// The slider and its box, and whether it is one of the thick ones.
    Slide(Slide, Rect, bool),
    Text(Field, Slot),
    /// An app being moved along the bar.
    App(String, isize),
    Island(Island),
    /// A tab of the open card being moved along the tab row.
    Tab(smooth_core::config::CardTab),
    /// The island on its own being moved to another place.
    Isle,
    /// A widget of the open card being moved to another place, by its place there.
    Tile(usize),
    /// A window hanging on the pointer by its picture.
    Window,
    /// A tray icon, by its key, on its way between the bar and the arrow (T21).
    Tray(String),
}

/// Pointer travel that turns a click into a drag.
const APP_DRAG: f32 = 5.0;
const ISLAND_DRAG: f32 = 9.0;
const TAKE_DRAG: f32 = 6.0;
/// A click on a preview may be a hurried one.
const WINDOW_DRAG: f32 = 14.0;
/// How far one notch of the wheel scrolls.
const NOTCH: f32 = 92.0;

impl App {
    fn index(&self, win: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.input == win)
    }

    pub fn input(&mut self, e: Ev) {
        match e {
            Ev::Move(h, x, y) => self.moved(h, x, y),
            Ev::Leave(h) => {
                // Automatic checks only pretend to have a pointer, so Windows says it is not here.
                if matches!(self.grab, Grab::None) && !self.run.hands_off {
                    if let Some(n) = self.index(h) {
                        self.point(n, None);
                    }
                }
            }
            Ev::Press(h, b, x, y) => self.press(h, b, x, y),
            Ev::Release(h, b, x, y) => self.release(h, b, x, y),
            // Letting go ourselves also reports this, perhaps after the next press.
            Ev::Lost if !win::captured() => self.let_go(),
            Ev::Wheel(h, d, x, y) => self.wheel(h, d, x, y),
            Ev::Key(k) => self.key_down(k),
            Ev::Char(c) => self.typed(c),
            _ => {}
        }
    }

    // The mouse.

    /// The pointer moved on screen `n`; if the bar is away, see whether it is being called.
    fn at_the_edge(&mut self, n: usize) {
        let s = &self.screens[n];
        if s.isle == smooth_core::island::Show::Edge && self.isle_pointed.is_none() && !self.covered.contains(&s.m.id) {
            if let Some((r, edge)) = s.own_isle() {
                let (x, y) = s.point(self.last.0 - s.m.x, self.last.1 - s.m.y);
                let t = 6.0;
                use smooth_core::island::Side4;
                let touching = match edge {
                    Side4::Top => y <= t && x >= r.x && x <= r.right(),
                    Side4::Bottom => y >= s.ctx.h - t && x >= r.x && x <= r.right(),
                    Side4::Left => x <= t && y >= r.y && y <= r.bottom(),
                    Side4::Right => x >= s.ctx.w - t && y >= r.y && y <= r.bottom(),
                };
                if touching {
                    self.isle_pointed = Some(s.m.id);
                    self.after(Tick::Look, 400);
                    self.aside();
                }
            }
        }
        // What is full screen has the edge to itself: a video has buttons there, and in a game the
        // pointer goes anywhere without being seen.
        if self.screens[n].side == Side::Here || self.waiting(Tick::Reveal) || self.covered.contains(&self.screens[n].m.id) {
            return;
        }
        // Only the edge where the bar hides lights up and calls it; the island on its own is elsewhere.
        if !self.at_edge(&self.screens[n]) {
            return;
        }
        let s = &self.screens[n];
        let (x, y) = s.point(self.last.0 - s.m.x, self.last.1 - s.m.y);
        let along = smooth_core::taskbar::along(s.edge(&self.st), x, y);
        self.screens[n].touched(&self.st, self.motion, along);
        self.after(Tick::Reveal, 30);
    }
    fn moved(&mut self, h: isize, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let pos = (self.screens[n].m.x + x, self.screens[n].m.y + y);
        self.last = pos;
        if self.switch_cursor.is_some() && pointer_moved(&mut self.switch_cursor, pos) && matches!(self.hover, Some((_, Slot::Sheet, _))) {
            // Re-evaluate hover if a synthetic move already cached the spot under the still cursor.
            self.hover = None;
        }
        if matches!(self.grab, Grab::Window) {
            return self.haul();
        }
        self.at_the_edge(n);
        let (x, y) = self.screens[n].point(x, y);
        match &self.grab {
            Grab::None => {
                self.point(n, Some((x, y)));
                self.point_clip();
            }
            Grab::Press { slot, place, x: px, y: py, take: Some(id), button: Button::Left, .. } => {
                if (x - px).hypot(y - py) > TAKE_DRAG {
                    let (id, slot, place, scale) = (*id, *slot, *place, self.screens[n].scale);
                    self.grab = Grab::None;
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                    self.point(n, None);
                    self.take_out(id, scale);
                }
            }
            Grab::Press { slot, place, x: px, y: py, drag, button, .. } => {
                let far = (x - px).hypot(y - py);
                if *button != Button::Left {
                    return;
                }
                match (slot, drag.clone()) {
                    (Slot::Bar(Island::Apps), Some(key)) if far > APP_DRAG => {
                        let place = *place;
                        self.hide_tip();
                        self.feel(n, Slot::Bar(Island::Apps), place, None);
                        self.grab = Grab::App(key, h);
                        self.drag_app(n, x, y);
                    }
                    (Slot::Bar(Island::Tray) | Slot::Pop, Some(key)) if far > APP_DRAG && key.starts_with("tray:") => {
                        let (place, slot) = (*place, *slot);
                        self.hide_tip();
                        self.feel(n, slot, place, None);
                        self.grab = Grab::Tray(key[5..].to_string());
                    }
                    (Slot::Bar(Island::Pill), Some(key)) if far > APP_DRAG && key.starts_with("tab:") => {
                        let Some(t) = key[4..].parse::<usize>().ok().and_then(|k| smooth_core::config::CardTab::ALL.get(k)).copied() else { return };
                        let place = *place;
                        self.hide_tip();
                        self.feel(n, Slot::Bar(Island::Pill), place, None);
                        self.grab = Grab::Tab(t);
                        self.drag_tab(n, x);
                    }
                    (Slot::Bar(Island::Pill), Some(key)) if far > APP_DRAG && key.starts_with("widget:") => {
                        let Ok(k) = key[7..].parse::<usize>() else { return };
                        let place = *place;
                        self.feel(n, Slot::Bar(Island::Pill), place, None);
                        self.grab = Grab::Tile(k);
                        self.drag_tile(n, x, y);
                    }
                    (Slot::Bar(Island::Pill), None) if far > ISLAND_DRAG && self.is_island(n, Slot::Bar(Island::Pill)) && self.screens[n].own_isle().is_some() => {
                        let place = *place;
                        self.hide_tip();
                        self.squeeze(n, Slot::Bar(Island::Pill), false);
                        self.feel(n, Slot::Bar(Island::Pill), place, None);
                        self.cancel(Tick::IsleOpen);
                        self.isle_click = None;
                        self.grab = Grab::Isle;
                        self.drag_isle(n, x, y);
                    }
                    (Slot::Bar(i), None) if far > ISLAND_DRAG && *i != Island::Pill && self.shown.panel.is_none() => {
                        let i = *i;
                        let place = *place;
                        self.hide_tip();
                        self.squeeze(n, Slot::Bar(i), false);
                        self.feel(n, Slot::Bar(i), place, None);
                        self.grab = Grab::Island(i);
                        self.drag_island(n, i, x, y);
                    }
                    (Slot::Pop, None) if far > WINDOW_DRAG && matches!(self.panel(), Some(What::Windows(_))) => {
                        let (place, px, py) = (*place, *px, *py);
                        let Some((Act::Window(win), r)) = self.screens[n].spot(Slot::Pop, place).map(|(s, r)| (s.act.clone(), r)) else { return };
                        let home = self.screens[n].nest(&self.st).unwrap_or_default();
                        self.feel(n, Slot::Pop, place, None);
                        self.close(false);
                        self.point(n, None);
                        // An earlier press does not count.
                        util::pressed(VK_ESCAPE);
                        self.grab = Grab::Window;
                        self.shown.cargo = Some(Cargo { win, at: self.last, grip: (px - r.x, py - r.y), home, to: None });
                        self.haul();
                    }
                    _ => {}
                }
            }
            Grab::Slide(s, r, thick) => {
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x);
            }
            Grab::Text(f, slot) => {
                let (f, slot) = (*f, *slot);
                self.place_caret(n, slot, f, x, true);
            }
            Grab::App(..) => self.drag_app(n, x, y),
            Grab::Tab(_) => self.drag_tab(n, x),
            Grab::Isle => self.drag_isle(n, x, y),
            Grab::Tile(_) => self.drag_tile(n, x, y),
            Grab::Island(i) => {
                let i = *i;
                self.drag_island(n, i, x, y);
            }
            Grab::Window | Grab::Tray(_) => {}
        }
    }

    /// A tray icon was let go: on the bar's tray icons it stands there, at the place it was dropped; anywhere else it
    /// goes behind the arrow (T21). Moving one makes the choice the user's own from then on.
    fn drop_tray(&mut self, n: usize, key: &str, x: f32, y: f32) {
        use smooth_core::config::TrayShows;
        let on_bar = matches!(self.screens[n].hit(&self.st, x, y), Some((Slot::Bar(Island::Tray), _)));
        let mut pins = if self.st.cfg.bar.tray == TrayShows::Chosen {
            self.st.cfg.bar.tray_pins.clone()
        } else {
            let ctx = self.screens[n].ctx;
            let (bar, _) = self.st.tray_split(smooth_core::taskbar::run(self.st.bar_edge(ctx.monitor), (ctx.w, ctx.h)));
            bar.iter().map(|i| self.st.tray[*i].pin_key.clone()).collect()
        };
        pins.retain(|k| k != key);
        if on_bar {
            // Among the icons on the bar, before the first whose middle is past the pointer along the bar.
            let edge = self.screens[n].edge(&self.st);
            let along = |r: smooth_core::Rect| smooth_core::taskbar::along(edge, r.cx(), r.cy());
            let me = smooth_core::taskbar::along(edge, x, y);
            let at = self.screens[n]
                .surface(Slot::Bar(Island::Tray))
                .map(|s| {
                    s.page
                        .out
                        .spots
                        .iter()
                        .filter_map(|p| Some((p.drag.as_ref()?.strip_prefix("tray:")?.to_string(), along(p.r.offset(s.rect.x, s.rect.y)))))
                        .filter(|(k, c)| k != key && *c < me)
                        .count()
                })
                .unwrap_or(pins.len());
            pins.insert(at.min(pins.len()), key.to_string());
        }
        self.set(|c| {
            c.bar.tray = TrayShows::Chosen;
            c.bar.tray_pins = pins;
            smooth_core::taskbar::put(&mut c.bar.order, Island::Tray);
        });
        self.dirty |= topic::TRAY | topic::VIEW;
    }

    /// The window on the pointer follows it, and where it would go is marked.
    pub fn haul(&mut self) {
        let Some(mut c) = self.shown.cargo else { return };
        // The keyboard belongs to another program, so nobody tells us about its keys.
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) || !wins::exists(c.win) {
            win::capture(None);
            return self.let_go();
        }
        c.at = self.last;
        let (x, y) = c.at;
        let glass = |s: &crate::overlay::Overlay| {
            let (x, y) = s.point(x - s.m.x, y - s.m.y);
            s.hit(&self.st, x, y).is_some()
        };
        let back = c.home.contains(x as f32, y as f32) || self.screens.iter().any(glass);
        c.to = if back { None } else { wins::landing(c.win, x, y) };
        self.shown.cargo = Some(c);
        if self.dirty == 0 {
            // Nothing else has changed, so there is no need to look at everything.
            self.aside();
            for s in &mut self.screens {
                if s.haul(&self.st, self.motion, Some(&c), 0).is_err() {
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }
    fn drop_window(&mut self) {
        self.dirty |= topic::VIEW;
        let Some((win, to)) = self.shown.cargo.take().and_then(|c| Some((c.win, c.to?))) else { return };
        if wins::move_to(win, &to) {
            if !self.run.hands_off {
                wins::front(win);
            }
            self.after(Tick::Windows, 200);
        } else {
            self.say(tr("This window stays where it is"), tr("It runs as administrator, so Windows does not let others move it."));
        }
    }

    /// The pointer is at a point of screen `n`, or has left it.
    pub fn point(&mut self, n: usize, at: Option<(f32, f32)>) {
        let win = self.screens[n].input;
        let hit = at.and_then(|(x, y)| self.screens[n].hit(&self.st, x, y)).filter(|(s, _)| self.shown.menu.is_none() || *s == Slot::Menu).map(|(s, p)| (win, s, p));
        self.pointer = at.map(|(x, y)| (win, x, y));
        let over_apps = matches!(hit, Some((_, Slot::Bar(Island::Apps), _)));
        let on_isle = |h: &Option<(isize, Slot, Option<Place>)>| matches!(h, Some((_, Slot::Bar(Island::Pill), _)));
        if self.st.alone() && on_isle(&hit) {
            // Resting, not passing: a pointer that keeps moving starts the wait again.
            let still = matches!((self.isle_rest, at), (Some(a), Some(b)) if (a.0 - b.0).hypot(a.1 - b.1) < 6.0);
            // A notice is there to be read: resting on it holds it, and only a click opens the island.
            let telling = matches!(self.st.pill(), Pill::Volume | Pill::Toast | Pill::Notice | Pill::Shot | Pill::Code);
            if !still && self.shown.panel.is_none() && !telling && self.st.cfg.island.open_hover {
                self.isle_rest = at;
                let ms = self.isle_delay(self.screens[n].m.id);
                self.after(Tick::IsleOpen, ms);
            }
        } else if self.isle_rest.take().is_some() {
            self.cancel(Tick::IsleOpen);
        }
        if hit == self.hover {
            if let (true, Some(at)) = (over_apps, at) {
                self.screens[n].lens_to(&self.st, at);
            }
            return;
        }
        let was = std::mem::replace(&mut self.hover, hit);
        // Resting on a notice keeps it there.
        let on_pill = |h: &Option<(isize, Slot, Option<Place>)>| matches!(h, Some((_, Slot::Bar(Island::Pill), _)));
        if on_pill(&hit) != on_pill(&was) {
            self.st.notices.hold(on_pill(&hit), crate::state::clock());
        }
        if self.st.alone() && on_isle(&hit) != on_isle(&was) {
            // Resting on the thin line, or leaving the island, changes how it shows.
            if on_isle(&hit) {
                self.isle_pointed = Some(self.screens[n].m.id);
                self.after(Tick::Look, 400);
            }
            self.aside();
        }
        // Another surface than before: that one loses its highlight.
        if let Some((w, slot, _)) = was.filter(|w| hit.is_none_or(|h| (h.0, h.1) != (w.0, w.1))) {
            if let Some(k) = self.index(w) {
                let _ = self.screens[k].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, None));
                if let Slot::Bar(i) = slot {
                    self.screens[k].lift(&self.st, i, false, self.motion);
                }
                if slot == Slot::Bar(Island::Apps) {
                    self.screens[k].magnify(&self.st, None, self.motion);
                }
            }
        }
        if let Some((_, slot, place)) = hit {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
            if let (Slot::Bar(i), true) = (slot, was.is_none_or(|w| (w.0, w.1) != (win, slot))) {
                self.screens[n].lift(&self.st, i, true, self.motion);
            }
            if over_apps && !matches!(was, Some((w, Slot::Bar(Island::Apps), _)) if w == win) {
                self.screens[n].magnify(&self.st, at, self.motion);
            }
        }
        let spot = hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).map(|(s, _)| s.clone());
        win::text_cursor(spot.as_ref().is_some_and(|s| s.role == Role::Field));
        // Pointing chooses in the switcher only after the cursor has moved, and never where the cards travel when
        // another is chosen: the card under the pointer would change at once.
        let still = matches!(self.st.cfg.general.alt_tab_style, SwitchStyle::Grid | SwitchStyle::Fan);
        if let (Some(What::Switcher), Some(Act::Window(w)), true) = (self.panel(), spot.as_ref().map(|s| &s.act), still) {
            if self.switch_cursor.is_none() {
                if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.selected) {
                    self.st.selected = i;
                    self.dirty |= topic::VIEW;
                }
            }
        }
        self.previews(hit, spot.map(|s| (s.act, s.tip)));
    }

    /// Tooltips, and pictures of an app's windows when pointing at it.
    fn previews(&mut self, hit: Option<(isize, Slot, Option<Place>)>, spot: Option<(Act, Option<String>)>) {
        self.hide_tip();
        // Whoever has just called the bar is still looking for something, not pointing at it.
        let calling = self.revealed.is_some() && self.screens.iter().any(|s| self.at_edge(s));
        let rest = if calling { 1000 } else { 450 };
        let windows = match &spot {
            Some((Act::App(id), _)) if self.st.cfg.bar.previews && matches!(hit, Some((_, Slot::Bar(_), _))) => {
                self.st.tasks.iter().find(|t| t.id == *id).filter(|t| !t.windows.is_empty()).map(|t| t.id.clone())
            }
            _ => None,
        };
        if self.soft {
            let over_it = matches!(hit, Some((_, s, _)) if s == Slot::Pop || matches!(s, Slot::Bar(i) if self.panel().and_then(|w| crate::overlay::panel_owner(&self.st, w)) == Some(i)));
            match (&windows, self.panel()) {
                (Some(a), Some(What::Windows(b))) if a == b => self.cancel(Tick::Unhover),
                // From one app to the next without waiting.
                (Some(_), Some(What::Windows(_))) => {
                    self.cancel(Tick::Unhover);
                    self.after(Tick::Tip, 60);
                }
                _ if over_it => self.cancel(Tick::Unhover),
                _ => self.after(Tick::Unhover, 260),
            }
            if windows.is_none() && spot.as_ref().is_some_and(|s| s.1.is_some()) {
                self.after(Tick::Tip, rest);
            }
        } else if self.shown.panel.is_none() && matches!(spot, Some((Act::Open(What::Shot), _))) {
            // Long enough for a pointer that only passes by.
            self.after(Tick::Tip, 140);
        } else if windows.is_some() && self.shown.panel.is_none() || windows.is_none() && spot.is_some_and(|s| s.1.is_some()) {
            self.after(Tick::Tip, rest);
        }
    }
    fn hide_tip(&mut self) {
        self.cancel(Tick::Tip);
        if self.shown.tip.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// The pointer has rested on something long enough.
    pub fn show_tip(&mut self) {
        let Some((win, slot, Some(place))) = self.hover else { return };
        let Some(n) = self.index(win) else { return };
        if !matches!(self.grab, Grab::None) || self.shown.menu.is_some() {
            return;
        }
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        let mon = self.screens[n].m.id;
        if let (Act::App(id), Slot::Bar(_), true) = (&s.act, slot, self.st.cfg.bar.previews) {
            if self.st.tasks.iter().any(|t| t.id == *id && !t.windows.is_empty()) {
                if self.soft || self.shown.panel.is_none() {
                    self.open_soft(What::Windows(id.clone()), mon, r);
                }
                return;
            }
        }
        if matches!(s.act, Act::Open(What::Shot)) && self.shown.panel.is_none() {
            return self.open_soft(What::Shot, mon, r);
        }
        if matches!((&s.act, slot), (Act::App(_), Slot::Bar(_))) && !self.st.cfg.bar.labels {
            return;
        }
        if let Some(t) = s.tip.filter(|t| !t.is_empty()) {
            if self.soft {
                self.close(false);
            }
            self.shown.tip = Some(Panel { what: What::Tip(t), monitor: mon, from: r });
            self.dirty |= topic::VIEW;
        }
    }

    fn press(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            // Any other button means "never mind".
            win::capture(None);
            return self.let_go();
        }
        let (x, y) = self.screens[n].point(x, y);
        self.point(n, Some((x, y)));
        self.hide_tip();
        self.show_focus(None);
        let hit = self.screens[n].hit(&self.st, x, y);
        if self.shown.menu.is_some() && !matches!(hit, Some((Slot::Menu, _))) {
            self.leave_menu();
            // The menu was in the way of whatever is under it: this click only closed it.
            return;
        }
        let Some((slot, place)) = hit else { return };
        // The first click of a double click may already have opened the card: the second lands on it.
        if button == Button::Left && slot == Slot::Bar(Island::Pill) && self.screens[n].own_isle().is_some() && self.isle_double(n, x, y) {
            return;
        }
        let Some((spot, r)) = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.clone(), r)) else {
            // On an empty part of the bar the right button still means the bar's menu.
            if self.is_island(n, slot) && button == Button::Right {
                self.open_menu(What::Menu(Menu::Bar), self.screens[n].m.id, x, y);
            } else {
                self.set_field(self.home_field());
            }
            return;
        };
        let place = place.unwrap();
        // A tray right-click hands focus over on release, after the click is confirmed.
        if button != Button::Right || !matches!(spot.alt, Act::TrayMenu(_)) {
            self.resume_tray_input(h);
        }
        // Using a panel that opened by itself makes it stay, and gives it the keyboard.
        if self.soft && button == Button::Left && matches!(spot.act, Act::Field(_)) {
            self.keep_open(h);
        }
        win::capture(Some(h));
        self.grab = match (&spot.act, button) {
            (Act::Slide(s), Button::Left) => {
                let thick = spot.r.h > 26.0;
                self.slide(s, r, thick, x);
                Grab::Slide(s.clone(), r, thick)
            }
            (Act::Field(f), Button::Left) => {
                self.set_field(Some(*f));
                self.place_caret(n, slot, *f, x, win::held(VK_SHIFT));
                Grab::Text(*f, slot)
            }
            _ => {
                if button == Button::Left && matches!(slot, Slot::Bar(_)) {
                    self.squeeze(n, slot, true);
                }
                self.feel(n, slot, place, Some((x, y)));
                Grab::Press { win: h, slot, place, label: spot.label.clone(), button, x, y, drag: spot.drag.clone(), take: spot.take }
            }
        };
    }
    /// What was pressed gives way and lights up at that point; `None` when it is let go.
    fn feel(&mut self, n: usize, slot: Slot, place: Place, at: Option<(f32, f32)>) {
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            s.page.press(cx, place, at.map(|(x, y)| (x - s.rect.x, y - s.rect.y)))?;
            match s.page.spot(place).and_then(|p| p.pic.as_ref()) {
                Some(key) => s.page.poke(cx, key, if at.is_some() { Poke::Down } else { Poke::Up }),
                None => Ok(()),
            }
        });
    }
    /// A panel that has grown out of an island takes its place, but is not the bar.
    fn is_island(&self, n: usize, slot: Slot) -> bool {
        matches!(slot, Slot::Bar(_)) && matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(_)))
    }
    /// The glass gives way a little under the finger.
    fn squeeze(&mut self, n: usize, slot: Slot, down: bool) {
        let on = if down { self.motion.feedback() } else { self.motion.bounce() };
        let island = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(i)) if *i != Island::Apps);
        // Letting go always counts, whatever the island has become since.
        if !down || island && !self.motion.reduced {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |_, s| s.glass.press(down, on));
        }
    }

    fn release(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            self.moved(h, x, y);
        }
        let (x, y) = self.screens[n].point(x, y);
        let monitor = self.screens[n].m.id;
        let grab = std::mem::replace(&mut self.grab, Grab::None);
        win::capture(None);
        match grab {
            Grab::Press { win, slot, place, label, button: b, .. } if win == h && b == button => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
                let hit = self.screens[n].hit(&self.st, x, y);
                let Some((spot, from)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
                // The page may have changed in the meantime; then this is a different button.
                if hit != Some((slot, Some(place))) || spot.label != label {
                    return;
                }
                let at = At { monitor, slot, from, x, y };
                match button {
                    Button::Left => self.act(spot.act, at),
                    Button::Right => {
                        // The menu is about this one, so the card next to the results should be too.
                        if let Act::Result(i) = spot.act {
                            self.st.selected = i;
                            self.dirty |= topic::SEARCH;
                        }
                        let act = match (&spot.alt, slot) {
                            (Act::None, _) if self.is_island(n, slot) => Act::Open(What::Menu(Menu::Bar)),
                            (Act::TrayMenu(i), _) if win::held(VK_SHIFT) => {
                                let Some(icon) = self.st.tray.get(*i) else { return };
                                let pid = smooth_platform::tray::owner_pid(icon);
                                let end = (pid != 0 && !wins::is_shell(pid)).then_some(pid);
                                Act::Open(What::Menu(Menu::Tray(end, icon.pin_key.clone())))
                            }
                            _ => spot.alt,
                        };
                        self.act(act, at);
                    }
                    Button::Middle => match spot.act {
                        Act::App(id) if slot == Slot::Bar(Island::Apps) && self.st.cfg.bar.middle_click_closes => self.act(Act::CloseApp(id), at),
                        Act::App(id) => self.act(Act::NewWindow(id), at),
                        Act::Window(w) => self.act(Act::CloseWindow(w), at),
                        _ => {}
                    },
                }
            }
            Grab::Press { slot, place, .. } => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::App(id, _) => self.drop_app(n, &id),
            Grab::Island(..) => {
                self.shown.held = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Window => self.drop_window(),
            Grab::Tray(key) => self.drop_tray(n, &key, x, y),
            Grab::Tab(_) | Grab::Isle | Grab::Tile(_) => self.dirty |= topic::VIEW,
            _ => {}
        }
        // What was pressed may have taken the bar off this screen.
        if let Some(n) = self.screens.iter().position(|s| s.m.id == monitor) {
            self.point(n, Some((x, y)));
        }
    }
    /// The button was released where we could not see it.
    pub fn let_go(&mut self) {
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::None => {}
            Grab::Press { win, slot, place, .. } => {
                if let Some(n) = self.index(win) {
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                } else if self.settings_window() == Some(win) {
                    self.unpress(place);
                }
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::App(id, win) => {
                if let Some(n) = self.index(win) {
                    self.drop_app(n, &id);
                }
            }
            Grab::Island(..) => {
                self.shown.held = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Window => {
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Text(..) | Grab::Tab(_) | Grab::Isle | Grab::Tile(_) | Grab::Tray(_) => {}
        }
    }

    pub fn slide(&mut self, s: &Slide, r: Rect, thick: bool, x: f32) {
        let v = if thick { (x - r.x - r.h / 2.0) / (r.w - r.h) } else { (x - r.x) / r.w };
        self.slide_to(s, v.clamp(0.0, 1.0));
    }
    pub fn slide_to(&mut self, s: &Slide, v: f32) {
        match s {
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
                (self.st.sound.volume, self.st.sound.muted) = (v, false);
                let _ = self.to.audio.send(audio::Cmd::Volume(v));
                self.dirty |= topic::SOUND;
            }
            Slide::App(exe) => {
                for x in self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe) {
                    x.volume = v;
                }
                let _ = self.to.audio.send(audio::Cmd::Session(exe.clone(), v));
                self.dirty |= topic::SOUND;
            }
            Slide::Brightness(m) => {
                for x in self.st.screens.iter_mut().filter(|x| x.monitor == *m) {
                    x.level = v;
                }
                let _ = self.to.light.send(smooth_platform::power::Cmd::Set(*m, v));
                self.dirty |= topic::SOUND;
            }
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                    self.dirty |= topic::MEDIA;
                }
            }
            Slide::Feature(id) => self.slide_feature(id, v),
            Slide::Preview => {
                let p = &mut self.st.preview;
                (p.position, p.at) = (SONGS[p.song % SONGS.len()].2 * v as f64, Instant::now());
                self.dirty |= topic::VIEW;
            }
        }
    }
    pub fn slide_end(&mut self, s: &Slide) {
        // A song is moved once, when the finger lifts.
        if let (Slide::Seek, Some(t)) = (s, &self.st.track) {
            if let Some(m) = &self.to.media {
                let _ = m.send(smooth_platform::media::Cmd::Seek(t.position));
            }
        }
    }

    /// An app button follows the pointer along the bar, down it on the left or right (T3).
    fn drag_app(&mut self, n: usize, x: f32, y: f32) {
        let Grab::App(id, _) = &self.grab else { return };
        let id = id.clone();
        let scale = self.screens[n].scale;
        let edge = self.screens[n].edge(&self.st);
        let down = edge.upright();
        let along = smooth_core::taskbar::along(edge, x, y);
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| {
            s.page.held = Some(id.clone());
            s.page.carry(&id, along - if down { s.rect.y } else { s.rect.x }, down, scale)
        });
        // The others make room.
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Apps)) else { return };
        let centres: Vec<(String, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.clone()?, if down { p.r.cy() + s.rect.y } else { p.r.cx() + s.rect.x }))).collect();
        let Some(from) = centres.iter().position(|c| c.0 == id) else { return };
        let to = drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, along);
        if to != from {
            let place = |st: &State, k: &str| st.order.iter().position(|o| o == k);
            if let (Some(a), Some(b)) = (place(&self.st, &id), place(&self.st, &centres[to].0)) {
                move_item(&mut self.st.order, a, b);
                self.windows();
            }
        }
    }
    fn drop_app(&mut self, n: usize, _id: &str) {
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| s.page.held = None);
        self.dirty |= topic::APPS;
        let pins: Vec<String> = self.st.order.iter().filter(|o| self.st.pins().contains(o)).cloned().collect();
        if pins != self.st.pins() {
            self.set(|c| c.bar.pins = Some(pins));
        }
    }
    /// A tab of the open card follows the pointer along the tab row; the others make room.
    fn drag_tab(&mut self, n: usize, x: f32) {
        let Grab::Tab(t) = self.grab else { return };
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Pill)) else { return };
        let centres: Vec<(usize, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.as_ref()?.strip_prefix("tab:")?.parse().ok()?, p.r.cx() + s.rect.x))).collect();
        let me = smooth_core::config::CardTab::ALL.iter().position(|x| *x == t).unwrap_or(0);
        let Some(from) = centres.iter().position(|c| c.0 == me) else { return };
        let to = smooth_core::layout::drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, x);
        if to == from {
            return;
        }
        let other = smooth_core::config::CardTab::ALL[centres[to].0];
        let mut tabs = self.st.cfg.island.tabs.clone();
        if let (Some(a), Some(b)) = (tabs.iter().position(|x| *x == t), tabs.iter().position(|x| *x == other)) {
            smooth_core::layout::move_item(&mut tabs, a, b);
            self.set(|c| c.island.tabs = tabs);
            self.dirty |= topic::VIEW;
        }
    }
    /// A widget of the open card follows the pointer: it takes the place of the tile nearest to it.
    fn drag_tile(&mut self, n: usize, x: f32, y: f32) {
        let Grab::Tile(from) = self.grab else { return };
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Pill)) else { return };
        let tiles: Vec<(usize, f32, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.as_ref()?.strip_prefix("widget:")?.parse().ok()?, p.r.cx() + s.rect.x, p.r.cy() + s.rect.y))).collect();
        let Some(to) = tiles.iter().min_by(|a, b| (a.1 - x).hypot(a.2 - y).total_cmp(&(b.1 - x).hypot(b.2 - y))).map(|t| t.0) else { return };
        if to != from {
            self.set(|c| c.widgets.reorder(from, to));
            self.grab = Grab::Tile(to);
            self.dirty |= topic::VIEW;
        }
    }
    /// The island on its own, held and moved: it goes to the place nearest the pointer, along its edge or to
    /// another one.
    fn drag_isle(&mut self, n: usize, x: f32, y: f32) {
        let ctx = self.screens[n].ctx;
        let to = smooth_core::island::spot_at(ctx.w, ctx.h, x, y);
        if to != self.st.cfg.island.position {
            self.set(|c| c.island.position = to);
        }
    }
    /// A second click on the island on its own, soon and close to the first, puts it back where it starts.
    fn isle_double(&mut self, n: usize, x: f32, y: f32) -> bool {
        let now = Instant::now();
        let soon = smooth_platform::tray::double_click_time();
        if let Some((t, px, py)) = self.isle_click.take() {
            if now.duration_since(t) <= soon && (x - px).hypot(y - py) < 6.0 {
                let d = smooth_core::config::IslandCfg::default();
                if self.shown.panel.is_some() {
                    self.close(false);
                }
                self.set(|c| (c.island.position, c.island.corner_gap, c.island.side_height) = (d.position, d.corner_gap, d.side_height));
                self.dirty |= topic::VIEW;
                return true;
            }
        }
        if self.is_island(n, Slot::Bar(Island::Pill)) {
            self.isle_click = Some((now, x, y));
        }
        false
    }
    fn drag_island(&mut self, n: usize, i: Island, x: f32, y: f32) {
        let edge = self.screens[n].edge(&self.st);
        let along = |r: smooth_core::Rect| smooth_core::taskbar::along(edge, r.cx(), r.cy());
        let me = smooth_core::taskbar::along(edge, x, y);
        self.shown.held = Some((i, me));
        self.dirty |= topic::VIEW;
        // The first island past the pointer along the bar comes after it.
        let next = self.screens[n].bar.iter().filter(|b| b.0 != i && along(b.1.rect) > me).min_by(|a, b| along(a.1.rect).total_cmp(&along(b.1.rect))).map(|b| b.0);
        let mut order = self.st.cfg.bar.order.clone();
        order.retain(|o| *o != i);
        let at = next.and_then(|k| order.iter().position(|o| *o == k)).unwrap_or(order.len());
        order.insert(at, i);
        if order != self.st.cfg.bar.order {
            self.set(|c| c.bar.order = order);
        }
    }

    fn wheel(&mut self, h: isize, delta: i32, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let (x, y) = self.screens[n].point(x, y);
        let Some((slot, _)) = self.screens[n].hit(&self.st, x, y) else { return };
        let isle = slot == Slot::Bar(Island::Pill) && self.screens[n].own_isle().is_some();
        // Over the island on its own the wheel can be turned round (I7).
        let delta = if isle && self.st.cfg.island.reverse_wheel { -delta } else { delta };
        let card = self.screens[n].surface(slot).filter(|s| isle && s.what == What::Home).map(|s| crate::views::home::wheel_at(&self.st, y - s.rect.y));
        // Over the song on the bar, the wheel is the volume too (T19).
        let song = slot == Slot::Bar(Island::Widgets)
            && self.screens[n]
                .hit(&self.st, x, y)
                .and_then(|(_, p)| self.screens[n].spot(slot, p?))
                .is_some_and(|(s, _)| matches!(s.act, Act::Toggle(What::Home) | Act::Media(_) | Act::Slide(Slide::Seek)));
        let bar = song || matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(Island::Pill | Island::Quick)));
        if matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(Island::Lang))) {
            self.turned += delta;
            let steps = self.turned / 120;
            if steps != 0 {
                self.turned -= steps * 120;
                self.next_lang(-steps.signum());
            }
            return;
        }
        if card == Some(crate::views::home::Wheel::Tabs) {
            self.turned += delta;
            let steps = self.turned / 60;
            if steps != 0 {
                self.turned -= steps * 60;
                // Down goes on to the next tab.
                self.card_step(-steps.signum());
            }
            return;
        }
        if bar || card == Some(crate::views::home::Wheel::Volume) {
            // Fine wheels send many small steps.
            self.turned += delta;
            let steps = self.turned / 60;
            if steps != 0 {
                self.turned -= steps * 60;
                self.volume(steps);
            }
            return;
        }
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let what = s.what.clone();
            // The highlight does not walk down the rows as they pass, like a selection would: it waits for the
            // pointer to move, as in Windows and the browser.
            s.page.hover(cx, None)?;
            s.page.scroll(cx, &what, -delta as f32 / 120.0 * NOTCH)
        });
        self.hover = None;
        self.point_clip();
    }
    /// Louder or quieter, and show how much.
    pub fn volume(&mut self, steps: i32) {
        let _ = self.to.audio.send(audio::Cmd::Step(steps));
        self.st.sound.volume = (self.st.sound.volume + steps as f32 / 100.0).clamp(0.0, 1.0);
        if steps > 0 {
            self.st.sound.muted = false;
        }
        self.volume_shown();
    }
    /// A lock key was let go: say how it is now, as Windows has it (I14).
    fn lock_key(&mut self, vk: u16) {
        if !self.st.cfg.notices.locks {
            return;
        }
        let on = smooth_core::notices::lock_on(keys::lock_state(vk));
        let text = match (vk, on) {
            (0x14, true) => tr("Caps Lock on"),
            (0x14, false) => tr("Caps Lock off"),
            (0x90, true) => tr("Num Lock on"),
            (0x90, false) => tr("Num Lock off"),
            (_, true) => tr("Scroll Lock on"),
            (_, false) => tr("Scroll Lock off"),
        };
        self.st.tell(smooth_core::notices::Notice::with(smooth_core::notices::Kind::Lock, "", text, Some(if on { 1.0 } else { 0.0 }), crate::state::Said::Plain));
        crate::uia::announce(self, text);
        self.dirty |= topic::PILL;
    }
    pub fn volume_shown(&mut self) {
        let v = if self.st.sound.muted { 0.0 } else { self.st.sound.volume };
        let device = self.st.sound.device.clone();
        self.st.tell(smooth_core::notices::Notice::with(smooth_core::notices::Kind::Volume, &device, "", Some(v), crate::state::Said::Plain));
        self.dirty |= topic::SOUND | topic::PILL;
    }

    // Text.

    /// The field that has the caret when nothing else does.
    fn home_field(&self) -> Option<Field> {
        match self.panel()? {
            What::Start => Some(Field::Search),
            What::Clips => Some(Field::Clips),
            _ => None,
        }
    }
    pub fn set_field(&mut self, f: Option<Field>) {
        if self.st.field == f {
            return;
        }
        self.commit_field();
        self.st.field = f;
        if let Some(f) = f {
            self.st.drafts.entry(f).or_default();
        }
        self.dirty |= topic::EDIT;
    }
    fn place_caret(&mut self, n: usize, slot: Slot, f: Field, x: f32, select: bool) {
        let Some((left, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f).map(|(r, q)| (r.x + s.rect.x, q))) else { return };
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let shown = if f == Field::WifiPassword { "•".repeat(t.len()) } else { t.text.clone() };
        t.place(sh.char_at(&shown, size, 400, x - left), select);
        self.dirty |= topic::EDIT;
    }
    /// Typing into a field; `true` when it changed the text.
    pub fn edit_key(&mut self, f: Field, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let host = self.link_host();
        let t = self.st.drafts.entry(f).or_default();
        let before = t.text.clone();
        match k {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X | VK_INSERT if ctrl => {
                let s = t.selected();
                // A password is never copied out.
                if !s.is_empty() && f != Field::WifiPassword {
                    clipboard::write(host, &clipboard::Clip::Text(s));
                    if k == VK_X {
                        t.insert("");
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(clipboard::Clip::Text(s)) = clipboard::read(host) {
                    t.insert(&s);
                }
            }
            _ => return false,
        }
        self.dirty |= topic::EDIT;
        self.st.drafts[&f].text != before
    }
    pub fn typed(&mut self, c: char) {
        if c.is_control() || win::held(VK_CONTROL) && !win::held(VK_MENU) {
            return;
        }
        if self.shown.menu.is_some() {
            return;
        }
        if self.st.field.is_none() {
            self.set_field(self.home_field());
        }
        let Some(f) = self.st.field else { return };
        self.show_focus(None);
        self.st.drafts.entry(f).or_default().insert(c.encode_utf8(&mut [0; 4]));
        self.dirty |= topic::EDIT;
        self.edited(f);
    }
    /// The text of a field is different now.
    pub fn edited(&mut self, f: Field) {
        match f {
            Field::Search => {
                (self.st.results, self.st.selected) = (crate::search::results(&self.st, self.st.draft(f)), 0);
                self.later(Tick::Files, 120);
                self.dirty |= topic::SEARCH;
            }
            Field::Town => self.later(Tick::Towns, 350),
            Field::Filter => self.filter_switcher(),
            Field::Clips => self.first_clip(),
            Field::Settings => {
                self.st.mark = None;
                self.dirty |= topic::VIEW;
            }
            Field::Widget(n) => self.widget_typed(n),
            _ => {}
        }
    }

    // The keyboard.

    fn key_down(&mut self, k: u16) {
        let k = VIRTUAL_KEY(k);
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        if self.shown.panel.is_none() && self.shown.menu.is_none() && !self.desk_typing() {
            return;
        }
        if self.record_key(k) {
            return;
        }
        let menu = self.shown.menu.is_some();
        let searching = self.panel() == Some(&What::Start) && !self.st.draft(Field::Search).trim().is_empty();
        match k {
            VK_ESCAPE if menu => return self.leave_menu(),
            VK_ESCAPE => {
                match self.st.field {
                    Some(f) if !self.st.draft(f).is_empty() && matches!(f, Field::Search | Field::Filter | Field::Clips) => {
                        self.st.drafts.insert(f, TextBox::default());
                        self.dirty |= topic::EDIT;
                        self.edited(f);
                    }
                    Some(Field::WifiPassword) => {
                        self.set_field(None);
                        self.forget_password();
                        self.dirty |= topic::VIEW;
                    }
                    _ => self.close(true),
                }
                return;
            }
            _ if self.clips_key(k, ctrl) => return,
            // The tabs of the open card on its own: Ctrl and a number, or Ctrl+Tab for the next one.
            VK_TAB if ctrl && !menu && self.st.alone() && self.panel() == Some(&What::Home) => return self.card_step(if shift { -1 } else { 1 }),
            k if ctrl && !menu && self.st.alone() && self.panel() == Some(&What::Home) && (0x31..=0x38).contains(&k.0) => {
                if let Some(t) = crate::views::home::card_tabs(&self.st).get((k.0 - 0x31) as usize) {
                    self.card_to(*t);
                }
                return;
            }
            VK_TAB => return self.step(if shift { -1 } else { 1 }),
            VK_UP | VK_DOWN if menu => return self.step(if k == VK_UP { -1 } else { 1 }),
            VK_UP | VK_DOWN if searching && self.focus.is_none() => {
                let n = self.st.results.len().min(crate::views::start::ROWS);
                if n > 0 {
                    self.st.selected = (self.st.selected + if k == VK_UP { n - 1 } else { 1 }) % n;
                    self.dirty |= topic::SEARCH;
                }
                return;
            }
            VK_RETURN if self.focus.is_none() => {
                if searching {
                    let hit = self.st.results.get(self.st.selected).cloned();
                    if let Some(h) = hit {
                        let admin = h.more.iter().find(|m| ctrl && matches!(m.2, Act::Admin(_))).map(|m| m.2.clone());
                        self.act(admin.unwrap_or(h.act), self.keyboard());
                    }
                } else if let Some(f) = self.st.field {
                    self.submit(f);
                } else if let Some(What::Welcome(n)) = self.panel() {
                    let next = if *n < 2 { Act::Open(What::Welcome(n + 1)) } else { Act::Close };
                    self.act(next, self.keyboard());
                }
                return;
            }
            VK_RETURN | VK_SPACE if self.focus.is_some() => return self.press_focus(false),
            VK_APPS | VK_F10 if (k == VK_APPS || shift) && !menu => return self.press_focus(true),
            _ => {}
        }
        if let (Some(f), None) = (self.st.field, self.focus) {
            if self.edit_key(f, k, ctrl, shift) {
                self.edited(f);
            }
            if !matches!(k, VK_UP | VK_DOWN) {
                return;
            }
        }
        match k {
            VK_LEFT | VK_RIGHT if self.nudge(if k == VK_LEFT { -0.05 } else { 0.05 }) => {}
            VK_LEFT => self.go(-1.0, 0.0),
            VK_RIGHT => self.go(1.0, 0.0),
            VK_UP => self.go(0.0, -1.0),
            VK_DOWN => self.go(0.0, 1.0),
            _ => {}
        }
    }
    /// An action started from the keyboard happens on the open panel.
    pub fn keyboard(&self) -> At {
        let monitor = self.shown.panel.as_ref().map_or(self.st.monitor, |p| p.monitor);
        let r = self.screens.iter().find(|s| s.m.id == monitor).and_then(|s| s.island(Island::Pill)).unwrap_or_default();
        At { monitor, slot: Slot::Pop, from: r, x: r.cx(), y: r.y }
    }
    /// The surface that has the keyboard.
    pub fn front(&self) -> Option<(usize, Slot)> {
        let p = self.shown.menu.as_ref().or(self.shown.panel.as_ref())?;
        let n = self.screens.iter().position(|s| s.m.id == p.monitor)?;
        let slot = [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().find(|s| self.screens[n].surface(*s).is_some());
        Some((n, slot.or_else(|| crate::overlay::grows_from(&self.st, &p.what).map(Slot::Bar))?))
    }
    /// Move the focus along the reading order.
    fn step(&mut self, by: isize) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all = s.page.order();
        if all.is_empty() {
            return;
        }
        let now = self.focus.filter(|f| f.1 == slot).and_then(|f| all.iter().position(|p| *p == f.2));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by < 0 => all.len() - 1,
            // From a field to what comes after it.
            None => {
                let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Field(g)) if *g == f)));
                field.map_or(0, |i| (i + 1) % all.len())
            }
        };
        self.focus_on(n, slot, all[next]);
    }
    /// Move the focus to the nearest place in a direction.
    fn go(&mut self, dx: f32, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<(Place, Rect)> = s.page.order().into_iter().filter_map(|p| Some((p, s.page.place(p)?))).collect();
        let here = match self.focus.filter(|f| f.1 == slot).and_then(|f| s.page.place(f.2)) {
            Some(r) => r,
            None => match self.st.field.and_then(|f| s.page.edit(f)) {
                Some((r, _)) => r,
                None => return self.step(1),
            },
        };
        let best = all
            .into_iter()
            .filter_map(|(p, r)| {
                let (ox, oy) = (r.cx() - here.cx(), r.cy() - here.cy());
                let (along, across) = if dx != 0.0 { (ox * dx, (oy.abs() - (r.h + here.h) / 2.0).max(0.0)) } else { (oy * dy, (ox.abs() - (r.w + here.w) / 2.0).max(0.0)) };
                let edge = if dx != 0.0 { along - (r.w + here.w) / 2.0 } else { along - (r.h + here.h) / 2.0 };
                (edge > -4.0 && along > 1.0).then(|| (p, edge.max(0.0) + across * 3.0 + if dx != 0.0 { oy.abs() } else { ox.abs() } * 0.2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((p, _)) = best {
            self.focus_on(n, slot, p);
        }
    }
    fn focus_on(&mut self, n: usize, slot: Slot, p: Place) {
        let act = self.screens[n].spot(slot, p).map(|s| s.0.act.clone());
        if let Some(Act::Field(f)) = act {
            // A field shows its own caret.
            self.show_focus(None);
            self.set_field(Some(f));
            return;
        }
        if self.st.field.is_some() && self.st.field != self.home_field() {
            self.set_field(None);
        }
        self.show_focus(Some((self.screens[n].input, slot, p)));
    }
    pub fn show_focus(&mut self, f: Option<(isize, Slot, Place)>) {
        if f.is_none() && self.focus.is_none() {
            return;
        }
        if let Some((w, slot, _)) = self.focus.filter(|o| f.is_none_or(|n| (n.0, n.1) != (o.0, o.1))) {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), None));
            }
        }
        self.focus = f;
        if let Some((w, slot, p)) = f {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), Some(p)));
                self.focus_name = self.screens[n].spot(slot, p).map(|s| s.0.label.clone()).unwrap_or_default();
            }
        }
        crate::uia::focused(self);
    }
    fn press_focus(&mut self, menu: bool) {
        let Some((w, slot, p)) = self.focus else { return };
        let Some(n) = self.index(w) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, p).map(|(s, r)| (s.clone(), r)) else { return };
        // Shift+F10 opens the normal menu, never the Shift+right click action (End task).
        let act = if menu { s.alt } else { s.act };
        let (x, y) = if matches!(act, Act::Tray(_) | Act::TrayMenu(_)) { r.center_point() } else { (r.x, r.bottom()) };
        self.act(act, At { monitor: self.screens[n].m.id, slot, from: r, x, y });
    }
    /// Arrow keys on a slider change it.
    fn nudge(&mut self, by: f32) -> bool {
        let Some((w, slot, p)) = self.focus else { return false };
        let Some(n) = self.index(w) else { return false };
        let Some((Act::Slide(s), v)) = self.screens[n].spot(slot, p).map(|(s, _)| (s.act.clone(), s.value)) else { return false };
        self.slide_to(&s, (v + by).clamp(0.0, 1.0));
        self.slide_end(&s);
        true
    }
    /// After repainting: places have new numbers or are gone, and pages may be new.
    pub fn check_focus(&mut self) {
        // A list changed under its chrome: a place kept by number would be another control.
        let swapped: Vec<(isize, Slot)> = self.screens.iter_mut().flat_map(|s| s.swapped().into_iter().map(move |slot| (s.input, slot))).collect();
        if let Some((w, slot, p)) = self.focus.filter(|f| swapped.contains(&(f.0, f.1))) {
            // The tab that was pressed is still there, and the keyboard goes on from it.
            let name = self.index(w).and_then(|n| self.screens[n].spot(slot, p)).map(|s| s.0.label.as_str());
            if name != Some(self.focus_name.as_str()) {
                self.show_focus(None);
            }
        }
        if self.hover.is_some_and(|h| swapped.contains(&(h.0, h.1))) {
            self.hover = None;
        }
        if std::mem::take(&mut self.focus_tray) && self.panel() == Some(&What::Quick(Quick::Main)) && self.shown.menu.is_none() {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| first_tray(s.page.order().into_iter().filter_map(|p| Some((p, &s.page.spot(p)?.act)))));
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if let Some((w, slot, p)) = self.focus {
            let there = self.index(w).is_some_and(|n| self.screens[n].spot(slot, p).is_some());
            self.show_focus(there.then_some((w, slot, p)));
        }
        if let (Some((w, x, y)), Grab::None) = (self.pointer, &self.grab) {
            if let Some(n) = self.index(w) {
                let over = self.hover;
                let hit = self.screens[n].hit(&self.st, x, y).map(|(s, p)| (w, s, p));
                if hit == over {
                    if let Some((_, slot, place)) = over {
                        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
                    }
                } else {
                    self.point(n, Some((x, y)));
                }
            }
        }
        if self.st.field.is_some() {
            if let Some((n, slot)) = self.front() {
                let s = &self.screens[n];
                if let Some(r) = s.surface(slot).and_then(|f| Some(f.page.caret()?.offset(f.rect.x, f.rect.y))) {
                    let r = crate::surface::px(r, s.scale);
                    win::caret(s.input, r.x as i32, r.y as i32, r.h as i32);
                }
            }
        }
    }

    // Keys pressed anywhere, from the hook.

    pub fn key(&mut self, k: keys::Key) {
        use keys::Key;
        let toggle = |a: &mut App, w: What| {
            if a.panel() == Some(&w) && !a.soft {
                a.close(true)
            } else {
                a.open(w, Some(a.here()), None)
            }
        };
        match k {
            Key::Win => {
                if self.shown.panel.is_some() && !self.soft && self.panel() != Some(&What::Start) {
                    self.close(true)
                } else {
                    toggle(self, What::Start)
                }
            }
            Key::Search => toggle(self, What::Start),
            Key::Clips => toggle(self, What::Clips),
            Key::Quick => toggle(self, What::Quick(Quick::Main)),
            Key::Tray => {
                self.open(What::Quick(Quick::Main), Some(self.here()), None);
                // The icons only have places once Quick settings has been painted.
                self.focus_tray = true;
            }
            Key::App(n, new) => {
                // Counted along the bar of the main screen, whatever the others show.
                let at = At { monitor: self.st.main, ..self.keyboard() };
                if let Some(id) = self.st.tasks_on(at.monitor).get(n).map(|t| t.id.clone()) {
                    self.act(if new { Act::NewWindow(id) } else { Act::App(id) }, at);
                }
            }
            Key::Notes => {
                let at = self.keyboard();
                self.act(Act::Bell, at);
            }
            // Windows answers the shortcut after it has gone by: look a moment later.
            Key::Language => self.after(crate::app::Tick::Lang, 200),
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Lock(vk) => self.lock_key(vk),
            Key::Mute => {
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.st.sound.muted ^= true;
                self.volume_shown();
            }
            Key::Switch(back) => {
                if self.st.switch.is_empty() {
                    self.windows();
                    self.switch_all = self.st.wins.iter().map(|w| w.hwnd).collect();
                    self.st.switch = self.switch_all.clone();
                    self.st.selected = 0;
                    self.st.drafts.remove(&Field::Filter);
                    // A quick press switches at once, without showing anything.
                    self.after(Tick::Switcher, 90);
                }
                self.choose(if back { -1 } else { 1 });
            }
            Key::SwitchKey(k) => self.switch_key(VIRTUAL_KEY(k)),
            Key::SwitchDone => {
                let to = self.st.switch.get(self.st.selected).copied();
                self.end_switch();
                if let Some(h) = to {
                    wins::activate(h);
                }
            }
        }
    }
    fn choose(&mut self, by: isize) {
        let n = self.st.switch.len();
        if n > 0 {
            self.st.selected = (self.st.selected as isize + by).rem_euclid(n as isize) as usize;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_switcher(&mut self) {
        if keys::SWITCHING.load(Relaxed) && !self.switch_all.is_empty() {
            self.open(What::Switcher, Some(self.here()), None);
        }
    }
    pub fn end_switch(&mut self) {
        self.cancel(Tick::Switcher);
        keys::SWITCHING.store(false, Relaxed);
        self.st.switch.clear();
        self.switch_all.clear();
        if self.panel() == Some(&What::Switcher) {
            self.close(false);
        }
    }
    fn switch_key(&mut self, k: VIRTUAL_KEY) {
        let filter = !self.st.draft(Field::Filter).is_empty();
        match k {
            VK_ESCAPE => return self.end_switch(),
            VK_LEFT => return self.choose(-1),
            VK_RIGHT => return self.choose(1),
            VK_UP | VK_DOWN if self.st.cfg.general.alt_tab_style == SwitchStyle::Grid => return self.go_switcher(if k == VK_UP { -1.0 } else { 1.0 }),
            VK_UP | VK_DOWN => return self.choose(if k == VK_UP { -1 } else { 1 }),
            VK_DELETE => {
                if let Some(h) = self.st.switch.get(self.st.selected).copied() {
                    wins::close(h);
                    self.st.wins.retain(|x| x.hwnd != h);
                    self.st.switch.retain(|x| *x != h);
                    self.switch_all.retain(|x| *x != h);
                    self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                    self.dirty |= topic::ALL;
                }
                return;
            }
            VK_RETURN => return self.key(keys::Key::SwitchDone),
            VIRTUAL_KEY(0x31..=0x39) if !filter => {
                let i = (k.0 - VK_1.0) as usize;
                if i < self.st.switch.len() {
                    self.st.selected = i;
                    self.key(keys::Key::SwitchDone);
                }
                return;
            }
            VK_BACK => self.st.drafts.entry(Field::Filter).or_default().delete(Move::Left),
            _ => {
                let c = unsafe { char::from_u32(MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) & 0xffff) };
                let Some(c) = c.filter(|c| c.is_alphanumeric() || *c == ' ') else { return };
                self.st.drafts.entry(Field::Filter).or_default().insert(&c.to_lowercase().to_string());
            }
        }
        self.filter_switcher();
    }
    /// One row up or down.
    fn go_switcher(&mut self, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let Some(here) = s.page.out.spots.get(self.st.selected).map(|s| s.r) else { return };
        let best = s.page.out.spots.iter().enumerate().filter(|(_, s)| (s.r.y - here.y) * dy > 1.0).min_by(|a, b| {
            let d = |r: &Rect| (r.y - here.y).abs() * 10.0 + (r.cx() - here.cx()).abs();
            d(&a.1.r).total_cmp(&d(&b.1.r))
        });
        if let Some((i, _)) = best {
            self.st.selected = i;
            self.dirty |= topic::VIEW;
        }
    }
    fn filter_switcher(&mut self) {
        let q = self.st.draft(Field::Filter).trim().to_string();
        let st = &self.st;
        let fits = |h: &isize| {
            let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) else { return false };
            let app = st.owner.get(h).map(|o| st.app_name(o)).unwrap_or_default();
            q.is_empty() || smooth_core::search::score(&q, &app).max(smooth_core::search::score(&q, &w.title)).is_some()
        };
        let v: Vec<isize> = self.switch_all.iter().filter(|h| fits(h)).copied().collect();
        self.st.switch = v;
        self.st.selected = 0;
        self.dirty |= topic::VIEW | topic::EDIT;
        if self.waiting(Tick::Switcher) {
            self.later(Tick::Switcher, 0);
        }
    }

    /// Put a panel that opened by itself under the user's control.
    fn keep_open(&mut self, h: isize) {
        self.soft = false;
        self.cancel(Tick::Unhover);
        if !self.run.hands_off {
            win::focus(h);
        }
    }

    // Dragging from other programs.

    pub fn dragged(&mut self, h: isize, at: Option<(i32, i32)>) {
        let Some(n) = self.index(h) else { return };
        match at {
            Some((x, y)) => {
                self.at_the_edge(n);
                let (x, y) = self.screens[n].point(x, y);
                let on_pill = matches!(self.screens[n].hit(&self.st, x, y), Some((Slot::Bar(Island::Pill), _)));
                // The island grows open where things can be put: the shelf, or else the clipboard list.
                let shelf = self.shelf_on();
                if on_pill && self.shown.panel.is_none() && (shelf || self.st.cfg.home.stash) {
                    (self.st.tab, self.st.day) = (if shelf { Tab::Files } else { Tab::Stash }, self.st.today());
                    if let (m, Some(r)) = (self.screens[n].m.id, self.screens[n].island(Island::Pill)) {
                        self.open_soft(What::Home, m, r);
                    }
                    if shelf {
                        self.show_shelf();
                    }
                }
                self.cancel(Tick::Unhover);
            }
            None => self.after(Tick::Unhover, 350),
        }
    }
    pub fn dropped(&mut self, h: isize, files: Vec<String>, text: Option<String>) {
        use smooth_core::stash::StashKind;
        // Videos dropped on the settings go into the live wallpaper's library.
        if self.window.as_ref().is_some_and(|w| w.hwnd == h) {
            self.add_videos(files);
            return;
        }
        // Onto the shelf, unless the clipboard list is what the island shows.
        let on_clips =
            self.panel() == Some(&What::Home) && if self.st.alone() { crate::views::home::card_tab(&self.st) == Some(smooth_core::config::CardTab::Clips) } else { self.st.tab == Tab::Stash };
        if self.shelf_on() && !on_clips {
            self.shelve(files, text);
        } else if !files.is_empty() {
            self.keep(StashKind::Files(files));
        } else if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
            self.keep(StashKind::Text(t));
        }
        self.after(Tick::Unhover, 1200);
    }
    /// Asked for by a screen reader.
    pub fn asked(&mut self, h: isize, id: usize, what: Ask) {
        let Some((slot, place)) = crate::uia::decode(id) else { return };
        if self.settings_window() == Some(h) {
            return self.window_asked(place, what);
        }
        if self.lyrics_window() == Some(h) {
            return self.lyrics_asked(place);
        }
        let Some(n) = self.index(h) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        match (what, &s.act) {
            (Ask::Focus, _) => self.focus_on(n, slot, place),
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
            _ => self.act(s.act, At { monitor: self.screens[n].m.id, slot, from: r, x: r.x, y: r.bottom() }),
        }
    }

    /// Beside the pointer, far enough for its shadow not to change the colour being picked.
    pub fn cursor_tip(&mut self, text: String, x: i32, y: i32) {
        let id = util::monitor_at(x, y);
        let Some(s) = self.screens.iter().find(|s| s.m.id == id) else { return };
        let (ux, uy) = s.point(x - s.m.x, y - s.m.y);
        let side = if ux + 180.0 > s.ctx.w { -90.0 } else { 90.0 };
        self.shown.picker = Some(Panel { what: What::Tip(text), monitor: id, from: rect(ux + side - 20.0, uy + 10.0, 40.0, 20.0) });
        self.dirty |= topic::VIEW;
    }
}

fn first_tray<'a>(mut spots: impl Iterator<Item = (Place, &'a Act)>) -> Option<Place> {
    spots.find_map(|(p, a)| matches!(a, Act::Tray(_)).then_some(p))
}

fn pointer_moved(origin: &mut Option<(i32, i32)>, at: (i32, i32)) -> bool {
    match *origin {
        Some(start) if (at.0 - start.0).abs().max((at.1 - start.1).abs()) <= 4 => false,
        Some(_) => {
            *origin = None;
            true
        }
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_b_skips_controls_and_hidden_icons() {
        let controls = [(Place::Chrome(0), &Act::Wifi(true))];
        assert_eq!(first_tray(controls.into_iter()), None);
        let icons = [(Place::Chrome(1), &Act::Tray(3)), (Place::Chrome(2), &Act::Tray(6))];
        assert_eq!(first_tray(controls.into_iter().chain(icons)), Some(Place::Chrome(1)));
    }

    #[test]
    fn switcher_ignores_still_cursor_until_it_moves() {
        let mut origin = Some((500, 300));
        assert!(!pointer_moved(&mut origin, (500, 300)));
        assert!(!pointer_moved(&mut origin, (504, 297)));
        assert_eq!(origin, Some((500, 300)));
        assert!(pointer_moved(&mut origin, (505, 300)));
        assert_eq!(origin, None);
        assert!(pointer_moved(&mut origin, (500, 300)));
    }
}
