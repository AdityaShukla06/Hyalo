//! What each widget looks like. One function per kind draws it into any rectangle: a tile of the island card, a
//! card or bare lettering on the desktop, a picture in the gallery. Sizes come from `smooth_core::widgets`.
use super::bar::{degrees, load_color, percent, sky_glyph, speed};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::color::Color;
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::{capital, month, tr, weekday, weekday_short};
use smooth_core::widgets::{self as w, opt, Kind, Look, Widget};
use smooth_core::{rect, Rect};

/// Where a widget is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// A tile on the island card.
    Island,
    /// On the desktop, in its own glass or bare.
    Desk,
    /// A picture in the gallery, from example data.
    Gallery,
}

/// The colours a widget writes in: those of its surface, or on bare wallpaper its own colour.
#[derive(Clone, Copy)]
struct Ink {
    text: Color,
    dim: Color,
    faint: Color,
    accent: Color,
    track: Color,
}
fn ink(ui: &Ui, c: &Widget, host: Host) -> Ink {
    if let Some(s) = ui.st.gadgets.ink.get() {
        return Ink { text: s, dim: s, faint: s, accent: s, track: s.alpha(0.0) };
    }
    let own = Color::parse(c.get(opt::COLOUR));
    if host == Host::Desk && c.look == Look::Bare {
        let t = own.unwrap_or(Color::WHITE);
        return Ink { text: t, dim: t.alpha(0.78), faint: t.alpha(0.55), accent: own.unwrap_or(ui.c.accent), track: t.alpha(0.22) };
    }
    let t = own.unwrap_or(ui.c.text);
    Ink { text: t, dim: ui.c.dim, faint: ui.c.faint, accent: ui.c.accent, track: ui.c.track }
}

/// The room a widget keeps from its edges.
fn pad(r: Rect) -> Rect {
    let p = (r.w.min(r.h) * 0.09).clamp(10.0, 20.0);
    r.inset(p, p)
}

/// Draw one widget in `r`.
pub fn draw(ui: &mut Ui, c: &Widget, r: Rect, host: Host) {
    if host == Host::Desk && c.look == Look::Bare {
        // A soft shadow under the lettering, drawn by the compositor.
        ui.out.shadow = true;
    }
    let k = ink(ui, c, host);
    match c.kind {
        Kind::DayClock => day_clock(ui, c, r, k),
        Kind::Today => today(ui, pad(r), k),
        Kind::Focus => focus(ui, c, pad(r), k),
        Kind::Weather => weather(ui, c, pad(r), k, host),
        Kind::Stats => stats(ui, pad(r), k),
        Kind::Clock => clock(ui, c, pad(r), k),
        Kind::Todo => todo(ui, pad(r), k, host),
        Kind::Photo => photo(ui, c, r, k, host),
        _ => more(ui, c, pad(r), k, host),
    }
}

/// A widget with nothing to show yet says why, and what to do about it.
fn note(ui: &mut Ui, r: Rect, k: Ink, glyph: char, title: &str, sub: &str, act: Option<(&str, Act)>) {
    let small = r.h < 120.0;
    let mut a = r.center(r.w, if small { 56.0 } else { 92.0 } + if act.is_some() { 36.0 } else { 0.0 });
    if !small {
        ui.p.icon(glyph, a.cut_top(30.0), 22.0, k.faint);
        a.cut_top(4.0);
    }
    ui.center(title, a.cut_top(20.0), 13.0, 600, k.dim);
    ui.p.text(sub, a.cut_top(36.0), smooth_compose::TextStyle { size: 11.5, weight: 400, align: Align::Center, color: k.faint, wrap: true });
    if let Some((label, act)) = act {
        let w = ui.p.measure(label, 13.0, 600) + 28.0;
        ui.button(a.cut_top(32.0).center(w.min(r.w), 30.0), None, label, Kind2::Normal, act);
    }
}
use crate::ui::Kind as Kind2;

/// Seconds since 1970 in UTC, from the local time the state keeps.
fn utc_of(st: &State) -> i64 {
    st.now - st.gadgets.offset
}

// W1 Day clock.

