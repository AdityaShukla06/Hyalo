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

/// Draw one widget in `r`. Large lists are drawn larger as a whole, so that a big card is not mostly empty.
pub fn draw(ui: &mut Ui, c: &Widget, r: Rect, host: Host) {
    let grow =
        c.size == w::Size::L && host != Host::Island && matches!(c.kind, Kind::Today | Kind::Todo | Kind::Currency | Kind::Website | Kind::ScreenTime | Kind::Screens | Kind::Note | Kind::PlayTime);
    if !grow {
        return draw_at(ui, c, r, host);
    }
    let k = 1.25;
    let (st, ctx, pal) = (ui.st, ui.ctx, ui.c);
    let mut out = Out::default();
    ui.p.scale_by(k, |p| {
        let mut inner = Ui::new(p, st, ctx);
        inner.c = pal;
        draw_at(&mut inner, c, rect(r.x / k, r.y / k, r.w / k, r.h / k), host);
        out = inner.out;
    });
    let up = |q: Rect| rect(q.x * k, q.y * k, q.w * k, q.h * k);
    for mut s in out.spots {
        s.r = up(s.r);
        ui.out.spots.push(s);
    }
    ui.out.caret = out.caret.map(up).or(ui.out.caret);
    ui.out.edits.extend(out.edits.into_iter().map(|(f, q, size)| (f, up(q), size * k)));
    ui.out.shadow |= out.shadow;
}
fn draw_at(ui: &mut Ui, c: &Widget, r: Rect, host: Host) {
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
        Kind::Analogue => analogue(ui, c, r, k, host),
        Kind::Text => own_text(ui, c, pad(r), k, host),
        Kind::Note => note_widget(ui, c, pad(r), k, host),
        Kind::Countdown => countdown(ui, c, pad(r), k, host),
        Kind::Calc => calc(ui, c, pad(r), k, host),
        Kind::Currency => currency(ui, c, pad(r), k),
        Kind::Website => website(ui, c, pad(r), k, host),
        Kind::Ping => ping(ui, c, pad(r), k),
        Kind::PlayTime => play_time(ui, pad(r), k, host),
        Kind::ScreenTime => screen_time(ui, pad(r), k, host),
        Kind::Air => air(ui, c, pad(r), k, host),
        Kind::SunMoon => sun_moon(ui, pad(r), k, host),
        Kind::Progress => progress(ui, pad(r), k),
        Kind::Cover => cover(ui, r, k, host),
        Kind::Record => record_widget(ui, r, k, host),
        Kind::Visualizer => visualizer(ui, c, pad(r), k, host),
        Kind::Screens => screens(ui, pad(r), k),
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
        // The weekday wide across the top in the wide display face, the date and then the time under it.
        _ => {
            use smooth_compose::painter::WIDE;
            let mut a = r;
            let big = a.cut_top(h * 0.52);
            let up = day.to_uppercase();
            // Long names or narrow places: smaller, so that the wide spacing still fits.
            let mut size = h * 0.36;
            while size > 10.0 && p.shared().lettering_width(&up, size, WIDE, 0.32) > r.w {
                size *= 0.94;
            }
            p.lettering(&up, big, size, WIDE, Align::Center, 0.32, None, k.text);
            let line = a.cut_top(a.h * 0.42);
            p.lettering(&format!("{}, {}", date.to_uppercase(), today.y), line, h * 0.085, WIDE, Align::Center, 0.28, None, k.text);
            p.lettering(&format!("- {} -", time.to_uppercase()), a, h * 0.1, WIDE, Align::Center, 0.2, None, k.text);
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
    // Wide: the week across the bottom, the date and what is next above it.
    let week = if wide { Some(a.cut_bottom(40.0)) } else { None };
    if wide {
        a.cut_bottom(6.0);
    }
    let mut head = if wide { a.cut_left((a.w * 0.42).min(170.0)) } else { a.cut_top(64.0) };
    let num = d.d.to_string();
    let size = if wide { 44.0 } else { 40.0 };
    let nw = ui.p.shared().lettering_width(&num, size, 600, -0.02);
    let n = if wide { head.cut_top(48.0) } else { head.cut_left(nw + 10.0) };
    ui.p.lettering(&num, n, size, 600, Align::Left, -0.02, None, k.text);
    let (t1, t2) = if wide { (head.cut_top(20.0), head.cut_top(16.0)) } else { (rect(head.x, head.y + 8.0, head.w, 22.0), rect(head.x, head.y + 30.0, head.w, 18.0)) };
    ui.text(&capital(weekday(d.weekday())), t1, 15.0, 600, k.text);
    ui.text(&format!("{} · {} {}", capital(month(d.m)), tr("week"), w::week_number(d)), t2, 12.0, 400, k.dim);
    if let Some(wk) = week {
        week_row(ui, wk, d, k);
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
        return note(ui, r, k, g::SUN, tr("Which town?"), tr("Choose one for the weather"), (host != Host::Gallery).then(|| (tr("Use my location"), Act::Locate)));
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
        let side = (cell.w * 0.72).min(cell.h - 34.0).clamp(24.0, 84.0);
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
            ui.text(city, rect(row.x, row.cy() - 18.0, row.w, 19.0), 13.0, 600, k.text);
            ui.text(&format!("{}{when}", smooth_core::zones::difference(there - utc, st.now - utc)), rect(row.x, row.cy() + 1.0, row.w, 17.0), 11.5, 400, k.dim);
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
    // Something can always be added, whatever the size; the list gives way to the field.
    let field = (host != Host::Gallery && a.h >= 60.0).then(|| a.cut_bottom(34.0));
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

// W9 Analogue clock.

fn analogue(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let side = r.w.min(r.h);
    let face = r.center(side, side).inset(side * 0.04, side * 0.04);
    let (cx, cy, rad) = (face.cx(), face.cy(), face.w / 2.0);
    // On the desktop only the face: a disc of its own instead of a card.
    // The face is a disc of its own; bare on the desktop it is all there is.
    let _ = host;
    ui.p.circle(cx, cy, rad, if c.look == Look::Bare { Color::BLACK.alpha(0.35) } else { ui.c.raised });
    for i in 0..60 {
        let a = i as f32 / 60.0 * std::f32::consts::TAU;
        let (s, co) = a.sin_cos();
        let hour = i % 5 == 0;
        let (o, len, w) = if hour { (rad * 0.9, rad * 0.12, (rad * 0.035).max(1.5)) } else { (rad * 0.9, rad * 0.04, (rad * 0.015).max(0.8)) };
        if !hour && side < 120.0 {
            continue;
        }
        let (x0, y0) = (cx + s * (o - len), cy - co * (o - len));
        let (x1, y1) = (cx + s * o, cy - co * o);
        line(ui, (x0, y0), (x1, y1), w, if hour { k.text } else { k.faint });
    }
    let secs = st.now.rem_euclid(86_400);
    let (h, m, s) = ((secs / 3600) % 12, (secs / 60) % 60, secs % 60);
    let hand = |turn: f32, len: f32, w: f32, col: Color, ui: &mut Ui| {
        let a = turn * std::f32::consts::TAU;
        line(ui, (cx - a.sin() * len * 0.14, cy + a.cos() * len * 0.14), (cx + a.sin() * len, cy - a.cos() * len), w, col);
    };
    hand((h as f32 + m as f32 / 60.0) / 12.0, rad * 0.52, (rad * 0.07).max(2.5), k.text, ui);
    hand((m as f32 + s as f32 / 60.0) / 60.0, rad * 0.78, (rad * 0.045).max(2.0), k.text, ui);
    if c.flag(opt::SECONDS) {
        hand(s as f32 / 60.0, rad * 0.84, (rad * 0.018).max(1.0), k.accent, ui);
    }
    ui.p.circle(cx, cy, (rad * 0.05).max(2.5), k.accent);
}
/// A straight line with round ends.
fn line(ui: &Ui, a: (f32, f32), b: (f32, f32), w: f32, col: Color) {
    ui.p.stroke_line(a, b, w, col);
}

// W10 Own text.

fn own_text(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, host: Host) {
    let words = if c.get(opt::TEXT).trim().is_empty() {
        if host == Host::Gallery {
            "Make it happen"
        } else {
            tr("Your words here")
        }
    } else {
        c.get(opt::TEXT)
    };
    let p = &ui.p;
    // The largest size at which it fits.
    let style = c.get(opt::STYLE);
    let (weight, spacing, upper) = match style {
        "spaced" => (300, 0.3, true),
        "outline" => (800, 0.02, false),
        "stamp" => (700, 0.12, true),
        "echo" => (800, 0.0, false),
        _ => (600, -0.01, false),
    };
    let shown = if upper { words.to_uppercase() } else { words.to_string() };
    let room = if style == "stamp" { r.inset(r.h * 0.18, r.h * 0.22) } else { r };
    let mut size = room.h * 0.72;
    while size > 10.0 && p.shared().lettering_width(&shown, size, weight, spacing) > room.w {
        size *= 0.92;
    }
    match style {
        "outline" => p.lettering(&shown, room, size, weight, Align::Center, spacing, Some((size * 0.03).max(1.2)), k.text),
        "echo" => {
            // The same words twice: the accent slightly behind.
            let off = (size * 0.06).max(2.0);
            p.lettering(&shown, room.offset(off, off), size, weight, Align::Center, spacing, None, k.accent);
            p.lettering(&shown, room, size, weight, Align::Center, spacing, None, k.text);
        }
        "stamp" => {
            let w = p.shared().lettering_width(&shown, size, weight, spacing) + r.h * 0.3;
            let b = r.center(w.min(r.w - 4.0), (size * 1.7).min(r.h - 4.0));
            p.stroke(b, b.h * 0.18, (size * 0.07).max(1.5), k.text);
            p.lettering(&shown, b, size, weight, Align::Center, spacing, None, k.text);
        }
        _ => p.lettering(&shown, room, size, weight, Align::Center, spacing, None, k.text),
    }
}

// W11 Note.

fn note_widget(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, host: Host) {
    let f = crate::gadgets::field(c.id, opt::TEXT);
    let editing = ui.st.field == Some(f);
    let text = if editing { ui.st.draft(f).to_string() } else { c.get(opt::TEXT).to_string() };
    let size = (r.h * 0.085).clamp(12.0, 17.0);
    let line_h = size * 1.45;
    if text.is_empty() && !editing {
        ui.text(if host == Host::Gallery { "Milk, call Ola, plants" } else { tr("Click and write") }, rect(r.x, r.y, r.w, line_h), size, 400, if host == Host::Gallery { k.text } else { k.faint });
    }
    let lines = wrap(ui, &text, size, r.w);
    let mut y = r.y;
    for l in lines.iter().take((r.h / line_h) as usize) {
        ui.text(l, rect(r.x, y, r.w, line_h), size, 400, k.text);
        y += line_h;
    }
    if editing {
        let last = lines.last().map_or("", |s| s.as_str());
        let x = r.x + ui.p.measure(last, size, 400);
        let cy = r.y + (lines.len().max(1) as f32 - 0.5) * line_h;
        ui.out.caret = Some(rect(x + 1.0, cy - size * 0.7, 1.6, size * 1.4));
    }
    if host != Host::Gallery {
        let s = ui.spot(r, tr("Note"), 12.0, Act::Field(f));
        s.role = Role::Field;
        s.glow = None;
        s.detail = text;
    }
}
/// Words broken into lines of a width, keeping the lines the user began.
fn wrap(ui: &Ui, text: &str, size: f32, w: f32) -> Vec<String> {
    let mut out = vec![];
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if ui.p.measure(&next, size, 400) > w && !line.is_empty() {
                out.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = next;
            }
        }
        out.push(line);
    }
    out
}

// W12 Countdown.

fn countdown(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let date = Date::parse(c.get(opt::DATE)).or_else(|| (host == Host::Gallery).then(|| st.today().add(23)));
    let Some(to) = date else {
        return note(ui, r, k, g::CALENDAR, tr("Which day?"), tr("Give it a name and a date"), Some((tr("Set up"), Act::Mark(Page::Widgets, "widgets.gallery"))));
    };
    let name = if c.get(opt::NAME).is_empty() {
        if host == Host::Gallery {
            "Holiday"
        } else {
            tr("The day")
        }
    } else {
        c.get(opt::NAME)
    };
    let (big, unit) = match w::left(to, st.now) {
        w::Left::Days(d) => (d.to_string(), if d == 1 { tr("day to go") } else { tr("days to go") }.to_string()),
        w::Left::Hours(h) => (h.to_string(), if h == 1 { tr("hour to go") } else { tr("hours to go") }.to_string()),
        w::Left::Today => (tr("Today").to_string(), String::new()),
        w::Left::Past(d) => (d.to_string(), if d == 1 { tr("day ago") } else { tr("days ago") }.to_string()),
    };
    let mut a = r;
    let size = (a.h * 0.5).min(a.w * 0.3);
    let row = a.cut_top(a.h * 0.66);
    let bw = ui.p.shared().lettering_width(&big, size, 700, -0.01);
    let mut row2 = row;
    ui.p.lettering(&big, row2.cut_left(bw + size * 0.15), size, 700, Align::Left, -0.01, None, k.text);
    ui.text(&unit, rect(row2.x, row2.cy() - 2.0, row2.w, size * 0.4), (size * 0.24).clamp(11.0, 18.0), 500, k.dim);
    ui.text(&format!("{name} · {} {}", to.d, capital(month(to.m))), a, (a.h * 0.4).clamp(11.0, 15.0), 600, k.text);
}

// W13 Calculator.

fn calc(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, host: Host) {
    let f = crate::gadgets::field(c.id, opt::TEXT);
    let src = if ui.st.field == Some(f) { ui.st.draft(f).to_string() } else { c.get(opt::TEXT).to_string() };
    let src = if src.is_empty() && host == Host::Gallery { "5 km in mi".to_string() } else { src };
    let mut a = r;
    let input = a.cut_bottom(34.0);
    a.cut_bottom(8.0);
    let answer = smooth_core::calc::answer(&src);
    let shown = answer.clone().unwrap_or_else(|| if src.trim().is_empty() { "0".into() } else { "…".into() });
    let mut size = (a.h * 0.42).min(44.0);
    while size > 12.0 && ui.p.measure(&shown, size, 600) > a.w {
        size *= 0.9;
    }
    ui.right(&shown, rect(a.x, a.bottom() - size * 1.4, a.w, size * 1.4), size, 600, if answer.is_some() { k.text } else { k.faint });
    if !src.is_empty() && answer.is_some() {
        ui.right(&src, rect(a.x, a.bottom() - size * 1.4 - 18.0, a.w, 18.0), 12.0, 400, k.dim);
    }
    if host == Host::Gallery {
        ui.p.fill(input, 14.0, ui.c.well);
        ui.text(&src, input.inset(14.0, 0.0), 12.5, 400, k.text);
    } else {
        ui.field(input, f, tr("12% of 80, 5 km in mi"), Some(g::CALC), 12.5);
    }
}

// W14 Currency.

fn currency(ui: &mut Ui, c: &Widget, r: Rect, k: Ink) {
    let st = ui.st;
    let base = smooth_core::feeds::currencies(c.get(opt::BASE)).first().cloned().unwrap_or("EUR".into());
    let quotes = smooth_core::feeds::currencies(if c.get(opt::QUOTES).is_empty() { "USD,INR,GBP" } else { c.get(opt::QUOTES) });
    let Some(rates) = st.gadgets.rates.get(&base) else {
        let offline = !st.net.online;
        let failed = st.gadgets.failed.contains(&format!("rates:{base}"));
        return note(
            ui,
            r,
            k,
            g::GLOBE,
            if offline {
                tr("Offline")
            } else if failed {
                tr("No rates right now")
            } else {
                tr("No rates yet")
            },
            if offline { tr("They come back with the internet") } else { tr("Asking Frankfurter…") },
            None,
        );
    };
    let mut a = r;
    ui.text(&format!("1 {base} ="), a.cut_top(22.0), 13.0, 600, k.dim);
    let foot = a.cut_bottom(18.0);
    let row = ((a.h) / quotes.len().max(1) as f32).min(34.0);
    for q in quotes.iter().filter(|q| **q != base) {
        let mut l = a.cut_top(row);
        let v = rates.rates.iter().find(|x| &x.0 == q).map(|x| x.1);
        let text = v.map_or("…".into(), |v| if v >= 100.0 { format!("{v:.2}") } else { format!("{v:.4}") });
        let vw = ui.p.measure(&text, (row * 0.55).min(18.0), 600) + 4.0;
        ui.right(&text, l.cut_right(vw), (row * 0.55).min(18.0), 600, k.text);
        ui.text(q, l, (row * 0.45).min(14.0), 500, k.dim);
    }
    // Which day the rates are from, and where.
    ui.text(&format!("{} {} {} · ECB via Frankfurter", tr("Rates of"), rates.date.d, capital(month(rates.date.m))), foot, 10.5, 400, k.faint);
}

// W15 Website check.

fn website(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let urls = w::sites(c.get(opt::SITES));
    let list: Vec<w::Site> = if host == Host::Gallery {
        st.gadgets.sites.clone()
    } else {
        urls.iter().map(|u| st.gadgets.sites.iter().find(|s| &s.url == u).cloned().unwrap_or(w::Site { url: u.clone(), ..Default::default() })).collect()
    };
    if list.is_empty() {
        return note(ui, r, k, g::GLOBE, tr("Which addresses?"), tr("Add the websites to check"), Some((tr("Set up"), Act::Mark(Page::Widgets, "widgets.gallery"))));
    }
    if !st.net.online {
        return note(ui, r, k, g::OFFLINE, tr("Offline"), tr("Checks start again with the internet"), None);
    }
    let utc = utc_of(st);
    let row = (r.h / list.len() as f32).clamp(30.0, 46.0);
    let mut a = r;
    for s in list.iter().take((r.h / row) as usize) {
        let mut l = a.cut_top(row);
        let dot = l.cut_left(16.0);
        let col = match s.up {
            Some(true) => ui.c.good,
            Some(false) => ui.c.bad,
            None => k.faint,
        };
        ui.p.circle(dot.cx(), l.y + row * 0.32, 4.5, col);
        let host_name = s.url.split("://").nth(1).unwrap_or(&s.url).trim_end_matches('/').to_string();
        let ms = s.ms.map_or(String::new(), |m| format!("{m} ms"));
        let mw = ui.p.measure(&ms, 12.0, 600) + 4.0;
        ui.right(&ms, rect(l.right() - mw, l.y, mw, row * 0.6), 12.0, 600, k.text);
        ui.text(&host_name, rect(l.x, l.y, l.w - mw, row * 0.6), 12.5, 600, k.text);
        let since = smooth_core::date::span(utc - s.since);
        let what = match s.up {
            Some(true) => format!("{} {since}", tr("up for")),
            Some(false) => format!("{} {since}", tr("down for")),
            None => tr("asking…").to_string(),
        };
        ui.text(&what, rect(l.x, l.y + row * 0.5, l.w, row * 0.45), 11.0, 400, k.dim);
    }
}

// W16 Ping.

fn ping(ui: &mut Ui, c: &Widget, r: Rect, k: Ink) {
    let st = ui.st;
    let host = if c.get(opt::HOST).is_empty() { "1.1.1.1" } else { c.get(opt::HOST).trim() };
    let samples: Vec<Option<f32>> = st.gadgets.pings.get(host).map(|v| v.iter().copied().collect()).unwrap_or_default();
    if !st.net.online {
        return note(ui, r, k, g::OFFLINE, tr("Offline"), host, None);
    }
    let s = w::ping_stats(&samples);
    let mut a = r;
    let mut head = a.cut_top((a.h * 0.42).clamp(30.0, 60.0));
    let delay = s.delay.map_or("…".into(), |d| format!("{:.0}", d));
    let size = (head.h * 0.8).min(38.0);
    let dw = ui.p.measure(&delay, size, 600) + 4.0;
    ui.text(&delay, head.cut_left(dw), size, 600, k.text);
    ui.text("ms", rect(head.x, head.y + head.h * 0.45, 30.0, head.h * 0.4), 12.0, 400, k.dim);
    let mut right = head;
    ui.right(host, right.cut_top(head.h / 2.0), 12.5, 600, k.text);
    let jl = format!("{} {} · {} {:.0}%", tr("jitter"), s.jitter.map_or("…".into(), |j| format!("{j:.0} ms")), tr("loss"), s.loss * 100.0);
    ui.right(&jl, right, 11.0, 400, if s.loss > 0.05 { ui.c.warn } else { k.dim });
    a.cut_top(6.0);
    if a.h > 16.0 && samples.len() >= 2 {
        let peak = samples.iter().flatten().fold(40.0f32, |m, v| m.max(*v));
        let v: Vec<f32> = samples.iter().map(|x| x.map_or(0.0, |x| x / peak)).collect();
        ui.p.chart(a, &v, 1.6, k.accent, true);
        // Lost answers are marked under the line.
        let step = a.w / (samples.len() - 1) as f32;
        for (i, x) in samples.iter().enumerate() {
            if x.is_none() {
                ui.p.fill(rect(a.x + i as f32 * step - 1.5, a.bottom() - 6.0, 3.0, 6.0), 1.5, ui.c.bad);
            }
        }
    }
}

// W17 Play time, W18 Screen time.

/// The apps of today that are games: those on the list of games, and Steam's.
fn games_today(st: &State) -> Vec<(String, i64)> {
    let today = st.today();
    let games: Vec<String> = st.cfg.games.exes.iter().map(|e| smooth_platform::util::file_stem(e).to_lowercase()).collect();
    st.screen
        .top(today, 200)
        .into_iter()
        .filter(|(id, _)| {
            let l = id.to_lowercase();
            l.starts_with("steam:") || l.contains("\\steamapps\\common\\") || games.iter().any(|g| !g.is_empty() && smooth_platform::util::file_stem(&l).to_lowercase() == *g)
        })
        .collect()
}
fn play_time(ui: &mut Ui, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let list = if host == Host::Gallery { vec![("Night Racer".to_string(), 4920), ("Tiny Farm".to_string(), 1380)] } else { games_today(st) };
    let total: i64 = list.iter().map(|x| x.1).sum();
    let mut a = r;
    ui.text(tr("Played today"), a.cut_top(20.0), 12.5, 600, k.dim);
    let size = (a.h * 0.42).min(34.0);
    ui.text(
        &if total == 0 { tr("Nothing yet").to_string() } else { smooth_core::date::span(total) },
        a.cut_top(size * 1.3),
        if total == 0 { 15.0 } else { size },
        600,
        if total == 0 { k.faint } else { k.text },
    );
    for (id, s) in list.iter().take((a.h / 22.0) as usize) {
        let mut l = a.cut_top(22.0);
        ui.right(&smooth_core::date::span(*s), l.cut_right(60.0), 11.5, 600, k.dim);
        let name = if host == Host::Gallery { id.clone() } else { st.app_name(id) };
        ui.text(&name, l, 12.0, 400, k.text);
    }
}
fn screen_time(ui: &mut Ui, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let today = st.today();
    let (total, top) = if host == Host::Gallery {
        (5 * 3600 + 1460, vec![("Code".to_string(), 7600), ("Browser".to_string(), 5400), ("Chat".to_string(), 2300)])
    } else {
        (st.screen.total(today), st.screen.top(today, 4))
    };
    let mut a = r;
    ui.text(tr("Screen time today"), a.cut_top(20.0), 12.5, 600, k.dim);
    let size = (a.h * 0.22).min(30.0);
    ui.text(&smooth_core::date::span(total), a.cut_top(size * 1.4), size, 600, k.text);
    // How the day was shared out, as one bar.
    let bar = a.cut_top(8.0);
    ui.p.fill(bar, 4.0, k.track);
    let mut x = bar.x;
    let cols = [k.accent, ui.c.good, ui.c.warn, k.dim];
    for (i, (_, s)) in top.iter().enumerate() {
        let w = bar.w * *s as f32 / total.max(1) as f32;
        ui.p.fill(rect(x, bar.y, w.max(2.0), bar.h), 4.0, cols[i % 4]);
        x += w;
    }
    a.cut_top(8.0);
    for (i, (id, s)) in top.iter().enumerate().take((a.h / 26.0) as usize) {
        let mut l = a.cut_top(26.0);
        ui.p.circle(l.x + 4.0, l.cy(), 4.0, cols[i % 4]);
        l.cut_left(14.0);
        if host != Host::Gallery {
            ui.picture(&IconRef::App(id.clone()), l.cut_left(18.0).center(18.0, 18.0));
            l.cut_left(6.0);
        }
        ui.right(&smooth_core::date::span(*s), l.cut_right(60.0), 11.5, 600, k.dim);
        ui.text(&if host == Host::Gallery { id.clone() } else { st.app_name(id) }, l, 12.0, 400, k.text);
    }
}

// W19 Air quality.

fn air(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let Some(town) = st.cfg.weather.town.as_ref() else {
        return note(ui, r, k, g::LEAF, tr("Which town?"), tr("It uses the town of the weather"), (host != Host::Gallery).then(|| (tr("Use my location"), Act::Locate)));
    };
    let us = c.get(opt::INDEX) != "eu";
    let Some(v) = st.gadgets.air.and_then(|a| if us { a.us } else { a.eu }) else {
        let offline = !st.net.online;
        return note(ui, r, k, g::LEAF, if offline { tr("Offline") } else { tr("No reading yet") }, if offline { tr("It comes back with the internet") } else { tr("Asking Open-Meteo…") }, None);
    };
    let (level, name) = smooth_core::feeds::air_level(us, v);
    let cols = [ui.c.good, ui.c.good.mix(ui.c.warn, 0.5), ui.c.warn, ui.c.warn.mix(ui.c.bad, 0.5), ui.c.bad, ui.c.bad.mix(Color::BLACK, 0.3)];
    let mut a = r;
    let mut head = a.cut_top(a.h * 0.55);
    let size = (head.h * 0.8).min(40.0);
    let num = format!("{:.0}", v);
    let nw = ui.p.measure(&num, size, 600) + 8.0;
    ui.text(&num, head.cut_left(nw), size, 600, k.text);
    ui.text(tr(name), rect(head.x, head.y + head.h * 0.12, head.w, head.h * 0.4), 13.0, 600, cols[level as usize]);
    // Which index this is: they are not the same scale.
    ui.text(&format!("{} · {}", if us { tr("US index") } else { tr("European index") }, town.name), rect(head.x, head.y + head.h * 0.52, head.w, head.h * 0.4), 11.0, 400, k.dim);
    a.cut_top(4.0);
    let bar = a.cut_top(8.0);
    for (i, cell) in bar.columns(6, 3.0).into_iter().enumerate() {
        ui.p.fill(cell, 4.0, if i as u8 == level { cols[i] } else { cols[i].alpha(0.3) });
    }
}

// W20 Sun and moon.

fn sun_moon(ui: &mut Ui, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let Some(town) = st.cfg.weather.town.as_ref() else {
        return note(ui, r, k, g::SUN, tr("Which town?"), tr("It uses the town of the weather"), (host != Host::Gallery).then(|| (tr("Use my location"), Act::Locate)));
    };
    let today = st.today();
    let offset = st.gadgets.offset;
    let sun = smooth_core::sky::sun(today, town.lat, town.lon);
    let age = smooth_core::sky::moon_age(utc_of(st));
    let mut a = r;
    let moon = a.cut_right(a.h.min(a.w * 0.32));
    a.cut_right(8.0);
    let rows: Vec<(char, String, String)> = match sun {
        smooth_core::sky::Sun::Day { rise, set } => vec![
            (g::SUN, tr("Sunrise").into(), st.clock(minutes(rise + offset))),
            (g::NIGHT, tr("Sunset").into(), st.clock(minutes(set + offset))),
            (g::CLOCK, tr("Daylight").into(), smooth_core::date::span(set - rise)),
        ],
        smooth_core::sky::Sun::Polar(up) => vec![(g::SUN, if up { tr("The sun does not set today") } else { tr("The sun does not rise today") }.into(), String::new())],
    };
    let row = (a.h / rows.len() as f32).min(30.0);
    for (glyph, name, v) in rows {
        let mut l = a.cut_top(row);
        ui.p.icon(glyph, l.cut_left(20.0), 13.0, k.dim);
        l.cut_left(4.0);
        let vw = ui.p.measure(&v, 13.0, 600) + 6.0;
        ui.right(&v, l.cut_right(vw), 13.0, 600, k.text);
        ui.text(&name, l, 12.0, 400, k.dim);
    }
    // The moon as it looks: the lit part grows from the right while it waxes.
    let side = (moon.w.min(moon.h) - if moon.h > 90.0 { 28.0 } else { 4.0 }).max(16.0);
    let (cx, cy, rad) = (moon.cx(), moon.y + side / 2.0 + 4.0, side / 2.0);
    // The moon keeps its own colours in either theme: a dark disc, lit pale.
    ui.p.circle(cx, cy, rad, smooth_core::color::rgb(0x2c303a));
    ui.p.moon(cx, cy, rad, age as f32, smooth_core::color::rgb(0xf1ead6));
    if moon.bottom() - (cy + rad) >= 18.0 && moon.w >= 90.0 {
        ui.center(tr(smooth_core::sky::moon_name(age)), rect(moon.x - 10.0, cy + rad + 4.0, moon.w + 20.0, 16.0), 10.5, 400, k.dim);
    }
}

// W21 Progress.

fn progress(ui: &mut Ui, r: Rect, k: Ink) {
    let st = ui.st;
    let p = w::progress(st.now, st.cfg.general.week_starts_monday);
    let names = [tr("Day"), tr("Week"), tr("Month"), tr("Year")];
    let row = r.h / 4.0;
    let mut a = r;
    for (v, n) in p.iter().zip(names) {
        let l = a.cut_top(row);
        let label = rect(l.x, l.y, l.w, row * 0.55);
        ui.text(n, label, (row * 0.32).clamp(10.5, 13.0), 500, k.dim);
        ui.right(&format!("{:.0}%", v * 100.0), label, (row * 0.32).clamp(10.5, 13.0), 600, k.text);
        let b = rect(l.x, l.y + row * 0.58, l.w, (row * 0.2).clamp(4.0, 8.0));
        ui.p.fill(b, b.h / 2.0, k.track);
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(b.h), b.h), b.h / 2.0, k.accent);
    }
}

