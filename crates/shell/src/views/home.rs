//! The pill's main panel: music, timer, things kept, the day.
use super::bar::greeting;
use crate::state::*;
use crate::ui::*;
use smooth_compose::meter::Look;
use smooth_compose::Align;
use smooth_core::color::Color;
use smooth_core::config::{CardTab, Stat};
use smooth_core::date::{clock, countdown, minutes};
use smooth_core::features::Value;
use smooth_core::i18n::{capital, long_date, month, tr, weekday_short};
use smooth_core::stash::StashKind;
use smooth_core::{rect, Rect};
use std::hash::{Hash, Hasher};

const W: f32 = 456.0;
const PAD: f32 = 18.0;
const LIST: f32 = 186.0;

fn tabs(st: &State) -> Vec<Tab> {
    let h = &st.cfg.home;
    let files = smooth_core::features::effective(&st.cfg, "panels.files");
    [(h.stash, Tab::Stash), (files, Tab::Files), (h.todo, Tab::Todo), (h.notifications, Tab::Notes), (agents_tab(st), Tab::Agents)].into_iter().filter(|t| t.0).map(|t| t.1).collect()
}
/// The tab on show; the chosen one may have been switched off.
fn tab(st: &State) -> Option<Tab> {
    let t = tabs(st);
    t.iter().copied().find(|x| *x == st.tab).or(t.first().copied())
}
fn weeks(st: &State) -> usize {
    if !st.month {
        return 1;
    }
    let first = smooth_core::date::Date::new(st.day.y, st.day.m, 1);
    let start = first.week_start(st.cfg.general.week_starts_monday);
    ((first.days() - start.days()) as usize + first.month_len() as usize).div_ceil(7)
}
fn agenda_height(st: &State) -> f32 {
    let n = st.agenda(st.day).len();
    if n == 0 {
        40.0
    } else {
        n.min(4) as f32 * 40.0
    }
}