fn day_clock(ui: &mut Ui, c: &Widget, r: Rect, k: Ink) {
    let st = ui.st;
    let today = st.today();
    let time = st.clock(minutes(st.now));
    let day = capital(weekday(today.weekday()));
    let date = format!("{} {}", today.d, capital(month(today.m)));
    let h = r.h;
    let p = &ui.p;
    match c.get(opt::STYLE) {
        "day" => {
            // The day of the month large, the rest stacked beside it.
            let n = today.d.to_string();
            let size = h * 0.92;
            let nw = p.shared().lettering_width(&n, size, 700, -0.02);
            let left = rect(r.x, r.y, nw, h);
            p.lettering(&n, left, size, 700, Align::Left, -0.02, None, k.text);
            let mut a = rect(r.x + nw + h * 0.12, r.y + h * 0.16, r.w - nw - h * 0.12, h * 0.68);
            let line = a.h / 3.0;
            ui.text(&capital(month(today.m)), a.cut_top(line), line * 0.72, 600, k.text);
            ui.text(&day, a.cut_top(line), line * 0.56, 400, k.dim);
            ui.text(&time, a.cut_top(line), line * 0.56, 300, k.dim);
        }
        "stacked" => {
            let mut a = r.inset(0.0, h * 0.04);
            let line = a.h / 3.0;
            p.lettering(&day, a.cut_top(line * 1.15), line * 0.95, 700, Align::Left, -0.01, None, k.text);
            p.lettering(&date, a.cut_top(line * 0.92), line * 0.6, 400, Align::Left, 0.0, None, k.dim);
            p.lettering(&time, a, line * 0.6, 300, Align::Left, 0.02, None, k.dim);
        }
        "outline" => {
            let mut a = r;
            let big = a.cut_top(h * 0.72);
            p.lettering(&time, big, h * 0.62, 700, Align::Center, 0.02, Some((h * 0.012).max(1.5)), k.text);
            p.lettering(&format!("{} · {}", day.to_uppercase(), date.to_uppercase()), a, h * 0.1, 500, Align::Center, 0.22, None, k.dim);
        }
        "digits" => {
            let mut a = r;
            let big = a.cut_top(h * 0.74);
            p.lettering(&time, big, h * 0.68, 200, Align::Center, 0.0, None, k.text);
            p.lettering(&format!("{day}, {date}"), a, h * 0.12, 400, Align::Center, 0.04, None, k.dim);
        }
        // Spaced capitals: the day across the middle, the date and the time under it.
        _ => {
            let mut a = r;
            let big = a.cut_top(h * 0.62);
            let up = day.to_uppercase();
            // Narrow screens or long names: smaller, so that the spacing still fits.
            let mut size = h * 0.42;
            while size > 10.0 && p.shared().lettering_width(&up, size, 300, 0.32) > r.w {
                size *= 0.92;
            }
            p.lettering(&up, big, size, 300, Align::Center, 0.32, None, k.text);
            p.lettering(&format!("{}  ·  {}", date.to_uppercase(), time), a, h * 0.11, 500, Align::Center, 0.26, None, k.dim);
        }
    }
}

// W2 Today.

