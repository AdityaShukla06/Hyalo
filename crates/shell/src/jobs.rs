//! Work done away from the interface: files, network, pictures. Each job sends its result back.
use smooth_core::agents::Agent;
use smooth_core::color::Color;
use smooth_core::date::{self, Date};
use smooth_core::feeds::{self, Town, Weather};
use smooth_core::i18n::tr;
use smooth_core::ics::{self, Event};
use smooth_core::removal::Remove;
use smooth_core::stash::{is_shot, Picture, StashKind};
use smooth_core::usage::{self, Plan};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use smooth_platform::util::{data_dir, hwnd, thread, to_local};
use smooth_platform::Post;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Which of several answers to the same question counts. A slow one may arrive after a newer one, or after what it is
/// about was removed from the settings. Each answer carries the number of its question.
pub struct Turn(AtomicU64);
impl Turn {
    /// Another question: answers to the ones before no longer count.
    pub fn next(&self) -> u64 {
        self.0.fetch_add(1, SeqCst) + 1
    }
    pub fn counts(&self, turn: u64) -> bool {
        self.0.load(SeqCst) == turn
    }
}
pub static WEATHER: Turn = Turn(AtomicU64::new(0));
pub static TOWNS: Turn = Turn(AtomicU64::new(0));
pub static CALENDARS: Turn = Turn(AtomicU64::new(0));
pub static GITHUB: Turn = Turn(AtomicU64::new(0));

static SCHEMES: Turn = Turn(AtomicU64::new(0));

/// What to do with the power mode before asking which one is on.
pub enum Scheme {
    Ask,
    Mode(os::power::Mode),
    Plan(u128),
}
/// Sets and tells the power mode and the plans away from the interface: Windows takes up to a third of a second to say
/// which one is on.
pub fn schemes(link: &Link, pick: Scheme) {
    static ONE: Mutex<()> = Mutex::new(());
    let (link, turn) = (link.clone(), SCHEMES.next());
    thread("schemes", move || {
        let _one = ONE.lock();
        match pick {
            Scheme::Ask => {}
            Scheme::Mode(m) => {
                let _ = os::power::set_mode(m);
            }
            Scheme::Plan(id) => {
                let _ = os::power::set_plan(id);
            }
        }
        // What was picked meanwhile makes this answer an old one.
        if SCHEMES.counts(turn) {
            link.send(Msg::Schemes(os::power::mode(), os::power::plans()));
        }
    });
}

