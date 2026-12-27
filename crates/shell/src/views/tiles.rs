//! Live tiles and agents in the island (D1, D5, D6). Every state has a shape and a word of its own, so that
//! colour is never the only sign: a ring for work going on, a check for done, a cross for failed, a question
//! mark for "needs you", a square for stopped.
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::tiles::{elapsed, Need, State as S, Tile};
use smooth_core::{rect, Rect};

pub fn title(t: &Tile) -> String {
    if t.title.is_empty() {
        tr("Working").into()
    } else {
        t.title.clone()
    }
}

/// What an agent is busy with, by the kind of step it takes; never what it says.
fn step(doing: &str) -> &'static str {
    match doing.to_ascii_lowercase().as_str() {
        "bash" | "powershell" | "terminal" | "run_command" | "shell" | "exec_command" | "local_shell" => tr("Running a command"),
        "edit" | "write" | "multiedit" | "apply_patch" | "write_file" | "patch" | "replace_file_content" | "write_to_file" | "notebookedit" => tr("Editing files"),
        "read" | "view_file" | "read_file" | "grep" | "glob" | "ls" | "list_dir" | "grep_search" | "find_by_name" | "codebase_search" => tr("Reading files"),
        "webfetch" | "websearch" | "read_url_content" | "search_web" | "web_search" | "browser" => tr("Looking online"),
        "task" | "agent" | "delegate_task" => tr("Asking a helper"),
        _ => tr("At work"),
    }
}

/// The state in words.
pub fn state_word(t: &Tile) -> &'static str {
    match (t.state, &t.agent) {
        (S::Asks, Some(a)) if a.need == Some(Need::Permission) => tr("Needs your permission"),
        (S::Asks, _) => tr("Needs your answer"),
        (S::Failed, _) => tr("Failed"),
        (S::Done, Some(_)) => tr("Finished"),
        (S::Done, None) => tr("Done"),
        (S::Stopped, _) => tr("Stopped"),
        (S::Idle, _) => tr("Ready"),
        (S::Running, Some(a)) => step(&a.doing),
        (S::Running, None) => tr("Running"),
    }
}

/// The second line: the state in words, then what it is about.
pub fn line(st: &State, t: &Tile, now: u64) -> String {
    let times = st.cfg.tiles.times();
    let mut parts: Vec<String> = vec![];
    if t.stale(now, &times) {
        parts.push(format!("{} {}", tr("No news for"), smooth_core::date::span(((now - t.changed) / 1000) as i64)));
    } else if t.state == S::Running && t.agent.is_none() {
        if let Some(p) = t.progress {
            parts.push(format!("{:.0} %", p * 100.0));
        } else {
            parts.push(state_word(t).into());
        }
    } else {
        parts.push(state_word(t).into());
    }
    match &t.agent {
        Some(a) => {
            if st.cfg.tiles.say && !a.said.is_empty() {
                parts.push(a.said.clone());
            }
            if !a.project.is_empty() {
                parts.push(a.project.clone());
            }
        }
        None if !t.detail.is_empty() => parts.push(t.detail.clone()),
        None => {}
    }
    parts.join(" · ")
}

/// The time it shows: how long it has run, or ran.
pub fn time(t: &Tile, now: u64) -> String {
    if t.state == S::Idle {
        return String::new();
    }
    elapsed(t.time(now))
}

/// The sign of a tile in a square `r`: a ring that the compositor fills for work going on, else a shape.
pub fn mark(ui: &mut Ui, t: &Tile, r: Rect, key: &str, now: u64) {
    let c = ui.c;
    let times = ui.st.cfg.tiles.times();
    let d = r.w.min(r.h);
    let sq = r.center(d, d);
    let sign = |ui: &mut Ui, glyph: char, back: smooth_core::color::Color, ink: smooth_core::color::Color| {
        ui.p.circle(sq.cx(), sq.cy(), d / 2.0, back);
        ui.p.icon(glyph, sq, d * 0.5, ink);
    };
    match t.state {
        S::Running => {
            let stale = t.stale(now, &times);
            let fill = if stale { c.faint } else { c.accent };
            ui.out.gauges.push(GaugeWant { key: key.into(), r: sq.inset(1.0, 1.0), ring: true, at: t.progress, fill, track: c.track });
        }
        // The warning colour is bright on dark glass and deep on light glass: the mark takes the other end.
        S::Asks => sign(ui, g::HELP, c.warn, if c.dark { smooth_core::color::Color::BLACK.alpha(0.85) } else { smooth_core::color::Color::WHITE }),
        S::Failed => sign(ui, g::CLOSE, c.bad, smooth_core::color::Color::WHITE),
        S::Done => sign(ui, g::CHECK, c.good, smooth_core::color::Color::WHITE),
        S::Stopped => {
            ui.p.circle(sq.cx(), sq.cy(), d / 2.0, c.track);
            let s = (d * 0.34).round();
            ui.p.fill(sq.center(s, s), 2.0, c.dim);
        }
        S::Idle => {
            ui.p.circle(sq.cx(), sq.cy(), d / 2.0, c.track);
            ui.p.circle(sq.cx(), sq.cy(), d * 0.14, c.dim);
        }
    }
}