fn today(ui: &mut Ui, r: Rect, k: Ink) {
    let st = ui.st;
    let d = st.today();
    let wide = r.w > r.h * 1.4;
    let tall = r.h > 240.0;
    let mut a = r;
    let mut head = if wide { a.cut_left((a.w * 0.42).min(170.0)) } else { a.cut_top(64.0) };
    let num = d.d.to_string();
    let size = if wide { 44.0 } else { 40.0 };
    let nw = ui.p.shared().lettering_width(&num, size, 600, -0.02);
    let n = if wide { head.cut_top(48.0) } else { head.cut_left(nw + 10.0) };
    ui.p.lettering(&num, n, size, 600, Align::Left, -0.02, None, k.text);
    let (t1, t2) = if wide { (head.cut_top(20.0), head.cut_top(16.0)) } else { (rect(head.x, head.y + 8.0, head.w, 22.0), rect(head.x, head.y + 30.0, head.w, 18.0)) };
    ui.text(&capital(weekday(d.weekday())), t1, 15.0, 600, k.text);
    ui.text(&format!("{} · {} {}", capital(month(d.m)), tr("week"), w::week_number(d)), t2, 12.0, 400, k.dim);
    if wide {
        head.cut_top(6.0);
        week_row(ui, head.cut_top(40.0), d, k);
        a.cut_left(14.0);
    } else {
        a.cut_top(6.0);
        week_row(ui, a.cut_top(44.0), d, k);
        a.cut_top(8.0);
    }
    if !wide && !tall {
        return;
    }
    // What is next: today's from now on, then the next days, at most a week ahead.
    let now = st.now;
    let mut next: Vec<(i64, String, String)> = vec![];
    for i in 0..7 {
        let day = d.add(i);
        for (start, _, title, place, _) in st.agenda(day) {
            if start + 60 >= now || i > 0 {
                let when = if i == 0 { st.clock(minutes(start)) } else { format!("{} {}", weekday_short(day.weekday()).trim_end_matches('.'), st.clock(minutes(start))) };
                next.push((start, title, if place.is_empty() { when } else { format!("{when} · {place}") }));
            }
        }
        if next.len() >= 4 {
            break;
        }
    }
    if next.is_empty() {
        ui.text(tr("Nothing planned"), a.cut_top(22.0), 12.5, 400, k.faint);
        return;
    }
    let row = 38.0;
    for (_, title, when) in next.iter().take(((a.h / row) as usize).max(1)) {
        let mut q = a.cut_top(row);
        ui.p.fill(rect(q.x, q.y + 6.0, 3.0, row - 12.0), 1.5, k.accent);
        q.cut_left(10.0);
        ui.text(title, rect(q.x, q.y + 3.0, q.w, 18.0), 12.5, 600, k.text);
        ui.text(when, rect(q.x, q.y + 20.0, q.w, 15.0), 11.0, 400, k.dim);
    }
}
fn week_row(ui: &mut Ui, r: Rect, d: Date, k: Ink) {
    let first = d.week_start(ui.st.cfg.general.week_starts_monday);
    for (i, cell) in r.columns(7, 2.0).into_iter().enumerate() {
        let day = first.add(i as i64);
        let on = day == d;
        if on {
            ui.p.fill(cell, 10.0, k.accent);
        }
        let col = if on { ui.c.on_accent } else { k.dim };
        ui.center(&weekday_short(day.weekday()).chars().next().map(|c| c.to_string()).unwrap_or_default(), rect(cell.x, cell.y + 3.0, cell.w, 16.0), 10.5, 400, if on { col } else { k.faint });
        ui.center(&day.d.to_string(), rect(cell.x, cell.y + 19.0, cell.w, 20.0), 13.0, if on { 700 } else { 500 }, if on { col } else { k.text });
    }
}

// W3 Focus timer.

fn focus(ui: &mut Ui, c: &Widget, r: Rect, k: Ink) {
    let st = ui.st;
    let work = c.num(opt::WORK, st.cfg.home.focus_minutes as f32).clamp(1.0, 240.0) as i64;
    let rest = c.num(opt::BREAK, 5.0).clamp(1.0, 60.0) as i64;
    let mut a = r;
    let buttons = a.cut_bottom(34.0);
    a.cut_bottom(8.0);
    let side = a.h.min(a.w);
    let ring = if r.w > r.h * 1.4 { a.cut_left(side) } else { a.center(side, side) };
    let (cx, cy, rad) = (ring.cx(), ring.cy(), side / 2.0 - 6.0);
    match &st.timer {
        Some(t) => {
            let left = t.left();
            let v = 1.0 - left.as_secs_f32() / t.total.max(1) as f32;
            ui.p.ring(cx, cy, rad, (side * 0.06).clamp(4.0, 9.0), v, if t.focus { k.accent } else { ui.c.good }, k.track);
            ui.center(
                &smooth_core::date::countdown(left.as_secs() as i64 + (left.subsec_millis() > 0) as i64),
                rect(ring.x, cy - side * 0.16, ring.w, side * 0.24),
                (side * 0.2).clamp(14.0, 40.0),
                600,
                k.text,
            );
            let what = match (t.focus, t.paused.is_some()) {
                (_, true) => tr("Paused"),
                (true, _) => tr("Focus"),
                (false, _) => tr("Break"),
            };
            ui.center(what, rect(ring.x, cy + side * 0.1, ring.w, 18.0), 11.5, 400, k.dim);
            let cells = buttons.columns(4, 6.0);
            let paused = t.paused.is_some();
            ui.button(cells[0], Some(g::REMOVE), "", Kind2::Normal, Act::TimerAdd(-60)).label = tr("A minute less").into();
            ui.button(cells[1], Some(if paused { g::PLAY } else { g::PAUSE }), "", Kind2::Primary, Act::TimerPause).label = if paused { tr("Go on") } else { tr("Pause") }.into();
            ui.button(cells[2], Some(g::ADD), "", Kind2::Normal, Act::TimerAdd(60)).label = tr("A minute more").into();
            ui.button(cells[3], Some(g::STOP), "", Kind2::Normal, Act::TimerStop).label = tr("Stop").into();
        }
        None => {
            ui.p.ring(cx, cy, rad, (side * 0.06).clamp(4.0, 9.0), 0.0, k.accent, k.track);
            ui.center(&format!("{work}:00"), rect(ring.x, cy - side * 0.16, ring.w, side * 0.24), (side * 0.2).clamp(14.0, 40.0), 600, k.text);
            let narrow = side < 130.0;
            let sub = if narrow { tr("Focus").to_string() } else { format!("{} · {} {rest} min", tr("Focus"), tr("break")) };
            ui.center(&sub, rect(ring.x, cy + side * 0.1, ring.w, 18.0), 11.5, 400, k.dim);
            let cells = buttons.columns(2, 6.0);
            let (f, b) = if r.w < 220.0 { ("", "") } else { (tr("Focus"), tr("Break")) };
            ui.button(cells[0], Some(g::FOCUS), f, Kind2::Primary, Act::TimerFor(work, true)).label = format!("{} {work} min", tr("Focus"));
            ui.button(cells[1], Some(g::TIMER), b, Kind2::Normal, Act::TimerFor(rest, false)).label = format!("{} {rest} min", tr("Break"));
        }
    }
}