/// The Agents tab is there while it is switched on and something can come into it (D6).
fn agents_tab(st: &State) -> bool {
    let c = &st.cfg;
    smooth_core::features::effective(c, "agents.tab") && (c.tiles.on || c.alerts.agents != smooth_core::config::Agents::Off)
}
/// Tiles that need the user, for the count on the tab.
fn asking(st: &State) -> usize {
    super::tiles::listed(st).iter().filter(|t| t.state == smooth_core::tiles::State::Asks).count()
}
/// The tabs of the open island on its own that are on and built.
pub fn card_tabs(st: &State) -> Vec<CardTab> {
    let h = &st.cfg.home;
    st.cfg
        .island
        .tabs
        .iter()
        .copied()
        .filter(|t| match t {
            CardTab::Music | CardTab::Controls => true,
            CardTab::Widgets => true,
            CardTab::Notes => h.notifications,
            CardTab::Clips => smooth_core::features::effective(&st.cfg, "home.stash"),
            CardTab::Todo => h.todo,
            CardTab::Files => smooth_core::features::effective(&st.cfg, "panels.files"),
            CardTab::Agents => agents_tab(st),
        })
        .collect()
}
/// The tab on show.
pub fn card_tab(st: &State) -> Option<CardTab> {
    let t = card_tabs(st);
    t.iter().copied().find(|x| *x == st.cfg.island.last_tab).or(t.first().copied())
}
/// The list a tab shows, for those that are lists.
pub fn list_of(t: CardTab) -> Option<Tab> {
    match t {
        CardTab::Notes => Some(Tab::Notes),
        CardTab::Clips => Some(Tab::Stash),
        CardTab::Files => Some(Tab::Files),
        CardTab::Todo => Some(Tab::Todo),
        CardTab::Agents => Some(Tab::Agents),
        _ => None,
    }
}
/// The open island shows the rings of the stats: they are measured while it does.
pub fn rings_shown(st: &State) -> bool {
    st.alone() && card_tab(st) == Some(CardTab::Music)
}
const RINGS: f32 = 76.0;
/// What the wheel does over the open card on its own (I7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wheel {
    Tabs,
    Volume,
    Scroll,
}
/// The wheel at `y` units from the top of the open card.
pub fn wheel_at(st: &State, y: f32) -> Wheel {
    let tabs = PAD + 50.0 + 12.0;
    let media = tabs + 36.0 + 12.0;
    if (tabs..tabs + 36.0).contains(&y) {
        Wheel::Tabs
    } else if card_tab(st) == Some(CardTab::Music) && st.cfg.home.media && st.track.is_some() && (media..media + MEDIA_H).contains(&y) {
        Wheel::Volume
    } else {
        Wheel::Scroll
    }
}
/// The open card's size against the usual one (A6): more room, the same text.
fn open_size(st: &State) -> f32 {
    st.cfg.island.open_size.clamp(80.0, 140.0) / 100.0
}
fn list_height(st: &State) -> f32 {
    (LIST * open_size(st)).round()
}
fn card_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let h = &st.cfg.home;
    let mut y = PAD + 50.0 + 12.0 + 36.0 + 12.0;
    y += match card_tab(st) {
        Some(CardTab::Music) => (if h.media && st.track.is_some() { MEDIA_H + 10.0 } else { 0.0 }) + if h.timer { 62.0 } else { 0.0 } + RINGS,
        Some(CardTab::Widgets) => super::widget::island_height(st),
        Some(CardTab::Controls) => super::quick::controls_height(st, ctx),
        Some(t) if list_of(t).is_some() => list_height(st),
        _ => 0.0,
    };
    ((W * open_size(st)).round().min(ctx.w - 24.0), (y + PAD).min(ctx.h - 24.0))
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if st.alone() {
        return card_size(st, ctx);
    }
    let h = &st.cfg.home;
    let mut y = PAD + 50.0 + 12.0;
    if h.media && st.track.is_some() {
        y += MEDIA_H + 10.0;
    }
    if h.timer {
        y += 52.0 + 10.0;
    }
    if tab(st).is_some() {
        y += 36.0 + 10.0 + LIST + 10.0;
    }
    if h.calendar {
        y += 34.0 + 22.0 + weeks(st) as f32 * 40.0 + 8.0 + agenda_height(st) + 8.0 + 40.0 + PAD - 4.0;
    }
    (W, y.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let h = &st.cfg.home;
    let mut a = ui.p.area().inset(PAD, PAD);
    if st.alone() {
        head(ui, a.cut_top(50.0));
        a.cut_top(12.0);
        return card(ui, a);
    }
    let mut head = a.cut_top(50.0);
    a.cut_top(12.0);
    let set = head.cut_right(36.0);
    ui.icon_button(set.center(34.0, 34.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(ui.st.last_page())));
    if let Some(r) = st.update.newer() {
        let b = head.cut_right(36.0).center(30.0, 30.0);
        ui.p.fill(b, 15.0, c.accent.alpha(0.18));
        ui.p.icon(g::DOWNLOAD, b, 14.0, c.accent);
        ui.spot(b, &tr("Update to {}").replace("{}", &r.version.to_string()), 15.0, Act::Open(What::Update));
        head.cut_right(8.0);
    }
    let time = st.clock(minutes(st.now));
    let w = ui.p.measure(&time, 30.0, 600) + 6.0;
    ui.right(&time, head.cut_right(w), 30.0, 600, c.text);
    head.cut_right(10.0);
    ui.text(&greeting(st), rect(head.x, head.y + 2.0, head.w, 26.0), 19.0, 600, c.text);
    ui.text(&capital(&long_date(st.today())), rect(head.x, head.y + 28.0, head.w, 18.0), 12.5, 400, c.dim);

    if h.media && st.track.is_some() {
        media(ui, a.cut_top(MEDIA_H));
        a.cut_top(10.0);
    }
    if h.timer {
        timer(ui, a.cut_top(52.0));
        a.cut_top(10.0);
    }
    if let Some(on) = tab(st) {
        let items: Vec<_> = tabs(st)
            .into_iter()
            .map(|t| {
                let (name, n) = match t {
                    Tab::Stash => (tr("Stash"), 0),
                    Tab::Files => (tr("Files"), 0),
                    Tab::Todo => (tr("To do"), st.todos.iter().filter(|t| !t.done).count()),
                    Tab::Notes => (tr("Notifications"), st.unread()),
                    Tab::Agents => (tr("Agents"), asking(st)),
                };
                (if n > 0 { format!("{name}  {n}") } else { name.to_string() }, t == on, Act::Tab(t))
            })
            .collect();
        ui.segments(a.cut_top(36.0), &items);
        a.cut_top(10.0);
        lists(ui, on, a.cut_top(LIST));
        a.cut_top(10.0);
    }
    if h.calendar {
        calendar(ui, a);
    }
}

/// Greeting, date, clock, and the way to the settings.
fn head(ui: &mut Ui, mut head: Rect) {
    let (st, c) = (ui.st, ui.c);
    let set = head.cut_right(36.0);
    ui.icon_button(set.center(34.0, 34.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(ui.st.last_page())));
    if let Some(r) = st.update.newer() {
        let b = head.cut_right(36.0).center(30.0, 30.0);
        ui.p.fill(b, 15.0, c.accent.alpha(0.18));
        ui.p.icon(g::DOWNLOAD, b, 14.0, c.accent);
        ui.spot(b, &tr("Update to {}").replace("{}", &r.version.to_string()), 15.0, Act::Open(What::Update));
        head.cut_right(8.0);
    }
    let time = st.clock(minutes(st.now));
    let w = ui.p.measure(&time, 30.0, 600) + 6.0;
    ui.right(&time, head.cut_right(w), 30.0, 600, c.text);
    head.cut_right(10.0);
    ui.text(&greeting(st), rect(head.x, head.y + 2.0, head.w, 26.0), 19.0, 600, c.text);
    ui.text(&capital(&long_date(st.today())), rect(head.x, head.y + 28.0, head.w, 18.0), 12.5, 400, c.dim);
}

