//! The bar: the islands and the pill at rest.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::Align;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Ai, Count, Detail, DiskShows, Island, Resting, Stat};
use smooth_core::date::{countdown, minutes, span, Date};
use smooth_core::feeds::Sky;
use smooth_core::i18n::{plural, tr, weekday_short};
use smooth_core::{rect, Rect};

pub const H: f32 = 40.0;
pub const PILL_H: f32 = 46.0;
pub const SLOT: f32 = 42.0;
/// The sprite of the mark, among those of the apps.
const START: &str = "start:";
/// The picture of a screenshot in the pill.
const SHOT_H: f32 = 34.0;
const SHOT_GAP: f32 = 6.0;
pub const SHOT_ROUND: f32 = 10.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);
/// The most the resting island on its own takes along the top. Stats beside the music fit into what is left.
pub const REST_MAX: f32 = 470.0;
/// One item of the upright island on a side.
const UPRIGHT_ITEM: f32 = 40.0;
/// How high the GIF on the bar is, in units of the interface.
pub const GIF_H: f32 = 30.0;

/// How thick a part is on a bar at the left or right.
pub const UP: f32 = 44.0;
/// Space above the first and below the last line of a part in a column. With the gap after the last line it
/// matches the space a part has at both ends in a row, so the apps fit as `taskbar::fit` counts them.
const COL_PAD: f32 = 6.5;
const LINE_GAP: f32 = 3.0;

/// Lays things out from left to right, or, on a bar at the left or right, in short lines down a column: what does
/// not fit beside the last thing starts a new line, and nothing is turned. Without a painter it only measures.
struct Flow<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    sh: &'u Shared,
    c: Palette,
    /// In a row, where the next thing goes.
    x: f32,
    /// How thick the bar is: the height of a row, the width of a column.
    h: f32,
    col: Option<Col>,
    /// How many things were put down.
    n: usize,
}

/// The lines of a column. A first pass measures them, so that the second can centre each one.
#[derive(Clone, Default)]
struct Col {
    /// The top of the current line, its width so far without a gap at its end, its height, and the gap waiting.
    y: f32,
    w: f32,
    line: f32,
    wait: f32,
    /// Lines finished so far, and the lines the first pass measured.
    done: Vec<(f32, f32)>,
    known: Vec<(f32, f32)>,
}
impl Col {
    fn new(known: Vec<(f32, f32)>) -> Col {
        Col { y: COL_PAD, known, ..Default::default() }
    }
    fn br(&mut self) {
        if self.w > 0.0 {
            self.done.push((self.w, self.line));
            self.y += self.line + LINE_GAP;
        }
        (self.w, self.line, self.wait) = (0.0, 0.0, 0.0);
    }
    /// How long the column is once finished.
    fn length(&mut self) -> f32 {
        self.br();
        if self.done.is_empty() {
            0.0
        } else {
            (self.y - LINE_GAP + COL_PAD).ceil()
        }
    }
}

/// Where a flow was, to see later how much it has added since.
#[derive(Clone)]
struct Mark {
    x: f32,
    col: Option<Col>,
    n: usize,
}

impl<'a, 'p> Flow<'_, 'a, 'p> {
    fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let tall = w.min(self.h).max(14.0);
        self.put(w, tall, f);
    }
    /// Something `w` wide; in a column it is `tall` high, in a row as high as the row.
    fn put(&mut self, w: f32, tall: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        self.n += 1;
        let r = match &mut self.col {
            None => {
                let r = rect(self.x, 0.0, w, self.h);
                self.x += w;
                r
            }
            Some(c) => {
                let w = w.min(self.h);
                if c.w > 0.0 && c.w + c.wait + w > self.h + 0.5 {
                    c.br();
                }
                let x = if c.w > 0.0 { c.w + c.wait } else { 0.0 };
                c.w = x + w;
                c.wait = 0.0;
                c.line = c.line.max(tall);
                let (lw, lh) = c.known.get(c.done.len()).copied().unwrap_or((c.w, c.line));
                rect(((self.h - lw) / 2.0).max(0.0) + x, c.y, w, lh)
            }
        };
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
    }
    fn gap(&mut self, w: f32) {
        match &mut self.col {
            None => self.x += w,
            // Space between things on one line; a line never starts with it.
            Some(c) if c.w > 0.0 => c.wait += w,
            Some(_) => {}
        }
    }
    /// In a column, what comes next starts a new line.
    fn br(&mut self) {
        if let Some(c) = &mut self.col {
            c.br();
        }
    }
    fn upright(&self) -> bool {
        self.col.is_some()
    }
    fn mark(&self) -> Mark {
        Mark { x: self.x, col: self.col.clone(), n: self.n }
    }
    /// Forget what was added since `m`.
    fn back_to(&mut self, m: Mark) {
        (self.x, self.col, self.n) = (m.x, m.col, m.n);
    }
    /// What was added since `m`, as one place: the part of the row, or the lines of the column.
    fn since(&self, m: &Mark) -> Rect {
        match (&self.col, &m.col) {
            (Some(c), Some(was)) => {
                let top = was.y;
                let line = c.known.get(c.done.len()).map_or(c.line, |l| l.1);
                let bottom = if c.w > 0.0 { c.y + line } else { c.y - LINE_GAP };
                rect(2.0, top - 2.0, self.h - 4.0, (bottom - top + 4.0).max(0.0))
            }
            _ => rect(m.x, 4.0, self.x - m.x, self.h - 8.0),
        }
    }
    fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit. In a column a
    /// text too wide for it gets smaller, down to 9 units, and is cut after that.
    fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        if self.upright() {
            let w = self.sh.measure(s, size, weight, None).0.ceil() + 1.0;
            let size = if w > self.h - 2.0 { (size * (self.h - 2.0) / w).max(9.0) } else { size };
            let w = (self.sh.measure(s, size, weight, None).0.ceil() + 1.0).min(self.h);
            return self.put(w, (size * 1.35).ceil(), |ui, r| ui.text(s, r, size, weight, col));
        }
        let w = self.sh.measure(s, size, weight, None).0.max(self.sh.measure(like, size, weight, None).0).ceil() + 1.0;
        self.add(w, |ui, r| ui.text(s, r, size, weight, col));
    }
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.put(size + 2.0, size + 6.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
}

/// The bar of this screen is at the left or right.
pub fn upright_bar(st: &State, ctx: Ctx) -> bool {
    st.bar_edge(ctx.monitor).upright()
}
/// The lines a part takes in a column, and how long that is.
fn column(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (Vec<(f32, f32)>, f32) {
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h: UP, col: Some(Col::new(vec![])), n: 0 };
    island(&mut f, st, ctx, i);
    let mut c = f.col.take().unwrap_or_default();
    let len = c.length();
    (c.done, len)
}

/// The song on the taskbar: a small cover and the title.
fn song(f: &mut Flow, st: &State) {
    let Some(t) = &st.track else { return };
    f.gap(8.0);
    f.add(26.0, |ui, r| {
        let r = r.center(26.0, 26.0);
        match &st.cover {
            Some(k) => ui.p.image(&k.1, r, 7.0, 1.0),
            None => ui.picture(&IconRef::App(t.app.clone()), r),
        }
    });
    f.gap(8.0);
    let w = (f.sh.measure(&t.title, 12.5, 600, None).0.ceil() + 2.0).clamp(40.0, 150.0);
    let c = f.c;
    f.add(w, |ui, r| ui.text(&t.title, r, 12.5, 600, c.text));
    f.gap(12.0);
}
/// The running timer on the taskbar: its ring and what is left.
fn timer(f: &mut Flow, st: &State) {
    let Some(t) = &st.timer else { return };
    let c = f.c;
    let left = t.left().as_secs_f32();
    f.gap(8.0);
    f.add(24.0, |ui, r| {
        ui.p.ring(r.cx(), r.cy(), 10.0, 2.5, left / t.total.max(1) as f32, c.accent, c.track);
        ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 10.0, c.dim);
    });
    f.gap(7.0);
    f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 13.0, 600, c.text);
    f.gap(12.0);
}

/// The size of a part at rest: along the bar and across it in a row, and as a column on a bar at the left or
/// right, where the pill in the bar is upright as the island on a side is.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    if upright_bar(st, ctx) && !(i == Island::Pill && st.alone()) {
        if i == Island::Pill {
            let s = upright_size(st);
            return (s.1, s.0);
        }
        return (UP, column(st, sh, ctx, i).1);
    }
    let h = if i == Island::Pill { pill_height(st) } else { H };
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h, col: None, n: 0 };
    island(&mut f, st, ctx, i);
    (f.x.ceil(), h)
}
/// How long a part is along the bar.
pub fn length(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> f32 {
    let s = size(st, sh, ctx, i);
    if upright_bar(st, ctx) && !(i == Island::Pill && st.alone()) {
        s.1
    } else {
        s.0
    }
}
pub fn pill_height(st: &State) -> f32 {
    match st.pill() {
        Pill::Toast => 62.0,
        _ => PILL_H,
    }
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c, h) = (ui.st, ui.ctx, ui.c, ui.p.area().h);
    let sh = ui.p.shared();
    let alone = i == Island::Pill && st.alone();
    if alone && st.isle(ctx.monitor) == smooth_core::island::Show::Line {
        // Only the thin line: resting the pointer on it opens the island.
        let a = ui.p.area();
        ui.spot(a, tr("Island"), a.h / 2.0, Act::Toggle(What::Home));
        return;
    }
    let column = upright_bar(st, ctx) && !alone;
    if (alone && ui.p.area().h > ui.p.area().w * 1.5) || (column && i == Island::Pill) {
        return upright(ui);
    }
    if let Some(whole) = whole(st, i) {
        let a = ui.p.area();
        let s = ui.spot(a, &whole.0, a.h / 2.0, whole.1);
        s.alt = Act::Open(What::Menu(if i == Island::Lang { Menu::Lang } else { Menu::Bar }));
        s.detail = detail(st, i);
        s.take = st.shot.map(|s| s.id).filter(|_| i == Island::Pill && st.pill() == Pill::Shot);
        // Without words on it, it says them when pointed at.
        s.tip = (i == Island::Ai && st.cfg.ai.detail == Detail::Rings).then(|| s.detail.clone());
    }
    if column {
        let w = ui.p.area().w;
        let known = self::column(st, sh, ctx, i).0;
        return island(&mut Flow { ui: Some(ui), sh, c, x: 0.0, h: w, col: Some(Col::new(known)), n: 0 }, st, ctx, i);
    }
    island(&mut Flow { ui: Some(ui), sh, c, x: 0.0, h, col: None, n: 0 }, st, ctx, i);
}