// W4 Weather.

fn weather(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let Some(town) = st.cfg.weather.town.as_ref() else {
        return note(ui, r, k, g::SUN, tr("Which town?"), tr("Choose one for the weather"), (host != Host::Gallery).then(|| (tr("Choose"), Act::Mark(Page::Widgets, "weather.town"))));
    };
    let Some(wx) = &st.weather else {
        let offline = !st.net.online;
        return note(ui, r, k, g::OFFLINE, if offline { tr("Offline") } else { tr("No weather yet") }, if offline { tr("It comes back with the internet") } else { tr("Asking Open-Meteo…") }, None);
    };
    let sky = sky_glyph(wx.sky, wx.day);
    let (lo, hi) = wx.days.first().map_or((wx.temp, wx.temp), |d| (d.1, d.2));
    if c.get(opt::PLAIN) == "1" {
        let line = format!("{} {}  {}  ·  {}", sky, degrees(st, wx.temp), super::widgets::sky_word(wx.sky), town.name);
        let size = (r.h * 0.4).clamp(12.0, 30.0);
        ui.text(&line, r, size, 500, k.text);
        return;
    }
    let mut a = r;
    if r.w < 220.0 {
        // Small: the temperature on top, then the town and the day's range.
        let top = a.cut_top(48.0);
        let mut t = top;
        ui.p.text(sky, t.cut_left(44.0), Ui::style(30.0, 400, k.text, Align::Left));
        ui.text(&degrees(st, wx.temp), t, 34.0, 600, k.text);
        ui.text(&town.name, a.cut_top(20.0), 13.0, 600, k.text);
        ui.text(&format!("{} · {} / {}", super::widgets::sky_word(wx.sky), degrees(st, hi), degrees(st, lo)), a.cut_top(18.0), 11.5, 400, k.dim);
        a.cut_top(6.0);
        if a.h >= 44.0 {
            for (cell, (h, temp, s, _)) in a.cut_top(56.0f32.min(a.h)).columns(3, 0.0).into_iter().zip(wx.hours.iter().step_by(2)) {
                ui.center(&st.clock(*h as i64 * 60), rect(cell.x, cell.y, cell.w, 14.0), 10.0, 400, k.faint);
                ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(cell.x, cell.y + 14.0, cell.w, 20.0), Ui::style(14.0, 400, k.text, Align::Center));
                ui.center(&degrees(st, *temp), rect(cell.x, cell.y + 34.0, cell.w, 16.0), 11.5, 600, k.text);
            }
        }
        return;
    }
    let top = a.cut_top((a.h * 0.42).clamp(56.0, 96.0));
    let big = (top.h * 0.62).min(46.0);
    let tw = ui.p.measure(&degrees(st, wx.temp), big, 600) + 8.0;
    let mut t = top;
    ui.p.text(sky, t.cut_left(big * 1.1), Ui::style(big * 0.82, 400, k.text, Align::Left));
    ui.text(&degrees(st, wx.temp), t.cut_left(tw), big, 600, k.text);
    let mut words = t;
    ui.right(&town.name, words.cut_top(top.h / 2.0), 13.0, 600, k.text);
    ui.right(&format!("{} / {}", degrees(st, hi), degrees(st, lo)), words, 12.0, 400, k.dim);
    ui.text(super::widgets::sky_word(wx.sky), a.cut_top(20.0), 12.5, 400, k.dim);
    a.cut_top(6.0);
    if a.h < 50.0 {
        return;
    }
    // The next hours, and with room the next days.
    let hours = a.cut_top(66.0f32.min(a.h));
    let n = ((hours.w / 44.0) as usize).clamp(3, 7);
    for (cell, (h, temp, s, _)) in hours.columns(n, 0.0).into_iter().zip(wx.hours.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(cell.x, cell.y, cell.w, 15.0), 10.5, 400, k.faint);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(cell.x, cell.y + 16.0, cell.w, 24.0), Ui::style(16.0, 400, k.text, Align::Center));
        ui.center(&degrees(st, *temp), rect(cell.x, cell.y + 42.0, cell.w, 18.0), 12.5, 600, k.text);
    }
    a.cut_top(8.0);
    for (i, (d, l, h, s)) in wx.days.iter().enumerate().skip(1).take((a.h / 26.0) as usize) {
        let mut row = a.cut_top(26.0);
        let name = if i == 1 { tr("Tomorrow").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, row.cut_left(row.w * 0.45), 12.5, 400, k.text);
        ui.p.text(sky_glyph(*s, true), row.cut_left(28.0), Ui::style(14.0, 400, k.text, Align::Center));
        ui.right(&format!("{} / {}", degrees(st, *h), degrees(st, *l)), row, 12.5, 400, k.dim);
    }
}