/// The open island on its own: one card with tabs.
fn card(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let h = &st.cfg.home;
    let Some(on) = card_tab(st) else { return };
    tab_row(ui, a.cut_top(36.0), on);
    a.cut_top(12.0);
    match on {
        CardTab::Music => {
            if h.media && st.track.is_some() {
                media(ui, a.cut_top(MEDIA_H));
                a.cut_top(10.0);
            }
            if h.timer {
                timer(ui, a.cut_top(52.0));
                a.cut_top(10.0);
            }
            rings(ui, a.cut_top(RINGS));
        }
        CardTab::Widgets => super::widget::island(ui, a),
        CardTab::Controls => super::quick::controls(ui, a),
        t => {
            let Some(list) = list_of(t) else { return };
            lists(ui, list, a.cut_top(list_height(st)));
        }
    }
}

/// A tab's name and its icon.
pub fn tab_name(t: CardTab) -> (&'static str, char) {
    match t {
        CardTab::Music => (tr("Music"), g::HEADPHONES),
        CardTab::Widgets => (tr("Widgets"), g::APPS),
        CardTab::Notes => (tr("Alerts"), g::BELL),
        CardTab::Clips => (tr("Copied"), g::STASH),
        CardTab::Todo => (tr("To do"), g::TODO),
        CardTab::Controls => (tr("Controls"), g::SUN),
        CardTab::Files => (tr("Files"), g::FOLDER),
        CardTab::Agents => (tr("Agents"), g::CODE),
    }
}
/// The tabs of the open card. Each has an icon (shown when every tab has room for it), a name with its shortcut for
/// screen readers, and can be dragged to another place.
fn tab_row(ui: &mut Ui, r: Rect, on: CardTab) {
    let st = ui.st;
    let tabs = card_tabs(st);
    let labels: Vec<String> = tabs
        .iter()
        .map(|t| {
            let n = match t {
                CardTab::Notes => st.unread(),
                CardTab::Todo => st.todos.iter().filter(|t| !t.done).count(),
                CardTab::Agents => asking(st),
                _ => 0,
            };
            let name = tab_name(*t).0;
            if n > 0 {
                format!("{name} {n}")
            } else {
                name.to_string()
            }
        })
        .collect();
    ui.p.fill(r, 12.0, ui.c.well);
    let inner = r.inset(3.0, 3.0);
    let mut cells = inner.columns(tabs.len().max(1), 3.0);
    // With many tabs an equal share cuts the long names while the short ones have room to spare: each gets what it
    // needs, and the rest is shared.
    let wide: Vec<f32> = labels.iter().map(|l| ui.p.measure(l, 12.0, 600) + 9.0).collect();
    let spare = inner.w - 3.0 * cells.len().saturating_sub(1) as f32 - wide.iter().sum::<f32>();
    if spare >= 0.0 && cells.iter().zip(&wide).any(|(c, w)| *w > c.w) {
        let (mut x, more) = (inner.x, spare / cells.len() as f32);
        for (c, w) in cells.iter_mut().zip(&wide) {
            (c.x, c.w) = (x, w + more);
            x += c.w + 3.0;
        }
    }
    let icons = cells.first().is_some_and(|c| labels.iter().all(|l| ui.p.measure(l, 12.0, 600) + 26.0 <= c.w));
    for (k, ((t, label), cell)) in tabs.iter().zip(&labels).zip(cells).enumerate() {
        let here = *t == on;
        if here {
            ui.p.fill(cell, 9.5, ui.c.raised);
        }
        let col = if here { ui.c.text } else { ui.c.dim };
        let mut a = cell.inset(4.0, 0.0);
        if icons {
            let w = ui.p.measure(label, 12.0, if here { 600 } else { 400 }) + 18.0;
            let mut b = a.center(w, a.h);
            ui.p.icon(tab_name(*t).1, b.cut_left(14.0), 12.0, col);
            b.cut_left(4.0);
            a = b;
        }
        ui.center(label, a, 12.0, if here { 600 } else { 400 }, col);
        let spoken = format!("{label} (Ctrl+{})", k + 1);
        let s = ui.spot(cell, &spoken, 9.5, Act::Card(*t));
        s.role = Role::Radio(here);
        s.drag = Some(format!("tab:{}", CardTab::ALL.iter().position(|x| x == t).unwrap_or(0)));
    }
}

/// Small rings for processor, memory, storage, network and battery. A click opens the details, out of the island.
fn rings(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let stats = [Stat::Cpu, Stat::Memory, Stat::Disk, Stat::Network];
    let n = stats.len() + st.battery.is_some() as usize;
    let cols = r.inset(6.0, 8.0).columns(n, 4.0);
    for (i, col) in cols.into_iter().enumerate() {
        let (v, number, glyph, name, act) = match stats.get(i) {
            Some(s) => {
                let (v, number, glyph, name) = super::bar::stat(st, *s);
                (v, number, glyph, name, Act::Open(What::Widget(smooth_core::island::stat_island(*s))))
            }
            None => {
                let b = st.battery.as_ref().unwrap();
                let v = b.percent as f32 / 100.0;
                (v, format!("{}%", b.percent), super::bar::battery_glyph(b), "Battery", Act::Open(What::Quick(Quick::Power)))
            }
        };
        let (cx, cy) = (col.cx(), col.y + 22.0);
        // Load turns warm as it fills; the network ring only says how busy it is, and the battery how full.
        let colour = match i {
            3 => c.accent,
            4 if v <= 0.1 => c.bad,
            4 => c.good,
            _ => super::bar::load_color(&c, v),
        };
        ui.p.ring(cx, cy, 17.0, 3.0, v, colour, c.track);
        ui.p.icon(glyph, rect(cx - 10.0, cy - 10.0, 20.0, 20.0), 12.0, c.dim);
        ui.center(&number, rect(col.x, col.y + 42.0, col.w, 16.0), 12.0, 600, c.text);
        let s = ui.spot(col, &format!("{}: {number}", tr(name)), 12.0, act);
        s.detail = tr(name).into();
    }
}