/// What an island says, in words.
fn detail(st: &State, i: Island) -> String {
    let s = &st.stats;
    match i {
        Island::Memory if s.mem_total > 0 => format!("{}, {}", percent(s.mem_used as f32 / s.mem_total as f32), bytes(s.mem_used)),
        Island::Cpu => percent(s.cpu),
        Island::Disk => s.disks.first().map_or(String::new(), |d| match st.cfg.bar.disk {
            DiskShows::Free => format!("{}: {} {}", d.letter, bytes(d.free), tr("free")),
            DiskShows::Activity => format!("{}: {} {}", d.letter, percent(d.busy), tr("active")),
        }),
        Island::Network => format!("{} {}, {} {}", tr("Download"), speed(s.down), tr("Upload"), speed(s.up)),
        Island::Ai => {
            let all: Vec<_> = on_bar(st).map(|(p, w)| format!("{} {}", p.name, percent(st.cfg.ai.shown(w.used / 100.0)))).collect();
            let what = if st.cfg.ai.count == Count::Left && !all.is_empty() { format!("{} ", tr("Left:")) } else { String::new() };
            what + &all.join(", ")
        }
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        _ => String::new(),
    }
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, i: Island) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        Island::Pill => Some(match st.pill() {
            Pill::Toast => {
                let t = st.toast()?;
                (
                    format!("{}: {}. {}", t.note.app, t.note.title, t.note.body),
                    match &t.to {
                        To::Sender => Act::NoteOpen(t.note.id),
                        To::Thread(id) => Act::Agent(id.clone()),
                        To::Tile(id) => Act::TileOpen(id.clone()),
                        To::Update => Act::Open(What::Update),
                    },
                )
            }
            Pill::Tiles => {
                let list = st.island_tiles();
                let t = list.first()?;
                let mut label = format!("{}: {}", super::tiles::title(t), super::tiles::line(st, t, crate::tiles::ms()));
                if list.len() > 1 {
                    label += &format!(", {}", plural(list.len() as u64 - 1, "more", "more"));
                }
                // The island grows into the list of all of them.
                (label, Act::TileOpen(String::new()))
            }
            Pill::Shot => (tr("Screenshot").into(), Act::Open(What::Shot)),
            Pill::Notice => {
                let n = st.notices.showing.as_ref()?;
                let v = n.value.map(|v| format!(" {}", percent(v))).unwrap_or_default();
                match &n.data {
                    Said::File(p) => (format!("{} {}", tr("Open"), n.text), Act::Url(p.clone())),
                    _ => (format!("{}{v}", n.text), Act::Toggle(What::Home)),
                }
            }
            Pill::Code => (format!("{}: {}", tr("Copy"), st.code.as_ref()?.digits), Act::CopyCode),
            Pill::Media => (st.track.as_ref().map(|t| format!("{} - {}", t.title, t.artist))?, Act::Toggle(What::Home)),
            _ => (tr("Home").to_string(), Act::Toggle(What::Home)),
        }),
        Island::Memory => w("Memory"),
        Island::Cpu => w("Processor"),
        Island::Disk => w("Disks"),
        Island::Network => w("Network"),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Wallpaper => w("Wallpaper"),
        Island::Song => Some((st.track.as_ref().map(|t| format!("{} - {}", t.title, t.artist))?, Act::Toggle(What::Home))),
        Island::Timer => Some((tr("Timer").into(), Act::Toggle(What::Home))),
        Island::Quick => Some((tr("Quick settings").into(), Act::Toggle(What::Quick(Quick::Main)))),
        Island::Bell => Some((format!("{}, {}", tr("Notifications"), st.unread()), Act::Bell)),
        Island::Lang => st.langs.iter().find(|l| l.on).map(|l| (format!("{}, {}", tr("Keyboard language"), l.name), Act::NextLang(1))),
        Island::Status | Island::Apps | Island::Tray | Island::Widgets => None,
    }
}

/// The AI accounts on the bar, each with the limit that stands for it.
fn on_bar(st: &State) -> impl Iterator<Item = (&smooth_core::usage::Plan, smooth_core::usage::Window)> {
    let seats = smooth_core::usage::seats(&st.cfg.ai, &st.accounts);
    st.accounts.iter().zip(seats).filter(|x| x.1 == smooth_core::config::Seat::Bar).filter_map(|(p, _)| Some((p, p.main(st.cfg.ai.number, utc(st))?)))
}