/// Everything that arrives from other threads. A number in front is the turn it belongs to.
pub enum Msg {
    Key(os::keys::Key),
    Track(Option<os::media::Track>),
    Players(Vec<os::media::Player>),
    Levels(Vec<f32>),
    /// Lyrics for a song (by its key), or none to be had.
    Lyrics(String, Option<smooth_core::lyrics::Found>),
    /// The default microphone changed or was muted.
    Mic(os::mic::Mic),
    Sound(os::audio::Sound),
    Net(os::net::Net),
    Schemes(Option<os::power::Mode>, Vec<os::power::Plan>),
    Screens(Vec<os::power::Screen>),
    /// A Bluetooth device came or went.
    Bluetooth(os::net::BluetoothChange),
    /// What the server for the phone has to say (P8).
    Phone(crate::phone::Event),
    /// Screenshots or recordings Windows saved, by their full paths (P7).
    Captured(Vec<String>),
    /// The things on the shelf whose files are gone.
    ShelfGone(Vec<u32>),
    /// Names in the Downloads folder came, grew, were renamed or went.
    Downloads(Vec<smooth_core::notices::Change>),
    /// Windows changed the brightness of the laptop panel, 0–1.
    Light(f32),
    InUse(os::privacy::InUse),
    Notes(os::notify::Event),
    Tray(os::tray::Event),
    Windows(os::wins::Change),
    Stats(os::stats::Stats, Option<Vec<os::stats::Process>>),
    /// What our own processes use, for the resource page.
    Usage(Vec<(crate::state::Proc, os::own::Usage)>),
    Copied(Copied),
    /// The pointer moves with something dragged out of the stash.
    Dragged,
    /// It has been let go; `true` when somebody took it.
    Taken(bool),
    Icon(String, Option<Pixels>),
    /// The id and the name of an app that is gone, or what went wrong.
    Uninstalled(String, String, Result<(), String>),
    Apps(Vec<os::apps::App>),
    /// Installed apps changed on this computer.
    AppsChanged,
    /// What is pinned to the Windows taskbar.
    Pins(Vec<smooth_core::tasks::Shortcut>),
    Name(String, String),
    Recent(Vec<(String, String)>),
    Files(String, Vec<os::files::Hit>),
    Weather(u64, Option<Weather>),
    Towns(u64, Vec<Town>),
    /// Where this PC is, with the name of its town, or why it is not known.
    Located(Result<Town, os::gadgets::NoPlace>),
    Events(u64, Vec<Event>),
    Github(u64, Vec<(Date, u8, u32)>),
    Limits(Vec<Plan>, Found),
    Release(crate::update::Answer),
    /// How much of the new version is here, 0–1.
    Fetched(f32),
    /// It is in place, or what went wrong.
    Updated(Result<(), String>),
    /// The threads of T3 Code, if they could be read.
    Agents(Option<Vec<Agent>>),
    /// From the pipe of the live tiles.
    Tile(crate::tiles::Ev),
    /// How the coding tools stand (D3).
    Tools(Vec<crate::tiles::ToolState>),
    /// A small picture of the desktop, its colour, and blurred ones for glass, by screen.
    Wallpaper(Pixels, Option<Color>, Vec<(isize, Pixels)>),
    Wallpapers(Vec<String>),
    ChosenIcon(String, String),
    /// Colour under the pointer while picking; `true` when it was clicked.
    Picked(Option<(Color, i32, i32, bool)>),
    /// A copy of the settings was chosen to be restored.
    RestoreFrom(String),
    /// The live wallpaper host (its process id) answered.
    Live(u32, smooth_core::live::Answer),
    /// The live wallpaper host ended.
    LiveEnded(u32),
    /// Videos were chosen for the library.
    AddVideos(Vec<String>),
    /// A program chosen for a rule of the island.
    RuleApp(String),
    /// A program file that never lights the privacy dot.
    DotIgnore(String),
    /// A program file whose copies are never read.
    ClipIgnore(String),
    /// Something a widget asked for.
    Gadget(crate::gadgets::Got),
    /// Followers on GitHub (T19).
    Followers(Option<u64>),
    /// Subscribers and views on YouTube, or `None` when asking failed.
    Youtube(Option<(Option<u64>, u64)>),
    /// The frames of the GIF widget, for that file.
    Gif(String, Option<os::image::Animation>),
}

/// A way back to the interface's thread, which it wakes up.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    host: isize,
    woken: Arc<AtomicBool>,
}
impl Link {
    pub fn new(host: isize) -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, host, woken: Default::default() }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        // One wake-up is enough for any number of messages.
        if !self.woken.swap(true, SeqCst) {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// Call before reading the messages.
    pub fn awake(&self) {
        self.woken.store(false, SeqCst);
    }
    pub fn post<T: 'static>(&self, wrap: fn(T) -> Msg) -> Post<T> {
        let me = Mutex::new(self.clone());
        Arc::new(move |v| me.lock().unwrap().send(wrap(v)))
    }
}

/// Loads pictures. Windows takes some 35 ms for one icon of a store app, hence several threads.
pub struct Loader(Sender<String>);
impl Loader {
    pub fn new(link: &Link) -> Loader {
        let (tx, rx) = channel::<String>();
        let rx = Arc::new(Mutex::new(rx));
        thread("icons", crate::icons::tidy);
        for _ in 0..4 {
            let (rx, link) = (rx.clone(), link.clone());
            thread("pictures", move || loop {
                let Ok(key) = rx.lock().unwrap().recv() else { return };
                let p = crate::icons::load(&key);
                link.send(Msg::Icon(key, p));
            });
        }
        Loader(tx)
    }
    pub fn load(&self, key: String) {
        let _ = self.0.send(key);
    }
}