// W5 System stats.

fn stats(ui: &mut Ui, r: Rect, k: Ink) {
    let st = ui.st;
    let s = &st.stats;
    let known = !st.cpu.is_empty();
    let mem = if s.mem_total > 0 { Some(s.mem_used as f32 / s.mem_total as f32) } else { None };
    let peak = st.traffic.iter().map(|t| t.0.max(t.1)).fold(1024.0 * 1024.0, f32::max);
    let net = (s.down + s.up) as f32 / peak;
    let items: [(char, &str, Option<f32>, String); 4] = [
        (g::CPU, tr("Processor"), known.then_some(s.cpu), if known { percent(s.cpu) } else { "…".into() }),
        // Windows tells programs the load of the graphics card only through counters this app does not read.
        (g::SCREEN, tr("Graphics"), None, tr("n/a").into()),
        (g::MEMORY, tr("Memory"), mem, mem.map_or("n/a".into(), percent)),
        (g::NETWORK, tr("Network"), known.then_some(net.clamp(0.0, 1.0)), if known { format!("↓ {}", speed(s.down)) } else { "…".into() }),
    ];
    let wide = r.w > r.h * 1.4;
    let cells: Vec<Rect> = if wide {
        r.columns(4, 8.0)
    } else {
        let rows = [rect(r.x, r.y, r.w, r.h / 2.0 - 4.0), rect(r.x, r.y + r.h / 2.0 + 4.0, r.w, r.h / 2.0 - 4.0)];
        rows.iter().flat_map(|row| row.columns(2, 8.0)).collect()
    };
    for (n, (cell, (glyph, name, v, text))) in cells.into_iter().zip(items).enumerate() {
        let side = (cell.w.min(cell.h - 34.0)).max(24.0);
        let ring = rect(cell.cx() - side / 2.0, cell.y, side, side);
        let rad = side / 2.0 - 4.0;
        match v {
            // A busy network is no warning: its ring keeps the accent.
            Some(v) => ui.p.ring(ring.cx(), ring.cy(), rad, (side * 0.09).clamp(3.0, 7.0), v, if n == 3 { k.accent } else { load_color(&ui.c, v) }, k.track),
            None => ui.p.arc(ring.cx(), ring.cy(), rad, (side * 0.09).clamp(3.0, 7.0), 0.0, 1.0, k.track),
        }
        ui.p.icon(glyph, ring, (side * 0.3).clamp(10.0, 20.0), k.dim);
        ui.center(&text, rect(cell.x - 6.0, ring.bottom() + 2.0, cell.w + 12.0, 17.0), 12.0, 600, if v.is_some() { k.text } else { k.faint });
        ui.center(name, rect(cell.x - 6.0, ring.bottom() + 18.0, cell.w + 12.0, 15.0), 10.5, 400, k.faint);
    }
}

