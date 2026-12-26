//! The lyrics window (I20): every line, the one being sung strong and the others quiet, scrolled to it with a spring.
//! A click on a line goes there, if the player lets itself be moved.
use crate::state::*;
use crate::ui::{g, Ui};
use smooth_compose::painter::Shared;
use smooth_compose::Align;
use smooth_core::config::MusicBack;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 420.0;
pub const H: f32 = 560.0;
const HEAD: f32 = 64.0;
const SIZE: f32 = 19.0;
const GAP: f32 = 14.0;

/// Where each line lies in the list, and how tall the list is, for a list `w` wide.
pub fn layout(st: &State, sh: &Shared, w: f32) -> (Vec<(f32, f32)>, f32) {
    let Some(s) = st.lyrics_now() else { return (vec![], 0.0) };
    let mut y = 0.0;
    let mut out = vec![];
    for l in &s.lyrics.lines {
        let h = if l.text.is_empty() { SIZE * 0.8 } else { sh.measure(&l.text, SIZE, 700, Some(w)).1.max(SIZE * 1.3) };
        out.push((y, h));
        y += h + GAP;
    }
    (out, y)
}

/// The line being sung, if the lyrics follow the song.
pub fn current(st: &State) -> Option<usize> {
    let s = st.lyrics_now().filter(|s| s.lyrics.synced)?;
    smooth_core::lyrics::current(&s.lyrics.lines, st.lyric_time()?)
}

/// Where the list should be scrolled to, so that the current line sits a third of the way down.
pub fn focus_y(st: &State, sh: &Shared, view: Rect) -> Option<f32> {
    let i = current(st)?;
    let (lines, _) = layout(st, sh, list_width(view));
    let (y, h) = *lines.get(i)?;
    Some((y + h / 2.0 - view.h / 3.0).max(0.0))
}

fn list_width(r: Rect) -> f32 {
    r.w - 56.0
}

/// The list's area in the window.
pub fn list_area(st: &State, ctx: crate::ui::Ctx) -> Rect {
    let _ = st;
    rect(0.0, HEAD, ctx.w, (ctx.h - HEAD).max(40.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    let cover = st.cfg.music.lyrics_back == MusicBack::Cover && st.soft.is_some() && st.track.is_some();
    if cover {
        ui.out.soft = Some((a, 0.0));
    } else {
        ui.p.fill(a, 0.0, c.solid);
    }
    let mut head = rect(16.0, 12.0, a.w - 32.0, 40.0);
    // The pin keeps the window above the others.
    let pinned = st.cfg.music.lyrics_pinned;
    let pin = head.cut_right(36.0);
    let s = ui.icon_button(
        pin.center(32.0, 32.0),
        if pinned { g::UNPIN } else { g::PIN },
        if pinned { tr("Stop keeping on top") } else { tr("Keep on top") },
        Act::Feature("island.lyrics_pinned", smooth_core::features::Value::Bool(!pinned)),
    );
    s.role = crate::ui::Role::Toggle(pinned);
    // Timing for this player, in tenths of a second.
    if let Some(t) = &st.track {
        let app = t.app.clone();
        let own = st.cfg.music.lyrics_offsets.iter().find(|(k, _)| k.eq_ignore_ascii_case(&app)).map_or(0.0, |(_, v)| *v);
        let step = |by: f32| {
            let app = app.clone();
            Act::Set(Rc::new(move |cfg: &mut smooth_core::config::Config| {
                let v = cfg.music.lyrics_offsets.entry(app.clone()).or_insert(0.0);
                *v = ((*v + by) * 10.0).round() / 10.0;
            }))
        };
        let later = head.cut_right(32.0);
        ui.icon_button(later.center(30.0, 30.0), g::ADD, tr("Lines sooner"), step(0.1));
        let shown = head.cut_right(46.0);
        ui.center(&format!("{:+.1} s", own), shown, 12.0, 600, if own == 0.0 { c.dim } else { c.text });
        let sooner = head.cut_right(32.0);
        ui.icon_button(sooner.center(30.0, 30.0), g::REMOVE, tr("Lines later"), step(-0.1));
        head.cut_right(6.0);
        match &st.cover {
            Some(k) => ui.p.image(&k.1, head.cut_left(40.0), 9.0, 1.0),
            None => ui.picture(&IconRef::App(t.app.clone()), head.cut_left(40.0).center(32.0, 32.0)),
        }
        head.cut_left(10.0);
        ui.text(&t.title, rect(head.x, head.y + 1.0, head.w, 20.0), 14.0, 600, c.text);
        ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, rect(head.x, head.y + 21.0, head.w, 18.0), 12.0, 400, c.dim);
    }
    let list = list_area(st, ui.ctx);
    let empty = |ui: &mut Ui, text: &str| ui.center(text, list.inset(24.0, 0.0), 14.0, 400, c.dim);
    if !smooth_core::lyrics::allowed(&st.cfg) {
        return empty(ui, tr("Lyrics are off. Switch them on in the settings, on the Island page."));
    }
    let Some(t) = &st.track else { return empty(ui, tr("Nothing is playing")) };
    let Some((key, _)) = st.song() else { return empty(ui, tr("No lyrics are looked for: it is not a song, or has no artist")) };
    let _ = t;
    match st.lyrics_now() {
        Some(s) if s.lyrics.instrumental => empty(ui, tr("This song has no words")),
        Some(s) if s.lyrics.lines.is_empty() => empty(ui, tr("No lyrics for this song")),
        Some(_) => {
            let (_, total) = layout(st, ui.p.shared(), list_width(list));
            ui.out.body = Some((list, total + list.h * 0.6));
        }
        None if st.unsung.as_deref() == Some(key.as_str()) => empty(ui, tr("No lyrics for this song")),
        None => empty(ui, tr("Looking for lyrics…")),
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(s) = st.lyrics_now() else { return };
    let a = ui.p.area();
    let w = list_width(a);
    let (lines, _) = layout(st, ui.p.shared(), w);
    let now = current(st);
    let seek = st.track.as_ref().is_some_and(|t| t.can_seek) && s.lyrics.synced;
    let top = a.h * 0.05;
    for (i, (l, (y, h))) in s.lyrics.lines.iter().zip(lines).enumerate() {
        let r = rect(28.0, top + y, w, h);
        if !ui.p.sees(r) {
            continue;
        }
        let strong = now == Some(i) || !s.lyrics.synced;
        let past = now.is_some_and(|n| i < n);
        let col = if strong {
            c.text
        } else if past {
            c.faint
        } else {
            c.dim
        };
        if l.text.is_empty() {
            ui.p.text("· · ·", r, crate::ui::Ui::style(SIZE * 0.8, 600, col, Align::Left));
            continue;
        }
        let mut style = Ui::style(SIZE, if strong { 700 } else { 500 }, col, Align::Left);
        style.wrap = true;
        ui.p.text(&l.text, r, style);
        if seek {
            let at = (l.at - smooth_core::lyrics::offset(st.cfg.music.lyrics_offset, &st.cfg.music.lyrics_offsets, &st.track.as_ref().map_or(String::new(), |t| t.app.clone()))).max(0.0);
            let spot = ui.spot(r.inset(-8.0, -4.0), &l.text, 10.0, Act::Media(smooth_platform::media::Cmd::Seek(at)));
            spot.detail = tr("Go to this line").into();
        }
    }
}