pub struct Copied {
    pub kind: StashKind,
    pub picture: Option<Picture>,
    /// A small version of a screenshot, to show at once.
    pub small: Option<Pixels>,
}

/// What the clipboard thread is to leave alone, sent with every change.
pub struct Watch {
    pub ignore: smooth_core::config::ClipCfg,
}

/// Reads what was copied, when told that something was. Programs may take their time to hand it over,
/// and a big picture takes a while to save.
pub fn clips(link: &Link) -> Sender<Watch> {
    let (tx, rx) = channel::<Watch>();
    let link = link.clone();
    thread("clipboard", move || {
        let (reader, mut sequence) = (os::clipboard::reader(), 0);
        while let Ok(mut w) = rx.recv() {
            // Some programs clear it first and open it again to fill it, and would find us in the way.
            std::thread::sleep(std::time::Duration::from_millis(20));
            // Of several in a row only the last is still there.
            while let Ok(later) = rx.try_recv() {
                w = later;
            }
            // What we copied ourselves is already where it belongs.
            if os::clipboard::owner() == link.host {
                continue;
            }
            // Asked first: the program may be gone once its picture has been read.
            let from = os::clipboard::owner_program().unwrap_or_default();
            // A program on the list is not even read.
            if w.ignore.ignores(&from) {
                continue;
            }
            let plain = |kind| Some(Copied { kind, picture: None, small: None });
            let pictures = w.ignore.pictures;
            let c = os::clipboard::read_changed(reader, &mut sequence).and_then(|c| match c {
                os::clipboard::Clip::Text(t) => plain(StashKind::Text(t)),
                os::clipboard::Clip::Files(f) => plain(StashKind::Files(f)),
                os::clipboard::Clip::Image(p) if pictures => keep_picture(&p, None, &from),
                os::clipboard::Clip::Png(b) if pictures => keep_picture(&os::image::decode(&b, 0).ok()?, Some(&b), &from),
                os::clipboard::Clip::Image(_) | os::clipboard::Clip::Png(_) => None,
            });
            if let Some(c) = c {
                link.send(Msg::Copied(c));
            }
        }
    });
    tx
}
/// The longer side of a picture that is looked at closely.
pub const BIG: u32 = 720;
/// Save a picture that was copied, sealed for this account (`vault`). It gets a name that says something
/// wherever it is dragged to, in a folder of its own.
fn keep_picture(p: &Pixels, png: Option<&[u8]>, from: &str) -> Option<Copied> {
    use smooth_core::vault::{self, SEALED};
    let shot = is_shot(from, os::keys::since_snip());
    let dir = data_dir().join("stash");
    // The same picture gets the same name, so copying it twice keeps it once.
    let sum = p.bgra.as_chunks::<8>().0.iter().fold(p.w as u64 * 31 + p.h as u64, |h, c| (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(0x517c_c1b7_2722_0a95));
    let own = dir.join(format!("{sum:016x}"));
    let there = || std::fs::read_dir(&own).ok()?.flatten().map(|e| e.path()).find(|p| vault::is_sealed(&p.to_string_lossy()));
    let (path, bytes) = match there() {
        Some(p) => {
            let n = p.metadata().map_or(0, |m| m.len());
            (p, n)
        }
        None => {
            std::fs::create_dir_all(&own).ok()?;
            let what = if shot { tr("Screenshot") } else { tr("Picture") };
            let path = own.join(format!("{what} {}.png{SEALED}", date::stamp(os::util::local_now())));
            let made;
            let b = match png {
                Some(b) => b,
                None => {
                    made = os::image::encode_png(p).ok()?;
                    &made
                }
            };
            vault::write(&path, &os::secret::Dpapi, b).ok()?;
            (path, b.len() as u64)
        }
    };
    let k = (BIG as f32 / p.w.max(p.h) as f32).min(1.0);
    Some(Copied {
        picture: Some(Picture { w: p.w, h: p.h, bytes, shot }),
        small: shot.then(|| p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32)),
        kind: StashKind::Image(path.to_string_lossy().into_owned()),
    })
}