/// A list tab: the field for a new to-do, the rows, or what to say when there are none.
fn lists(ui: &mut Ui, on: Tab, mut list: Rect) {
    let st = ui.st;
    if on == Tab::Todo {
        ui.field(list.cut_bottom(36.0), Field::Todo, tr("Add a to-do"), Some(g::ADD), 13.0);
        list.cut_bottom(6.0);
    }
    let n = rows(st, on);
    if n == 0 {
        match on {
            Tab::Stash => ui.empty(list, g::STASH, tr("Nothing here yet"), tr("What you copy waits here for you")),
            Tab::Files => ui.empty(list, g::FOLDER, tr("Drop files here"), tr("Files, folders, links and text wait here until you drag them somewhere")),
            Tab::Todo => ui.empty(list, g::TODO, tr("All done"), tr("Write down what you must not forget")),
            Tab::Notes if st.notes_denied => {
                ui.empty(rect(list.x, list.y, list.w, list.h - 40.0), g::BELL, tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"));
                let b = rect(list.cx() - 80.0, list.bottom() - 44.0, 160.0, 32.0);
                ui.button(b, None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-notifications".into()));
            }
            Tab::Notes => ui.empty(list, g::BELL, tr("No notifications"), tr("Enjoy the quiet")),
            Tab::Agents => {
                ui.empty(rect(list.x, list.y, list.w, list.h - 40.0), g::CODE, tr("Nothing running"), tr("Try hyaloctl run -- cargo build, or connect an agent in the settings"));
                let b = rect(list.cx() - 80.0, list.bottom() - 44.0, 160.0, 32.0);
                ui.button(b, None, tr("Agent settings"), Kind::Normal, Act::Open(What::Settings(smooth_core::features::Page::Agents)));
            }
        }
    } else {
        let extra = if on == Tab::Todo { 0.0 } else { 34.0 };
        ui.out.body = Some((list, n as f32 * row_height(on) + extra));
    }
}

/// Height of the music card (A13, A14, I18).
pub const MEDIA_H: f32 = 160.0;

fn media(ui: &mut Ui, r: Rect) {
    use smooth_core::config::{MusicBack, Progress as P};
    use smooth_platform::media::Cmd;
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let soft = st.cfg.music.back == MusicBack::Cover && st.soft.is_some();
    if soft {
        ui.out.soft = Some((r, 18.0));
    } else {
        ui.card(r);
    }
    // The cover's colour, made readable on what lies behind it.
    let behind = if soft {
        if c.dark {
            smooth_core::color::rgb(0x1a1a1a)
        } else {
            Color::WHITE
        }
    } else {
        c.card
    };
    let tint = smooth_core::music::readable_on(super::bar::music_color(st), behind, 4.5);
    let mut a = r.inset(12.0, 12.0);
    let mut volume = a.cut_bottom(24.0);
    a.cut_bottom(4.0);
    let mut cover = a.cut_left(92.0);
    cover.h = cover.h.min(92.0);
    match &st.cover {
        Some(k) => ui.p.image(&k.1, cover, 13.0, 1.0),
        None => {
            ui.p.fill(cover, 13.0, c.track);
            ui.picture(&IconRef::App(t.app.clone()), cover.center(44.0, 44.0));
        }
    }
    // The playing app, small, on the cover's corner.
    if st.cover.is_some() {
        let sign = rect(cover.right() - 22.0, cover.bottom() - 22.0, 18.0, 18.0);
        ui.p.circle(sign.cx(), sign.cy(), 11.0, c.card);
        ui.picture(&IconRef::App(t.app.clone()), sign);
    }
    a.cut_left(14.0);
    let mut top = a.cut_top(40.0);
    let mut corner = top.cut_right(30.0 * (1 + usize::from(t.sources > 1) + usize::from(smooth_core::lyrics::allowed(&st.cfg))) as f32);
    let (gl, label, other) = if soft { (g::COLOR, tr("Plain background"), "plain") } else { (g::COLOR, tr("Cover colours behind"), "cover") };
    ui.icon_button(rect(corner.right() - 28.0, corner.y, 28.0, 28.0), gl, label, Act::Feature("look.music_back", Value::Pick(other.into())));
    corner.cut_right(30.0);
    if smooth_core::lyrics::allowed(&st.cfg) {
        ui.icon_button(rect(corner.right() - 28.0, corner.y, 28.0, 28.0), g::MUSIC, tr("Lyrics"), Act::LyricsWindow);
        corner.cut_right(30.0);
    }
    if t.sources > 1 {
        ui.icon_button(rect(corner.right() - 28.0, corner.y, 28.0, 28.0), g::CAST, tr("Another player"), Act::Media(Cmd::Other));
    }
    let title = rect(top.x, top.y, top.w, 21.0);
    let style = Ui::style(14.5, 600, c.text, Align::Left);
    if ui.p.measure(&t.title, 14.5, 600) > title.w && st.cfg.look.marquee && st.look.animations {
        ui.out.marquee = Some((title, t.title.clone(), style));
    } else {
        ui.p.text(&t.title, title, style);
    }
    ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, rect(top.x, top.y + 20.0, top.w, 18.0), 12.5, 400, c.dim);
    let mut keys = a.cut_bottom(32.0);
    let now = t.now();
    if t.duration > 0.0 {
        let line = rect(a.x, a.y + 2.0, a.w, 14.0);
        let v = (now / t.duration).clamp(0.0, 1.0) as f32;
        let look = match st.cfg.music.progress {
            P::Wave => Look::Wave,
            P::Pixels => Look::Pixels,
            P::Comet => Look::Comet,
            P::Shape => Look::Shape(smooth_core::music::song_shape(&format!("{}{}", t.artist, t.title), 40)),
            P::Simple => Look::Simple,
            P::Hearts => Look::Hearts(g::HEART, g::HEART_EMPTY),
        };
        let rate = if t.rate > 0.0 { t.rate } else { 1.0 };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&t.title, t.position.to_bits(), rate.to_bits(), t.playing, t.duration.to_bits()).hash(&mut h);
        ui.out.meter = Some(Meter { r: line, look, fill: tint, track: c.track, at: v, left: t.playing.then_some(((t.duration - now) / rate) as f32), playing: t.playing, stamp: h.finish() });
        let s = ui.spot(line, tr("Position"), 0.0, if t.can_seek { Act::Slide(Slide::Seek) } else { Act::None });
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
        let w = 56.0;
        ui.text(&countdown(now as i64), keys.cut_left(w), 11.5, 400, c.dim);
        ui.right(&countdown(t.duration as i64), keys.cut_right(w), 11.5, 400, c.dim);
    }
    // The line being sung, under the bar (I18).
    if let Some(i) = super::lyrics::current(st) {
        if let Some(l) = st.lyrics_now().and_then(|s| s.lyrics.lines.get(i)).filter(|l| !l.text.is_empty()) {
            ui.text(&l.text, rect(a.x, a.y + 19.0, a.w, 17.0), 12.0, 600, tint);
        }
    }
    transport_keys(ui, keys, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
    // Volume, with the device it goes to.
    let device = st.sound.devices.iter().find(|d| d.id == st.sound.device).map(|d| d.name.as_str()).unwrap_or("");
    let name = volume.cut_right(if device.is_empty() { 0.0 } else { 150.0 });
    ui.slider(volume, if st.sound.muted { 0.0 } else { st.sound.volume }, Some(super::bar::volume_glyph(st)), tr("Volume"), Slide::Volume);
    if !device.is_empty() {
        ui.right(device, name, 11.5, 400, c.dim);
    }
}

pub(super) fn transport_keys(
    ui: &mut Ui,
    keys: Rect,
    playing: bool,
    prev: Option<smooth_platform::media::Cmd>,
    toggle: Option<smooth_platform::media::Cmd>,
    next: Option<smooth_platform::media::Cmd>,
) {
    let c = ui.c;
    let m = keys.center(128.0, 32.0);
    let [p, k, n] = [0.0, 48.0, 96.0].map(|x| rect(m.x + x, m.y, 32.0, 32.0));
    if let Some(cmd) = prev {
        ui.icon_button(p, g::PREV, tr("Previous"), Act::Media(cmd));
    }
    if let Some(cmd) = toggle {
        ui.p.circle(k.cx(), k.cy(), 16.0, c.text);
        let ink = if c.dark { smooth_core::color::rgb(0x111114) } else { smooth_core::color::Color::WHITE };
        ui.p.icon(if playing { g::PAUSE } else { g::PLAY }, k, 14.0, ink);
        ui.spot(k, if playing { tr("Pause") } else { tr("Play") }, 16.0, Act::Media(cmd));
    }
    if let Some(cmd) = next {
        ui.icon_button(n, g::NEXT, tr("Next"), Act::Media(cmd));
    }
}

fn timer(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let mut a = r.inset(10.0, 9.0);
    if let Some(t) = &st.timer {
        let left = t.left().as_secs_f32();
        let ring = a.cut_left(34.0);
        ui.p.ring(ring.cx(), ring.cy(), 13.0, 3.2, left / t.total.max(1) as f32, c.accent, c.track);
        a.cut_left(10.0);
        ui.text(&countdown(left.ceil() as i64), a.cut_left(86.0), 20.0, 600, c.text);
        ui.icon_button(a.cut_right(34.0), g::CLOSE, tr("End"), Act::TimerStop);
        a.cut_right(4.0);
        let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
        ui.icon_button(a.cut_right(34.0), gl, l, Act::TimerPause);
        ui.text(if t.focus { tr("Focus: alerts are quiet") } else { tr("Timer") }, a, 12.5, 400, c.dim);
        return;
    }
    let focus = a.cut_right(118.0);
    let m = st.cfg.home.focus_minutes;
    ui.button(focus, Some(g::FOCUS), &format!("{} {m}", tr("Focus")), Kind::Primary, Act::Focus);
    a.cut_right(8.0);
    for n in [15, 5] {
        ui.button(a.cut_right(if n > 9 { 62.0 } else { 55.0 }), None, &format!("{n} min"), Kind::Normal, Act::Timer(n * 60)).label = format!("{} {n} min", tr("Timer"));
        a.cut_right(6.0);
    }
    ui.spot(a, tr("Set a timer"), 10.0, Act::Field(Field::Timer)).role = Role::Field;
    ui.p.icon(g::TIMER, a.cut_left(20.0), 15.0, c.dim);
    a.cut_left(6.0);
    ui.edit(a, Field::Timer, tr("Timer: 1h 30…"), 13.0);
}

fn rows(st: &State, t: Tab) -> usize {
    match t {
        Tab::Stash => st.stash.items.len(),
        Tab::Files => st.shelf.items.len(),
        Tab::Todo => st.todos.len(),
        Tab::Notes => st.history.items.len(),
        Tab::Agents => super::tiles::listed(st).len(),
    }
}
fn row_height(t: Tab) -> f32 {
    match t {
        Tab::Stash | Tab::Files => 46.0,
        Tab::Todo => 36.0,
        Tab::Notes => 62.0,
        Tab::Agents => super::tiles::ROW,
    }
}
/// When a notification came: the clock time, or how long ago (P5). Repainted with the minute, and only when seen.
pub fn when(st: &State, utc: i64) -> String {
    if st.cfg.notices.clock_times {
        let local = utc + (st.now - super::bar::utc(st));
        st.clock(local.rem_euclid(86400) / 60)
    } else {
        smooth_core::notices::ago(super::bar::utc(st) - utc)
    }
}
pub fn ago(st: &State, utc: i64) -> String {
    let s = (super::bar::utc(st) - utc).max(0);
    match s {
        0..=59 => tr("now").into(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86399 => format!("{} h", s / 3600),
        _ => smooth_core::i18n::plural((s / 86400) as u64, "day", "days"),
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let t = if st.alone() { card_tab(st).and_then(list_of) } else { tab(st) };
    let Some(t) = t else { return };
    let mut a = ui.p.area();
    let h = row_height(t);
    match t {
        Tab::Stash => {
            for i in &st.stash.items {
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                let title = super::clips::title(i);
                let sub = if matches!(i.kind, StashKind::Code { .. }) { super::clips::about(i) } else { String::new() };
                let s = ui.spot(hit, &format!("{}: {title}", tr("Copy")), 12.0, Act::StashCopy(i.id));
                s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
                s.take = Some(i.id);
                r.cut_left(6.0);
                super::clips::tile(ui, i, r.cut_left(34.0).center(34.0, 34.0), 9.0);
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Delete"), Act::StashDelete(i.id));
                if i.pinned {
                    ui.p.icon(g::PIN, r.cut_right(20.0), 12.0, c.accent);
                }
                ui.right(&ago(st, i.at), r.cut_right(58.0), 11.5, 400, c.faint);
                r.cut_right(8.0);
                if sub.is_empty() {
                    ui.text(&title, r, 13.0, 400, c.text);
                } else {
                    ui.text(&title, rect(r.x, r.y + 5.0, r.w, 20.0), 14.0, 600, c.text);
                    ui.text(&sub, rect(r.x, r.y + 24.0, r.w, 16.0), 11.5, 400, c.dim);
                }
            }
            let [more, clear] = a.center(a.w.min(340.0), 28.0).columns(2, 8.0)[..] else { return };
            ui.button(more, None, tr("Show everything"), Kind::Quiet, Act::Open(What::Clips));
            ui.button(clear, None, tr("Clear everything"), Kind::Quiet, Act::StashClear);
        }
        Tab::Files => shelf(ui, a, h),
        Tab::Agents => super::tiles::body(ui, a),
        Tab::Todo => {
            for (i, t) in st.todos.iter().enumerate() {
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                let s = ui.spot(hit, &t.text, 10.0, Act::TodoDone(i));
                s.role = Role::Toggle(t.done);
                r.cut_left(8.0);
                let b = r.cut_left(20.0).center(18.0, 18.0);
                if t.done {
                    ui.p.fill(b, 6.0, c.accent);
                    ui.p.icon(g::CHECK, b, 11.0, c.on_accent);
                } else {
                    ui.p.stroke(b, 6.0, 1.6, c.faint);
                }
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::TodoDelete(i));
                ui.text(&t.text, r, 13.0, 400, if t.done { c.faint } else { c.text });
            }
        }
        Tab::Notes => {
            // What the island said, grouped by app (P4).
            for i in st.history.grouped() {
                let n = &st.history.items[i];
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                ui.spot(hit, &format!("{}: {}. {}", n.name, n.title, n.text), 12.0, Act::HeardOpen(i));
                r.cut_left(8.0);
                let face = st.notes.iter().find(|w| w.id == n.id && n.id != 0).cloned();
                let note = face.unwrap_or_else(|| smooth_platform::notify::Note {
                    id: n.id,
                    app: n.name.clone(),
                    aumid: n.app.clone(),
                    title: n.title.clone(),
                    body: n.text.clone(),
                    at: n.at,
                    face: None,
                    link: None,
                });
                ui.sender(&note, r.cut_left(34.0).center(32.0, 32.0));
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::HeardDismiss(i));
                if !n.app.is_empty() {
                    ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::MUTE, tr("Mute this app"), Act::HeardMute(i));
                }
                ui.right(&when(st, n.at), rect(r.right() - 70.0, r.y + 8.0, 66.0, 16.0), 11.5, 400, c.faint);
                let title = if n.count > 1 { format!("{} ({})", n.title, n.count) } else { n.title.clone() };
                ui.text(&title, rect(r.x, r.y + 6.0, r.w - 74.0, 20.0), 13.0, 600, c.text);
                let body = if n.text.is_empty() { n.name.clone() } else { n.text.replace('\n', " ") };
                ui.p.text(&body, rect(r.x, r.y + 25.0, r.w, 32.0), smooth_compose::TextStyle { size: 12.0, weight: 400, align: Align::Left, color: c.dim, wrap: true });
            }
            ui.button(a.center(170.0, 28.0), None, tr("Clear everything"), Kind::Quiet, Act::NotesClear);
        }
    }
}