pub fn percent(v: f32) -> String {
    format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.accent
    }
}
/// The empty part next to it. That is all there is to see of a limit with nothing left, so it has to say so.
pub fn load_track(c: &Palette, v: f32) -> Color {
    if v > 0.8 {
        load_color(c, v).alpha(0.3)
    } else {
        c.track
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    let p = percent(ai.shown(used / 100.0));
    match ai.count {
        Count::Left => tr("{} left").replace("{}", &p),
        Count::Used => p,
    }
}
pub fn speed(v: f64) -> String {
    format!("{}/s", bytes(v as u64))
}

fn gauge(f: &mut Flow, v: f32, glyph: char) {
    let c = f.c;
    f.add(24.0, |ui, r| {
        ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, load_color(&c, v), c.track);
        ui.p.icon(glyph, r, 10.0, c.dim);
    });
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "\u{2600}\u{fe0f}",
        Sky::Clear => "\u{1f319}",
        Sky::Partly if day => "\u{26c5}",
        Sky::Partly | Sky::Cloudy => "\u{2601}\u{fe0f}",
        Sky::Fog => "\u{1f32b}\u{fe0f}",
        Sky::Rain => "\u{1f327}\u{fe0f}",
        Sky::Snow => "\u{1f328}\u{fe0f}",
        Sky::Storm => "\u{26c8}\u{fe0f}",
    }
}
pub fn degrees(st: &State, t: f32) -> String {
    let t = if st.cfg.weather.units == smooth_core::config::Units::Fahrenheit { t * 1.8 + 32.0 } else { t };
    format!("{}°", t.round() as i32)
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
pub fn volume_glyph(st: &State) -> char {
    let s = &st.sound;
    match (s.volume * 100.0) as u32 {
        _ if s.muted => g::MUTE,
        0 => g::VOLUME[0],
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
pub fn battery_glyph(b: &smooth_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

/// The tray icons on the bar, and an arrow to the rest.
fn tray(f: &mut Flow, st: &State, ctx: Ctx) {
    let edge = st.bar_edge(ctx.monitor);
    let (bar, rest) = st.tray_split(smooth_core::taskbar::run(edge, (ctx.w, ctx.h)));
    if bar.is_empty() && rest.is_empty() {
        return;
    }
    let c = f.c;
    f.gap(5.0);
    if !rest.is_empty() {
        f.add(30.0, |ui, r| {
            let q = r.center(28.0, 32.0);
            use smooth_core::config::Edge;
            let away = match edge {
                Edge::Bottom => g::UP,
                Edge::Top => g::DOWN,
                Edge::Left => g::RIGHT,
                Edge::Right => g::LEFT,
            };
            ui.p.icon(away, q, 11.0, c.dim);
            ui.spot(q, &format!("{}, {}", tr("Show hidden icons"), rest.len()), 11.0, Act::Toggle(What::Quick(Quick::Tray)));
        });
    }
    for &i in &bar {
        f.add(32.0, |ui, r| super::quick::tray_icon(ui, i, r.center(32.0, 32.0)));
    }
    f.gap(5.0);
}

/// Up to three small widgets, side by side, each of them a button of its own.
fn widgets(f: &mut Flow, st: &State) {
    use smooth_core::config::BarWidget as W;
    let start = f.n;
    for w in &st.cfg.bar.widgets {
        let before = f.mark();
        f.gap(if f.n > start { 4.0 } else { 10.0 });
        f.br();
        let at = f.n;
        let spots = f.ui.as_ref().map_or(0, |u| u.out.spots.len());
        match w {
            W::Song => w_song(f, st),
            W::Ai => w_ai(f, st),
            W::Github => w_github(f, st),
            W::Batteries => w_batteries(f, st),
            W::Gif => w_gif(f, st),
            W::Followers => w_followers(f, st),
            W::Views => w_views(f, st),
            W::Mic => w_mic(f, st),
            W::Storage => w_storage(f, st),
            W::Bin => w_bin(f, st),
        }
        // A widget with nothing to show takes no room.
        if f.n == at {
            f.back_to(before);
        }
        // A right click on any part of it opens its own menu.
        if let Some(ui) = &mut f.ui {
            for s in ui.out.spots[spots..].iter_mut().filter(|s| matches!(s.alt, Act::Open(What::Menu(Menu::Bar | Menu::Bin)) | Act::None)) {
                s.alt = Act::Open(What::Menu(Menu::BarWidget(*w)));
            }
        }
    }
    if f.n > start {
        f.gap(10.0);
    }
}

/// A part of a widget that is one button: what it is called, what it says when asked, what a click and a right
/// click do. The button lies under what is drawn on it, so smaller buttons inside win.
fn button(f: &mut Flow, label: &str, detail: String, act: Act, alt: Act, draw: impl FnOnce(&mut Flow)) {
    let from = f.mark();
    let at = f.ui.as_ref().map(|u| u.out.spots.len());
    f.gap(6.0);
    draw(f);
    f.gap(6.0);
    let r = f.since(&from);
    if let (Some(ui), Some(at)) = (&mut f.ui, at) {
        let s = ui.spot(r, label, 14.0, act);
        s.alt = alt;
        s.detail = detail;
        let s = ui.out.spots.pop().expect("just added");
        ui.out.spots.insert(at, s);
    }
}

fn w_song(f: &mut Flow, st: &State) {
    let Some(t) = &st.track else { return };
    let c = f.c;
    let lyric = super::lyrics::current(st).and_then(|i| st.lyrics_now()?.lyrics.lines.get(i).map(|l| l.text.clone())).filter(|l| !l.is_empty());
    let second = lyric.clone().unwrap_or_else(|| t.artist.clone());
    let text_w = f.sh.measure(&t.title, 12.0, 600, None).0.max(f.sh.measure(&second, 11.0, 400, None).0).ceil().clamp(60.0, 140.0);
    let name = format!("{} - {}", t.title, t.artist);
    if f.upright() {
        button(f, &name, if t.playing { tr("Playing").into() } else { tr("Paused").into() }, Act::Toggle(What::Home), Act::Open(What::Menu(Menu::Bar)), |f| {
            f.add(24.0, |ui, r| {
                let r = r.center(24.0, 24.0);
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, 6.0, 1.0),
                    None => ui.picture(&IconRef::App(t.app.clone()), r),
                }
            });
        });
        f.br();
        f.add(24.0, |ui, r| {
            let q = r.center(24.0, 24.0);
            ui.p.icon(if t.playing { g::PAUSE } else { g::PLAY }, q, 11.0, c.text);
            ui.spot(q, if t.playing { tr("Pause") } else { tr("Play") }, 8.0, Act::Media(smooth_platform::media::Cmd::Toggle));
        });
        return;
    }
    button(f, &name, if t.playing { tr("Playing").into() } else { tr("Paused").into() }, Act::Toggle(What::Home), Act::Open(What::Menu(Menu::Bar)), |f| {
        f.add(24.0, |ui, r| {
            let r = r.center(24.0, 24.0);
            match &st.cover {
                Some(k) => ui.p.image(&k.1, r, 6.0, 1.0),
                None => ui.picture(&IconRef::App(t.app.clone()), r),
            }
        });
        f.gap(7.0);
        f.add(text_w, |ui, r| {
            ui.text(&t.title, rect(r.x, 6.0, r.w, 15.0), 12.0, 600, c.text);
            ui.text(&second, rect(r.x, 20.0, r.w, 13.0), 11.0, if lyric.is_some() { 600 } else { 400 }, if lyric.is_some() { music_color(st) } else { c.dim });
            if t.duration > 0.0 {
                // The place in the song, moved by the compositor; a click goes there.
                use std::hash::{Hash, Hasher};
                let line = rect(r.x, r.h - 5.0, r.w, 3.0);
                let v = (t.now() / t.duration).clamp(0.0, 1.0) as f32;
                let rate = if t.rate > 0.0 { t.rate } else { 1.0 };
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (&t.title, t.position.to_bits(), rate.to_bits(), t.playing, t.duration.to_bits()).hash(&mut h);
                let left = t.playing.then_some(((t.duration - t.now()) / rate) as f32);
                ui.out.meter = Some(Meter { r: line, look: smooth_compose::meter::Look::Simple, fill: music_color(st), track: c.track, at: v, left, playing: t.playing, stamp: h.finish() });
                let s = ui.spot(line.inset(0.0, -3.0), tr("Position"), 0.0, if t.can_seek { Act::Slide(Slide::Seek) } else { Act::None });
                s.role = Role::Slider;
                s.value = v;
            }
        });
    });
    for (glyph, label, cmd, on) in [
        (g::PREV, tr("Previous"), smooth_platform::media::Cmd::Prev, t.can_prev),
        (if t.playing { g::PAUSE } else { g::PLAY }, if t.playing { tr("Pause") } else { tr("Play") }, smooth_platform::media::Cmd::Toggle, true),
        (g::NEXT, tr("Next"), smooth_platform::media::Cmd::Next, t.can_next),
    ] {
        f.add(22.0, |ui, r| {
            let q = r.center(22.0, 26.0);
            ui.p.icon(glyph, q, 11.0, if on { c.text } else { c.faint });
            ui.spot(q, label, 8.0, if on { Act::Media(cmd) } else { Act::None });
        });
    }
}

fn w_ai(f: &mut Flow, st: &State) {
    let c = f.c;
    let cfg = &st.cfg.ai;
    let rings: Vec<_> = on_bar(st).take(3).map(|(p, w)| (p.name.clone(), w.used / 100.0)).collect();
    let detail = rings.iter().map(|(n, v)| format!("{n} {}", percent(cfg.shown(*v)))).collect::<Vec<_>>().join(", ");
    button(f, tr("AI use"), detail, Act::Toggle(What::Widget(Island::Ai)), Act::Open(What::Menu(Menu::Bar)), |f| {
        if rings.is_empty() {
            f.icon(g::BOLT, 14.0, c.dim);
            return;
        }
        f.add(24.0, |ui, r| {
            for (i, (_, v)) in rings.iter().enumerate() {
                ui.p.ring(r.cx(), r.cy(), 10.6 - 3.7 * i as f32, 2.3, cfg.shown(*v), load_color(&c, *v), load_track(&c, *v));
            }
        });
        f.gap(6.0);
        let first = rings[0].1;
        f.sized(&percent(cfg.shown(first)), "88%", 12.5, 600, c.text);
    });
}

fn w_github(f: &mut Flow, st: &State) {
    if st.cfg.feeds.github.is_empty() {
        return;
    }
    let c = f.c;
    let day = Date::of(st.now);
    let today = st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2);
    let row = smooth_core::taskbar::streak(&st.github, day);
    let detail = format!("{} {}, {} {}", today, tr("today"), row, tr("days in a row"));
    button(f, "GitHub", detail, Act::Toggle(What::Widget(Island::Github)), Act::Open(What::Menu(Menu::Bar)), |f| {
        if f.upright() {
            f.icon(g::CODE, 13.0, c.dim);
            f.br();
            f.text(&today.to_string(), 12.5, 600, c.text);
            f.br();
            f.icon(g::BOLT, 11.0, if row > 0 { c.warn } else { c.faint });
            f.text(&row.to_string(), 12.0, 400, c.dim);
            return;
        }
        // Twelve weeks, a column a week, ending this week.
        let monday = day.add(-(day.weekday() as i64));
        f.add(12.0 * 4.0, |ui, r| {
            for wk in 0..12 {
                for d in 0..7 {
                    let date = monday.add((wk as i64 - 11) * 7 + d);
                    if date > day {
                        continue;
                    }
                    let level = st.github.iter().find(|x| x.0 == date).map_or(0, |x| x.1);
                    ui.p.fill(rect(r.x + wk as f32 * 4.0, 6.0 + d as f32 * 4.0, 3.0, 3.0), 0.8, level_color(&c, level));
                }
            }
        });
        f.gap(8.0);
        f.text(&today.to_string(), 12.5, 600, c.text);
        f.gap(6.0);
        f.icon(g::BOLT, 11.0, if row > 0 { c.warn } else { c.faint });
        f.text(&row.to_string(), 12.0, 400, c.dim);
    });
}

fn device_glyph(name: &str) -> char {
    let n = name.to_lowercase();
    if ["mouse", "mx ", "trackball"].iter().any(|k| n.contains(k)) {
        g::MOUSE
    } else if ["keyboard", "keys"].iter().any(|k| n.contains(k)) {
        g::KEYBOARD
    } else if ["controller", "gamepad", "xbox", "dualsense", "dualshock"].iter().any(|k| n.contains(k)) {
        g::GAME
    } else if ["bud", "head", "ear", "pods", "wh-", "wf-", "airpods", "audio"].iter().any(|k| n.contains(k)) {
        g::HEADPHONES
    } else {
        g::BLUETOOTH
    }
}

fn w_batteries(f: &mut Flow, st: &State) {
    let on: Vec<_> = st.net.devices.iter().filter(|d| d.connected).collect();
    if on.is_empty() {
        return;
    }
    let c = f.c;
    let silent: Vec<&str> = on.iter().filter(|d| d.battery.is_none()).map(|d| d.name.as_str()).collect();
    let mut detail = on.iter().filter_map(|d| Some(format!("{} {}%", d.name, d.battery?))).collect::<Vec<_>>().join(", ");
    if !silent.is_empty() {
        // Only what Windows tells: some devices never report their battery to it.
        detail = format!("{detail}. {}: {}", tr("Not reporting a battery"), silent.join(", ")).trim_start_matches(". ").to_string();
    }
    button(f, tr("Device batteries"), detail, Act::Toggle(What::Quick(Quick::Bluetooth)), Act::Open(What::Menu(Menu::Bar)), |f| {
        for (i, d) in on.iter().take(4).enumerate() {
            if i > 0 {
                f.gap(9.0);
            }
            f.icon(device_glyph(&d.name), 13.0, c.dim);
            f.gap(3.0);
            match d.battery {
                Some(v) => f.sized(&format!("{v}%"), "88%", 12.0, 600, if v <= 15 { c.bad } else { c.text }),
                None => f.text("-", 12.0, 400, c.faint),
            }
        }
    });
}

fn w_gif(f: &mut Flow, st: &State) {
    let Some(gif) = &st.barw.gif else {
        if !st.cfg.bar.gif.is_empty() {
            return;
        }
        let c = f.c;
        button(f, "GIF", tr("Choose a GIF in the settings").into(), Act::Open(What::Settings(Page::Taskbar)), Act::Open(What::Menu(Menu::Bar)), |f| {
            f.icon(g::PICTURE, 14.0, c.dim);
        });
        return;
    };
    // Never on battery saver, and not while paused: then it rests on its first frame.
    let saver = st.battery.as_ref().is_some_and(|b| b.saver);
    let run = !st.barw.gif_paused && !saver;
    // In a column it is as wide as the column allows.
    let (w, gh) = if f.upright() {
        let w = f.h - 6.0;
        (w, (w * gif.h as f32 / gif.w.max(1) as f32).round())
    } else {
        ((GIF_H * gif.w as f32 / gif.h.max(1) as f32).round(), GIF_H)
    };
    let label = if run { tr("Pause the GIF") } else { tr("Play the GIF") };
    let detail = if saver { tr("Resting while battery saver is on").to_string() } else { String::new() };
    button(f, label, detail, Act::GifPause, Act::Open(What::Menu(Menu::Bar)), |f| {
        f.put(w, gh, |ui, r| {
            let q = rect(r.x, r.y + (r.h - gh) / 2.0, w, gh);
            ui.out.sprites.push(Sprite { key: "bar:gif".into(), r: q, draw: Drawn::Flip { sheet: gif.sheet.clone(), frames: gif.frames, ms: gif.ms, run }, magnify: false });
        });
    });
}

fn w_followers(f: &mut Flow, st: &State) {
    let c = f.c;
    let gh = st.barw.followers.filter(|_| !st.cfg.feeds.github.is_empty());
    let yt = st.barw.youtube.and_then(|y| y.0);
    if gh.is_none() && yt.is_none() {
        let why = if st.cfg.feeds.github.is_empty() && st.cfg.bar.youtube.is_empty() { tr("Add your GitHub name or YouTube channel in the settings") } else { tr("Not known yet") };
        button(f, tr("Followers"), why.into(), Act::Open(What::Settings(Page::Taskbar)), Act::Open(What::Menu(Menu::Bar)), |f| f.icon(g::PEOPLE, 14.0, c.faint));
        return;
    }
    let detail = [gh.map(|n| format!("GitHub {n}")), yt.map(|n| format!("YouTube {n}"))].into_iter().flatten().collect::<Vec<_>>().join(", ");
    button(f, tr("Followers"), detail, Act::None, Act::Open(What::Menu(Menu::Bar)), |f| {
        f.icon(g::PEOPLE, 14.0, c.dim);
        for (i, n) in [gh, yt].into_iter().flatten().enumerate() {
            f.gap(if i == 0 { 5.0 } else { 8.0 });
            f.text(&smooth_core::taskbar::short_count(n), 12.5, 600, c.text);
        }
    });
}

fn w_views(f: &mut Flow, st: &State) {
    let c = f.c;
    let (text, detail) = match st.barw.youtube {
        Some((_, v)) => (smooth_core::taskbar::short_count(v), format!("YouTube {v}")),
        None if st.cfg.bar.youtube.is_empty() || st.cfg.bar.youtube_key.is_empty() => ("-".into(), tr("Add your YouTube channel and your own API key in the settings").into()),
        None if st.barw.youtube_failed => ("!".into(), tr("YouTube did not answer: check the channel and the key").into()),
        None => ("…".into(), tr("Not known yet").into()),
    };
    button(f, tr("Views"), detail, Act::Open(What::Settings(Page::Taskbar)), Act::Open(What::Menu(Menu::Bar)), |f| {
        f.icon(g::EYE, 14.0, c.dim);
        f.gap(5.0);
        f.text(&text, 12.5, 600, c.text);
    });
}

fn w_mic(f: &mut Flow, st: &State) {
    let c = f.c;
    let m = &st.mic;
    if !m.present {
        return;
    }
    let (glyph, col, label) = if m.muted { (g::MIC_OFF, c.bad, tr("Microphone muted")) } else { (g::MIC, if st.in_use.microphone.is_empty() { c.text } else { c.warn }, tr("Microphone on")) };
    button(f, label, m.name.clone(), Act::MicToggle, Act::Open(What::Menu(Menu::Bar)), |f| f.icon(glyph, 15.0, col));
}

fn w_storage(f: &mut Flow, st: &State) {
    let Some(d) = st.stats.disks.first() else { return };
    let c = f.c;
    let used = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
    button(f, tr("Storage"), format!("{} {}", bytes(d.free), tr("free")), Act::Url("shell:MyComputerFolder".into()), Act::Open(What::Menu(Menu::Bar)), |f| {
        gauge(f, used, g::DISK);
        f.gap(6.0);
        f.text(&bytes(d.free), 12.5, 600, c.text);
    });
}

fn w_bin(f: &mut Flow, st: &State) {
    let c = f.c;
    let (size, items) = st.barw.bin.unwrap_or_default();
    let detail = if items == 0 { tr("Empty").to_string() } else { format!("{}, {}", bytes(size), plural(items, "item", "items")) };
    button(f, tr("Recycle Bin"), detail, Act::Url("shell:RecycleBinFolder".into()), if items > 0 { Act::Open(What::Menu(Menu::Bin)) } else { Act::None }, |f| {
        f.icon(g::DELETE, 14.0, if items > 0 { c.text } else { c.dim });
        if items > 0 {
            f.gap(5.0);
            f.text(&bytes(size), 12.5, 600, c.text);
        }
    });
}

fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    match i {
        Island::Pill => return pill(f, st),
        Island::Apps => return apps(f, st, ctx),
        Island::Tray => return tray(f, st, ctx),
        Island::Song => return song(f, st),
        Island::Timer => return timer(f, st),
        Island::Widgets => return widgets(f, st),
        Island::Quick => {
            f.gap(15.0);
            if !st.in_use.microphone.is_empty() {
                f.icon(g::MIC, 13.0, c.warn);
                f.gap(7.0);
            }
            if !st.in_use.camera.is_empty() {
                f.icon(g::CAMERA, 13.0, c.good);
                f.gap(7.0);
            }
            f.icon(net_glyph(st), 15.0, if st.net.online { c.text } else { c.dim });
            f.gap(8.0);
            f.icon(volume_glyph(st), 15.0, if st.sound.muted { c.dim } else { c.text });
            if let Some(b) = &st.battery {
                f.gap(8.0);
                f.icon(battery_glyph(b), 17.0, if b.percent <= 10 && !b.plugged { c.bad } else { c.text });
                if st.cfg.bar.battery_percent {
                    f.gap(3.0);
                    f.sized(&format!("{}%", b.percent), "88%", 12.5, 400, c.dim);
                }
            }
            f.gap(15.0);
            return;
        }
        Island::Bell => {
            let n = st.unread();
            f.gap(13.0);
            f.icon(g::BELL, 15.0, if n > 0 { c.text } else { c.dim });
            if n > 0 {
                f.gap(5.0);
                f.add(18.0f32.max(f.sh.measure(&n.to_string(), 11.0, 700, None).0.ceil() + 9.0), |ui, r| {
                    let q = r.center(r.w, 18.0);
                    ui.p.fill(q, 9.0, c.accent);
                    ui.center(&n.min(99).to_string(), q, 11.0, 700, c.on_accent);
                });
            }
            f.gap(13.0);
            return;
        }
        Island::Lang => {
            let Some(l) = st.langs.iter().find(|l| l.on).filter(|_| st.langs.len() > 1) else { return };
            f.gap(13.0);
            f.sized(&l.short, "MM", 12.5, 600, c.text);
            f.gap(13.0);
            return;
        }
        Island::Status => {
            f.gap(6.0);
            let chunk = |f: &mut Flow, label: &str, detail: String, act: Act, draw: &mut dyn FnMut(&mut Flow)| {
                let from = f.mark();
                // The clickable area goes under what is drawn, so reserve it first.
                f.gap(9.0);
                draw(f);
                f.gap(9.0);
                let r = f.since(&from);
                f.br();
                if let Some(ui) = &mut f.ui {
                    let s = ui.spot(r, label, 16.0, act);
                    s.alt = Act::Open(What::Menu(Menu::Bar));
                    s.detail = detail;
                }
            };
            if let Some(w) = &st.weather {
                chunk(f, tr("Weather"), degrees(st, w.temp), Act::Toggle(What::Weather), &mut |f| {
                    f.text(sky_glyph(w.sky, w.day), 14.0, 400, c.text);
                    f.gap(5.0);
                    f.br();
                    f.text(&degrees(st, w.temp), 13.0, 600, c.text);
                });
            }
            let now = smooth_core::i18n::long_date(day) + ", " + &st.clock(minutes(st.now));
            chunk(f, tr("Home"), now, Act::Toggle(What::Home), &mut |f| {
                if f.upright() {
                    // Stacked: the day, the date, then the hours over the minutes. Nothing is turned.
                    f.text(weekday_short(day.weekday()), 11.5, 400, c.dim);
                    f.br();
                    f.text(&day.d.to_string(), 13.0, 400, c.dim);
                    f.br();
                    for part in st.clock(minutes(st.now)).split([':', ' ']).filter(|p| !p.is_empty()) {
                        f.text(part, 13.5, 600, c.text);
                        f.br();
                    }
                    return;
                }
                f.text(&format!("{} {}", weekday_short(day.weekday()), day.d), 13.0, 400, c.dim);
                f.gap(7.0);
                f.sized(&st.clock(minutes(st.now)), &st.clock(20 * 60), 13.5, 600, c.text);
            });
            f.gap(6.0);
            return;
        }
        _ => {}
    }
    f.gap(10.0);
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            gauge(f, v, g::MEMORY);
            f.gap(8.0);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            f.gap(6.0);
            f.sized(&bytes(s.mem_used), &bytes(s.mem_total), 12.5, 400, c.dim);
        }
        Island::Cpu => {
            let v = st.stats.cpu;
            f.icon(g::CPU, 15.0, c.dim);
            f.gap(7.0);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            f.gap(8.0);
            f.add(52.0, |ui, r| {
                let mut h: Vec<f32> = st.cpu.iter().copied().collect();
                while h.len() < 30 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(rect(r.x, 11.0, r.w, r.h - 22.0), &h[h.len() - 30..], 1.6, load_color(&c, v), true);
            });
        }
        Island::Disk => {
            let d = st.stats.disks.first().cloned().unwrap_or_default();
            match st.cfg.bar.disk {
                DiskShows::Free => {
                    let v = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
                    gauge(f, v, g::DISK);
                    f.gap(8.0);
                    f.text(&bytes(d.free), 13.0, 600, c.text);
                    f.gap(5.0);
                    f.text(tr("free"), 12.5, 400, c.dim);
                }
                DiskShows::Activity => {
                    gauge(f, d.busy, g::DISK);
                    f.gap(8.0);
                    f.sized(&percent(d.busy), "88%", 13.0, 600, c.text);
                }
            }
        }
        Island::Network => {
            for (glyph, v) in [('↓', st.stats.down), ('↑', st.stats.up)] {
                f.text(&glyph.to_string(), 13.0, 600, c.accent);
                f.gap(4.0);
                f.sized(&speed(v), "88.8 MB/s", 12.5, 400, c.text);
                f.gap(if glyph == '↓' { 8.0 } else { 0.0 });
            }
        }
        Island::Ai => {
            let mut any = false;
            let cfg = &st.cfg.ai;
            if cfg.detail == Detail::Rings && on_bar(st).next().is_some() {
                // One small thing, quiet until a limit is nearly used up. The rest is a click away.
                if !f.upright() {
                    f.x = (f.h - 24.0) / 2.0;
                }
                f.add(24.0, |ui, r| {
                    for (i, (_, w)) in on_bar(st).take(3).enumerate() {
                        let v = w.used / 100.0;
                        ui.p.ring(r.cx(), r.cy(), 10.6 - 3.7 * i as f32, 2.3, cfg.shown(v), if v > 0.8 { load_color(&c, v) } else { c.dim }, load_track(&c, v));
                    }
                });
                if !f.upright() {
                    f.x += (f.h - 24.0) / 2.0;
                }
                return;
            }
            for (p, w) in on_bar(st) {
                let v = w.used / 100.0;
                let shown = cfg.shown(v);
                f.gap(if any { 12.0 } else { 0.0 });
                any = true;
                f.add(20.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 8.5, 3.0, shown, load_color(&c, v), load_track(&c, v)));
                f.gap(7.0);
                if cfg.detail == Detail::Names {
                    f.text(&p.name, 12.5, 400, c.dim);
                    f.gap(5.0);
                }
                f.sized(&percent(shown), "88%", 13.0, 600, c.text);
            }
            if !any {
                f.icon(g::BOLT, 14.0, c.dim);
                f.gap(7.0);
                f.text(tr("AI limits"), 12.5, 400, c.dim);
            }
        }
        Island::Github => {
            let today = st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2);
            f.icon(g::CODE, 14.0, c.dim);
            f.gap(8.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            f.gap(5.0);
            f.text(tr("today"), 12.5, 400, c.dim);
            f.gap(9.0);
            for i in (0..7).rev() {
                let level = st.github.iter().find(|d| d.0 == day.add(-i)).map_or(0, |d| d.1);
                f.add(10.0, |ui, r| ui.p.fill(r.center(10.0, 10.0), 3.0, level_color(&c, level)));
                f.gap(if i > 0 { 3.0 } else { 0.0 });
            }
        }
        Island::ScreenTime => {
            for (id, _) in st.screen.top(day, 3) {
                f.add(20.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                f.gap(3.0);
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Wallpaper => {
            if !f.upright() {
                f.x = 5.0;
            }
            f.add(74.0, |ui, r| {
                let r = r.inset(0.0, 5.0);
                match &st.wallpaper {
                    Some(b) => ui.p.image(b, r, r.h / 2.0, 1.0),
                    None => ui.p.fill(r, r.h / 2.0, c.track),
                }
            });
            f.gap(5.0);
            return;
        }
        _ => {}
    }
    f.gap(14.0);
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    smooth_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    let icon = st.cfg.bar.icon_size;
    f.gap(5.0);
    f.put(SLOT, SLOT - LINE_GAP, |ui, r| {
        let a = r.center(36.0, 32.0);
        ui.out.sprites.push(Sprite { key: START.into(), r: a.center(icon, icon), draw: Drawn::Mark, magnify: true });
        let s = ui.spot(a, tr("Start"), 11.0, Act::Toggle(What::Start));
        s.alt = Act::Open(What::Menu(Menu::Power));
        s.pic = Some(START.into());
    });
    let tasks = st.tasks_on(ctx.monitor);
    let n = tasks.len().min(ctx.apps);
    for t in &tasks[..n] {
        f.put(SLOT, SLOT - LINE_GAP, |ui, r| {
            let name = st.app_name(&t.id);
            let on = t.windows.contains(&st.active);
            let alert = st.alert(t);
            let open = if t.windows.is_empty() { String::new() } else { format!(", {}", plural(t.windows.len() as u64, "window", "windows")) };
            let s = ui.spot(r.center(38.0, 34.0), &format!("{name}{open}"), 11.0, Act::App(t.id.clone()));
            s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
            s.tip = Some(name.clone());
            s.drag = Some(t.id.clone());
            s.pic = s.drag.clone();
            let icon = rect(r.cx() - icon / 2.0, r.cy() - icon / 2.0 - 1.0, icon, icon);
            let key = st.cfg.bar.icons.get(&t.id).unwrap_or(&t.id);
            let draw = match ui.st.icon(key) {
                Some(b) => Drawn::Icon(b, 1.0),
                None => Drawn::Letter(name),
            };
            ui.out.sprites.push(Sprite { key: t.id.clone(), r: icon, draw, magnify: true });
            if !t.windows.is_empty() {
                let w = if on {
                    16.0
                } else if t.windows.len() > 1 {
                    9.0
                } else {
                    4.0
                };
                let col = if alert {
                    c.warn
                } else if on {
                    c.accent
                } else {
                    c.faint
                };
                use smooth_core::config::Edge;
                let dot = match st.bar_edge(ctx.monitor) {
                    Edge::Left => rect(r.x + 1.0, r.cy() - w / 2.0, 3.4, w),
                    Edge::Right => rect(r.right() - 4.4, r.cy() - w / 2.0, 3.4, w),
                    _ => rect(r.cx() - w / 2.0, r.bottom() - 6.0, w, 3.4),
                };
                ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: dot, draw: Drawn::Dot(col), magnify: false });
            }
        });
    }
    if n < tasks.len() {
        f.put(SLOT, SLOT - LINE_GAP, |ui, r| {
            let alert = tasks[n..].iter().any(|t| st.alert(t));
            ui.p.icon(g::MORE, r, 16.0, if alert { c.warn } else { c.dim });
            ui.spot(r.center(36.0, 32.0), tr("More apps"), 11.0, Act::Toggle(What::Widget(Island::Apps)));
        });
    }
    f.gap(5.0);
}

pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        format!("{hello}, {name}")
    }
}
/// The colour of the album cover, if that is wanted and there is one.
pub fn music_color(st: &State) -> Color {
    st.cover.as_ref().and_then(|c| c.2).filter(|_| st.cfg.look.album_colour).unwrap_or(st.pal.accent)
}

/// Where the picture of a screenshot sits in the pill.
pub fn shot_place(st: &State) -> Option<Rect> {
    let p = st.stash.get(st.shot?.id)?.picture?;
    let w = (SHOT_H * p.w as f32 / p.h.max(1) as f32).clamp(SHOT_H, 64.0).round();
    Some(rect(SHOT_GAP, (PILL_H - SHOT_H) / 2.0, w, SHOT_H))
}

fn pill(f: &mut Flow, st: &State) {
    let c = f.c;
    match st.pill() {
        Pill::Idle if st.alone() => resting(f, st),
        Pill::Idle => {
            f.gap(18.0);
            f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent));
            f.gap(9.0);
            f.text(&greeting(st), 13.5, 600, c.text);
            f.gap(20.0);
        }
        Pill::Tiles => {
            let list = st.island_tiles();
            let Some(t) = list.first() else { return };
            let now = crate::tiles::ms();
            let warn = matches!(t.state, smooth_core::tiles::State::Asks | smooth_core::tiles::State::Failed);
            f.gap(10.0);
            f.add(26.0, |ui, r| super::tiles::mark(ui, t, r.center(24.0, 24.0), &format!("pill:{}", t.id), now));
            f.gap(10.0);
            let title = super::tiles::title(t);
            let sub = super::tiles::line(st, t, now);
            let w = f.sh.measure(&title, 13.0, 600, None).0.max(f.sh.measure(&sub, 11.5, 400, None).0).ceil() + 2.0;
            f.add(w.clamp(60.0, 230.0), |ui, r| {
                ui.text(&title, rect(r.x, 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(&sub, rect(r.x, 23.0, r.w, 16.0), 11.5, 400, if warn { c.warn } else { c.dim });
            });
            let time = super::tiles::time(t, now);
            if !time.is_empty() {
                f.gap(10.0);
                // As wide as the longest time of that many digits, so it does not jitter every second.
                let wide: String = time.chars().map(|ch| if ch.is_ascii_digit() { '0' } else { ch }).collect();
                let tw = f.sh.measure(&wide, 12.0, 500, None).0.ceil() + 2.0;
                f.add(tw, |ui, r| ui.right(&time, r, 12.0, 500, c.dim));
            }
            if list.len() > 1 {
                f.gap(8.0);
                let more = format!("+{}", list.len() - 1);
                let mw = f.sh.measure(&more, 11.5, 600, None).0.ceil() + 14.0;
                f.add(mw.max(24.0), |ui, r| {
                    let b = r.center(r.w, 20.0);
                    ui.p.fill(b, 10.0, c.track);
                    ui.center(&more, b, 11.5, 600, c.text);
                });
            }
            f.gap(16.0);
        }
        Pill::Media => {
            let Some(t) = &st.track else { return };
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, 9.0, 1.0),
                    None => ui.picture(&IconRef::App(t.app.clone()), r),
                }
            });
            f.gap(10.0);
            // The title, and below it the line being sung or the artist.
            if let Some(shown) = media_words(st, f.sh) {
                let lyric = resting_lyric(st);
                f.add(shown, |ui, r| {
                    let full = ui.p.measure(&t.title, 13.0, 600);
                    let second = lyric.or((!t.artist.is_empty()).then_some(t.artist.as_str()));
                    let (title, below) = match second {
                        None => (r, None),
                        Some(_) => (rect(r.x, 6.0, r.w, 18.0), Some(rect(r.x, 23.0, r.w, 16.0))),
                    };
                    let style = Ui::style(13.0, 600, c.text, Align::Left);
                    if full > r.w && st.cfg.look.marquee && st.look.animations && lyric.is_none() {
                        ui.out.marquee = Some((title, t.title.clone(), style));
                    } else {
                        ui.p.text(&t.title, title, style);
                    }
                    if let (Some(a), Some(text)) = (below, second) {
                        ui.text(text, a, 11.5, if lyric.is_some() { 600 } else { 400 }, if lyric.is_some() { music_color(st) } else { c.dim });
                    }
                });
                f.gap(14.0);
            }
            if visualizer(st) {
                f.add(26.0, |ui, r| ui.out.wave = Some((r.center(26.0, 20.0), music_color(st))));
                f.gap(16.0);
            } else {
                f.gap(6.0);
            }
            if let Some(apps) = mic_mark(st) {
                mark(f, apps);
                f.gap(12.0);
            }
            // On its own the island has room for stats beside the music, if they fit.
            if st.alone() {
                for s in resting_shown(st, f.sh) {
                    chip(f, st, s);
                    f.gap(12.0);
                }
                f.gap(2.0);
            }
        }
        Pill::Call => {
            // How long an app has used the microphone, with a mute button.
            let Some((app, since)) = st.call() else { return };
            f.gap(14.0);
            f.icon(if st.mic.muted { g::MIC_OFF } else { g::MIC }, 15.0, c.warn);
            f.gap(10.0);
            let name = st.app_name(app);
            let w = f.sh.measure(&name, 13.0, 600, None).0.min(170.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(&name, r, 13.0, 600, c.text));
            if let Some(s) = since {
                let min = ((utc(st) - s).max(0) / 60) as u64;
                f.gap(8.0);
                f.text(&format!("{min} min"), 12.5, 400, c.dim);
            }
            if st.mic.present {
                f.gap(10.0);
                let muted = st.mic.muted;
                f.add(30.0, move |ui, r| {
                    let b = r.center(28.0, 28.0);
                    if muted {
                        ui.p.fill(b, 14.0, c.warn.alpha(0.22));
                    }
                    let s = ui.icon_button(b, if muted { g::MIC_OFF } else { g::MIC }, if muted { tr("Unmute the microphone") } else { tr("Mute the microphone") }, Act::MicToggle);
                    s.role = crate::ui::Role::Toggle(muted);
                });
                f.gap(8.0);
            } else {
                f.gap(16.0);
            }
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return };
            let left = t.left().as_secs_f32();
            f.gap(10.0);
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, left / t.total.max(1) as f32, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            });
            f.gap(10.0);
            f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 15.0, 600, c.text);
            f.gap(8.0);
            f.text(
                if t.paused.is_some() {
                    tr("Paused")
                } else if t.focus {
                    tr("Focus")
                } else {
                    tr("Timer")
                },
                12.5,
                400,
                c.dim,
            );
            f.gap(10.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r, gl, l, Act::TimerPause);
            });
            f.gap(8.0);
        }
        Pill::Toast => {
            let Some(Toast { note: n, .. }) = st.toast() else { return };
            f.gap(16.0);
            f.add(32.0, |ui, r| match smooth_core::color::Color::parse(&n.body) {
                _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(34.0, 34.0)),
                Some(picked) => ui.p.fill(r.center(30.0, 30.0), 9.0, picked),
                None if n.app == smooth_core::APP => super::welcome::mark(ui, r.center(26.0, 26.0)),
                None => ui.p.icon(g::BELL, r, 20.0, c.dim),
            });
            f.gap(13.0);
            let body = n.body.replace('\n', " · ");
            // Several from one chat: the newest, and how many.
            let count = st.notices.showing.as_ref().map_or(1, |s| s.count);
            let title = match (n.title.is_empty(), count) {
                (true, 1) => n.app.clone(),
                (true, k) => format!("{} ({k})", n.app),
                (false, 1) => n.title.clone(),
                (false, k) => format!("{} ({k})", n.title),
            };
            let w = f.sh.measure(&title, 13.5, 600, None).0.max(f.sh.measure(&body, 12.5, 400, None).0).clamp(150.0, 330.0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(&title, rect(r.x, 11.0, r.w, 20.0), 13.5, 600, c.text);
                ui.text(if body.is_empty() { &n.app } else { &body }, rect(r.x, 31.0, r.w, 18.0), 12.5, 400, c.dim);
            });
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                ui.icon_button(r.center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
            });
            f.gap(12.0);
        }
        Pill::Shot => {
            let Some((shot, item, place)) = st.shot.and_then(|s| Some((s, st.stash.get(s.id)?, shot_place(st)?))) else { return };
            f.gap(SHOT_GAP);
            f.add(place.w, |ui, r| {
                let r = r.center(place.w, place.h);
                match item.face().and_then(|p| st.icon(&format!("{}{p}", crate::icons::BIG))) {
                    Some(b) if !shot.away => {
                        ui.p.image(&b, r, SHOT_ROUND, 1.0);
                        ui.p.stroke(r, SHOT_ROUND, 1.0, c.line);
                    }
                    // Its place, until it is there.
                    _ => ui.p.fill(r, SHOT_ROUND, c.track),
                }
            });
            f.gap(11.0);
            let (title, sub) = (tr("Screenshot"), tr("Drag it anywhere"));
            let w = f.sh.measure(title, 13.0, 600, None).0.max(f.sh.measure(sub, 11.5, 400, None).0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(title, rect(r.x, 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(sub, rect(r.x, 23.0, r.w, 16.0), 11.5, 400, c.dim);
            });
            f.gap(20.0);
        }
        Pill::Code => {
            let Some(k) = &st.code else { return };
            f.gap(18.0);
            f.icon(g::KEY, 14.0, c.dim);
            f.gap(9.0);
            f.text(&spaced(&k.digits), 16.0, 600, c.text);
            f.gap(10.0);
            f.icon(if k.copied { g::CHECK } else { g::COPY }, 14.0, if k.copied { c.good } else { c.dim });
            f.gap(18.0);
        }
        Pill::Notice => notice(f, st),
        Pill::Volume => {
            let v = if st.sound.muted { 0.0 } else { st.sound.volume };
            f.gap(16.0);
            f.icon(volume_glyph(st), 16.0, c.text);
            f.gap(12.0);
            f.add(130.0, |ui, r| {
                let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, c.accent);
            });
            f.gap(12.0);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(16.0);
        }
        Pill::Next(i) => {
            let e = &st.events[i];
            let min = (e.start - st.now + 59) / 60;
            f.gap(16.0);
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(10.0);
            let w = f.sh.measure(&e.title, 13.0, 600, None).0.min(210.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(&e.title, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(&if min > 0 { format!("{} {min} min", tr("in")) } else { tr("now").to_string() }, 12.5, 400, c.dim);
            f.gap(18.0);
        }
    }
}