/// Measures the computer when asked: `Some(true)` also lists what takes the most memory, `Some(false)` processor.
pub fn stats(link: &Link) -> Sender<Option<bool>> {
    let (tx, rx) = channel::<Option<bool>>();
    let link = link.clone();
    thread("stats", move || {
        let mut s = os::stats::Sampler::default();
        while let Ok(mut top) = rx.recv() {
            while let Ok(t) = rx.try_recv() {
                top = t;
            }
            let now = s.sample();
            let list = match top {
                Some(m) => Some(s.top(6, m)),
                None => {
                    s.clear_top();
                    None
                }
            };
            link.send(Msg::Stats(now, list));
        }
    });
    tx
}

/// Looks at our own processes each time it is told to; ends with the last way to reach it. It is told the process of
/// the live wallpaper, if there is one.
pub fn usage(link: &Link) -> Sender<Option<u32>> {
    use crate::state::Proc;
    let (tx, rx) = channel::<Option<u32>>();
    let link = link.clone();
    thread("usage", move || {
        let me = std::process::id();
        let mut m = os::own::Meter::new();
        let mut guards: Vec<u32> = vec![];
        let mut n = 0;
        while let Ok(live) = rx.recv() {
            if n % 10 == 0 {
                // What is left of our program file: not a copy with a window of its own, nor a helper of one.
                let copies = crate::win::copies();
                guards = os::own::family().into_iter().filter(|(p, from)| *p != me && Some(*p) != live && !copies.contains(p) && !copies.contains(from)).map(|(p, _)| p).collect();
            }
            n += 1;
            let mut who = vec![(Proc::Shell, me)];
            who.extend(live.map(|p| (Proc::Wallpaper, p)));
            who.extend(guards.iter().map(|p| (Proc::Guard, *p)));
            let u = m.read(&who.iter().map(|w| w.1).collect::<Vec<_>>());
            link.send(Msg::Usage(u.into_iter().filter_map(|u| Some((who.iter().find(|w| w.1 == u.pid)?.0, u))).collect()));
        }
    });
    tx
}