// W6 Clock.

fn clock(ui: &mut Ui, c: &Widget, r: Rect, k: Ink) {
    let st = ui.st;
    let secs = c.flag(opt::SECONDS);
    let show = |local: i64| {
        let t = st.clock(minutes(local));
        if secs {
            let (hm, ampm) = t.split_once(' ').map_or((t.as_str(), ""), |(a, b)| (a, b));
            format!("{hm}:{:02}{}{ampm}", local.rem_euclid(60), if ampm.is_empty() { "" } else { " " })
        } else {
            t
        }
    };
    let here = show(st.now);
    let zone = c.get(opt::ZONE);
    let rule = st.gadgets.zones.get(zone);
    let mut a = r;
    let two = !zone.is_empty();
    let big = if two { a.cut_top(a.h * 0.55) } else { a };
    let size = (big.h * if two { 0.62 } else { 0.5 }).min(big.w * 0.24).max(14.0);
    ui.p.lettering(&here, rect(big.x, big.y, big.w, big.h * if two { 0.75 } else { 0.7 }), size, 600, Align::Left, 0.0, None, k.text);
    let today = st.today();
    let sub = rect(big.x, big.y + big.h * if two { 0.72 } else { 0.68 }, big.w, 18.0);
    ui.text(&format!("{}, {} {}", capital(weekday(today.weekday())), today.d, capital(month(today.m))), sub, 12.0, 400, k.dim);
    if !two {
        return;
    }
    ui.p.fill(rect(a.x, a.y + 4.0, a.w, 1.0), 0.0, k.track);
    a.cut_top(10.0);
    let city = if c.get(opt::CITY).is_empty() { zone } else { c.get(opt::CITY) };
    match rule {
        Some(rule) => {
            let utc = utc_of(st);
            let there = rule.local(utc);
            let days = Date::of(there).days() - today.days();
            let when = match days {
                0 => String::new(),
                1 => format!(" · {}", tr("tomorrow")),
                -1 => format!(" · {}", tr("yesterday")),
                _ => String::new(),
            };
            let mut row = a;
            let tw = ui.p.measure(&show(there), (row.h * 0.42).clamp(13.0, 26.0), 600) + 4.0;
            ui.right(&show(there), row.cut_right(tw), (row.h * 0.42).clamp(13.0, 26.0), 600, k.text);
            ui.text(city, rect(row.x, row.y + row.h * 0.12, row.w, row.h * 0.4), 13.0, 600, k.text);
            ui.text(&format!("{}{when}", smooth_core::zones::difference(there - utc, st.now - utc)), rect(row.x, row.y + row.h * 0.5, row.w, row.h * 0.4), 11.5, 400, k.dim);
        }
        None => ui.text(&format!("{city} · …"), a, 13.0, 400, k.faint),
    }
}

// W7 To-do.

fn todo(ui: &mut Ui, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let open: Vec<(usize, &smooth_core::store::Todo)> = st.todos.iter().enumerate().filter(|(_, t)| !t.done).collect();
    let mut a = r;
    let mut head = a.cut_top(24.0);
    let n = open.len();
    ui.right(&n.to_string(), head.cut_right(40.0), 13.0, 600, k.dim);
    ui.text(tr("To do"), head, 15.0, 600, k.text);
    a.cut_top(6.0);
    let field = (host != Host::Gallery && a.h > 110.0).then(|| a.cut_bottom(34.0));
    let row = 30.0;
    if open.is_empty() {
        ui.text(tr("All done"), a.cut_top(24.0), 12.5, 400, k.faint);
    }
    for (i, t) in open.iter().take(((a.h - 4.0) / row).max(0.0) as usize) {
        let mut q = a.cut_top(row);
        let b = q.cut_left(24.0).center(16.0, 16.0);
        ui.p.stroke(b, 8.0, 1.5, k.dim);
        q.cut_left(6.0);
        ui.text(&t.text, q, 12.5, 400, k.text);
        let s = ui.spot(rect(b.x - 4.0, q.y, q.right() - b.x + 4.0, q.h), &format!("{} {}", tr("Done:"), t.text), 8.0, Act::TodoDone(*i));
        s.role = Role::Toggle(false);
    }
    if let Some(f) = field {
        ui.field(f, Field::Todo, tr("Add something"), Some(g::ADD), 12.5);
    }
}