/// The picture and colour of a kind of notice. They are one family: a glyph, then a bar or a line.
pub fn notice_look(c: &Palette, n: &smooth_core::notices::Notice<Said>) -> (char, Color) {
    use smooth_core::notices::Kind as K;
    let level = ((n.value.unwrap_or(0.0).clamp(0.0, 1.0) * 10.0).round() as usize).min(10);
    match n.kind {
        K::Alarm => (g::TIMER, c.warn),
        K::BatteryLow => (g::BATTERY[level], c.bad),
        K::Call => (g::PERSON, c.good),
        K::Message => (g::BELL, c.text),
        K::Volume => (g::VOLUME[3], c.text),
        K::Brightness => (g::SUN, c.text),
        K::Lock => (g::KEYBOARD, if n.value == Some(1.0) { c.accent } else { c.dim }),
        K::Copied => (g::COPY, c.good),
        K::Power if n.key == "in" => (g::CHARGING[level], c.good),
        K::Power => (g::BATTERY[level], c.text),
        K::Bluetooth => (g::BLUETOOTH, if n.key.ends_with("+") { c.accent } else { c.dim }),
        K::Download => (g::DOWNLOAD, c.accent),
        K::Song => (g::PLAY, c.text),
        K::Mic if n.key == "off" => (g::MIC_OFF, c.warn),
        K::Mic => (g::MIC, c.good),
    }
}