static APPS: AtomicU64 = AtomicU64::new(0);
pub fn apps(link: &Link) {
    let link = link.clone();
    let turn = APPS.fetch_add(1, SeqCst) + 1;
    thread("apps", move || {
        // Quick to read, so the bar does not wait for the list of apps to have its pins.
        link.send(Msg::Pins(os::apps::taskbar_pins()));
        let mut v = os::apps::installed();
        for g in os::apps::steam() {
            // Steam puts shortcuts of its own into the Start menu.
            if !v.iter().any(|a| a.name == g.name) {
                v.push(g);
            }
        }
        v.sort_by_key(|a| a.name.chars().flat_map(|c| smooth_core::search::fold(c).to_lowercase()).collect::<String>());
        // A newer scan has started in the meantime.
        if APPS.load(SeqCst) == turn {
            link.send(Msg::Apps(v));
        }
    });
}
/// Remove an app, and tell when it is gone. An uninstaller asks questions and starts others to do the
/// work, so what counts is the list of Windows. After ten minutes nobody waits any more.
pub fn uninstall(link: &Link, a: os::apps::App) {
    let link = link.clone();
    thread("uninstall", move || {
        let there = || match &a.remove {
            Remove::Entry(e) => os::apps::listed(e),
            Remove::Steam(_) => os::apps::steam().iter().any(|g| g.id == a.id),
            _ => false,
        };
        let done = match os::apps::uninstall(&a.remove) {
            Ok(false) => return,
            Ok(true) => {
                let mut turns = 0;
                while there() {
                    turns += 1;
                    if turns > 300 {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                Ok(())
            }
            Err(e) => Err(e),
        };
        link.send(Msg::Uninstalled(a.id, a.name, done));
    });
}
pub fn describe(link: &Link, exe: String) {
    let link = link.clone();
    thread("name", move || {
        let name = os::wins::describe(&exe);
        link.send(Msg::Name(exe, name));
    });
}
pub fn recent(link: &Link) {
    let link = link.clone();
    thread("recent", move || link.send(Msg::Recent(os::apps::recent(6))));
}
pub fn wallpapers(link: &Link) {
    let link = link.clone();
    thread("wallpapers", move || link.send(Msg::Wallpapers(os::wallpaper::choices(60))));
}

static QUERY: AtomicU64 = AtomicU64::new(0);
pub fn files(link: &Link, query: String) {
    let link = link.clone();
    let turn = QUERY.fetch_add(1, SeqCst) + 1;
    thread("files", move || {
        const MAX: usize = 8;
        // Something else may be typed in the meantime.
        let current = || QUERY.load(SeqCst) == turn;
        let mut hits = os::files::search(&query, MAX).unwrap_or_default();
        if current() {
            link.send(Msg::Files(query.clone(), hits.clone()));
        }
        if hits.len() < MAX && current() {
            let more = os::files::elsewhere(&query, MAX - hits.len());
            if !more.is_empty() && current() {
                hits.extend(more);
                link.send(Msg::Files(query, hits));
            }
        }
    });
}

pub fn weather(link: &Link, t: &Town) {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
        t.lat, t.lon
    );
    let (link, turn) = (link.clone(), WEATHER.next());
    thread("weather", move || link.send(Msg::Weather(turn, os::web::get(&url).ok().and_then(|j| feeds::weather(&j)))));
}
/// Ask Windows where this PC is, then OpenStreetMap what the town there is called. Without an answer from the
/// latter the position is still used, under a plain name.
pub fn locate(link: &Link) {
    let link = link.clone();
    thread("location", move || {
        let r = os::gadgets::locate().map(|(lat, lon)| {
            let url = format!("https://nominatim.openstreetmap.org/reverse?format=jsonv2&lat={lat:.4}&lon={lon:.4}&zoom=10&accept-language=en");
            let name = os::web::ask(&url, concat!("Hyalo/", env!("CARGO_PKG_VERSION"), " (desktop widgets; github.com/AdityaShukla06/Hyalo)"))
                .ok()
                .filter(|r| r.code == 200)
                .and_then(|r| feeds::place(&String::from_utf8_lossy(&r.body), lat, lon));
            name.unwrap_or(Town { name: tr("This PC's location").into(), region: format!("{lat:.2}, {lon:.2}"), lat, lon })
        });
        link.send(Msg::Located(r));
    });
}
pub fn towns(link: &Link, name: &str) {
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=6&language=en&name={}", smooth_core::search::encode(name));
    let (link, turn) = (link.clone(), TOWNS.next());
    thread("towns", move || link.send(Msg::Towns(turn, os::web::get(&url).map(|j| feeds::towns(&j)).unwrap_or_default())));
}
/// Calendars from last year to next year; a calendar that cannot be fetched keeps its last copy.
pub fn calendars(link: &Link, urls: Vec<String>) {
    // Many years of appointments can be longer than other documents.
    const LARGEST: usize = 32 << 20;
    let (link, turn) = (link.clone(), CALENDARS.next());
    thread("calendars", move || {
        let today = Date::of(os::util::local_now());
        let dir = data_dir().join("calendars");
        let _ = std::fs::create_dir_all(&dir);
        let mut all = vec![];
        for u in &urls {
            let copy = dir.join(format!("{:016x}.ics", hash(u)));
            let text = match os::web::get_up_to(u, LARGEST) {
                Ok(t) if ics::whole(&t) => {
                    let _ = smooth_core::store::write_atomic(&copy, t.as_bytes());
                    t
                }
                _ => std::fs::read_to_string(&copy).unwrap_or_default(),
            };
            all.extend(ics::events(&text, today.add(-60), today.add(370), &to_local));
        }
        all.sort_by_key(|e| e.start);
        link.send(Msg::Events(turn, all));
    });
}
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
pub fn github(link: &Link, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let url = format!("https://github.com/users/{user}/contributions");
    let (link, turn) = (link.clone(), GITHUB.next());
    thread("github", move || {
        if let Ok(t) = os::web::get(&url) {
            link.send(Msg::Github(turn, feeds::contributions(&t)));
        }
    });
}

/// Followers of a GitHub account, from GitHub's public API (no key; 60 questions an hour are allowed, this asks one).
pub fn followers(link: &Link, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let url = format!("https://api.github.com/users/{user}");
    let link = link.clone();
    thread("followers", move || {
        let n = os::web::get(&url).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["followers"].as_u64());
        link.send(Msg::Followers(n));
    });
}
/// Subscribers and views of a YouTube channel, from the YouTube Data API with the user's own key (one unit of the
/// daily quota of 10,000).
pub fn youtube(link: &Link, channel: &str, key: String) {
    if channel.is_empty() || !channel.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return;
    }
    let url = format!("https://www.googleapis.com/youtube/v3/channels?part=statistics&id={channel}&key={}", smooth_core::search::encode(&key));
    let link = link.clone();
    thread("youtube", move || {
        let got = os::web::get(&url).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| {
            let s = &v["items"][0]["statistics"];
            let num = |k: &str| s[k].as_str().and_then(|x| x.parse::<u64>().ok());
            let hidden = s["hiddenSubscriberCount"].as_bool().unwrap_or(false);
            Some((num("subscriberCount").filter(|_| !hidden), num("viewCount")?))
        });
        link.send(Msg::Youtube(got));
    });
}
/// Decode the GIF widget's picture into frames `height` pixels high, within the memory limit (T19).
pub fn gif(link: &Link, path: String, height: u32) {
    let link = link.clone();
    thread("gif", move || {
        let plan = |w, h, n| {
            let p = smooth_core::taskbar::gif_plan(w, h, n, height, smooth_core::taskbar::GIF_BUDGET);
            (p.w, p.h, p.step)
        };
        let a = os::image::gif(&path, plan).ok();
        link.send(Msg::Gif(path, a));
    });
}