// W8 Photo.

fn photo(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, host: Host) {
    let round = 16.0 * ui.st.cfg.look.corners;
    let inner = if host == Host::Desk { r } else { r.inset(4.0, 4.0) };
    match ui.st.gadgets.photos.get(&c.id) {
        Some((_, b, _)) => ui.p.image(b, inner, round, 1.0),
        None if c.get(opt::PATH).is_empty() => {
            note(ui, pad(r), k, g::PICTURE, tr("No picture yet"), tr("Choose a picture or a folder"), (host != Host::Gallery).then(|| (tr("Choose"), Act::PhotoPick(c.id, false))))
        }
        None => note(ui, pad(r), k, g::PICTURE, tr("Loading the picture"), "", None),
    }
}

/// Widgets of the later groups: their picture in the gallery says what they will be.
fn more(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, _host: Host) {
    let s = w::spec(c.kind);
    note(ui, r, k, g::APPS, tr(s.title), tr("Not built yet."), None);
}

// The island card: up to four widgets, two to a row.

const TILE_H: f32 = 156.0;
const GAP: f32 = 10.0;

/// How tall the widgets of the island card are.
pub fn island_height(st: &State) -> f32 {
    let n = st.cfg.widgets.island_copies().len();
    if n == 0 {
        return 150.0;
    }
    n.div_ceil(2) as f32 * (TILE_H + GAP) - GAP
}
/// The widgets of the island card; each can be dragged to another place.
pub fn island(ui: &mut Ui, a: Rect) {
    let st = ui.st;
    let list: Vec<Widget> = st.cfg.widgets.island_copies().into_iter().cloned().collect();
    if list.is_empty() {
        let k = Ink { text: ui.c.text, dim: ui.c.dim, faint: ui.c.faint, accent: ui.c.accent, track: ui.c.track };
        return note(ui, a, k, g::APPS, tr("No widgets here yet"), tr("Pick up to four in the gallery"), Some((tr("Open gallery"), Act::Mark(Page::Widgets, "widgets.gallery"))));
    }
    let w2 = (a.w - GAP) / 2.0;
    for (n, c) in list.iter().enumerate() {
        // An odd one out at the end takes the whole row.
        let alone = n + 1 == list.len() && list.len() % 2 == 1;
        let r = rect(a.x + if n % 2 == 1 { w2 + GAP } else { 0.0 }, a.y + (n / 2) as f32 * (TILE_H + GAP), if alone { a.w } else { w2 }, TILE_H);
        ui.card(r);
        let s = ui.spot(r, tr(w::spec(c.kind).title), 16.0, Act::None);
        s.glow = None;
        s.drag = Some(format!("widget:{n}"));
        draw(ui, c, r, Host::Island);
    }
}

/// The bar of arrange mode on the desktop: what it does, undo and done.
pub fn arrange(ui: &mut Ui) {
    let a = ui.p.area().inset(10.0, 9.0);
    let mut row = a;
    let done = row.cut_right(84.0);
    ui.button(done, Some(g::CHECK), tr("Done"), Kind2::Primary, Act::Arrange(false));
    row.cut_right(6.0);
    let undo = row.cut_right(84.0);
    if ui.st.gadgets.undo.is_empty() {
        ui.p.fill(undo, 14.0, ui.c.track.alpha(ui.c.track.a * 0.5));
        ui.center(tr("Undo"), undo, 13.0, 600, ui.c.faint);
    } else {
        ui.button(undo, Some(g::BACK), tr("Undo"), Kind2::Normal, Act::ArrangeUndo);
    }
    row.cut_right(8.0);
    ui.p.icon(g::APPS, row.cut_left(24.0), 15.0, ui.c.dim);
    ui.text(tr("Drag to move, wheel to resize"), row, 12.5, 400, ui.c.text);
}