/// How tall a row of the Agents tab is.
pub const ROW: f32 = 60.0;

/// One row of the Agents tab: its sign, name, what it is doing, how long, and a bar of how far it is.
pub fn row(ui: &mut Ui, t: &Tile, mut r: Rect, now: u64) {
    let (st, c) = (ui.st, ui.c);
    let times = st.cfg.tiles.times();
    let stale = t.stale(now, &times);
    let label = format!("{}: {}", title(t), line(st, t, now));
    if t.agent.is_some() {
        ui.spot(rect(r.x, r.y + 2.0, r.w - 40.0, r.h - 4.0), &label, 12.0, Act::TileOpen(t.id.clone())).tip = Some(tr("Bring its window forward").into());
    }
    r.cut_left(8.0);
    mark(ui, t, r.cut_left(30.0).center(28.0, 28.0), &format!("row:{}", t.id), now);
    r.cut_left(12.0);
    ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::TileDismiss(t.id.clone()));
    if let Some(l) = &t.link {
        let b = ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::LINK, tr("Open the link"), Act::TileLink(t.id.clone()));
        b.tip = Some(l.clone());
    }
    let tm = time(t, now);
    if !tm.is_empty() {
        ui.right(&tm, r.cut_right(64.0), 11.5, 400, c.faint);
        r.cut_right(6.0);
    }
    let ink = if stale { c.faint } else { c.text };
    let warn = matches!(t.state, S::Asks | S::Failed) && !stale;
    let mut name = title(t);
    if let Some(a) = &t.agent {
        // The tool's name, unless it is the title already.
        let tool = smooth_core::tiles::tool_name(&a.tool);
        if tool != name {
            name = format!("{name} · {tool}");
        }
    }
    let bar = t.state == S::Running && (t.progress.is_some() || t.agent.is_none());
    let top = if bar { r.y + 8.0 } else { r.y + 11.0 };
    ui.text(&name, rect(r.x, top, r.w, 20.0), 13.5, 600, ink);
    ui.text(&line(st, t, now), rect(r.x, top + 20.0, r.w, 17.0), 11.5, 400, if warn { c.warn } else { c.dim });
    if bar {
        let fill = if stale { c.faint } else { c.accent };
        ui.out.gauges.push(GaugeWant { key: format!("bar:{}", t.id), r: rect(r.x, top + 40.0, r.w, 6.0), ring: false, at: t.progress, fill, track: c.track });
    }
}

/// The tiles of the Agents tab, in their order.
pub fn listed(st: &State) -> Vec<&Tile> {
    let now = crate::tiles::ms();
    st.tiles
        .board
        .ordered(now, &st.cfg.tiles.times())
        .into_iter()
        .filter(|t| match &t.agent {
            None => st.cfg.tiles.on,
            Some(_) => st.cfg.alerts.agents != smooth_core::config::Agents::Off,
        })
        .collect()
}

/// The list, painted in the scrolled part of the open card.
pub fn body(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let now = crate::tiles::ms();
    let list = listed(st);
    for t in &list {
        let r = a.cut_top(ROW);
        row(ui, t, r, now);
    }
    if list.iter().any(|t| t.finished() && t.state != S::Idle) {
        let b = a.cut_top(34.0).center(a.w.min(200.0), 28.0);
        ui.button(b, None, tr("Dismiss finished"), Kind::Quiet, Act::TilesClear);
    }
}
/// A gauge as a still picture, for `--render`, where no compositor moves anything.
pub fn still(p: &smooth_compose::Painter, g: &GaugeWant) {
    match (g.ring, g.at) {
        (true, at) => {
            let line = (g.r.w * 0.13).clamp(2.5, 4.0);
            let rad = g.r.w.min(g.r.h) / 2.0 - line / 2.0;
            match at {
                Some(v) => p.ring(g.r.cx(), g.r.cy(), rad, line, v, g.fill, g.track),
                None => {
                    p.ring(g.r.cx(), g.r.cy(), rad, line, 0.0, g.fill, g.track);
                    p.arc(g.r.cx(), g.r.cy(), rad, line, 0.15, 0.4, g.fill);
                }
            }
        }
        (false, at) => {
            let q = g.r.h / 2.0;
            p.fill(g.r, q, g.track);
            let (x, w) = match at {
                Some(v) => (g.r.x, if v <= 0.0 { 0.0 } else { (g.r.w * v).max(g.r.h) }),
                None => (g.r.x + g.r.w * 0.25, g.r.w * 0.3),
            };
            if w > 0.0 {
                p.fill(rect(x, g.r.y, w, g.r.h), q, g.fill);
            }
        }
    }
}