/// A notice from the queue that is not the volume or a message.
fn notice(f: &mut Flow, st: &State) {
    use smooth_core::notices::Kind as K;
    let c = f.c;
    let Some(n) = st.notices.showing.as_ref() else { return };
    let (glyph, tint) = notice_look(&c, n);
    f.gap(16.0);
    f.icon(glyph, 16.0, tint);
    f.gap(12.0);
    // A value that is a level shows as a bar; a lock key's on or off is said in words.
    let bar = n.value.filter(|_| !matches!(n.kind, K::Lock));
    if !n.text.is_empty() {
        let w = f.sh.measure(&n.text, 13.0, 600, None).0.min(if bar.is_some() { 210.0 } else { 260.0 }).ceil() + 1.0;
        f.add(w, |ui, r| ui.text(&n.text, r, 13.0, 600, c.text));
        f.gap(12.0);
    }
    if let Some(v) = bar {
        f.add(if n.text.is_empty() { 130.0 } else { 70.0 }, |ui, r| {
            let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
            ui.p.fill(b, 3.0, c.track);
            ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, c.accent);
        });
        f.gap(12.0);
        f.sized(&percent(v), "100%", 13.0, 600, c.text);
    }
    if n.count > 1 && n.kind != K::Download {
        f.gap(6.0);
        f.text(&format!("×{}", n.count), 12.5, 400, c.dim);
    }
    // A finished download: the whole notice opens it; this shows it in its folder.
    if let Said::File(path) = &n.data {
        let p = path.clone();
        f.add(30.0, move |ui, r| {
            ui.icon_button(r.center(28.0, 28.0), g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()));
        });
        f.gap(8.0);
    }
    f.gap(16.0);
}