/// Number of a thing on the shelf as something to drag out (`take`), and all of them at once.
pub const SHELF: u64 = 1 << 48;
pub const SHELF_ALL: u64 = SHELF | 0xffff_ffff;

/// The file shelf: what was dropped on the island, to open, copy or drag somewhere else (P6).
fn shelf(ui: &mut Ui, mut a: Rect, h: f32) {
    use smooth_core::shelf::{From, Thing};
    let (st, c) = (ui.st, ui.c);
    for i in &st.shelf.items {
        let mut r = a.cut_top(h);
        let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
        let gone = st.shelf_gone.contains(&i.id);
        let name = i.name();
        let s = ui.spot(hit, &format!("{}: {name}", tr("Open")), 12.0, if gone { Act::None } else { Act::ShelfOpen(i.id) });
        s.alt = Act::Open(What::Menu(Menu::Shelf(i.id)));
        s.take = (!gone).then_some(SHELF | i.id as u64);
        r.cut_left(6.0);
        let tile = r.cut_left(34.0).center(34.0, 34.0);
        match &i.thing {
            Thing::File(p) if !gone => match st.icon(&format!("{}{p}", crate::icons::THUMB)) {
                Some(b) => ui.p.image(&b, tile, 8.0, 1.0),
                None => ui.picture(&IconRef::File(p.clone()), tile.center(28.0, 28.0)),
            },
            t => {
                ui.p.fill(tile, 9.0, c.track);
                let glyph = match t {
                    Thing::Link(_) => g::LINK,
                    Thing::Text(_) => g::TEXT,
                    Thing::File(_) => g::FILE,
                };
                ui.p.icon(glyph, tile, 14.0, if gone { c.faint } else { c.dim });
            }
        }
        r.cut_left(10.0);
        ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Remove from the shelf"), Act::ShelfRemove(i.id));
        if i.path().is_some() && !gone {
            ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::FOLDER, tr("Show in folder"), Act::ShelfReveal(i.id));
        }
        ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::COPY, tr("Copy"), Act::ShelfCopy(i.id));
        r.cut_right(6.0);
        let sub = if gone {
            tr("Missing: moved or deleted").to_string()
        } else {
            let from = match i.from {
                From::Screenshot => tr("Screenshot"),
                From::Recording => tr("Screen recording"),
                From::Phone => tr("From the phone"),
                From::Dropped => "",
            };
            let place = match &i.thing {
                Thing::File(_) => i.folder(),
                Thing::Link(_) => tr("Link").to_string(),
                Thing::Text(_) => tr("Text").to_string(),
            };
            [from.to_string(), place, ago(st, i.at)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
        };
        ui.text(&name, rect(r.x, r.y + 6.0, r.w, 19.0), 13.0, 600, if gone { c.faint } else { c.text });
        ui.text(&sub, rect(r.x, r.y + 25.0, r.w, 16.0), 11.5, 400, if gone { c.bad } else { c.dim });
    }
    let phone = smooth_core::features::effective(&st.cfg, "panels.phone");
    let row = a.center(a.w.min(if phone { 420.0 } else { 340.0 }), 28.0).columns(if phone { 3 } else { 2 }, 8.0);
    let (all, clear) = (row[0], row[row.len() - 1]);
    if phone {
        ui.button(row[1], Some(g::PHONE), tr("To the phone"), Kind::Quiet, Act::Open(What::Phone));
    }
    let any = st.shelf.items.iter().any(|i| i.path().is_some() && !st.shelf_gone.contains(&i.id));
    let b = ui.button(all, Some(g::DRAG), tr("Drag all"), Kind::Quiet, Act::None);
    b.take = any.then_some(SHELF_ALL);
    b.label = tr("Drag all files out: press and move").into();
    ui.button(clear, None, tr("Clear the shelf"), Kind::Quiet, Act::ShelfClear);
}