/// Where the status line command leaves what Claude Code told it.
pub fn claude_file() -> PathBuf {
    data_dir().join("claude.json")
}
fn age(p: &std::path::Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}
/// What the search for limits came upon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Accounts T3 Code knows; `None` when it is not on this PC.
    pub t3: Option<usize>,
    /// Accounts in each source of one's own.
    pub own: Vec<usize>,
}

/// Where T3 Code keeps the state of its providers, one file for each.
fn t3_files() -> Option<Vec<PathBuf>> {
    let dir = std::fs::read_dir(os::agents::root()?.join("caches")).ok()?;
    let mut v: Vec<_> = dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    Some(v)
}
pub fn agents(link: &Link) {
    let link = link.clone();
    thread("agents", move || {
        let rows = os::agents::root().and_then(|r| os::agents::read(&r));
        link.send(Msg::Agents(rows.map(|r| smooth_core::agents::agents(&r))));
    });
}
/// Reads the limits the tools left on this computer, and whatever else the settings name.
pub fn limits(link: &Link, cfg: &smooth_core::config::Ai) {
    let (link, cfg) = (link.clone(), cfg.clone());
    thread("limits", move || {
        let f = claude_file();
        let mut all: Vec<Plan> = os::util::read(&f).and_then(|t| usage::claude(&t, age(&f)?)).into_iter().collect();
        if cfg.codex {
            all.extend(codex());
        }
        let files = t3_files();
        let mut t3: Vec<Plan> = files.iter().flatten().filter_map(|f| usage::t3(&os::util::read(f)?)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        let mut found = Found { t3: files.map(|_| t3.len()), own: vec![] };
        if cfg.t3 {
            all.extend(t3);
        }
        for s in &cfg.sources {
            let own = match s.starts_with("https://") {
                true => usage::own(&fetched(s), s, os::util::now()),
                false => os::util::read(s).map(|t| usage::own(&t, s, age(s.as_ref()).unwrap_or(0))).unwrap_or_default(),
            };
            found.own.push(own.len());
            all.extend(own);
        }
        all = usage::merge(all);
        // Claude and Codex first, accounts of one service together.
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            _ => 2 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        link.send(Msg::Limits(all, found));
    });
}
/// A page that was asked for before.
struct Page {
    url: String,
    text: String,
    /// When it came. `None` while somebody is still waiting for it.
    at: Option<Instant>,
}
/// A page, asked for at most every five minutes.
fn fetched(url: &str) -> String {
    static KEPT: Mutex<Vec<Page>> = Mutex::new(vec![]);
    kept(&KEPT, url, || os::web::get(url).unwrap_or_default())
}
/// Nobody waits for a page that somebody else is fetching: a server may take very long, and the other limits have nothing to do with it.
fn kept(pages: &Mutex<Vec<Page>>, url: &str, get: impl FnOnce() -> String) -> String {
    {
        let mut pages = pages.lock().unwrap();
        match pages.iter_mut().find(|p| p.url == url) {
            Some(p) if p.at.is_none_or(|t| t.elapsed().as_secs() < 290) => return p.text.clone(),
            Some(p) => p.at = None,
            None => pages.push(Page { url: url.into(), text: String::new(), at: None }),
        }
    }
    let text = get();
    if let Some(p) = pages.lock().unwrap().iter_mut().find(|p| p.url == url) {
        (p.text, p.at) = (text.clone(), Some(Instant::now()));
    }
    text
}
fn codex() -> Option<Plan> {
    use std::io::{Read, Seek, SeekFrom};
    let root = PathBuf::from(std::env::var_os("USERPROFILE")?).join(r".codex\sessions");
    // Year, month, day: the newest folders are the last ones by name.
    let newest = |p: &PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v.reverse();
        v
    };
    let days = newest(&root).into_iter().take(2).flat_map(|y| newest(&y).into_iter().take(2)).flat_map(|m| newest(&m).into_iter().take(4));
    let mut files: Vec<_> = days.take(6).flat_map(|d| newest(&d)).filter_map(|f| Some((age(&f)?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.iter().take(5).find_map(|(at, f)| {
        // The limits are repeated all the time, so the end of the file is enough.
        let mut f = std::fs::File::open(f).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(512 << 10))).ok()?;
        let mut b = vec![];
        f.read_to_end(&mut b).ok()?;
        usage::codex(&String::from_utf8_lossy(&b), *at)
    })
}

/// `screens`: the ones that need a blurred picture, as id, x, y, width, height.
pub fn wallpaper(link: &Link, main: (i32, i32), screens: Vec<(isize, i32, i32, i32, i32)>) {
    let link = link.clone();
    thread("wallpaper", move || {
        let small = os::wallpaper::pixels(&os::wallpaper::current(main.0, main.1), 320, 180);
        let accent = smooth_core::color::accent(&small.rgba());
        let blurred = screens
            .into_iter()
            .map(|(id, x, y, w, h)| {
                let mut p = os::wallpaper::pixels(&os::wallpaper::current(x + w / 2, y + h / 2), (w / 8).max(1) as u32, (h / 8).max(1) as u32);
                p.blur(9);
                (id, p)
            })
            .collect();
        link.send(Msg::Wallpaper(small, accent, blurred));
    });
}

/// Let the user choose a picture for an app.
pub fn choose_icon(link: &Link, id: String) {
    let link = link.clone();
    thread("icon", move || {
        if let Some(p) = crate::pick::file() {
            link.send(Msg::ChosenIcon(id, p));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_server_holds_up_nobody_else() {
        let pages = Mutex::new(vec![]);
        kept(&pages, "slow", || {
            // While this one is still on its way.
            assert_eq!(kept(&pages, "quick", || "b".into()), "b");
            assert_eq!(kept(&pages, "slow", || unreachable!("asked for twice")), "");
            "a".into()
        });
        for (url, text) in [("slow", "a"), ("quick", "b")] {
            assert_eq!(kept(&pages, url, || unreachable!("asked for again too soon")), text);
        }
        // Once it is old it is fetched again, and until then the last answer counts.
        pages.lock().unwrap()[0].at = Instant::now().checked_sub(std::time::Duration::from_secs(300));
        let text = kept(&pages, "slow", || {
            assert_eq!(kept(&pages, "slow", || unreachable!("asked for twice")), "a");
            "c".into()
        });
        assert_eq!(text, "c");
    }
}