/// A stat as its ring (0 to 1), its short number, its glyph and its name.
pub fn stat(st: &State, s: Stat) -> (f32, String, char, &'static str) {
    let v = &st.stats;
    match s {
        Stat::Cpu => (v.cpu, percent(v.cpu), g::CPU, "Processor"),
        Stat::Memory => {
            let f = if v.mem_total > 0 { v.mem_used as f32 / v.mem_total as f32 } else { 0.0 };
            (f, percent(f), g::MEMORY, "Memory")
        }
        Stat::Disk => {
            let d = v.disks.first().cloned().unwrap_or_default();
            let f = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
            (f, bytes(d.free), g::DISK, "Storage")
        }
        Stat::Network => {
            // Against the fastest of the last minute, so the ring says how busy it is now.
            let peak = st.traffic.iter().map(|t| t.0).fold(1024.0 * 1024.0, f32::max);
            ((v.down as f32 / peak).clamp(0.0, 1.0), speed(v.down), g::NETWORK, "Network")
        }
    }
}
/// The stats the resting island on its own shows now: all that were chosen when nothing else goes on, beside the
/// music only what fits, and none while it says something else.
pub fn resting_shown(st: &State, sh: &Shared) -> Vec<Stat> {
    use smooth_core::island::resting_stats;
    match st.pill() {
        Pill::Idle => resting_stats(&st.cfg.island.stats, false, 0.0, |_| 0.0),
        Pill::Media => {
            if st.track.is_none() {
                return vec![];
            }
            let words = media_words(st, sh).map_or(0.0, |w| w + 14.0);
            let bars = if visualizer(st) { 26.0 + 16.0 } else { 6.0 };
            let mark = if mic_mark(st).is_some() { 26.0 } else { 0.0 };
            let music = 8.0 + 30.0 + 10.0 + words + bars + mark;
            resting_stats(&st.cfg.island.stats, true, REST_MAX - music, |s| chip_width(sh, st, s) + 12.0)
        }
        _ => vec![],
    }
}
fn chip_width(sh: &Shared, st: &State, s: Stat) -> f32 {
    let (_, text, ..) = stat(st, s);
    let like = if s == Stat::Cpu || s == Stat::Memory { "88%" } else { &text };
    24.0 + 6.0 + sh.measure(&text, 12.5, 600, None).0.max(sh.measure(like, 12.5, 600, None).0).ceil() + 1.0
}
/// A stat in the resting island: a small ring and its number.
fn chip(f: &mut Flow, st: &State, s: Stat) {
    let c = f.c;
    let (v, text, glyph, _) = stat(st, s);
    if s == Stat::Network {
        f.add(24.0, |ui, r| {
            ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, c.accent, c.track);
            ui.p.icon(glyph, r, 10.0, c.dim);
        });
    } else {
        gauge(f, v, glyph);
    }
    f.gap(6.0);
    let like = if s == Stat::Cpu || s == Stat::Memory { "88%" } else { text.as_str() };
    f.sized(&text, like, 12.5, 600, c.text);
}
/// The resting island on its own: what the setting asks for, then the stats.
/// How far the pet may walk on the resting island.
const PET_ROOM: f32 = 36.0;
fn resting(f: &mut Flow, st: &State) {
    let c = f.c;
    let day = Date::of(st.now);
    let from = f.x;
    f.gap(16.0);
    let mut any = true;
    match st.cfg.island.resting {
        Resting::Clock => f.sized(&st.clock(minutes(st.now)), &st.clock(20 * 60), 13.5, 600, c.text),
        Resting::Date => f.text(&format!("{} {}", weekday_short(day.weekday()), day.d), 13.5, 600, c.text),
        Resting::Weather if st.weather.is_some() => {
            let w = st.weather.as_ref().unwrap();
            f.text(sky_glyph(w.sky, w.day), 14.0, 400, c.text);
            f.gap(5.0);
            f.text(&degrees(st, w.temp), 13.5, 600, c.text);
        }
        Resting::Pet => {
            let (w, h) = super::pet::SIZE;
            let room = PET_ROOM;
            f.add(w + room, |ui, r| {
                ui.out.pet = Some((rect(r.x, (r.cy() - h / 2.0).round(), w, h), st.cfg.island.pet, room));
                ui.spot(r, tr("Pet"), r.h / 2.0, Act::Pet);
            });
        }
        Resting::Battery if st.battery.is_some() => {
            let b = st.battery.as_ref().unwrap();
            f.icon(battery_glyph(b), 17.0, if b.percent <= 10 && !b.plugged { c.bad } else { c.text });
            f.gap(4.0);
            f.sized(&format!("{}%", b.percent), "88%", 13.0, 600, c.text);
        }
        _ => any = false,
    }
    let stats = resting_shown(st, f.sh);
    for s in &stats {
        if any {
            f.gap(12.0);
        }
        chip(f, st, *s);
        any = true;
    }
    let lit = dots(st);
    let muted = mic_mark(st);
    if !any && lit.is_empty() && muted.is_none() {
        // Never an empty shape: a small light where it is.
        f.gap(6.0);
        f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent));
        f.gap(6.0);
    }
    if let Some(apps) = muted {
        f.gap(10.0);
        mark(f, apps);
    }
    // Who uses the microphone, the camera or the screen: each its own colour and shape.
    for (what, apps, color, square) in lit.into_iter().filter(|d| !(d.2 == 0 && st.mic.muted && st.cfg.mic.key)) {
        f.gap(10.0);
        let col = match color {
            0 => c.warn,
            1 => c.good,
            _ => c.bad,
        };
        let label = format!("{}: {}", tr(what), apps.join(", "));
        f.add(10.0, move |ui, r| {
            if square {
                ui.p.fill(r.center(8.0, 8.0), 2.0, col);
            } else {
                ui.p.circle(r.cx(), r.cy(), 4.0, col);
            }
            let s = ui.spot(r.inset(-5.0, -8.0), &label, 6.0, Act::None);
            s.tip = Some(label.clone());
        });
    }
    f.gap(16.0);
    let _ = from;
}