fn calendar(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let monday = st.cfg.general.week_starts_monday;
    let today = st.today();
    let mut head = a.cut_top(34.0);
    let step = |n: i64| Act::Day(if st.month { st.day.add_months(n as i32) } else { st.day.add(n * 7) });
    ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Later"), step(1));
    ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Earlier"), step(-1));
    if st.day != today {
        ui.button(head.cut_right(68.0).inset(2.0, 3.0), None, tr("Today"), Kind::Normal, Act::Day(today));
    }
    let title = format!("{} {}", month(st.day.m), st.day.y);
    let w = ui.p.measure(&title, 14.0, 600) + 34.0;
    let mut t = head.cut_left(w);
    ui.spot(t.inset(-4.0, 3.0), tr("Whole month"), 9.0, Act::Month).role = Role::Toggle(st.month);
    ui.p.icon(g::DOWN, t.cut_right(20.0), 10.0, c.dim);
    ui.text(&title, t, 14.0, 600, c.text);

    let first = if st.month { smooth_core::date::Date::new(st.day.y, st.day.m, 1) } else { st.day }.week_start(monday);
    let names = a.cut_top(22.0).columns(7, 4.0);
    for (i, r) in names.into_iter().enumerate() {
        ui.center(weekday_short(first.add(i as i64).weekday()).trim_end_matches('.'), r, 11.5, 400, c.faint);
    }
    for week in 0..weeks(st) {
        for (i, r) in a.cut_top(40.0).inset(0.0, 1.0).columns(7, 4.0).into_iter().enumerate() {
            let d = first.add((week * 7 + i) as i64);
            let on = d == st.day;
            let q = r.center(36.0, 36.0);
            if on {
                ui.p.fill(q, 12.0, c.accent);
            } else if d == today {
                ui.p.stroke(q, 12.0, 1.5, c.accent);
            }
            let col = if on {
                c.on_accent
            } else if st.month && d.m != st.day.m {
                c.faint
            } else {
                c.text
            };
            ui.center(&d.d.to_string(), rect(q.x, q.y - 1.0, q.w, q.h - 4.0), 13.5, 600, col);
            for k in 0..st.agenda(d).len().min(3) {
                let n = st.agenda(d).len().min(3) as f32;
                ui.p.circle(q.cx() + (k as f32 - (n - 1.0) / 2.0) * 5.0, q.bottom() - 6.5, 1.7, if on { c.on_accent } else { c.accent });
            }
            ui.spot(q, &long_date(d), 12.0, Act::Day(d)).role = Role::Radio(on);
        }
    }
    a.cut_top(8.0);
    let list = st.agenda(st.day);
    if list.is_empty() {
        ui.text(tr("Nothing planned"), a.cut_top(40.0).inset(4.0, 0.0), 13.0, 400, c.dim);
    }
    for (i, (start, end, title, place, own)) in list.iter().take(4).enumerate() {
        let mut r = a.cut_top(40.0).inset(0.0, 2.0);
        ui.p.fill(r, 11.0, c.card);
        let all_day = end - start >= 86400 || minutes(*start) == 0 && (own.is_some() || end > start && minutes(*end) == 0);
        let past = if all_day { st.day < today } else { *end.max(start) < st.now };
        ui.p.fill(rect(r.x + 7.0, r.y + 8.0, 3.0, r.h - 16.0), 1.5, if past { c.faint } else { c.accent });
        r.cut_left(18.0);
        let when = if all_day { tr("All day").to_string() } else { clock(minutes(*start), st.h24()) };
        ui.text(&when, r.cut_left(62.0), 12.5, 600, c.dim);
        if let Some(k) = own {
            ui.icon_button(r.cut_right(32.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::EventDelete(*k));
        }
        if i == 3 && list.len() > 4 {
            ui.right(&format!("+{}", list.len() - 4), r.cut_right(34.0).inset(6.0, 0.0), 12.0, 600, c.dim);
        }
        let w = ui.p.measure(title, 13.0, 400).min(r.w);
        ui.text(title, r, 13.0, 400, if past { c.dim } else { c.text });
        if !place.is_empty() && r.w - w > 60.0 {
            ui.text(place, rect(r.x + w + 10.0, r.y, r.w - w - 18.0, r.h), 12.0, 400, c.faint);
        }
    }
    a.cut_top(8.0);
    let hint = if st.day == today { tr("Add to today: lunch 13:00") } else { tr("Add to this day: lunch 13:00") };
    ui.field(a.cut_top(40.0), Field::Agenda, hint, Some(g::ADD), 13.0);
}