// W22 Big cover, W23 Spinning record.

fn cover(ui: &mut Ui, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let round = 18.0 * st.cfg.look.corners;
    let Some(t) = st.track.as_ref() else {
        return note(ui, pad(r), k, g::MUSIC, tr("Nothing playing"), tr("The cover shows up when music plays"), None);
    };
    match &st.cover {
        Some(c) => ui.p.image(&c.1, r, round, 1.0),
        None => ui.p.fill_gradient(r, round, &[(0.0, k.accent), (1.0, k.accent.mix(Color::BLACK, 0.5))], false),
    }
    // The words and the controls on a shade at the bottom, so they read on any cover.
    let shade = rect(r.x, r.y + r.h * 0.45, r.w, r.h * 0.55);
    ui.p.fill_gradient(shade, round, &[(0.0, Color::BLACK.alpha(0.0)), (0.55, Color::BLACK.alpha(0.5)), (1.0, Color::BLACK.alpha(0.72))], false);
    let white = Color::WHITE;
    let a = pad(r);
    let keys = rect(a.x, a.bottom() - 34.0, a.w, 34.0);
    let bar = rect(a.x, keys.y - 12.0, a.w, 4.0);
    let now = t.now();
    let v = if t.duration > 0.0 { (now / t.duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    if host == Host::Desk && t.duration > 0.0 {
        // The place in the song moves by the compositor, as on the island.
        use std::hash::{Hash, Hasher};
        let rate = if t.rate > 0.0 { t.rate } else { 1.0 };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&t.title, t.position.to_bits(), rate.to_bits(), t.playing, t.duration.to_bits()).hash(&mut h);
        let line = rect(bar.x, bar.y - 5.0, bar.w, 14.0);
        ui.out.meter = Some(Meter {
            r: line,
            look: smooth_compose::meter::Look::Simple,
            fill: white,
            track: white.alpha(0.3),
            at: v,
            left: t.playing.then_some(((t.duration - now) / rate) as f32),
            playing: t.playing,
            stamp: h.finish(),
        });
    } else {
        ui.p.fill(bar, 2.0, white.alpha(0.3));
        ui.p.fill(rect(bar.x, bar.y, bar.w * v, bar.h), 2.0, white);
    }
    ui.text(&t.artist, rect(a.x, bar.y - 22.0, a.w, 18.0), 12.0, 400, white.alpha(0.8));
    ui.text(&t.title, rect(a.x, bar.y - 44.0, a.w, 22.0), (r.h * 0.07).clamp(13.0, 18.0), 600, white);
    if host != Host::Gallery {
        use smooth_platform::media::Cmd;
        let cells = keys.center(keys.w.min(180.0), 34.0).columns(3, 6.0);
        for (cell, (glyph, act, label)) in cells.into_iter().zip([
            (g::PREV, Act::Media(Cmd::Prev), tr("Previous")),
            (if t.playing { g::PAUSE } else { g::PLAY }, Act::Media(Cmd::Toggle), if t.playing { tr("Pause") } else { tr("Play") }),
            (g::NEXT, Act::Media(Cmd::Next), tr("Next")),
        ]) {
            ui.p.icon(glyph, cell, 16.0, white);
            ui.spot(cell, label, 17.0, act);
        }
    }
}
fn record_widget(ui: &mut Ui, r: Rect, k: Ink, host: Host) {
    let st = ui.st;
    let side = r.w.min(r.h);
    let disc = r.center(side, side);
    let playing = st.track.as_ref().is_some_and(|t| t.playing);
    if host == Host::Desk {
        // The compositor turns the record; nothing is painted again while it does.
        ui.out.spin = Some((disc, playing));
    } else {
        record(ui.p, st, &ui.c, disc);
    }
    if st.track.is_none() && host != Host::Gallery {
        ui.center(tr("Nothing playing"), rect(r.x, r.bottom() - 22.0, r.w, 18.0), 11.5, 400, k.faint);
    }
}
/// A record with the cover as its label.
pub fn record(p: &smooth_compose::Painter, st: &State, c: &smooth_core::color::Palette, r: Rect) {
    let (cx, cy, rad) = (r.cx(), r.cy(), r.w.min(r.h) / 2.0 - 1.0);
    p.circle(cx, cy, rad, smooth_core::color::rgb(0x111114));
    // Grooves, and a sheen that shows the record turning.
    for i in 1..12 {
        let q = rad * (0.42 + i as f32 * 0.05);
        p.arc(cx, cy, q, 0.6, 0.0, 1.0, Color::WHITE.alpha(0.05));
    }
    for (from, to) in [(0.06, 0.16), (0.56, 0.66)] {
        p.arc(cx, cy, rad * 0.7, rad * 0.5, from, to, Color::WHITE.alpha(0.035));
    }
    let label = rad * 0.36;
    match &st.cover {
        Some(cv) => p.image(&cv.1, rect(cx - label, cy - label, label * 2.0, label * 2.0), label, 1.0),
        None => p.circle(cx, cy, label, c.accent),
    }
    p.circle(cx, cy, rad * 0.035, smooth_core::color::rgb(0x111114));
}

// W24 Visualizer.

fn visualizer(ui: &mut Ui, c: &Widget, r: Rect, k: Ink, host: Host) {
    use smooth_compose::parts::SpectrumStyle as S;
    let style = match c.get(opt::SHAPE) {
        "line" => S::Line,
        "ring" => S::Ring,
        _ => S::Bars,
    };
    let bands = match c.get(opt::BANDS) {
        "16" => 16,
        "64" => 64,
        _ => 32,
    };
    let playing = ui.st.track.as_ref().is_some_and(|t| t.playing);
    let area = if style == S::Ring { r.center(r.w.min(r.h), r.w.min(r.h)) } else { r };
    if host == Host::Desk {
        ui.out.spectrum = Some((area, k.accent, style, bands, !playing));
        return;
    }
    spectrum_still(ui.p, area, k.accent, style, bands);
}
/// The visualizer as a still picture, for the gallery and for pictures of the desktop.
pub fn spectrum_still(p: &smooth_compose::Painter, area: Rect, col: Color, style: smooth_compose::parts::SpectrumStyle, bands: usize) {
    use smooth_compose::parts::SpectrumStyle as S;
    let lv = |i: usize| 0.2 + 0.6 * ((i as f32 * 0.7).sin() * 0.5 + 0.5) * (1.0 - i as f32 / bands as f32 * 0.6);
    match style {
        S::Bars | S::Line => {
            let step = area.w / bands as f32;
            for i in 0..bands {
                let h = area.h * lv(i);
                if style == S::Bars {
                    let w = (step * 0.6).max(1.5);
                    p.fill(rect(area.x + i as f32 * step + (step - w) / 2.0, area.bottom() - h, w, h), w / 2.0, col);
                } else {
                    let d = (step * 0.55).clamp(2.0, area.h * 0.12);
                    p.circle(area.x + i as f32 * step + step / 2.0, area.bottom() - h, d / 2.0, col);
                }
            }
        }
        S::Ring => {
            let (cx, cy) = (area.cx(), area.cy());
            let inner = area.w * 0.24;
            let reach = area.w * 0.5 - inner - 2.0;
            for i in 0..bands {
                let a = i as f32 / bands as f32 * std::f32::consts::TAU;
                let len = 3.0 + reach * lv(i);
                let (s, co) = a.sin_cos();
                p.stroke_line((cx + s * inner, cy - co * inner), (cx + s * (inner + len), cy - co * (inner + len)), (std::f32::consts::TAU * inner / bands as f32 * 0.55).max(1.5), col);
            }
        }
    }
}

// W25 Screens.

fn screens(ui: &mut Ui, r: Rect, k: Ink) {
    let st = ui.st;
    let list = &st.gadgets.displays;
    if list.is_empty() {
        return note(ui, r, k, g::SCREEN, tr("Looking at the screens…"), "", None);
    }
    let mut a = r;
    let row = (a.h / list.len() as f32).clamp(36.0, 56.0);
    for (n, d) in list.iter().enumerate().take((a.h / row).max(1.0) as usize) {
        let mut l = a.cut_top(row);
        let icon = l.cut_left(28.0);
        ui.p.icon(g::SCREEN, rect(icon.x, l.y, 24.0, row * 0.6), 16.0, if d.primary { k.accent } else { k.dim });
        let name = if d.name.is_empty() { format!("{} {}", tr("Screen"), n + 1) } else { d.name.clone() };
        let tag = if d.primary { format!(" · {}", tr("main")) } else { String::new() };
        ui.text(&format!("{name}{tag}"), rect(l.x, l.y, l.w, row * 0.5), 12.5, 600, k.text);
        let hz = if d.hz > 0.0 { format!(" · {:.0} Hz", d.hz) } else { String::new() };
        let long = format!("{} × {} · {:.0}%{hz}", d.w, d.h, d.scale * 100.0);
        let text = if ui.p.measure(&long, 11.5, 400) <= l.w { long } else { format!("{}×{}{hz}", d.w, d.h) };
        ui.text(&text, rect(l.x, l.y + row * 0.45, l.w, row * 0.45), if l.w < 150.0 { 10.5 } else { 11.5 }, 400, k.dim);
    }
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