/// Whether the bars beside the cover are on.
pub fn visualizer(st: &State) -> bool {
    st.cfg.music.visualizer != smooth_core::config::Visualizer::Off
}

/// How wide the words beside the cover are in the resting island, or `None` when it shows none: on its own it shows
/// the title only when asked to or when it sings along; in the bar it always does.
pub fn media_words(st: &State, sh: &Shared) -> Option<f32> {
    let t = st.track.as_ref()?;
    let lyric = resting_lyric(st);
    if st.alone() && !st.cfg.music.song_title && lyric.is_none() {
        return None;
    }
    if lyric.is_some() {
        // A line changes often; the island keeps one width while it sings.
        return Some(210.0);
    }
    let w = sh.measure(&t.title, 13.0, 600, None).0.max(sh.measure(&t.artist, 11.5, 400, None).0).ceil() + 2.0;
    Some(w.clamp(60.0, 210.0))
}

/// The line being sung, for the resting island, when that is wanted.
pub fn resting_lyric(st: &State) -> Option<&str> {
    if !st.cfg.music.lyrics_resting {
        return None;
    }
    let i = super::lyrics::current(st)?;
    st.lyrics_now()?.lyrics.lines.get(i).map(|l| l.text.as_str()).filter(|t| !t.is_empty())
}

/// While the microphone is muted by its key and an app wants it, a small crossed-out microphone stays.
pub fn mic_mark(st: &State) -> Option<Vec<String>> {
    if !(st.cfg.mic.key && st.mic.muted) || st.in_use.microphone.is_empty() {
        return None;
    }
    Some(st.in_use.microphone.iter().map(|p| st.app_name(p)).collect())
}
fn mark(f: &mut Flow, apps: Vec<String>) {
    let c = f.c;
    let label = format!("{}: {}", tr("Microphone muted"), apps.join(", "));
    f.add(14.0, move |ui, r| {
        ui.p.icon(g::MIC_OFF, r.center(14.0, 14.0), 12.0, c.warn);
        let s = ui.spot(r.inset(-5.0, -8.0), &label, 7.0, Act::MicToggle);
        s.tip = Some(format!("{label}. {}", tr("Click to unmute")));
    });
}

/// The lit dots: what is used, by whom and since when, its colour (0 microphone, 1 camera, 2 screen) and whether it
/// is a square. Programs the user trusts never light one.
pub fn dots(st: &State) -> Vec<(&'static str, Vec<String>, u8, bool)> {
    let n = &st.cfg.notices;
    if !n.dot {
        return vec![];
    }
    let u = &st.in_use;
    let offset = st.now - utc(st);
    let who = |v: &[String]| -> Vec<String> {
        v.iter()
            .filter(|p| n.lights_dot(p))
            .map(|p| {
                let since = u.since.iter().find(|s| s.0 == *p).map(|s| st.clock((s.1 + offset).rem_euclid(86400) / 60));
                let name = st.app_name(p);
                since.map_or(name.clone(), |t| format!("{name} {} {t}", tr("since")))
            })
            .collect()
    };
    [("Microphone", who(&u.microphone), 0, false), ("Camera", who(&u.camera), 1, false), ("Screen capture", who(&u.screen), 2, true)].into_iter().filter(|d| !d.1.is_empty()).collect()
}

/// What the upright island on a side shows, top to bottom. Text is never turned: icons, cover, bars and short numbers.
#[derive(Clone, Copy, PartialEq)]
enum Up {
    Cover,
    Bars,
    Timer,
    Clock,
    Bell,
    Stat(Stat),
    Dot,
    /// The picture of a notice from the queue, and below it its value as a ring.
    Notice,
    Level,
}
fn upright_items(st: &State) -> Vec<Up> {
    let mut v = match st.pill() {
        Pill::Media => vec![Up::Cover, Up::Bars],
        Pill::Timer => vec![Up::Timer],
        // Two items at least, so the island stays upright and nothing is drawn across it.
        Pill::Toast => vec![Up::Bell, Up::Dot],
        Pill::Notice | Pill::Volume => vec![Up::Notice, Up::Level],
        Pill::Idle if st.cfg.island.resting == Resting::Clock => vec![Up::Clock],
        Pill::Idle => vec![],
        _ => vec![Up::Dot],
    };
    if matches!(st.pill(), Pill::Idle | Pill::Media) {
        let room = if v.is_empty() { 3 } else { 1 };
        v.extend(st.cfg.island.stats.iter().take(room).map(|s| Up::Stat(*s)));
    }
    if v.is_empty() {
        v.push(Up::Dot);
    }
    v
}
/// The upright island: as long as its items, as wide as the pill is high.
pub fn upright_size(st: &State) -> (f32, f32) {
    (upright_items(st).len() as f32 * UPRIGHT_ITEM + 12.0, PILL_H)
}
fn upright(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    let whole = whole(st, Island::Pill);
    if let Some((label, act)) = whole {
        ui.spot(a, &label, a.w / 2.0, act).alt = Act::Open(What::Menu(Menu::Bar));
    }
    let mut y = 6.0;
    for it in upright_items(st) {
        let r = rect(0.0, y, a.w, UPRIGHT_ITEM);
        match it {
            Up::Cover => match (&st.cover, &st.track) {
                (Some(k), _) => ui.p.image(&k.1, r.center(28.0, 28.0), 8.0, 1.0),
                (None, Some(t)) => ui.picture(&IconRef::App(t.app.clone()), r.center(26.0, 26.0)),
                _ => {}
            },
            Up::Bars if visualizer(st) => ui.out.wave = Some((r.center(24.0, 18.0), music_color(st))),
            Up::Bars => ui.p.icon(g::MUSIC, r, 14.0, music_color(st)),
            Up::Timer => {
                if let Some(t) = &st.timer {
                    let left = t.left().as_secs_f32();
                    ui.p.ring(r.cx(), r.cy(), 13.0, 3.0, left / t.total.max(1) as f32, c.accent, c.track);
                    ui.p.text(&format!("{}", (left / 60.0).ceil() as i64), r.center(26.0, 14.0), Ui::style(10.5, 600, c.text, Align::Center));
                }
            }
            Up::Clock => {
                let t = st.clock(minutes(st.now));
                ui.p.text(&t, r.center(a.w - 4.0, 16.0), Ui::style(11.0, 600, c.text, Align::Center));
            }
            Up::Bell => ui.p.icon(g::BELL, r, 16.0, c.text),
            Up::Stat(s) => {
                let (v, ..) = stat(st, s);
                ui.p.ring(r.cx(), r.cy(), 13.0, 2.6, v, load_color(&c, v), c.track);
                let n = if matches!(s, Stat::Cpu | Stat::Memory) { format!("{}", (v * 100.0).round() as i64) } else { String::new() };
                if n.is_empty() {
                    ui.p.icon(stat(st, s).2, r, 11.0, c.dim);
                } else {
                    ui.p.text(&n, r.center(26.0, 14.0), Ui::style(10.0, 600, c.text, Align::Center));
                }
            }
            Up::Dot => ui.p.circle(r.cx(), r.cy(), 3.5, c.accent),
            Up::Notice => match st.notices.showing.as_ref() {
                Some(n) if n.kind != smooth_core::notices::Kind::Volume => {
                    let (glyph, tint) = notice_look(&c, n);
                    ui.p.icon(glyph, r, 16.0, tint);
                }
                _ => ui.p.icon(volume_glyph(st), r, 16.0, c.text),
            },
            Up::Level => {
                let n = st.notices.showing.as_ref();
                let v = match n.map(|n| n.kind) {
                    Some(smooth_core::notices::Kind::Volume) => Some(if st.sound.muted { 0.0 } else { st.sound.volume }),
                    // On or off: a lit or a dim light.
                    Some(smooth_core::notices::Kind::Lock) => {
                        let on = n.and_then(|n| n.value) == Some(1.0);
                        ui.p.circle(r.cx(), r.cy(), 4.0, if on { c.accent } else { c.faint });
                        None
                    }
                    _ => n.and_then(|n| n.value),
                };
                match v {
                    Some(v) => {
                        ui.p.ring(r.cx(), r.cy(), 13.0, 2.6, v, c.accent, c.track);
                        ui.p.text(&format!("{}", (v * 100.0).round() as i64), r.center(26.0, 14.0), Ui::style(10.0, 600, c.text, Align::Center));
                    }
                    None if n.is_some_and(|n| n.kind == smooth_core::notices::Kind::Lock) => {}
                    None => ui.p.circle(r.cx(), r.cy(), 3.5, c.accent),
                }
            }
        }
        y += UPRIGHT_ITEM;
    }
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = &ui.st.code else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&format!("{} {}", tr("Code from"), k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = rect(x, row.y, w, row.h);
        ui.p.fill(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        ui.center(&ch.to_string(), r, 28.0, 600, if k.copied { c.good } else { c.text });
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes_are_split_in_half() {
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }
}
