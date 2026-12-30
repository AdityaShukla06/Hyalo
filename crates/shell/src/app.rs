//! The program: one thread that waits, hears what happened, changes the state and repaints
//! what the change touched. Between events it sleeps.
use crate::icons::FACE;
use crate::jobs::{self, Link, Loader, Msg};
use crate::overlay::{in_the_middle, Overlay, Panel, Scene, Shown, Side, Slot};
use crate::state::*;
use crate::surface::{Place, Poke, LEAP};
use crate::update::Answer;
use crate::views::topic;
use crate::win::{self, Call, Ev};
use smooth_compose::{Bitmap, Gfx};
use smooth_core::agents::Agent;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, Config, Edge, Follow, Hide, Island, MotionSpeed, MotionStyle, Seat, Theme};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::release::{Memory, News, Version, UPDATES};
use smooth_core::stash::StashKind;
use smooth_core::store::{self, KeptTimer};
use smooth_core::tray_menu::{self, Foreground, MenuFocus};
use smooth_core::usage::{self, Turn};
use smooth_core::{rect, Rect};
use smooth_motion::{Motion, Speed, Style};
use smooth_platform as os;
use smooth_platform::{audio, keys, media, net, notify, power, taskbar, tray, util, wins};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Things that happen at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Minute,
    Second,
    Stats,
    /// Something the pill shows has run out.
    Pill,
    Windows,
    /// Is anything covering a screen?
    Look,
    Cover,
    /// The same, sooner, and without a question to Explorer.
    CoverSoon,
    /// Look whether the space kept for the bar is still kept.
    Strip,
    Tip,
    /// The pointer left a preview.
    Unhover,
    /// Nothing has come of what was started.
    Passing,
    /// Put what was chosen where the user was writing.
    Paste,
    /// The picture of a screenshot reaches the pill.
    Land,
    /// What is being dragged hangs straight again.
    Level,
    Reveal,
    /// Is the window on the pointer still wanted there?
    Haul,
    /// Icons of what is being started hop again.
    Hop,
    Switcher,
    Apps,
    Files,
    Towns,
    Rescan,
    Weather,
    Calendars,
    Github,
    Limits,
    Agents,
    /// Is there a new version?
    Update,
    /// What an update has left behind can go.
    Clean,
    Save,
    /// The bar turns solid or back, after a short wait; or finishes doing so.
    Solid,
    SolidDone,
    Restyle,
    Display,
    Trim,
    /// `--probe-idle`: switch everything off if asked, then report what still runs.
    Probe,
    /// The next step of a drill.
    Drill,
    /// A window has poured into the bar; what it left behind can go.
    Pour,
    /// The song of the preview in the settings moved on.
    Preview,
    /// The next line of lyrics begins.
    Lyric,
    /// The second click of a double click on a tray icon did not come.
    TrayClick,
    /// Decide again whether the live wallpaper plays.
    Live,
    /// A live tile finishes its time, turns grey or leaves.
    Tiles,
    /// The live wallpaper host may end now.
    LiveEnd,
    /// Keep a still of the live wallpaper as the Windows wallpaper.
    LiveStill,
    /// Give a tray app time to take focus or finish exiting.
    TrayMenu,
    /// Look at the keyboard language again.
    Lang,
    /// A tray icon that called for attention goes back behind the arrow.
    TrayCall,
    /// The widgets on the bar look at their sources again: device batteries, followers and views.
    BarData,
    /// The Recycle Bin changed a moment ago.
    Bin,
    /// The pointer has rested on the island on its own long enough: it opens.
    IsleOpen,
    /// The next thing a widget that can be seen shows: a second hand, or a source that is due.
    Widgets,
    /// A plain copy of a sealed picture has had its time.
    Exports,
    /// Five minutes without a request: the server for the phone stops.
    PhoneIdle,
    /// Look at what our processes use, while the resource page is open.
    Usage,
    /// The next step of a measurement (`--cost`), and the made-up sound of it.
    Cost,
    CostBeat,
}

struct TrayMenu {
    window: isize,
    pid: u32,
    input: isize,
    focus: MenuFocus,
}

/// How often painting is tried again after it failed, with twice the time in between each time: a minute in all. After
/// that it waits for something that has everything painted.
const PAINT_AGAIN: u32 = 8;
/// After this many failures the taskbar comes back while we keep trying.
const GIVE_BACK: u32 = 3;
/// How long a login code is offered.
const CODE: Duration = Duration::from_secs(45);
/// How often to look for a new version, in milliseconds.
const LOOK: u64 = 6 * 60 * 60_000;

/// What must be written to disk.
#[derive(Default)]
pub struct Unsaved {
    pub config: bool,
    pub todos: bool,
    pub own: bool,
    pub stash: bool,
    pub shelf: bool,
    pub screen: bool,
    pub history: bool,
}

/// Something is being started. Until its window comes, the keyboard stays where it was, and that may be
/// with us. Windows lets the new window have it only sometimes: not after the next key, and that is
/// already the release of Enter; and not if a program hands the work to a copy that is running, as browsers do.
struct Passing {
    /// Who had the keyboard at the start, and who gets it back if nothing comes.
    holder: isize,
    pub before: isize,
    /// The windows that were open then.
    known: Vec<isize>,
}

pub struct Services {
    pub audio: Sender<audio::Cmd>,
    /// The threads below run only while something needs them.
    pub media: Option<Sender<media::Cmd>>,
    pub net: Sender<net::Cmd>,
    pub notes: Option<Sender<notify::Cmd>>,
    pub light: Sender<power::Cmd>,
    /// Hears of brightness changes while the island tells of them.
    pub light_events: Option<Sender<()>>,
    /// The Downloads folder, watched while the island tells of downloads.
    pub downloads: Option<os::downloads::Watch>,
    /// The folders of screenshots and recordings, while they go onto the shelf.
    pub captures: Option<os::downloads::Watch>,
    /// Paired Bluetooth devices, watched while the island tells of them.
    pub bluetooth: Option<net::BluetoothWatch>,
    /// The Recycle Bin, watched while its widget is on the bar.
    pub bin: Option<os::bin::Watch>,
    pub stats: Option<Sender<Option<bool>>>,
    /// Looks at our own processes while the resource page is open.
    pub usage: Option<Sender<Option<u32>>>,
    pub clips: Option<Sender<jobs::Watch>>,
    pub loader: Loader,
}

/// How it was started.
#[derive(Clone, Copy, Default)]
pub struct Run {
    /// Beside the Windows taskbar: no keys taken, nothing hidden.
    pub trial: bool,
    /// Never take the keyboard; for automatic checks.
    pub hands_off: bool,
    /// Only on these screens: the first is bit 0. None of them means whatever the settings say.
    pub screens: u32,
    /// `--probe-idle`: 1 reports what runs, 2 switches every feature off first.
    pub probe: u8,
    /// `--settings`: open the settings window at the start.
    pub settings: bool,
    /// `--drill`: an automatic check to run.
    pub drill: Option<crate::drill::Kind>,
    /// `--cost`: a feature to measure, and for how many seconds.
    pub cost: Option<(&'static str, u64)>,
}

pub struct App {
    pub gfx: Rc<Gfx>,
    pub st: State,
    pub motion: Motion,
    /// The backdrops the glass was last made with.
    pub styled: [smooth_core::surface::Backdrop; 3],
    pub run: Run,
    pub drill: Option<crate::drill::Drill>,
    /// The measurement that runs, if any.
    pub cost: Option<crate::cost::Cost>,
    pub link: Link,
    rx: Receiver<Msg>,
    host: isize,
    pub to: Services,
    pub screens: Vec<Overlay>,
    pub shown: Shown,
    pub dirty: u32,
    /// The island's stats as they read on the last measurement.
    reads: [String; 4],
    timers: Vec<(Tick, Instant)>,
    pub unsaved: Unsaved,
    lister: wins::Lister,
    walls: HashMap<isize, Rc<Bitmap>>,
    /// How full each limit was at the last look: account, limit, length.
    used_up: HashMap<(String, String, i64), f32>,
    /// The GIF file whose frames were asked for last.
    gif_asked: Option<String>,
    /// When the size of the Recycle Bin was asked for last.
    bin_looked: Option<Instant>,
    /// When T3 Code last wrote something.
    agents_at: Option<(u64, std::time::SystemTime)>,
    // The pointer and the keyboard.
    pub hover: Option<(isize, Slot, Option<Place>)>,
    /// Where it is, on which input window.
    pub pointer: Option<(isize, f32, f32)>,
    /// Where the last event had it, on the desktop.
    pub last: (i32, i32),
    /// Cursor position when the switcher opened; hover selection waits until it moves.
    pub switch_cursor: Option<(i32, i32)>,
    /// Parts of a wheel step not used yet.
    pub turned: i32,
    pub grab: crate::input::Grab,
    pub focus_tray: bool,
    pub focus: Option<(isize, Slot, Place)>,
    /// What the place with the focus is called.
    pub focus_name: String,
    /// The panel was opened by pointing, so it leaves with the pointer and never takes the keyboard.
    pub soft: bool,
    /// Whose keyboard it was before a panel took it.
    pub before: isize,
    active: bool,
    tray_menu: Option<TrayMenu>,
    passing: Option<Passing>,
    // The world outside.
    /// Screens covered by something that is full screen, and those where a window reaches the bar.
    pub covered: Vec<isize>,
    reached: Vec<isize>,
    /// Per screen: does a window touch the bar, and since when. For the solid bar.
    touched: std::collections::HashMap<isize, (bool, Instant)>,
    /// The screen where the pointer called the bar back.
    pub revealed: Option<isize>,
    /// When the pointer left the bar it called back: the bar waits a moment before it goes again.
    left_bar: Option<Instant>,
    /// Per screen: a window fills it, and the program in front there. For the island on its own.
    fronts: std::collections::HashMap<isize, (bool, String)>,
    /// The screen where the pointer called the hidden island, or rests on its thin line.
    pub isle_pointed: Option<isize>,
    /// Where the pointer came to rest on the island, while waiting to open it.
    pub isle_rest: Option<(f32, f32)>,
    /// When and where the island on its own was last pressed, to know a double click.
    pub isle_click: Option<(Instant, f32, f32)>,
    /// The sound has been heard of once: later changes are news.
    heard: bool,
    /// Windows tells this window of every copy.
    clip_watch: bool,
    pub game: bool,
    /// The taskbar of Explorer that knows of us.
    explorer: isize,
    pub visible: bool,
    pub live: crate::live::Live,
    listening: bool,
    /// How many bands the listener was asked for.
    bands: usize,
    used: (String, i64),
    /// The last notification shown, and when.
    said: (String, Instant),
    /// How many times in a row the screens could not be set up.
    failed: u32,
    /// How often in a row not everything could be painted.
    unpainted: u32,
    /// Keys registered with Windows, and for which shortcuts.
    hot: Vec<i32>,
    hot_for: Option<Vec<(usize, smooth_core::shortcuts::Combo)>>,
    pub tray_click: Option<(usize, Instant)>,
    /// Apps being started, how many windows each had before, and how many hops are left.
    starting: Vec<(String, usize, u32)>,
    pub switch_all: Vec<isize>,
    // What was copied; see `clips`.
    pub pasting: Option<crate::clips::Pasting>,
    pub flight: Option<crate::clips::Flight>,
    pub shots: smooth_core::stash::ShotOffers,
    /// The last version of a screenshot that is being drawn on.
    pub sketch: Option<u64>,
    /// What is being dragged into another program.
    pub taking: Option<crate::clips::Taking>,
    /// Plain copies of sealed pictures, made for another program, and when they go.
    pub exports: Vec<(PathBuf, Instant)>,
    /// The clipboard list has been read from its sealed file. While the history is off it is not.
    pub stash_loaded: bool,
    /// The shelf has been read (or started empty) since it was switched on.
    pub shelf_loaded: bool,
    /// The server for the phone, while its panel is open.
    pub phone: Option<crate::phone::Server>,
    /// The pipe of the live tiles, while it is wanted.
    pub tiles_pipe: Option<crate::tiles::Server>,
    /// Bring what is selected into view after the next painting.
    pub reveal: bool,
    /// The ordinary settings window, while it is open, and whether it should show its mark.
    pub window: Option<crate::window::Prefs>,
    /// The lyrics window, while it is open.
    pub lyrics_win: Option<crate::lyrics_win::LyricsWin>,
    /// Asks LRCLIB, while lyrics are allowed.
    pub lyrics_job: Option<std::sync::mpsc::Sender<crate::lyrics::Ask>>,
    /// Watches the default microphone, while its key or the call timer is on.
    pub mic: Option<std::sync::mpsc::Sender<smooth_platform::mic::Cmd>>,
    /// What the media thread was told about which apps to follow.
    pub media_filter: Option<(smooth_core::config::MusicFrom, Vec<String>)>,
    /// The song the lyrics job was last told about.
    pub lyrics_told: Option<String>,
    pub reveal_window: bool,
    apps_at: Option<Instant>,
    /// How long to wait before each further look at them, the next one last.
    apps_again: Vec<u64>,
    /// About updates, from one run to the next.
    memory: Memory,
    /// The pins the order of the apps was made for.
    pins_were: Vec<String>,
    /// When this PC's position was last looked up.
    located: Option<Instant>,
    /// The widgets on the desktop, one pair of windows for each screen that has some.
    pub desks: Vec<crate::desk::DeskScreen>,
    pub desk_grab: Option<crate::desk::DeskGrab>,
    /// Under the pointer: which window, which widget, which place.
    pub desk_hover: Option<(isize, u32, crate::surface::Place)>,
    /// The widget window that has the keyboard, while the user writes there.
    pub desk_keys: Option<isize>,
    quit: bool,
}

/// The colours, with higher contrast when the settings or Windows ask for it.
/// The colours of one part, from its surface.
pub fn surface_palette(st: &State, part: smooth_core::surface::Part, dark: bool, accent: Color) -> Palette {
    let s = st.cfg.look.surface_of(part);
    let t = s.tone(dark);
    let accent = s.accent.unwrap_or(accent);
    let mut p = palette(st, t.dark, accent);
    let a = s.alpha(st.cfg.look.tint01());
    let (h, _, _) = accent.hsl();
    // Glass that takes the accent's hue keeps the old look; the others have colours of their own.
    let (top, bottom) = if s.tinted_by_accent {
        if t.dark {
            (Color::from_hsl(h, 0.16, 0.075), Color::from_hsl(h, 0.20, 0.055))
        } else {
            let base = Color::from_hsl(h, 0.30, 0.97);
            (base, base.mix(Color::from_hsl(h, 0.35, 0.9), 0.6))
        }
    } else {
        (t.top, t.bottom)
    };
    p.tint = (top.alpha(a), bottom.alpha((a + 0.04).min(if s.see_through() { 0.97 } else { 1.0 })));
    p.solid = smooth_core::surface::plain(s, t.dark);
    if s.tinted_by_accent {
        p.solid = top.mix(bottom, 0.5);
    }
    p.rim = t.rim.alpha((t.rim.a * st.cfg.look.rim).clamp(0.0, 1.0));
    if p.text != t.text {
        p.text = t.text;
    }
    // Secondary text is never weaker than the surface allows; higher contrast may make it stronger.
    let ink = t.text;
    p.dim = ink.alpha(p.dim.a.max(t.dim));
    p
}

pub fn palette(st: &State, dark: bool, accent: Color) -> Palette {
    let p = Palette::new(dark, accent, st.cfg.look.tint);
    let more = match st.cfg.access.contrast {
        Follow::Windows => st.look.contrast,
        Follow::On => true,
        Follow::Off => false,
    };
    if more {
        p.contrast()
    } else {
        p
    }
}

pub fn file(name: &str) -> PathBuf {
    util::data_dir().join(name)
}

impl App {
    pub fn new(run: Run) -> Result<App> {
        let _ = std::fs::create_dir_all(util::data_dir());
        let cfg = Config::load(&file("config.toml"));
        let look = util::system_look();
        win::register()?;
        let host = win::host()?;
        let (link, rx) = Link::new(host);
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        let mut st = State::new(cfg, look);
        st.user = util::user_name();
        st.windows_apps = taskbar::apps_mode();
        st.todos = store::load(&file("todos.json"));
        st.own = store::load(&file("events.json"));
        // Sealed for this account (`vault`); read only while the history is on.
        let stash_loaded = st.cfg.feeds.clipboard;
        if stash_loaded {
            st.stash = crate::clips::load_stash(&st.cfg);
        }
        crate::clips::forget_exports_now();
        util::thread("tidy", || store::tidy(&util::data_dir()));
        st.screen = store::load(&file("screen.json"));
        if st.cfg.notices.keep_history {
            st.history = store::load(&file("history.json"));
        }
        st.battery = power::battery();
        st.claude_ready = crate::install::claude_ready();
        st.autostart = crate::install::autostart();
        st.pc = smooth_core::modes::Pc { ram: util::total_memory(), battery: st.battery.is_some(), ..Default::default() };
        if !st.cfg.general.welcomed {
            // Only the first start asks; it loads what knows the graphics cards.
            st.pc.gpu = smooth_core::modes::gpu(os::own::graphics());
        }
        // Windows keeps the truth about starting with it; the file follows.
        st.cfg.general.autostart = st.autostart;
        // Started on battery: Lite from the first picture on.
        st.saving = st.saving.step(st.cfg.general.lite_battery && run.cost.is_none(), st.battery.map(|b| b.plugged));
        if st.saving.active {
            let low = smooth_core::modes::on_battery(&st.cfg);
            st.own_cfg = Some(Box::new(std::mem::replace(&mut st.cfg, low)));
        }
        let to = Services {
            audio: audio::start(link.post(Msg::Sound)),
            media: None,
            net: net::start(link.post(Msg::Net)),
            notes: None,
            light: power::brightness(link.post(Msg::Screens)),
            light_events: None,
            downloads: None,
            captures: None,
            bluetooth: None,
            bin: None,
            stats: None,
            usage: None,
            clips: None,
            loader: Loader::new(&link),
        };
        let mut a = App {
            gfx,
            st,
            motion: Motion::default(),
            styled: [smooth_core::surface::Backdrop::Plain; 3],
            run,
            drill: None,
            cost: run.cost.map(|(what, seconds)| crate::cost::Cost::new(what, seconds)),
            link,
            rx,
            host,
            to,
            screens: vec![],
            shown: Shown::default(),
            dirty: topic::ALL,
            reads: Default::default(),
            timers: vec![],
            unsaved: Unsaved::default(),
            lister: wins::Lister::default(),
            walls: HashMap::new(),
            used_up: HashMap::new(),
            gif_asked: None,
            bin_looked: None,
            agents_at: None,
            hover: None,
            pointer: None,
            last: (0, 0),
            switch_cursor: None,
            turned: 0,
            grab: crate::input::Grab::None,
            focus_tray: false,
            focus: None,
            focus_name: String::new(),
            soft: false,
            before: 0,
            passing: None,
            active: false,
            tray_menu: None,
            covered: vec![],
            reached: vec![],
            touched: Default::default(),
            revealed: None,
            left_bar: None,
            fronts: Default::default(),
            isle_pointed: None,
            isle_rest: None,
            isle_click: None,
            heard: false,
            clip_watch: false,
            game: false,
            explorer: taskbar::main_bar(),
            visible: true,
            live: Default::default(),
            listening: false,
            bands: 0,
            used: (String::new(), util::now()),
            said: (String::new(), Instant::now()),
            failed: 0,
            unpainted: 0,
            hot: vec![],
            hot_for: None,
            tray_click: None,
            starting: vec![],
            switch_all: vec![],
            pasting: None,
            flight: None,
            shots: Default::default(),
            sketch: None,
            taking: None,
            exports: vec![],
            stash_loaded,
            shelf_loaded: false,
            phone: None,
            tiles_pipe: None,
            reveal: false,
            window: None,
            lyrics_win: None,
            lyrics_job: None,
            mic: None,
            lyrics_told: None,
            media_filter: None,
            reveal_window: false,
            apps_at: None,
            apps_again: vec![],
            memory: store::load(&crate::update::memory_file()),
            pins_were: vec![],
            located: None,
            desks: vec![],
            desk_grab: None,
            desk_hover: None,
            desk_keys: None,
            quit: false,
        };
        a.tidy();
        a.load_profiles();
        a.services();
        a.look();
        a.windows();
        a.build()?;
        // take_over reserves space after asking Explorer to hide its bar. Reserving it
        // in build would queue a strip helper per screen ahead of that request.
        a.take_over();
        a.st.gadgets.offset = util::local_now() - util::now();
        a.desk_sync();
        // Everything else arrives while the bar is already there.
        wins::watch(a.link.post(Msg::Windows));
        os::privacy::watch(a.link.post(Msg::InUse));
        os::apps::watch(a.link.post(|()| Msg::AppsChanged));
        a.refresh_apps();
        a.wallpaper();
        a.power();
        let now = Instant::now();
        // Starting takes memory that nothing needs afterwards.
        a.after(Tick::Trim, 15_000);
        for t in [Tick::Minute, Tick::Weather, Tick::Calendars, Tick::Github, Tick::Limits, Tick::Agents, Tick::Look] {
            a.at(t, now);
        }
        a.arrived();
        if run.probe > 0 {
            a.after(Tick::Probe, 4000);
        }
        if a.cost.is_some() {
            a.cost_start();
        }
        if let Some(k) = run.drill {
            a.drill = Some(crate::drill::Drill::new(k));
            a.after(Tick::Drill, crate::drill::SETTLE.as_millis() as u64);
        }
        if !a.st.cfg.general.welcomed && !run.hands_off {
            a.open(What::Welcome(0), None, None);
        }
        Ok(a)
    }

    // Time.

    /// Do this at `when`; an earlier appointment is kept.
    pub fn at(&mut self, t: Tick, when: Instant) {
        match self.timers.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 = x.1.min(when),
            None => self.timers.push((t, when)),
        }
    }
    pub fn after(&mut self, t: Tick, ms: u64) {
        self.at(t, Instant::now() + Duration::from_millis(ms));
    }
    /// Do this `ms` from now, however often it was asked for before.
    pub fn later(&mut self, t: Tick, ms: u64) {
        self.cancel(t);
        self.after(t, ms);
    }
    pub fn cancel(&mut self, t: Tick) {
        self.timers.retain(|x| x.0 != t);
    }
    pub fn waiting(&self, t: Tick) -> bool {
        self.timers.iter().any(|x| x.0 == t)
    }

    pub fn main_loop(&mut self) {
        while !self.quit {
            let next = self.settle();
            // The compositor sends what was changed from inside `GetMessageW`. Waiting in any
            // other way, however similar, leaves its changes lying around until something else happens.
            unsafe {
                let mut m = MSG::default();
                let due = next.is_some_and(|t| t <= Instant::now());
                if !due {
                    let ms = next.map_or(60_000, |t| t.saturating_duration_since(Instant::now()).as_millis().min(60_000) as u32 + 1);
                    SetTimer(Some(util::hwnd(self.host)), 1, ms, None);
                    if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                        self.quit = true;
                    }
                    // Without this the key that wakes us up types nothing.
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        self.quit = true;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            while let Some(e) = win::next() {
                self.event(e);
            }
            self.link.awake();
            while let Ok(m) = self.rx.try_recv() {
                self.message(m);
            }
            let now = Instant::now();
            let due: Vec<Tick> = self.timers.iter().filter(|t| t.1 <= now).map(|t| t.0).collect();
            for t in due {
                self.cancel(t);
                self.tick(t);
            }
        }
        self.leave();
    }

    /// Repaint what changed and find out when something happens next.
    fn settle(&mut self) -> Option<Instant> {
        if self.dirty != 0 {
            self.aside();
            let dirty = std::mem::take(&mut self.dirty);
            self.refresh(dirty);
        }
        let now = Instant::now();
        let mut next = None::<Instant>;
        for s in &mut self.screens {
            if let Some(t) = s.tick(now) {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        if let Some(t) = self.tick_window(now) {
            next = Some(next.map_or(t, |n| n.min(t)));
        }
        if let Some(t) = self.tick_lyrics(now) {
            next = Some(next.map_or(t, |n| n.min(t)));
        }
        if let Some(t) = self.tick_desk(now) {
            next = Some(next.map_or(t, |n| n.min(t)));
        }
        self.timers.iter().map(|t| t.1).chain(next).min()
    }

    fn refresh(&mut self, dirty: u32) {
        let mut failed = false;
        let mut whole = dirty == topic::ALL;
        for s in &mut self.screens {
            failed |= s.refresh(&self.st, self.motion, &self.shown, dirty).is_err();
        }
        self.st.slide = 0;
        // The graphics device can be taken away at any time: a driver update, a crash, sleep.
        if failed && self.gfx.recover() {
            self.screens.iter_mut().for_each(|s| s.recover_thumbs());
            self.restyle();
            failed = false;
            whole = true;
            for s in &mut self.screens {
                failed |= s.refresh(&self.st, self.motion, &self.shown, topic::ALL).is_err();
            }
        }
        if !failed {
            // Others may have been painted while the one that failed was not asked.
            if whole {
                self.unpainted = 0;
            }
        } else if self.unpainted < PAINT_AGAIN {
            // What has changed is forgotten by now, and a page may be half done, so everything starts over.
            self.after(Tick::Restyle, 250 << self.unpainted);
            self.unpainted += 1;
        }
        self.refresh_window(dirty);
        self.refresh_lyrics(dirty);
        self.refresh_desk(dirty);
        let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().collect();
        self.take_off();
        if std::mem::take(&mut self.reveal) {
            if let Some((n, slot)) = self.front() {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                    let what = s.what.clone();
                    s.page.reveal(cx, &what)
                });
            }
        }
        if !wanted.is_empty() {
            self.thin_out();
        }
        for k in wanted {
            // Remember that it is on its way, or it would be asked for with every repaint.
            if self.st.icons.borrow_mut().insert(k.clone(), None).is_none() {
                self.to.loader.load(k);
            }
        }
        self.check_focus();
        self.demand();
        crate::uia::publish(self);
    }

    /// Start and stop whatever costs something, depending on what is on show.
    fn demand(&mut self) {
        self.bar_sources();
        let bar = self.visible && !self.game && self.screens.iter().any(|s| s.side == Side::Here);
        let widget = match self.shown.panel.as_ref().map(|p| &p.what) {
            Some(What::Widget(i)) => Some(*i),
            _ => None,
        };
        let measured = |i: &Island| matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network);
        // The island on its own shows stats at rest, and rings when it is open.
        let isle = {
            let open = self.shown.panel.as_ref().is_some_and(|p| p.what == What::Home && crate::views::home::rings_shown(&self.st));
            let shows: Vec<_> = self.screens.iter().filter(|s| s.own_isle().is_some()).map(|s| s.isle).collect();
            let resting = if self.st.alone() { crate::views::bar::resting_shown(&self.st, &self.gfx.shared).len() } else { 0 };
            smooth_core::island::measure(self.st.alone(), self.visible && !self.game, open, &shows, resting)
        };
        let widgets = self.widget_sources();
        // Storage on the bar reads the same sampler as everything else.
        let storage = self.bar_widgets().contains(&smooth_core::config::BarWidget::Storage);
        let stats = widget.is_some_and(|i| measured(&i)) || bar && self.st.cfg.bar.order.iter().any(measured) || isle || widgets || storage;
        if stats && self.to.stats.is_none() {
            self.to.stats = Some(jobs::stats(&self.link));
        } else if !stats {
            // Its thread ends with the last way to reach it.
            self.to.stats = None;
        }
        if stats && !self.waiting(Tick::Stats) {
            // Real numbers as soon as possible: the processor's load needs two looks.
            self.after(
                Tick::Stats,
                if self.st.cpu.len() < 2 {
                    250
                } else if widget.is_some() {
                    1000
                } else {
                    2000
                },
            );
        } else if !stats {
            self.cancel(Tick::Stats);
        }
        // The resource page reads our own processes once a second while it is open.
        let page = self.window.as_ref().is_some_and(|w| w.page == smooth_core::features::Page::Performance);
        if page != self.to.usage.is_some() {
            self.to.usage = page.then(|| jobs::usage(&self.link));
            self.st.usage.clear();
            self.cancel(Tick::Usage);
        }
        if page && !self.waiting(Tick::Usage) {
            self.after(Tick::Usage, if self.st.usage.is_empty() { 200 } else { 1000 });
        }
        // The second hand: a running timer, or a song that is being looked at.
        let home = self.shown.panel.as_ref().is_some_and(|p| p.what == What::Home);
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        let running = self.st.timer.as_ref().filter(|t| t.paused.is_none()).map(|t| t.left());
        if let Some(left) = running {
            let ms = left.subsec_millis() as u64 + 2;
            self.after(Tick::Second, if ms > 990 || left.is_zero() { 1 } else { ms });
        } else if home && playing {
            self.after(Tick::Second, 1000);
        }
        // The next line of lyrics: one timer, only while a line is seen somewhere, following pause, seek and speed.
        let card = home && (!self.st.alone() || crate::views::home::card_tab(&self.st) == Some(smooth_core::config::CardTab::Music));
        let resting = self.visible && self.st.cfg.music.lyrics_resting && self.st.pill() == Pill::Media;
        let seen = (card || resting || self.lyrics_win.is_some()) && playing;
        let wait = self.st.lyrics_now().filter(|s| s.lyrics.synced && seen).and_then(|s| {
            let t = self.st.track.as_ref()?;
            smooth_core::lyrics::wait(&s.lyrics.lines, self.st.lyric_time()?, t.rate)
        });
        self.cancel(Tick::Lyric);
        if let Some(w) = wait {
            self.after(Tick::Lyric, (w * 1000.0).ceil() as u64 + 15);
        }
        // When does what the pill shows run out?
        let now = Instant::now();
        // Do not disturb or focus came on: what is there goes quiet.
        if self.st.rules().quiet {
            let r = self.st.rules();
            self.st.notices.hush(clock(), &r);
        }
        let ends = [self.st.notices.next_wake().map(instant), self.st.code.as_ref().map(|c| c.until), self.st.shot.map(|s| s.until)];
        if let Some(t) = ends.into_iter().flatten().filter(|t| *t > now).min() {
            self.cancel(Tick::Pill);
            self.at(Tick::Pill, t);
        }
        let desk_bands = self.desk_bands();
        let dance = self.visible && !self.game && playing && !self.motion.reduced && (self.screens.iter().any(|s| s.has_wave()) || desk_bands > 0);
        let bands = audio::BANDS.max(desk_bands);
        if dance != self.listening || dance && bands != self.bands {
            self.listening = dance;
            self.bands = bands;
            if dance {
                // One listener for everyone, with as many bands as the widest wants; the others spread them.
                audio::listen(bands, self.link.post(Msg::Levels));
            } else {
                audio::stop_listening();
                for s in &self.screens {
                    s.levels(&[0.0; 5], Duration::from_millis(250));
                }
                self.desk_levels(&[0.0; 5], Duration::from_millis(250));
            }
        }
        self.tiles_demand();
    }

    fn tick(&mut self, t: Tick) {
        match t {
            Tick::Minute => {
                self.st.now = util::local_now();
                self.st.gadgets.offset = self.st.now - util::now();
                self.dirty |= topic::CLOCK | topic::AGENDA;
                self.power();
                self.screen_time();
                self.after(Tick::Minute, (60 - self.st.now.rem_euclid(60)) as u64 * 1000 + 20);
            }
            Tick::Second => {
                if self.st.timer.as_ref().is_some_and(|t| t.paused.is_none() && t.left().is_zero()) {
                    self.timer_done();
                }
                self.dirty |= topic::TIMER | topic::TILES | if self.shown.panel.as_ref().is_some_and(|p| p.what == What::Home) { topic::MEDIA } else { 0 };
            }
            Tick::Stats => {
                let top = match self.shown.panel.as_ref().map(|p| &p.what) {
                    Some(What::Widget(Island::Memory)) => Some(true),
                    Some(What::Widget(Island::Cpu)) => Some(false),
                    _ => None,
                };
                if let Some(s) = &self.to.stats {
                    let _ = s.send(top);
                }
            }
            Tick::Usage => {
                let live = self.live.pid();
                if let Some(s) = &self.to.usage {
                    let _ = s.send(live);
                    self.after(Tick::Usage, 1000);
                }
            }
            Tick::Cost => self.cost_step(),
            Tick::CostBeat => self.cost_beat(),
            Tick::Pill => {
                let now = Instant::now();
                let r = self.st.rules();
                self.st.notices.tick(clock(), &r);
                if self.st.code.as_ref().is_some_and(|c| c.until <= now) {
                    self.st.code = None;
                    if self.soft && self.panel() == Some(&What::Code) {
                        self.close(false);
                    }
                }
                self.shot_expires();
                self.dirty |= topic::PILL | topic::NOTES;
            }
            Tick::Paste => self.go_on_pasting(),
            Tick::Land => self.land(),
            Tick::Level => self.level(),
            Tick::Windows => {
                self.windows();
                self.look_around();
            }
            Tick::Passing => {
                if let Some(p) = self.passing.take() {
                    let ours = self.screens.iter().any(|s| s.input == p.holder);
                    if ours && wins::foreground() == p.holder && self.shown.panel.is_none() && wins::exists(p.before) {
                        wins::activate(p.before);
                    }
                }
            }
            Tick::Haul => self.haul(),
            Tick::Look => {
                self.look_around();
                // Only what can hide the bar needs the regular look; full screen is also told by window events.
                let c = &self.st.cfg;
                if c.bar.hide() != Hide::Never || self.hides_when_covered() || self.side_hides() || smooth_core::features::effective(c, "games.step_aside") {
                    self.after(Tick::Look, 2000);
                }
            }
            Tick::Cover => taskbar::cover_again(),
            Tick::CoverSoon => taskbar::cover(),
            Tick::Strip => {
                // Only while one is lost or Explorer still has to answer, and a few times at most.
                if self.screens.iter_mut().filter_map(|s| s.check_strip(&self.st).then_some(())).count() > 0 {
                    self.after(Tick::Strip, 2000);
                }
            }
            Tick::Tip => self.show_tip(),
            Tick::IsleOpen => self.isle_open(),
            Tick::Unhover => {
                if self.soft {
                    self.close(false);
                }
            }
            Tick::Reveal => {
                if let Some(s) = self.screens.iter().find(|s| s.side != Side::Here && !self.covered.contains(&s.m.id) && self.at_edge(s)) {
                    self.revealed = Some(s.m.id);
                    self.look_around();
                }
            }
            Tick::Hop => self.hop(),
            Tick::Switcher => self.open_switcher(),
            Tick::Apps => {
                self.apps_at = None;
                self.refresh_apps();
                if let Some(ms) = self.apps_again.pop() {
                    self.after(Tick::Apps, ms);
                }
            }
            Tick::Files => {
                let q = self.st.draft(Field::Search).trim().to_string();
                if self.st.cfg.search.files && q.chars().count() >= 2 {
                    jobs::files(&self.link, q);
                }
            }
            Tick::Towns => {
                let q = self.st.draft(Field::Town).trim().to_string();
                if q.chars().count() >= 2 {
                    jobs::towns(&self.link, &q);
                }
            }
            Tick::Rescan => {
                if matches!(self.panel(), Some(What::Quick(Quick::Wifi | Quick::Bluetooth))) {
                    let _ = self.to.net.send(net::Cmd::Scan);
                    self.after(Tick::Rescan, 10_000);
                }
            }
            Tick::Weather => {
                // Following the PC: look where it is now and then, at most every three hours.
                if self.st.cfg.weather.auto && self.located.is_none_or(|t| t.elapsed() > Duration::from_secs(3 * 3600)) {
                    self.locate();
                }
                if let Some(t) = &self.st.cfg.weather.town {
                    jobs::weather(&self.link, t);
                    self.after(Tick::Weather, 30 * 60_000);
                }
            }
            Tick::Calendars => {
                let urls = self.st.cfg.feeds.calendars.clone();
                if !urls.is_empty() {
                    jobs::calendars(&self.link, urls);
                    self.after(Tick::Calendars, 30 * 60_000);
                }
            }
            Tick::Github => {
                if !self.st.cfg.feeds.github.is_empty() {
                    jobs::github(&self.link, &self.st.cfg.feeds.github);
                    self.after(Tick::Github, 60 * 60_000);
                }
            }
            Tick::Limits => {
                use smooth_core::features::effective;
                let c = &self.st.cfg;
                let sources = effective(c, "ai.t3") || effective(c, "ai.codex") || !c.ai.sources.is_empty() || self.st.claude_ready;
                let shown = c.bar.order.contains(&Island::Ai) || self.panel() == Some(&What::Widget(Island::Ai));
                if sources && (shown || effective(c, "ai.warn")) {
                    jobs::limits(&self.link, &self.st.cfg.ai);
                    self.after(Tick::Limits, if shown { 60_000 } else { 600_000 });
                }
            }
            Tick::Probe => self.probe(),
            Tick::Drill => self.drill_step(),
            Tick::Pour => self.screens.iter_mut().for_each(|s| s.poured()),
            // T3 Code writes its threads into a database that says nothing when it changes, so it is looked at every
            // two seconds; only where T3 Code is used at all. A new app or a change of settings looks again.
            Tick::Agents if self.st.cfg.alerts.agents != Agents::Off && smooth_platform::agents::root().is_some_and(|r| r.join("userdata").is_dir()) => {
                let now = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::stamp(&r));
                if now != self.agents_at {
                    self.agents_at = now;
                    jobs::agents(&self.link);
                }
                self.after(Tick::Agents, 2000);
            }
            Tick::Agents => {
                (self.agents_at, self.st.agents) = (None, None);
                self.dirty |= topic::APPS | topic::PILL;
            }
            Tick::Update => {
                if UPDATES && self.st.cfg.general.updates && !self.st.update.busy() {
                    crate::update::look(&self.link);
                    self.after(Tick::Update, LOOK);
                }
            }
            Tick::Clean if self.st.update.busy() => {}
            Tick::Clean => crate::update::clean(),
            Tick::Save => self.save(),
            Tick::Exports => self.tidy_exports(),
            Tick::PhoneIdle => self.phone_idle(),
            Tick::Tiles => self.tiles_tick(),
            Tick::Restyle => self.restyle(),
            Tick::Display => self.rebuild(),
            Tick::Trim => {
                if self.shown.panel.is_none() {
                    self.thin_out();
                    if self.window.is_none() {
                        self.gfx.shared.forget();
                    }
                    // Pictures are painted already; Start alone leaves hundreds of icons behind.
                    self.st.icons.borrow().values().flatten().for_each(|b| b.unload());
                    self.gfx.trim();
                    util::give_back();
                }
            }
            Tick::TrayClick => self.tray_click = None,
            Tick::Preview => self.dirty |= topic::VIEW,
            Tick::Lyric => self.dirty |= topic::MEDIA,
            Tick::Live | Tick::LiveEnd | Tick::LiveStill => self.live_tick(t),
            Tick::Solid => self.solid_bar(),
            Tick::SolidDone => self.screens.iter().for_each(|s| s.solid_tick()),
            Tick::TrayMenu => self.tray_foreground(true),
            Tick::Lang => self.langs(),
            Tick::BarData => self.bar_data(),
            Tick::Bin => {
                self.bin_looked = Some(Instant::now());
                self.st.barw.bin = os::bin::size();
                self.dirty |= topic::WIDGETS;
            }
            Tick::TrayCall => {
                self.calls_due(util::now_ms() as u64);
                self.dirty |= topic::TRAY;
            }
            Tick::Widgets => {
                self.st.now = util::local_now();
                self.dirty |= topic::WIDGETS;
            }
        }
    }

    // What the system says.

    fn event(&mut self, e: Ev) {
        if self.desk_event(&e) {
            return;
        }
        if self.lyrics_event(&e) {
            return;
        }
        if self.window_event(&e) {
            return;
        }
        match e {
            Ev::Active(h, on) => {
                if !self.screens.iter().any(|s| s.input == h) {
                    return;
                }
                self.active = on;
                if self.tray_menu.is_some() {
                    self.tray_foreground(false);
                    return;
                }
                // Clicking anywhere else closes what is open.
                if !on && !self.soft && self.shown.panel.is_some() && !matches!(self.panel(), Some(What::Switcher | What::Welcome(_))) {
                    self.close(false);
                } else if !on {
                    self.close_menu();
                }
            }
            Ev::Shell(code, h) => self.shell(code, h),
            Ev::Clipboard => {
                if let Some(c) = &self.to.clips {
                    let _ = c.send(jobs::Watch { ignore: self.st.cfg.clip.clone() });
                }
                // Only that something was copied, never what. What Hyalo copies itself it says itself.
                if self.st.cfg.notices.copied && os::clipboard::owner() != self.host {
                    self.st.tell(smooth_core::notices::Notice::with(smooth_core::notices::Kind::Copied, "", tr("Copied"), None, Said::Plain));
                    self.dirty |= topic::PILL;
                }
            }
            Ev::Settings(what) => {
                // SPI_SETDESKWALLPAPER
                if what == 0x14 {
                    self.wallpaper();
                }
                // Explorer says "TraySettings" when its taskbar settings change; the word is not passed on, so look.
                let apps = taskbar::apps_mode();
                if apps != self.st.windows_apps {
                    self.st.windows_apps = apps;
                    self.dirty |= topic::APPS;
                }
                let look = util::system_look();
                if look != self.st.look {
                    self.st.look = look;
                    self.look();
                    self.restyle();
                    self.wallpaper();
                    // The text size of Windows changed.
                    if self.screens.iter().any(|s| s.scale != s.m.scale * crate::overlay::growth(&self.st, &s.m)) {
                        self.start_over();
                    }
                }
                self.after(Tick::Display, 400);
            }
            Ev::Display => self.after(Tick::Display, 400),
            Ev::Clock => {
                let before = self.st.gadgets.offset;
                self.later(Tick::Minute, 0);
                // Meetings are kept in local time.
                if util::local_now() - util::now() != before {
                    self.later(Tick::Calendars, 1000);
                }
            }
            Ev::Resumed => {
                self.after(Tick::Display, 800);
                self.after(Tick::Minute, 0);
                for t in [Tick::Weather, Tick::Calendars, Tick::Github] {
                    self.later(t, 8000);
                }
                let _ = self.to.net.send(net::Cmd::Refresh);
                self.refresh_power();
            }
            Ev::Visible(on) => {
                self.screen_time();
                self.visible = on;
                // Seen again: the right time first, then everything painted.
                self.st.now = util::local_now();
                self.desk_look();
                self.dirty |= topic::CLOCK;
                self.live_update();
                if on {
                    self.after(Tick::Display, 1500);
                }
            }
            Ev::Power => self.power(),
            // News within a moment of our own look is the echo of it.
            Ev::Bin if self.bin_looked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) => self.after(Tick::Bin, 400),
            Ev::Bin => {}
            Ev::Explorer => {
                // Each of our windows hears this, and also when the tray asks programs for their icons. Every strip that is
                // given back and asked for again moves maximised windows and the icons of the desktop.
                let now = taskbar::main_bar();
                if now != 0 && std::mem::replace(&mut self.explorer, now) != now {
                    // A new taskbar knows nothing about the old one, nor about our strips.
                    if !self.run.trial {
                        taskbar::cover_again();
                    }
                    for s in &mut self.screens {
                        s.forget_strip();
                    }
                    self.reserve();
                }
                self.after(Tick::Cover, 1500);
            }
            Ev::Strip => self.after(Tick::Strip, 1200),
            Ev::Ending => {
                self.screen_time();
                self.save();
            }
            Ev::Call(Call::Quit) => self.quit(),
            Ev::Hotkey(id) => self.hotkey(id),
            Ev::Call(Call::Show) => self.open(What::Settings(self.st.last_page()), None, None),
            Ev::Drop(h, files, text) => self.dropped(h, files, text),
            Ev::Drag(h, at) => self.dragged(h, at),
            Ev::Ask(h, n, a) => self.asked(h, n, a),
            e => self.input(e),
        }
    }

    fn shell(&mut self, code: u32, h: isize) {
        const ACTIVATED: [u32; 2] = [4, 0x8004];
        const FLASH: u32 = 0x8006;
        if code == FLASH && self.pass_to(h) {
            return;
        }
        if code == FLASH {
            if h != self.st.active && self.st.attention.insert(h) {
                self.dirty |= topic::APPS;
                if let Some(id) = self.st.owner.get(&h).cloned() {
                    self.poke(&id, Poke::Hop(LEAP));
                }
            }
            return;
        }
        const LANGUAGE: u32 = 8;
        if code == LANGUAGE {
            self.langs();
        }
        if ACTIVATED.contains(&code) {
            self.langs();
            self.activated();
            self.desk_front();
            for s in &self.screens {
                // A tray app's own popup must be free to appear over Quick settings.
                if !self.tray_menu.as_ref().is_some_and(|menu| menu.input == s.input) {
                    s.raise();
                }
            }
        }
        self.after(Tick::Windows, 40);
    }
    /// Look at the keyboard languages and the one of the window in front, while the bar shows them. Called on
    /// events only: a new window in front, the shell's word, the usual shortcuts, our own switch.
    pub fn langs(&mut self) {
        let want = self.st.cfg.bar.order.contains(&Island::Lang) && !self.st.cfg.bar.minimal;
        let now = if want { smooth_platform::lang::list() } else { vec![] };
        if now != self.st.langs {
            self.st.langs = now;
            self.dirty |= topic::LANG;
        }
    }
    /// Something is about to be started: its window is to have the keyboard.
    pub fn expect(&mut self) {
        let known = self.st.wins.iter().filter(|w| !w.minimized).map(|w| w.hwnd).collect();
        let holder = wins::foreground();
        self.passing = Some(Passing { holder, before: self.before, known });
        // Started from the bar, the keyboard is with another program, where somebody may go on typing.
        let ours = self.screens.iter().any(|s| s.input == holder);
        self.later(Tick::Passing, if ours { 15_000 } else { 5000 });
        wins::let_forward();
    }
    /// This is the window that was started, or one that wants to come forward and may not.
    fn pass_to(&mut self, h: isize) -> bool {
        let Some(p) = self.passing.take() else { return false };
        self.cancel(Tick::Passing);
        // Somebody else has the keyboard by now, most likely the right one.
        let still = wins::foreground() == p.holder && h != p.holder;
        if still {
            wins::activate(h);
        }
        still
    }
    /// Let the icon of an app feel something, wherever it can be seen.
    pub fn poke(&mut self, id: &str, p: Poke) {
        for s in self.screens.iter_mut().filter(|s| s.side == Side::Here) {
            let _ = s.with(&self.st, self.motion, Slot::Bar(Island::Apps), |cx, s| s.page.poke(cx, id, p));
        }
    }
    /// The icon hops until the app has a new window, or it takes too long.
    pub fn starts(&mut self, id: &str) {
        let had = self.open_windows(id);
        self.starting.retain(|s| s.0 != id);
        // An app that is open already may only come to the front.
        self.starting.push((id.into(), had, if had > 0 { 2 } else { 8 }));
        self.later(Tick::Hop, 0);
    }
    fn open_windows(&self, id: &str) -> usize {
        self.st.tasks.iter().find(|t| t.id == id).map_or(0, |t| t.windows.len())
    }
    fn hop(&mut self) {
        let mut list = std::mem::take(&mut self.starting);
        list.retain_mut(|(id, had, left)| {
            let on = *left > 0 && self.open_windows(id) <= *had;
            if on {
                *left -= 1;
                self.poke(id, Poke::Hop(LEAP));
            }
            on
        });
        self.starting = list;
        let time = self.motion.hop();
        if !self.starting.is_empty() && !time.is_zero() {
            self.after(Tick::Hop, time.as_millis() as u64 + 40);
        }
    }
    /// Another window came to the front.
    fn activated(&mut self) {
        let h = wins::root_owner(wins::foreground());
        if self.screens.iter().any(|s| s.input == h) || h == 0 {
            return;
        }
        if self.st.active != h {
            self.screen_time();
            self.st.active = h;
            self.st.attention.remove(&h);
            self.dirty |= topic::APPS;
        }
        self.used.0 = self.st.owner.get(&h).cloned().unwrap_or_default();
    }

    pub fn message(&mut self, m: Msg) {
        let st = &mut self.st;
        match m {
            Msg::Key(k) => self.key(k),
            Msg::Players(players) => {
                st.players = players;
                self.dirty |= topic::PLAYERS;
            }
            // A measurement has music of its own.
            Msg::Track(_) if self.cost.is_some() => {}
            Msg::Track(t) => {
                let new = t.as_ref().and_then(|t| t.cover.clone());
                match new {
                    Some(p) => {
                        if !st.cover.as_ref().is_some_and(|c| std::sync::Arc::ptr_eq(&c.0, &p)) {
                            let tint = smooth_core::color::accent(&p.rgba());
                            st.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), tint));
                        }
                    }
                    None => st.cover = None,
                }
                if let Some(t) = &t {
                    if !st.played.iter().any(|p| p.eq_ignore_ascii_case(&t.app)) {
                        st.played.push(t.app.clone());
                        st.played.truncate(24);
                    }
                }
                let was = st.track.as_ref().is_some_and(|t| t.playing);
                st.track = t;
                let now = st.track.as_ref().is_some_and(|t| t.playing);
                self.soften();
                self.tell_lyrics();
                self.dirty |= topic::MEDIA;
                // Playing or not decides whether the resting island stays in sight.
                if was != now && self.st.cfg.island.show_playing {
                    self.look_around();
                }
            }
            Msg::Levels(v) => {
                for s in self.screens.iter().filter(|s| s.has_wave()) {
                    s.levels(&v, Duration::from_millis(60));
                }
                for d in &self.desks {
                    d.levels(&v, Duration::from_millis(60));
                }
                st.levels = v;
            }
            Msg::Lyrics(key, found) => {
                let length = st.track.as_ref().map_or(0.0, |t| t.duration);
                match found {
                    Some(record) => {
                        let lyrics = smooth_core::lyrics::shown(&record, length);
                        st.sung = Some(crate::state::Sung { key, lyrics });
                    }
                    None => st.unsung = Some(key),
                }
                self.dirty |= topic::MEDIA;
            }
            Msg::Mic(m) => {
                // Muted or unmuted here, in Windows' settings or by a headset: the island says so.
                let said = st.mic.present && m.present && st.mic.muted != m.muted;
                st.mic = m;
                if said && st.cfg.mic.key {
                    let text = if st.mic.muted { tr("Microphone muted") } else { tr("Microphone on") };
                    let key = if st.mic.muted { "off" } else { "on" };
                    st.tell(smooth_core::notices::Notice::with(smooth_core::notices::Kind::Mic, key, text, None, Said::Plain));
                    crate::uia::announce(self, text);
                }
                self.dirty |= topic::PRIVACY | topic::PILL;
            }
            Msg::Sound(s) => {
                // While a slider is being dragged it knows better.
                let mine = matches!(&self.grab, crate::input::Grab::Slide(Slide::Volume | Slide::App(_), ..));
                if !mine && st.sound != s {
                    // Another program, or the keys of a headset, changed it: show it as if it were done here.
                    let was = &st.sound;
                    let changed = self.heard && (was.volume != s.volume || was.muted != s.muted || was.device != s.device);
                    self.heard = true;
                    st.sound = s;
                    self.dirty |= topic::SOUND;
                    if changed {
                        self.volume_shown();
                    }
                }
            }
            Msg::Net(n) => {
                if st.net != n {
                    st.net = n;
                    self.dirty |= topic::NET;
                }
            }
            Msg::Screens(v) => {
                if !matches!(&self.grab, crate::input::Grab::Slide(Slide::Brightness(_), ..)) {
                    st.screens = v;
                    self.dirty |= topic::SOUND;
                }
            }
            Msg::Downloads(v) => self.downloads(v),
            Msg::Captured(v) => self.captured(v),
            Msg::Phone(e) => self.phone_event(e),
            Msg::Tile(e) => self.tile_event(e),
            Msg::Tools(v) => {
                st.tiles.tools = v;
                self.dirty |= topic::VIEW;
            }
            Msg::ShelfGone(v) => self.shelf_gone(v),
            Msg::Bluetooth(b) => {
                // A device that comes or goes; the "+" in the key lights its picture.
                let text = format!("{} {}", b.name, if b.connected { tr("connected") } else { tr("disconnected") });
                let key = format!("{}{}", b.name, if b.connected { "+" } else { "-" });
                let value = b.battery.map(|v| v as f32 / 100.0);
                crate::uia::announce(self, &text);
                self.st.tell(smooth_core::notices::Notice::with(smooth_core::notices::Kind::Bluetooth, &key, &text, value, Said::Plain));
                let _ = self.to.net.send(net::Cmd::Scan);
                self.dirty |= topic::PILL;
            }
            Msg::Light(v) => {
                // The slider of the island knows already; anything else is news.
                if !matches!(&self.grab, crate::input::Grab::Slide(Slide::Brightness(_), ..)) {
                    let _ = self.to.light.send(power::Cmd::Refresh);
                    st.tell(smooth_core::notices::Notice::with(smooth_core::notices::Kind::Brightness, "panel", "", Some(v), Said::Plain));
                    self.dirty |= topic::PILL;
                }
            }
            Msg::InUse(v) => {
                st.in_use = v;
                self.dirty |= topic::PRIVACY | if st.cfg.mic.call_timer || st.mic.muted { topic::PILL } else { 0 };
            }
            Msg::Notes(e) => self.notes(e),
            Msg::Tray(e) => self.tray(e),
            Msg::Windows(wins::Change::List) => self.after(Tick::Windows, 40),
            Msg::Windows(wins::Change::Foreground) => {
                self.langs();
                self.tray_foreground(false);
                self.desk_front();
            }
            Msg::Windows(wins::Change::Moved) => self.after(Tick::Look, 60),
            Msg::Windows(wins::Change::Taskbar) => {
                if !self.run.trial {
                    taskbar::cover();
                    // Shown again within 50 ms goes unheard (see `wins::watch`), and a starting Explorer does that.
                    self.after(Tick::CoverSoon, 60);
                    self.after(Tick::Cover, 300);
                }
            }
            Msg::Stats(s, top) => {
                st.cpu.push_back(s.cpu);
                st.traffic.push_back((s.down as f32, s.up as f32));
                while st.cpu.len() > 60 {
                    st.cpu.pop_front();
                }
                while st.traffic.len() > 60 {
                    st.traffic.pop_front();
                }
                st.stats = s;
                if let Some(t) = top {
                    st.top = t;
                }
                self.dirty |= topic::STATS;
                // The island shows numbers, not charts: it is painted again only when one of them reads differently.
                use smooth_core::config::Stat;
                let reads = [Stat::Cpu, Stat::Memory, Stat::Disk, Stat::Network].map(|s| crate::views::bar::stat(st, s).1);
                if reads != self.reads {
                    self.reads = reads;
                    self.dirty |= topic::RINGS;
                }
            }
            Msg::Usage(u) => {
                st.usage = u;
                self.dirty |= topic::USAGE;
            }
            Msg::Copied(c) => self.copied(c),
            Msg::Followers(n) => {
                st.barw.followers = n.or(st.barw.followers);
                self.dirty |= topic::WIDGETS;
            }
            Msg::Youtube(y) => {
                st.barw.youtube_failed = y.is_none();
                st.barw.youtube = y.or(st.barw.youtube);
                self.dirty |= topic::WIDGETS;
            }
            Msg::Gif(path, a) => {
                if path == st.cfg.bar.gif {
                    st.barw.gif = a.filter(|a| !a.frames.is_empty()).map(|a| {
                        let (w, h, n) = (a.frames[0].w, a.frames[0].h, a.frames.len() as u32);
                        // One strip, the frames side by side, for the compositor to step through.
                        let mut strip = vec![0u8; (w * n * h * 4) as usize];
                        for (i, f) in a.frames.iter().enumerate() {
                            for y in 0..h as usize {
                                let to = (y * (w * n) as usize + i * w as usize) * 4;
                                strip[to..to + w as usize * 4].copy_from_slice(&f.bgra[y * w as usize * 4..(y + 1) * w as usize * 4]);
                            }
                        }
                        crate::state::Gif { path, sheet: Bitmap::new(w * n, h, strip), frames: n, w, h, ms: a.delay }
                    });
                    self.dirty |= topic::WIDGETS;
                }
            }
            Msg::Dragged => self.drag_on(),
            Msg::Taken(yes) => self.taken(yes),
            Msg::Icon(k, p) => {
                // Whatever is still in use will be asked for again. App icons stay: the app list shows them all at once.
                if st.icons.borrow().len() > 500 {
                    let apps: std::collections::HashSet<&str> = st.apps.iter().map(|a| st.icon_key(&a.id)).collect();
                    st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:") || apps.contains(k.as_str()));
                }
                st.icons.borrow_mut().insert(k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                self.dirty |= topic::ICONS;
            }
            Msg::Apps(v) => {
                if st.apps == v {
                    return;
                }
                let gone: Vec<String> = st.apps.iter().map(|a| a.id.clone()).filter(|id| !v.iter().any(|a| a.id == *id)).collect();
                if !gone.is_empty() {
                    let mut icons = st.icons.borrow_mut();
                    for id in &gone {
                        icons.remove(id);
                    }
                    let gone = gone.clone();
                    util::thread("icons", move || crate::icons::forget(&gone));
                    self.dirty |= topic::ICONS;
                }
                st.apps = v;
                self.icons_ahead();
                self.mend_pins();
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH;
            }
            Msg::AppsChanged => {
                self.apps_changed(1200);
                // T3 Code may just have been installed.
                if !self.waiting(Tick::Agents) {
                    self.after(Tick::Agents, 3000);
                }
            }
            Msg::Uninstalled(_, name, Err(e)) => self.say(&format!("{}: {name}", tr("That did not work")), &e),
            Msg::Uninstalled(id, name, Ok(())) => {
                st.apps.retain(|a| a.id != id);
                st.icons.borrow_mut().remove(&id);
                let start = st.cfg.bar.start_pins.clone().filter(|v| v.contains(&id));
                let bar = Some(st.pins().to_vec()).filter(|v| v.contains(&id));
                if start.is_some() || bar.is_some() {
                    let without = |v: Vec<String>| v.into_iter().filter(|p| *p != id).collect::<Vec<_>>();
                    let (start, bar) = (start.map(without), bar.map(without));
                    self.set(|c| {
                        c.bar.start_pins = start.or(c.bar.start_pins.take());
                        c.bar.pins = bar.or(c.bar.pins.take());
                    });
                }
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH | topic::ICONS;
                // Its shortcut may go a moment later, so rescan once it has settled.
                self.apps_changed(2000);
                self.say(&tr("{} is uninstalled").replace("{}", &name), "");
            }
            Msg::Pins(v) => {
                st.taskbar_pins = v.iter().map(|p| p.id.clone()).collect();
                st.shortcuts = v;
                self.mend_pins();
                self.windows();
            }
            Msg::Name(exe, name) => {
                st.names.insert(exe, name);
                self.dirty |= topic::APPS | topic::STATS;
            }
            Msg::Recent(v) => {
                st.recent = v;
                self.dirty |= topic::SEARCH;
            }
            Msg::Files(q, v) => {
                if st.draft(Field::Search).trim() == q {
                    st.results.retain(|h| !matches!(h.icon, IconRef::File(_)));
                    st.results.extend(v.iter().map(crate::search::file_hit));
                    crate::search::sort(&mut st.results);
                    self.dirty |= topic::SEARCH;
                }
            }
            Msg::Gadget(g) => self.got(g),
            Msg::Schemes(mode, plans) => {
                if (st.mode, &st.plans) != (mode, &plans) {
                    (st.mode, st.plans) = (mode, plans);
                    self.dirty |= topic::POWER;
                }
            }
            Msg::Weather(turn, _) if !jobs::WEATHER.counts(turn) => {}
            Msg::Towns(turn, _) if !jobs::TOWNS.counts(turn) => {}
            Msg::Events(turn, _) if !jobs::CALENDARS.counts(turn) => {}
            Msg::Github(turn, _) if !jobs::GITHUB.counts(turn) => {}
            Msg::Weather(_, w) => match w {
                Some(w) => {
                    st.weather = Some(w);
                    self.dirty |= topic::WEATHER;
                }
                // Perhaps there is no network yet.
                None => self.later(Tick::Weather, 60_000),
            },
            Msg::Located(r) => {
                self.st.locating = false;
                self.located = Some(Instant::now());
                match r {
                    Ok(t) => {
                        self.st.place_problem = None;
                        // Only a real move changes the town: positions wander a little.
                        let far = self.st.cfg.weather.town.as_ref().is_none_or(|o| smooth_core::feeds::km((o.lat, o.lon), (t.lat, t.lon)) > 5.0);
                        if self.st.cfg.weather.auto && far {
                            self.set(|c| c.weather.town = Some(t));
                        }
                    }
                    Err(e) => self.st.place_problem = Some(e),
                }
                self.dirty |= topic::VIEW | topic::WEATHER;
            }
            Msg::Towns(_, v) => {
                st.towns = v;
                self.dirty |= topic::VIEW;
            }
            Msg::Events(_, v) => {
                st.events = v;
                self.dirty |= topic::AGENDA;
            }
            Msg::Github(_, v) => {
                st.github = v;
                self.dirty |= topic::GITHUB;
            }
            Msg::Limits(accounts, found) => {
                if st.accounts != accounts || st.found != found {
                    (st.accounts, st.found) = (accounts, found);
                    self.dirty |= topic::LIMITS;
                }
                self.limits();
            }
            Msg::Release(a) => self.newest(a),
            Msg::Fetched(v) => {
                if st.update.busy() {
                    st.update.stage = Stage::Fetching(v);
                    self.dirty |= topic::UPDATE;
                }
            }
            Msg::Updated(Ok(())) => {
                st.update.stage = Stage::Ready;
                self.dirty |= topic::UPDATE;
                self.keep_timer();
                self.quit();
            }
            Msg::Updated(Err(e)) => {
                if self.panel() != Some(&What::Update) {
                    self.say(tr("That did not work"), &e);
                }
                self.st.update.stage = Stage::Failed(e);
                self.dirty |= topic::UPDATE;
            }
            Msg::Agents(now) => {
                if now != st.agents {
                    self.agents(now);
                }
            }
            Msg::Wallpaper(small, accent, blurred) => {
                st.wallpaper = Some(Bitmap::new(small.w, small.h, small.bgra));
                self.walls = blurred.into_iter().map(|(id, p)| (id, Bitmap::new(p.w, p.h, p.bgra))).collect();
                let accent = accent.unwrap_or(smooth_core::color::rgb(0x7aa2f7));
                let glass = !self.walls.is_empty();
                if accent != st.accent || glass {
                    st.accent = accent;
                    self.look();
                    self.restyle();
                }
                self.dirty |= topic::WALL;
            }
            Msg::Wallpapers(v) => {
                st.wallpapers = v;
                self.dirty |= topic::WALL;
            }
            Msg::ChosenIcon(id, path) => self.set(move |c| {
                c.bar.icons.insert(id.clone(), path.clone());
            }),
            Msg::Picked(p) => self.picked(p),
            Msg::RestoreFrom(p) => self.restore_from(p),
            Msg::Live(pid, a) => self.live_answer(pid, a),
            Msg::LiveEnded(pid) => self.live_ended(pid),
            Msg::AddVideos(v) => self.add_videos(v),
            Msg::DotIgnore(p) => {
                let name = p.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
                if !name.is_empty() {
                    self.set(move |c| {
                        if !c.notices.dot_ignore.contains(&name) {
                            c.notices.dot_ignore.push(name);
                        }
                    });
                    self.dirty |= topic::VIEW;
                }
            }
            Msg::ClipIgnore(p) => {
                let name = p.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
                if !name.is_empty() {
                    self.set(move |c| {
                        if !c.clip.ignore.contains(&name) {
                            c.clip.ignore.push(name);
                        }
                    });
                    self.dirty |= topic::VIEW;
                }
            }
            Msg::RuleApp(p) => {
                let name = p.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
                if !name.is_empty() {
                    self.set(|c| smooth_core::island::set_rule(&mut c.island.rules, &name, Some(smooth_core::config::Rule::Hide)));
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }

    // The desktop around.

    /// Everything about how it looks: colours, motion.
    pub fn look(&mut self) {
        let (cfg, sys) = (&self.st.cfg, self.st.look);
        let dark = match cfg.look.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => sys.dark,
        };
        let accent = match cfg.look.accent.as_str() {
            "windows" => sys.accent.map(|c| smooth_core::color::readable(smooth_core::color::rgb(c))),
            // Any colour may be typed; a black one would hide every switch.
            c => Color::parse(c).map(smooth_core::color::readable),
        };
        let accent = accent.unwrap_or(self.st.accent);
        // The battery saver of movement: calm, and one step quicker.
        let sparing = cfg.look.rate.spares(self.st.battery.is_some_and(|b| !b.plugged));
        self.motion = Motion {
            style: if sparing || cfg.look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy },
            speed: match cfg.look.speed {
                MotionSpeed::Relaxed => Speed::Relaxed,
                MotionSpeed::Normal if sparing => Speed::Snappy,
                MotionSpeed::Normal => Speed::Normal,
                MotionSpeed::Snappy => Speed::Snappy,
            },
            reduced: match cfg.access.motion {
                Follow::Windows => !sys.animations,
                Follow::On => true,
                Follow::Off => false,
            },
        };
        use smooth_core::surface::Part;
        self.st.pals = [Part::Island, Part::Bar, Part::Panels].map(|p| surface_palette(&self.st, p, dark, accent));
        self.st.pal = palette(&self.st, dark, accent);
    }
    /// What is going on that changes how glass can be made.
    fn now(&self) -> smooth_core::surface::Now {
        smooth_core::surface::Now {
            transparency: self.st.look.transparency,
            saver: self.st.battery.is_some_and(|b| b.saver),
            video: self.live_playing(),
            still_over_video: self.st.cfg.look.video_still,
            liquid_ready: false,
            recorded: self.st.cfg.look.liquid_recordings,
        }
    }
    /// What each part's backdrop is now.
    fn bases(&self) -> [smooth_core::surface::Backdrop; 3] {
        use smooth_core::surface::{base, Backdrop, Part};
        let now = self.now();
        [Part::Island, Part::Bar, Part::Panels].map(|p| {
            let b = base(self.st.cfg.look.surface_of(p), &now);
            // Before Windows 11 there is no live blur behind a window: the picture takes its place.
            if b == Backdrop::Live && !util::win11() {
                Backdrop::Picture
            } else {
                b
            }
        })
    }
    fn wallpaper_glass(&self) -> bool {
        self.bases().contains(&smooth_core::surface::Backdrop::Picture)
    }
    pub fn restyle(&mut self) {
        // The soft cover picture is toned for dark or light.
        self.soften();
        let bases = self.bases();
        self.styled = bases;
        let use_wall = bases.contains(&smooth_core::surface::Backdrop::Picture);
        for s in &mut self.screens {
            let wall = self.walls.get(&s.m.id).filter(|_| use_wall);
            let _ = s.restyle(&self.st, self.motion, bases, wall);
        }
        self.restyle_window();
        self.restyle_desk();
        self.dirty = topic::ALL;
    }
    /// Restyle only when the backdrops would change, such as when a video starts behind the glass.
    pub fn restyle_if_needed(&mut self) {
        let bases = self.bases();
        if bases != self.styled {
            if bases.contains(&smooth_core::surface::Backdrop::Picture) && !self.styled.contains(&smooth_core::surface::Backdrop::Picture) {
                self.wallpaper();
            }
            self.restyle();
        }
    }
    pub fn wallpaper(&self) {
        let v = if self.wallpaper_glass() { self.screens.iter().map(|s| (s.m.id, s.m.x, s.m.y, s.m.w, s.m.h)).collect() } else { vec![] };
        let main = self.screens.first().map_or((0, 0), |s| (s.m.x + s.m.w / 2, s.m.y + s.m.h / 2));
        jobs::wallpaper(&self.link, main, v);
    }

    /// The screens with an overlay: those with the bar, and those with only the island on its own.
    fn monitors(&self) -> Vec<util::Monitor> {
        let all = util::monitors();
        let bar = self.bar_monitors(&all);
        let isle: Vec<isize> = if self.st.alone() && self.run.screens == 0 {
            let list: Vec<_> = all.iter().map(|m| (m.id, m.name.as_str(), m.primary)).collect();
            smooth_core::island::screens(self.st.cfg.island.screen, &self.st.cfg.island.chosen, &list)
        } else {
            vec![]
        };
        all.into_iter().filter(|m| bar.contains(&m.id) || isle.contains(&m.id)).collect()
    }
    /// The screens with the bar. None while only the Windows taskbar is hidden.
    fn bar_monitors(&self, all: &[util::Monitor]) -> Vec<isize> {
        if self.windows_only() {
            return vec![];
        }
        match self.run.screens {
            0 if self.st.cfg.bar.all_screens => all.iter().map(|m| m.id).collect(),
            0 => all.iter().take(1).map(|m| m.id).collect(),
            bits => all.iter().enumerate().filter(|(n, _)| bits >> n & 1 == 1).map(|m| m.1.id).collect(),
        }
    }
    fn build(&mut self) -> Result<()> {
        self.screens.clear();
        let bar = self.bar_monitors(&util::monitors());
        for m in self.monitors() {
            let mut o = Overlay::new(&self.gfx, &self.st, &m)?;
            o.bar_here = bar.contains(&m.id);
            if self.st.cfg.look.hide_capture {
                [o.show, o.input].into_iter().for_each(|h| win::hide_from_capture(h, true));
            }
            self.screens.push(o);
        }
        for s in &self.screens {
            crate::drop::accept(s.input);
        }
        self.st.monitor = self.screens.first().map_or(0, |s| s.m.id);
        self.st.main = self.screens.iter().find(|s| s.m.primary).map_or(self.st.monitor, |s| s.m.id);
        self.place_isles();
        let px = if self.screens.iter().any(|s| s.scale > 1.55) { 96 } else { 64 };
        if crate::icons::SIZE.swap(px, Relaxed) != px {
            self.st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
        }
        self.restyle();
        Ok(())
    }
    /// Which screens have the island on its own, which sides of them touch another screen, and whether the island is
    /// where its setting says.
    fn place_isles(&mut self) {
        let all: Vec<_> = self.screens.iter().map(|s| (s.m.id, s.m.name.as_str(), s.m.primary)).collect();
        let c = &self.st.cfg.island;
        self.st.isle_screens = smooth_core::island::screens(c.screen, &c.chosen, &all);
        let every = util::monitors();
        self.st.neighbours.clear();
        for s in &self.screens {
            let m = &s.m;
            let left = every.iter().any(|o| o.id != m.id && o.x + o.w == m.x && o.y < m.y + m.h && m.y < o.y + o.h);
            let right = every.iter().any(|o| o.id != m.id && o.x == m.x + m.w && o.y < m.y + m.h && m.y < o.y + o.h);
            self.st.neighbours.insert(m.id, (left, right));
        }
        let sh = self.gfx.shared.clone();
        self.st.island_moved = self.screens.iter().find(|s| s.m.id == self.st.main).and_then(|s| crate::layout::isle(&self.st, &sh, s.ctx)).and_then(|p| p.moved);
    }
    /// Screens came, went or changed size.
    fn rebuild(&mut self) {
        // Screens may have come, gone or changed size: the widgets follow, and the screens widget looks again.
        self.st.gadgets.displays.clear();
        self.desk_sync();
        let same = {
            let now = self.monitors();
            now.len() == self.screens.len() && now.iter().zip(&self.screens).all(|(a, b)| *a == b.m)
        };
        if same {
            if self.gfx.recover() {
                self.screens.iter_mut().for_each(|s| s.recover_thumbs());
                self.restyle();
            } else {
                self.screens.iter_mut().for_each(|s| s.check_thumbs());
            }
            self.screens.iter().for_each(|s| s.put_right());
            return;
        }
        self.start_over();
        // The screens may still be waking up.
        self.after(Tick::Display, 2000);
        let _ = self.to.light.send(power::Cmd::Refresh);
        self.live_update();
    }
    pub fn start_over(&mut self) {
        (self.shown, self.hover, self.pointer, self.focus, self.switch_cursor) = (Shown::default(), None, None, None, None);
        self.grab = crate::input::Grab::None;
        self.gfx.recover();
        if self.build().is_ok() {
            if self.failed >= GIVE_BACK {
                self.take_over();
            } else {
                self.reserve();
            }
            self.failed = 0;
        } else {
            self.after(Tick::Display, 2000);
            self.failed += 1;
            if self.failed == GIVE_BACK && !self.run.trial {
                // Nothing to show, so nobody should have to do without the real one.
                keys::stop();
                tray::stop();
                taskbar::give_back(Duration::ZERO);
            }
        }
        self.wallpaper();
        self.look_around();
    }

    /// Hide the taskbar, take the keys: whatever the settings say.
    pub fn take_over(&mut self) {
        let g = &self.st.cfg.general;
        let on = !self.run.trial;
        keys::WIN.store(on && g.win_key, Relaxed);
        keys::ALT_TAB.store(on && g.alt_tab, Relaxed);
        keys::VOLUME.store(on && g.media_keys, Relaxed);
        // The list of Windows does the job when ours has nothing to show.
        let clips = g.clips_key && self.st.cfg.feeds.clipboard;
        keys::CLIPS.store(on && clips, Relaxed);
        // Lock keys are only looked at, so they are told about in a trial too.
        let locks = self.st.cfg.notices.locks;
        keys::LOCKS.store(locks, Relaxed);
        // The keyboard language on the bar looks after the usual shortcuts, also in a trial.
        let language = self.st.cfg.bar.order.contains(&Island::Lang) && !self.st.cfg.bar.minimal && !self.windows_only();
        keys::LANGUAGE.store(language, Relaxed);
        if !self.game && (on && (g.win_key || g.alt_tab || g.media_keys || clips) || locks || language) {
            keys::start(self.link.post(Msg::Key));
        } else {
            keys::stop();
        }
        let replace = g.replace_taskbar;
        self.register_keys();
        if on && replace {
            taskbar::hide();
            self.after(Tick::Cover, 500);
            // Better before there is a tray host of ours in between, but not at any price.
            taskbar::finish(Duration::from_millis(300));
            tray::start(self.link.post(Msg::Tray));
        } else if on {
            tray::stop();
            taskbar::give_back(Duration::ZERO);
            self.st.tray.clear();
        }
        self.reserve();
    }
    /// The bar steps aside when a window reaches it. A trial keeps the Windows taskbar and reserves no space, so
    /// there a bar that should keep its space steps aside instead of covering the bottom of maximised windows.
    pub fn hides_when_covered(&self) -> bool {
        let b = &self.st.cfg.bar;
        // Beside the real taskbar nothing is reserved, so the bar steps aside; a drill measures it where it is.
        b.hide() == Hide::Covered || (self.run.trial && self.run.drill.is_none() && b.hide() == Hide::Never)
    }
    /// Keep maximised windows off the bar, or keep an eye on whether they reach it.
    fn reserve(&mut self) {
        let c = &self.st.cfg;
        // The live wallpaper pauses when a window is maximised, which only the window's own moves tell.
        wins::FOLLOW.store(self.hides_when_covered() || c.bar.solid() || smooth_core::features::effective(c, "wallpaper.video"), Relaxed);
        let on = c.bar.reserve_space && c.bar.hide() == Hide::Never && c.general.replace_taskbar && !self.run.trial;
        for s in &mut self.screens {
            s.reserve(&self.st, on);
        }
        if on {
            self.after(Tick::Strip, 3000);
        }
    }

    /// While the app list is open, ask for every app's icon at once, not row by row as it scrolls into view.
    fn icons_ahead(&mut self) {
        if self.panel() == Some(&What::Start) {
            for a in &self.st.apps {
                let _ = self.st.icon(self.st.icon_key(&a.id));
            }
        }
    }
    pub fn refresh_apps(&mut self) {
        if self.apps_at.is_none_or(|t| t.elapsed().as_secs() > 600) {
            self.apps_at = Some(Instant::now());
            jobs::apps(&self.link);
        }
    }
    /// Look at the apps again in `ms`, and twice more: Windows takes some seconds to put a new shortcut into its own
    /// list, or to drop one, and does not say when it has.
    fn apps_changed(&mut self, ms: u64) {
        self.apps_at = None;
        self.apps_again = vec![10_000, 4000];
        self.later(Tick::Apps, ms);
    }
    fn refresh_search(&mut self) {
        if self.panel() != Some(&What::Start) {
            return;
        }
        let q = self.st.draft(Field::Search).to_string();
        if q.trim().is_empty() {
            return;
        }
        self.st.results = crate::search::refresh(&self.st, &q, &self.st.results);
        self.st.selected = self.st.selected.min(self.st.results.len().saturating_sub(1));
    }

    /// Exchange pins that cannot be started for the apps they stand for.
    fn mend_pins(&mut self) {
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mend = |v: &[String]| smooth_core::tasks::mend(v, &st.shortcuts, &apps);
        let (bar, start) = (st.cfg.bar.pins.as_deref().map(mend), st.cfg.bar.start_pins.as_deref().map(mend));
        st.taskbar_pins = mend(&st.taskbar_pins);
        self.set(|c| (c.bar.pins, c.bar.start_pins) = (bar, start));
    }

    /// Read the list of windows and match them with apps.
    pub fn windows(&mut self) {
        let list = self.lister.list();
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mut owner = HashMap::new();
        for w in &list {
            let own = smooth_core::tasks::own_shortcut(&w.aumid, &st.shortcuts, &apps).map(str::to_string);
            let app = || smooth_core::tasks::match_app(&w.aumid, &w.exe, &apps).map(|i| st.apps[i].id.clone());
            let id = own.or_else(app).unwrap_or_else(|| {
                // A pinned program that is not in the app list goes by its path.
                if !w.exe.is_empty() {
                    w.exe.clone()
                } else {
                    w.aumid.clone()
                }
            });
            owner.insert(w.hwnd, id);
        }
        let pairs: Vec<(isize, String)> = list.iter().map(|w| (w.hwnd, owner[&w.hwnd].clone())).collect();
        let pins = st.pins().to_vec();
        if st.cfg.bar.pins.is_none() && self.pins_were != pins {
            // The taskbar's pins arrive after the first look at the windows, and again with better ids. An arrangement
            // of one's own is in the settings.
            smooth_core::tasks::pins_first(&mut st.order, &pins);
            self.pins_were.clone_from(&pins);
        }
        let tasks = smooth_core::tasks::arrange(&mut st.order, &pins, &pairs, &st.cfg.bar.hidden_apps);
        for id in owner.values() {
            if id.contains(":\\") && !st.apps.iter().any(|a| a.id == *id) && !st.names.contains_key(id) {
                st.names.insert(id.clone(), util::file_stem(id));
                jobs::describe(&self.link, id.clone());
            }
        }
        if tasks != st.tasks || list != st.wins {
            self.dirty |= topic::APPS;
        }
        st.attention.retain(|h| owner.contains_key(h));
        (st.wins, st.owner, st.tasks) = (list, owner, tasks);
        self.activated();
        if let Some(p) = &self.passing {
            if let Some(h) = self.st.wins.iter().find(|w| !w.minimized && !p.known.contains(&w.hwnd)).map(|w| w.hwnd) {
                self.pass_to(h);
            }
        }
    }

    /// Only the Windows taskbar is hidden and none of ours is shown. Needs the island on its own.
    pub fn windows_only(&self) -> bool {
        smooth_core::features::effective(&self.st.cfg, "bar.windows_only")
    }
    /// The bar hides by itself while the island stands upright on a side.
    fn side_hides(&self) -> bool {
        use smooth_core::config::Spot;
        smooth_core::features::effective(&self.st.cfg, "bar.side_hides") && matches!(self.st.cfg.island.position, Spot::SideLeft | Spot::SideRight)
    }
    /// Movements of the bar coming and going, at the speed chosen for it.
    fn bar_motion(&self) -> Motion {
        use smooth_core::config::BarSpeed;
        let mut m = self.motion;
        match self.st.cfg.bar.speed {
            BarSpeed::Normal => {}
            BarSpeed::Slow => m.speed = Speed::Relaxed,
            BarSpeed::Fast => m.speed = Speed::Snappy,
            BarSpeed::Off => m.reduced = true,
        }
        m
    }
    /// Step aside on screens where something covers everything; let go of the keys during games.
    pub fn look_around(&mut self) {
        let front = wins::foreground();
        let mut covered: Vec<isize> = vec![];
        let mut fronts = std::collections::HashMap::new();
        self.reached.clear();
        for s in &self.screens {
            let reaches = |w: &wins::Win| !w.minimized && wins::reaches(w.hwnd, s.m.id, s.area(&self.st));
            let covered_hides = self.hides_when_covered();
            let touch = (covered_hides || self.st.cfg.bar.solid()) && self.st.wins.iter().any(reaches);
            if covered_hides && touch {
                self.reached.push(s.m.id);
            }
            let was = self.touched.get(&s.m.id).map(|t| t.0);
            if was != Some(touch) {
                self.touched.insert(s.m.id, (touch, Instant::now()));
            }
            // What is in front on that screen decides, not only what has the keyboard.
            let top = self.st.wins.iter().find(|w| w.monitor == s.m.id && !w.minimized).map(|w| w.hwnd);
            if self.st.alone() {
                let w = self.st.wins.iter().find(|w| w.monitor == s.m.id && !w.minimized);
                fronts.insert(s.m.id, (w.is_some_and(|w| wins::covers(w.hwnd, s.m.id)), w.map(|w| w.exe.clone()).unwrap_or_default()));
            }
            if [Some(front), top].into_iter().flatten().any(|h| wins::fullscreen(h) == Some(s.m.id)) {
                covered.push(s.m.id);
            }
        }
        if self.cost.is_some() {
            // What else is on this screen has no say in a measurement.
            covered.clear();
        }
        let game = self.st.cfg.games.step_aside && !covered.is_empty() && {
            let exe = self.st.wins.iter().find(|w| w.hwnd == front).map(|w| w.exe.to_lowercase()).unwrap_or_default();
            let known = exe.contains("\\steamapps\\common\\") || self.st.cfg.games.exes.iter().any(|e| exe.ends_with(&e.to_lowercase())) || wins::listed_game(&exe);
            wins::fullscreen(front).is_some() && known || wins::game_running()
        };
        if game != self.game {
            self.game = game;
            if game {
                self.close(false);
                keys::stop();
                self.register_keys();
            } else {
                self.take_over();
            }
            for s in &self.screens {
                s.vanish(game);
            }
            self.dirty |= topic::CLOCK;
        }
        if let Some(m) = self.revealed {
            // Shown by the pointer at the edge; hidden again once the pointer is elsewhere.
            let near = !covered.contains(&m) && self.screens.iter().any(|s| s.m.id == m && self.near(s));
            let busy = self.shown.panel.is_some() || self.shown.menu.is_some() || !matches!(self.grab, crate::input::Grab::None) || self.in_tray_menu();
            if near || busy {
                self.left_bar = None;
                self.after(Tick::Look, 400);
            } else {
                // A pointer that slips off for a moment, on its way to an app, does not lose the bar.
                const LINGER: Duration = Duration::from_millis(900);
                let since = *self.left_bar.get_or_insert_with(Instant::now);
                if since.elapsed() >= LINGER || covered.contains(&m) {
                    (self.revealed, self.left_bar) = (None, None);
                } else {
                    self.after(Tick::Look, (LINGER - since.elapsed()).as_millis() as u64 + 20);
                }
            }
        }
        self.covered = covered;
        self.fronts = fronts;
        self.desk_look();
        if let Some(m) = self.isle_pointed {
            // Called by the pointer; it goes back once the pointer has left it and nothing of it is open.
            let near = self.screens.iter().any(|s| s.m.id == m && self.near_isle(s));
            let busy = self.shown.panel.as_ref().is_some_and(|p| p.monitor == m) || self.shown.menu.is_some();
            if !near && !busy {
                self.isle_pointed = None;
            } else {
                self.after(Tick::Look, 400);
            }
        }
        self.aside();
        self.live_update();
        self.solid_bar();
    }
    /// The bar turns nearly solid where a window touches it, after a short wait so that quick switching
    /// does not flicker, and back when it leaves.
    fn solid_bar(&mut self) {
        let on = self.st.cfg.bar.solid();
        let time = if self.motion.reduced { Duration::ZERO } else { Duration::from_millis(smooth_core::surface::SOLID_FADE_MS) };
        let mut wait: Option<u64> = None;
        let mut done: Option<Instant> = None;
        for s in &mut self.screens {
            let (touch, since) = self.touched.get(&s.m.id).copied().unwrap_or((false, Instant::now()));
            let ms = since.elapsed().as_millis() as u64;
            match smooth_core::surface::solid_bar(on, touch, ms) {
                Some(want) if want != s.solid => done = s.solidify(want, time).or(done),
                Some(_) => {}
                None => wait = Some(wait.unwrap_or(u64::MAX).min(smooth_core::surface::SOLID_WAIT_MS - ms)),
            }
        }
        if let Some(ms) = wait {
            self.after(Tick::Solid, ms.max(1));
        }
        if let Some(t) = done {
            self.after(Tick::SolidDone, t.saturating_duration_since(Instant::now()).as_millis() as u64 + 1);
        }
    }
    /// Show as much of the bar on each screen as is wanted there.
    pub fn aside(&mut self) {
        for n in 0..self.screens.len() {
            let id = self.screens[n].m.id;
            // A drill measures the bar over whatever is open, so for it nothing is full screen.
            let full = self.covered.contains(&id) && self.run.drill.is_none();
            self.screens[n].keep_off(&self.st, full);
            let s = &self.screens[n];
            let away = full || self.st.cfg.bar.hide() == Hide::Always || self.reached.contains(&id) || self.side_hides();
            // It does not leave from under the pointer, except for something that is full screen.
            if away && !full && s.side == Side::Here && self.revealed.is_none() && self.near(s) {
                self.revealed = Some(id);
                self.after(Tick::Look, 400);
            }
            let s = &self.screens[n];
            let panel = self.shown.panel.as_ref().filter(|p| p.monitor == id).map(|p| in_the_middle(&p.what));
            let cargo = self.shown.cargo.as_ref().is_some_and(|c| s.concerns(c)) || self.taking.as_ref().is_some_and(|t| s.touches(t.size, t.at));
            let menu = self.shown.menu.as_ref().is_some_and(|p| p.monitor == id);
            // A screenshot preview can float above the pill while the other islands stay hidden.
            let shot = panel.is_some() && self.panel() == Some(&What::Shot);
            // Nor does the pill, while it is pointed at.
            let pointed = s.side == Side::Pill && matches!(self.hover, Some((w, Slot::Bar(Island::Pill), _)) if w == s.input);
            let alone = self.st.alone();
            // With the island on its own, what grows out of it does not bring the bar.
            let isle_open = alone && self.shown.panel.as_ref().is_some_and(|p| p.monitor == id && crate::overlay::grows_from(&self.st, &p.what) == Some(Island::Pill));
            let side = Side::of(Scene {
                away,
                revealed: self.revealed == Some(id),
                used: panel == Some(false) && !shot && !isle_open || panel.is_none() && menu,
                middle: panel == Some(true) || cargo || self.shown.picker.as_ref().is_some_and(|p| p.monitor == id) || isle_open,
                // The island on its own is not part of the bar: it stays when the bar steps aside, except for
                // something full screen, where only news brings it.
                news: if alone { !full || self.news(full) } else { pointed || shot || self.news(full) },
            });
            if s.side != side {
                let from = self.along(&self.screens[n]);
                let motion = self.bar_motion();
                self.screens[n].step_aside(&self.st, motion, side, from);
                self.dirty |= topic::CLOCK;
            }
            let input = self.screens[n].input;
            if alone {
                let (maximised, exe) = self.fronts.get(&id).cloned().unwrap_or_default();
                let c = &self.st.cfg.island;
                let scene = smooth_core::island::Scene {
                    open: isle_open || shot,
                    pointed: self.isle_pointed == Some(id) || matches!(self.hover, Some((w, Slot::Bar(Island::Pill), _)) if w == input),
                    news: self.news(full),
                    full_screen: full,
                    maximised,
                    rule: smooth_core::island::rule_for(&c.rules, &exe),
                    autohide: c.autohide,
                    playing: c.show_playing && self.st.track.as_ref().is_some_and(|t| t.playing),
                };
                let show = smooth_core::island::show(scene, c.over_max);
                if self.st.isle(id) != show {
                    self.st.isles.insert(id, show);
                    self.screens[n].isle_to(&self.st, self.motion, show);
                    self.dirty |= topic::CLOCK | topic::PILL;
                }
            }
            if pointed {
                self.after(Tick::Look, 400);
            }
        }
    }
    /// Has the pill something to say that is worth coming out for? Over a video only the volume is.
    fn news(&self, full: bool) -> bool {
        let (st, now) = (&self.st, Instant::now());
        let secs = st.note_time();
        // A code is offered for longer than anyone wants the pill in the way.
        let code = st.code.as_ref().is_some_and(|c| c.until > now && (c.copied || c.until - now + secs > st.notice(CODE)));
        let shot = st.shot.is_some_and(|s| s.until > now);
        // Over a video only what answers a key, or cannot wait, comes out.
        let said = st.notices.showing.as_ref().is_some_and(|s| !full || s.kind.priority() >= smooth_core::notices::Priority::Feedback);
        said || !full && (shot || code)
    }
    /// Where the pointer is on the desktop. Automatic checks only pretend to have one.
    pub fn pointer(&self) -> (i32, i32) {
        if self.run.hands_off {
            self.last
        } else {
            util::cursor()
        }
    }
    /// How far the pointer is from the edge the bar is at, if it is on that screen.
    pub fn depth(&self, s: &Overlay) -> Option<i32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then_some(match s.edge(&self.st) {
            Edge::Bottom => s.m.y + s.m.h - y,
            Edge::Top => y - s.m.y,
            Edge::Left => x - s.m.x,
            Edge::Right => s.m.x + s.m.w - x,
        })
    }
    /// Where along the bar the pointer is, if it is on that screen.
    fn along(&self, s: &Overlay) -> Option<f32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then(|| {
            let (x, y) = s.point(x - s.m.x, y - s.m.y);
            smooth_core::taskbar::along(s.edge(&self.st), x, y)
        })
    }
    pub fn at_edge(&self, s: &Overlay) -> bool {
        self.depth(s).is_some_and(|d| (d as f32) <= (12.0 * s.scale).max(8.0))
    }
    fn near(&self, s: &Overlay) -> bool {
        self.depth(s).is_some_and(|d| (d as f32) < 110.0 * s.scale)
    }
    /// The pointer is within reach of the island on its own on this screen.
    pub fn near_isle(&self, s: &Overlay) -> bool {
        let (x, y) = self.pointer();
        let Some((r, _)) = s.own_isle() else { return false };
        let (px, py) = s.point(x - s.m.x, y - s.m.y);
        util::monitor_at(x, y) == s.m.id && r.inset(-60.0, -60.0).contains(px, py.max(r.y))
    }

    /// The charger was plugged in or out, battery saver started, or the PC woke up: Windows may have changed both.
    fn refresh_power(&mut self) {
        // Only where they have been asked for; opening quick settings asks anyway.
        if self.st.mode.is_some() || !self.st.plans.is_empty() {
            jobs::schemes(&self.link, jobs::Scheme::Ask);
        }
        let _ = self.to.light.send(power::Cmd::Refresh);
    }
    fn power(&mut self) {
        let b = power::battery();
        let source = |b: Option<power::Battery>| b.map(|b| (b.plugged, b.saver));
        if source(b) != source(self.st.battery) {
            self.refresh_power();
        }
        if let (Some(now), true) = (b, self.st.cfg.notices.battery) {
            let n = &self.st.cfg.notices;
            let was = self.st.battery.map(|w| (w.percent, w.plugged));
            if let Some(news) = smooth_core::notices::power_news(was, (now.percent, now.plugged), n.low as u8, n.very_low as u8) {
                self.power_notice(news, now);
            }
        }
        if b != self.st.battery {
            let moved = self.st.battery.map(|w| w.plugged) != b.map(|n| n.plugged);
            self.st.battery = b;
            self.dirty |= topic::POWER;
            if moved {
                // Movement may be spared on battery.
                self.look();
            }
        }
        self.lite_on_battery(true);
        self.live_update();
        self.restyle_if_needed();
    }
    /// Files coming into the Downloads folder: their name and size as they grow, then "finished".
    fn downloads(&mut self, v: Vec<smooth_core::notices::Change>) {
        use smooth_core::notices::{downloads_line, Downloaded, Kind, Notice};
        for c in v {
            match self.st.downloads.change(c) {
                Some(Downloaded::Finished(name)) => {
                    // "Coming in" makes way for "finished"; it comes back if others still come in.
                    let r = self.st.rules();
                    self.st.notices.remove(|n| n.kind == Kind::Download && n.key == "live", clock(), &r);
                    let path = os::downloads::folder().map(|d| d.join(&name).to_string_lossy().into_owned()).unwrap_or_default();
                    let text = format!("{} {name}", tr("Downloaded"));
                    self.remember_notice(tr("Downloaded"), &name);
                    crate::uia::announce(self, &text);
                    self.st.tell(Notice::with(Kind::Download, &format!("done/{name}"), &name, None, Said::File(path)));
                }
                Some(Downloaded::Gone) if self.st.downloads.live.is_empty() => {
                    let r = self.st.rules();
                    self.st.notices.remove(|n| n.kind == Kind::Download && n.key == "live", clock(), &r);
                }
                Some(_) | None => {}
            }
        }
        // While some are coming in: one notice for all of them, with the size so far.
        let finishing = self.st.notices.showing.as_ref().is_some_and(|n| n.kind == Kind::Download && n.key != "live");
        if !self.st.downloads.live.is_empty() && !finishing {
            let sizes = self.st.downloads.sizes();
            let got: u64 = sizes.iter().map(|s| s.0).sum();
            let (line, share) = downloads_line(&sizes);
            let what = if sizes.len() == 1 { self.st.downloads.name().unwrap_or_default().to_string() } else { line };
            let text = if got > 0 { format!("{what} · {}", smooth_core::notices::size(got)) } else { what };
            self.st.tell(Notice::with(Kind::Download, "live", &text, share, Said::Plain));
        }
        self.dirty |= topic::PILL;
    }
    /// Say what happened to the battery, with the time left when Windows knows it.
    fn power_notice(&mut self, news: smooth_core::notices::Power, b: power::Battery) {
        use smooth_core::notices::{Kind, Notice, Power as P};
        let left = smooth_core::notices::time_left(b.minutes).filter(|_| self.st.cfg.notices.battery_time && !b.plugged);
        let (kind, key, text) = match news {
            P::Plugged => (Kind::Power, "in", tr("Charging").to_string()),
            P::Unplugged => (Kind::Power, "out", left.map_or(tr("On battery").to_string(), |l| format!("{} · {l} {}", tr("On battery"), tr("left")))),
            P::Low | P::VeryLow => (Kind::BatteryLow, "low", left.map_or(tr("Battery low").to_string(), |l| format!("{} · {l} {}", tr("Battery low"), tr("left")))),
        };
        crate::uia::announce(self, &text);
        if kind == Kind::BatteryLow {
            self.remember_notice(&text, &format!("{}%", b.percent));
        }
        self.st.tell(Notice::with(kind, key, &text, Some(b.percent as f32 / 100.0), Said::Plain));
        self.dirty |= topic::PILL;
    }
    /// Give the time since the last look to the app that was in front, unless nobody was there.
    fn screen_time(&mut self) {
        let now = util::now();
        let secs = now - self.used.1;
        self.used.1 = now;
        if self.visible && (1..=300).contains(&secs) && util::idle_seconds() < 180 && !self.used.0.is_empty() {
            let id = self.used.0.clone();
            self.st.screen.add(self.st.today(), &id, secs);
            self.unsaved.screen = true;
            self.after(Tick::Save, 60_000);
            self.dirty |= topic::SCREEN;
        }
    }

    pub fn panel(&self) -> Option<&What> {
        self.shown.panel.as_ref().map(|p| &p.what)
    }
    /// The screen to open something on when nobody said which.
    pub fn here(&self) -> isize {
        let (x, y) = util::cursor();
        let m = util::monitor_at(x, y);
        if self.screens.iter().any(|s| s.m.id == m) {
            m
        } else {
            self.st.monitor
        }
    }
    pub fn screen(&self, id: isize) -> Option<&Overlay> {
        self.screens.iter().find(|s| s.m.id == id)
    }

    /// Open a panel. `from`: what it belongs to; found out when not given.
    pub fn open(&mut self, what: What, monitor: Option<isize>, from: Option<Rect>) {
        // The settings have a window of their own.
        if let What::Settings(p) = what {
            if self.window.as_ref().is_none_or(|w| w.page != p) {
                self.prepare(&what);
            }
            if self.shown.panel.is_some() {
                self.close(false);
            }
            return self.show_settings(p);
        }
        self.clear_tray_menu();
        self.close_menu();
        self.cancel(Tick::Unhover);
        // A screen that has just lost its bar cannot show anything.
        let monitor = monitor.filter(|m| self.screen(*m).is_some()).unwrap_or_else(|| match &self.shown.panel {
            Some(p) => p.monitor,
            None => self.here(),
        });
        let island = match &what {
            What::Widget(i) => *i,
            What::Weather => Island::Status,
            What::Quick(_) if crate::layout::on_bar(&self.st, Island::Quick) => Island::Quick,
            What::Quick(_) => Island::Status,
            What::Start if self.st.cfg.bar.floating_panels => Island::Apps,
            What::Windows(_) => Island::Apps,
            _ => Island::Pill,
        };
        let from = from.or_else(|| {
            let s = self.screen(monitor)?;
            if !self.st.cfg.bar.floating_panels || crate::overlay::panel_owner(&self.st, &what).is_none() {
                return s.island(island).or_else(|| s.island(Island::Pill));
            }
            // Keyboard shortcuts and deeper Quick settings pages use the same button as a click.
            let target = if matches!(what, What::Quick(_)) { &What::Quick(Quick::Main) } else { &what };
            let bar = s.surface(Slot::Bar(island)).or_else(|| s.surface(Slot::Bar(Island::Pill)))?;
            let button = bar.page.out.spots.iter().find(|b| matches!(&b.act, Act::Toggle(w) if w == target));
            Some(button.map_or(bar.rect, |b| b.r.offset(bar.rect.x, bar.rect.y)))
        });
        let fresh = self.panel() != Some(&what);
        let was = std::mem::take(&mut self.soft);
        self.shown.panel = Some(Panel { what: what.clone(), monitor, from: from.unwrap_or(rect(0.0, 0.0, 0.0, 0.0)) });
        self.passing = None;
        self.shown.tip = None;
        self.st.monitor = monitor;
        self.focus = None;
        self.set_field(None);
        if fresh {
            self.switch_cursor = matches!(what, What::Switcher).then(|| self.pointer());
        }
        if fresh || was {
            self.prepare(&what);
        }
        self.dirty |= topic::VIEW;
        if what != What::Switcher && !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                let front = wins::foreground();
                if front != h {
                    if !self.screens.iter().any(|s| s.input == front) {
                        self.before = front;
                    }
                    win::focus(h);
                }
            }
        }
    }
    /// The pointer rested on the island on its own: open it, as if by pointing, so it leaves with the pointer.
    fn isle_open(&mut self) {
        if !self.st.alone() || self.shown.panel.is_some() || !matches!(self.grab, crate::input::Grab::None) {
            return;
        }
        // A notice that came meanwhile is read, not opened by resting on it.
        if !self.st.cfg.island.open_hover || matches!(self.st.pill(), Pill::Volume | Pill::Toast | Pill::Notice | Pill::Shot | Pill::Code) {
            return;
        }
        let Some((w, Slot::Bar(Island::Pill), _)) = self.hover else { return };
        let Some(s) = self.screens.iter().find(|s| s.input == w) else { return };
        let (id, from) = (s.m.id, s.island(Island::Pill).unwrap_or_default());
        self.open_soft(What::Home, id, from);
    }
    /// How long the pointer must rest on the island before it opens. Over a maximised window the title bar and the
    /// tabs are right there, so it waits longer and never opens on the way past.
    pub fn isle_delay(&self, monitor: isize) -> u64 {
        let base = self.st.cfg.island.open_delay;
        let busy = self.fronts.get(&monitor).is_some_and(|f| f.0);
        (if busy { (base * 2.5).max(450.0) } else { base }) as u64
    }
    /// Open by pointing: no keyboard, and it leaves with the pointer.
    pub fn open_soft(&mut self, what: What, monitor: isize, from: Rect) {
        if what == What::Home {
            self.first_tab();
        }
        self.shown.panel = Some(Panel { what, monitor, from });
        self.shown.tip = None;
        self.soft = true;
        self.dirty |= topic::VIEW;
    }
    /// The open island starts on the tab used last, or on music.
    fn first_tab(&mut self) {
        if !self.st.alone() {
            return;
        }
        let c = &self.st.cfg.island;
        let on = crate::views::home::card_tabs(&self.st);
        let t = smooth_core::island::first_tab(c.first_tab, c.last_tab, &on, self.st.track.is_some());
        if let Some(t) = t.filter(|t| *t != c.last_tab) {
            self.set(|c| c.island.last_tab = t);
        }
        if let Some(l) = t.and_then(crate::views::home::list_of) {
            self.st.tab = l;
        }
    }
    /// Have ready what a panel is going to show.
    fn prepare(&mut self, w: &What) {
        self.st.mixer = false;
        // Another panel takes the place of the code: the port closes as if the panel had been closed.
        if !matches!(w, What::Phone | What::Menu(_) | What::Tip(_)) && self.phone.is_some() {
            self.phone_stop();
        }
        if *w == What::Home {
            self.first_tab();
        }
        let watch = matches!(w, What::Quick(Quick::Sound));
        let _ = self.to.audio.send(audio::Cmd::Watch(watch));
        match w {
            What::Start => {
                self.st.drafts.insert(Field::Search, TextBox::default());
                (self.st.results, self.st.selected) = (vec![], 0);
                self.set_field(Some(Field::Search));
                self.refresh_apps();
                self.icons_ahead();
                if self.st.cfg.search.recent {
                    jobs::recent(&self.link);
                }
            }
            What::Clips => self.open_clips(),
            What::Phone => self.phone_open(),
            What::Home => {
                self.st.day = self.st.today();
                self.st.now = util::local_now();
            }
            What::Quick(q) => {
                if matches!(q, Quick::Main | Quick::Tray) {
                    tray::ask_again();
                }
                jobs::schemes(&self.link, jobs::Scheme::Ask);
                let _ = self.to.light.send(power::Cmd::Refresh);
                match q {
                    Quick::Wifi | Quick::Bluetooth => {
                        self.forget_password();
                        self.after(Tick::Rescan, 0);
                    }
                    Quick::Main => {
                        let _ = self.to.net.send(net::Cmd::Refresh);
                    }
                    _ => {}
                }
            }
            What::Update if self.st.update.release.is_none() => self.look_for_update(),
            What::Widget(Island::Wallpaper) => jobs::wallpapers(&self.link),
            What::Widget(Island::Ai) => self.after(Tick::Limits, 0),
            What::Widget(Island::ScreenTime) => {
                self.st.screen_day = 0;
                self.screen_time();
            }
            What::Widget(Island::Memory | Island::Cpu | Island::Disk | Island::Network) => {
                self.st.top.clear();
                self.later(Tick::Stats, 0);
            }
            What::Settings(p) => {
                let key = p.key().to_string();
                if self.st.cfg.general.last_page != key {
                    if let Some(own) = &mut self.st.own_cfg {
                        own.general.last_page = key.clone();
                    }
                    self.st.cfg.general.last_page = key;
                    self.unsaved.config = true;
                    self.after(Tick::Save, 2000);
                }
                (self.st.recording, self.st.restoring, self.st.level) = (None, None, None);
                let c = self.st.mine();
                for (f, t) in [(Field::Name, c.general.name.clone()), (Field::Font, c.look.font.clone()), (Field::Github, c.feeds.github.clone())] {
                    self.st.drafts.insert(f, TextBox::new(&t));
                }
                self.st.autostart = crate::install::autostart();
                self.st.claude_ready = crate::install::claude_ready();
            }
            _ => {}
        }
    }
    /// Close what is open. `back`: return the keyboard to whoever had it.
    pub fn close(&mut self, back: bool) {
        self.clear_tray_menu();
        self.close_menu();
        self.shown.tip = None;
        let Some(p) = self.shown.panel.take() else { return };
        // Closing the panel closes the port.
        if p.what == What::Phone {
            self.phone_stop();
        }
        self.commit_field();
        self.set_field(None);
        self.forget_password();
        if matches!(p.what, What::Welcome(_)) && !self.st.cfg.general.welcomed {
            self.set(|c| c.general.welcomed = true);
        }
        let _ = self.to.audio.send(audio::Cmd::Watch(false));
        self.focus = None;
        self.soft = false;
        self.switch_cursor = None;
        self.dirty |= topic::VIEW;
        self.later(Tick::Trim, 5000);
        if back {
            self.hand_back();
        }
        self.before = 0;
    }
    /// Return the keyboard to whoever had it, if it is still with us.
    fn hand_back(&mut self) {
        let mine = wins::foreground();
        if self.before != 0 && self.screens.iter().any(|s| s.input == mine) {
            // The window that was in front may be the one that was just closed.
            let next = Some(self.before).filter(|w| wins::exists(*w)).or_else(|| self.st.wins.iter().find(|w| !w.minimized && wins::exists(w.hwnd)).map(|w| w.hwnd));
            if let Some(w) = next {
                wins::activate(w);
            }
        }
        self.before = 0;
    }
    pub fn forget_password(&mut self) {
        self.st.wifi_ask = None;
        self.st.drafts.remove(&Field::WifiPassword);
    }
    pub fn close_menu(&mut self) {
        if self.shown.menu.take().is_some() {
            self.focus = None;
            self.dirty |= topic::VIEW;
        }
    }
    /// Close the menu when nothing comes after it that would have the keyboard.
    pub fn leave_menu(&mut self) {
        self.close_menu();
        // An open panel goes on using it. One that opened by itself never had it.
        if self.shown.panel.is_none() || self.soft {
            self.hand_back();
        }
    }
    pub fn open_menu(&mut self, what: What, monitor: isize, x: f32, y: f32) {
        self.clear_tray_menu();
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        self.focus = None;
        self.shown.menu = Some(Panel { what, monitor, from: rect(x, y, 0.0, 0.0) });
        self.dirty |= topic::VIEW;
        if !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                let front = wins::foreground();
                if front != h {
                    if !self.screens.iter().any(|s| s.input == front) {
                        self.before = front;
                    }
                    win::focus(h);
                }
            }
        }
    }
    /// Whether this is already open, in any of its variants.
    pub fn is_open(&self, w: &What, monitor: isize) -> bool {
        self.shown.panel.as_ref().is_some_and(|p| p.monitor == monitor && (p.what == *w || matches!((&p.what, w), (What::Quick(_), What::Quick(_)))))
    }

    // Things that happen to the user.

    fn notes(&mut self, e: notify::Event) {
        match e {
            notify::Event::Denied => self.st.notes_denied = true,
            notify::Event::All(v, new) => {
                self.st.notes_denied = false;
                self.st.notes = v;
                // Pictures of people go when their messages do.
                let notes = &self.st.notes;
                self.st.icons.borrow_mut().retain(|k, _| k.strip_prefix(FACE).is_none_or(|p| notes.iter().any(|n| n.face.as_ref().is_some_and(|f| f.path == p))));
                let mut fresh: Vec<_> = self.st.notes.iter().filter(|n| new.contains(&n.id) && !self.st.cfg.alerts.muted.contains(&n.aumid)).cloned().collect();
                // Oldest first, so that of joined messages the newest is the one shown.
                fresh.sort_by_key(|n| (n.at, n.id));
                for n in fresh {
                    self.toast(n);
                }
            }
        }
        self.dirty |= topic::NOTES;
    }
    pub fn quiet(&self) -> bool {
        self.st.rules().quiet
    }
    /// Let the pill say something.
    pub fn toast(&mut self, n: notify::Note) {
        // The same thing said twice: by a program and by the phone, or as a balloon that Windows
        // turns into a notification.
        let text = format!("{}\n{}", n.title, n.body);
        let again = self.said.0 == text && self.said.1.elapsed() < Duration::from_secs(4);
        self.said = (text, Instant::now());
        if again || self.told_by_shot(&n.aumid) {
            return;
        }
        // The agents of T3 Code are told about by `agents`, which knows the thread.
        if self.st.cfg.alerts.agents != Agents::Off && self.st.t3().is_some_and(|a| a.id == self.st.sender(&n)) {
            return;
        }
        self.remember(&n);
        if self.st.cfg.alerts.codes {
            if let Some(d) = smooth_core::codes::find(&format!("{}\n{}", n.title, n.body)) {
                let from = if n.title.is_empty() { n.app.clone() } else { n.title.clone() };
                self.keep(StashKind::Code { code: d.clone(), from: from.clone() });
                self.st.code = Some(Code { digits: d, from, copied: false, until: Instant::now() + self.st.notice(CODE) });
                self.dirty |= topic::PILL;
                return;
            }
        }
        if self.st.cfg.alerts.in_pill {
            self.tell_note(n, To::Sender);
        }
    }
    /// Put a message on the list of what the island said, also when it came in quietly.
    fn remember(&mut self, n: &notify::Note) {
        let h = smooth_core::notices::Heard { app: n.aumid.clone(), name: n.app.clone(), title: n.title.clone(), text: n.body.clone(), at: n.at, count: 1, id: n.id, link: n.link.clone() };
        self.st.history.add(h, 30);
        self.history_changed();
    }
    /// A notice worth finding later, such as a low battery or a finished download.
    pub fn remember_notice(&mut self, title: &str, text: &str) {
        let h = smooth_core::notices::Heard { name: smooth_core::APP.into(), title: title.into(), text: text.into(), at: util::now(), ..Default::default() };
        self.st.history.add(h, 0);
        self.history_changed();
    }
    pub fn history_changed(&mut self) {
        self.unsaved.history = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::NOTES;
    }
    /// A message in the island. Messages of one chat close together are one notice with a count.
    fn tell_note(&mut self, mut n: notify::Note, to: To) {
        let key = format!("{}/{}", if n.aumid.is_empty() { &n.app } else { &n.aumid }, n.title);
        // How much this app's messages may show in the island; the list in the open island keeps them whole.
        match self.st.cfg.notices.reveal_for(&n.aumid) {
            smooth_core::config::Reveal::All => {}
            smooth_core::config::Reveal::Sender => n.body = tr("New message").into(),
            smooth_core::config::Reveal::Nothing => {
                (n.title, n.body, n.face) = (tr("New message").into(), n.app.clone(), None);
            }
        }
        let body = n.body.clone();
        self.st.tell(smooth_core::notices::Notice::with(smooth_core::notices::Kind::Message, &key, &body, None, Said::Toast(Toast { note: n, to })));
        self.dirty |= topic::NOTES | topic::PILL;
    }
    /// A message of our own.
    pub fn say(&mut self, title: &str, body: &str) {
        self.say_to(title, body, String::new(), To::Sender);
    }
    /// What a live tile or an agent wants said; a click leads to it.
    pub fn say_tile(&mut self, title: &str, body: &str, id: String) {
        let from = if id.starts_with("t3:") { self.st.t3().map_or(String::new(), |a| a.id.clone()) } else { String::new() };
        self.say_to(title, body, from, To::Tile(id));
    }
    fn say_to(&mut self, title: &str, body: &str, from: String, to: To) {
        let app = if from.is_empty() { smooth_core::APP.to_string() } else { "T3 Code".into() };
        let n = notify::Note { id: 0, app, aumid: from, title: title.into(), body: body.into(), at: util::now(), face: None, link: None };
        self.tell_note(n, to);
        crate::uia::announce(self, &format!("{title} {body}"));
    }
    /// Whether the tray icons are shown in a panel, which has the keyboard. On the bar they leave it where it is.
    fn tray_in_panel(&self) -> bool {
        self.panel() == Some(&What::Quick(Quick::Main))
    }
    /// A tray app can only take focus for its menu if the foreground app grants it. Until the menu is gone the bar stays
    /// below it.
    pub fn begin_tray_menu(&mut self, input: isize, window: isize, pid: u32) {
        if pid == 0 || self.run.hands_off {
            return;
        }
        let panel = self.tray_in_panel();
        if panel && wins::foreground() != input {
            win::focus(input);
        }
        self.tray_menu = Some(TrayMenu { window, pid, input, focus: MenuFocus::Waiting });
        // On the bar nothing waits to be closed, so a slow program may take its time.
        self.later(Tick::TrayMenu, if panel { 500 } else { 3000 });
    }

    pub fn resume_tray_input(&mut self, input: isize) {
        if !self.run.hands_off && self.tray_in_panel() && self.tray_menu.as_ref().is_some_and(|menu| menu.input == input) && wins::foreground() != input {
            win::focus(input);
        }
    }

    /// Is the menu of a tray icon open, or about to be? The bar does not leave from under it.
    fn in_tray_menu(&self) -> bool {
        self.tray_menu.as_ref().is_some_and(|m| matches!(m.focus, MenuFocus::Waiting) || wins::menu_of(m.pid, |h| self.st.wins.iter().any(|w| w.hwnd == h)))
    }
    fn clear_tray_menu(&mut self) {
        self.tray_menu = None;
        self.cancel(Tick::TrayMenu);
    }

    fn tray_foreground(&mut self, settled: bool) {
        let Some(menu) = &mut self.tray_menu else { return };
        let front = wins::foreground();
        let foreground = if front == menu.input {
            Foreground::Panel
        } else if wins::pid(util::hwnd(front)) == menu.pid {
            Foreground::Owner
        } else {
            Foreground::Elsewhere
        };
        match menu.focus.change(foreground, settled, wins::exists(menu.window)) {
            tray_menu::Action::KeepWaiting => {}
            tray_menu::Action::TrackOwner => {
                menu.focus = MenuFocus::App;
                self.cancel(Tick::TrayMenu);
            }
            tray_menu::Action::WaitForExit => self.later(Tick::TrayMenu, 120),
            tray_menu::Action::Clear => self.clear_tray_menu(),
            tray_menu::Action::Close => self.close(false),
            tray_menu::Action::Restore => {
                let input = menu.input;
                self.clear_tray_menu();
                if self.tray_in_panel() {
                    win::focus(input);
                }
            }
        }
    }

    fn tray(&mut self, e: tray::Event) {
        match e {
            tray::Event::Icons(v) => {
                // A picture that changes again and again is blinking for attention.
                let now = util::now_ms() as u64;
                for t in &v {
                    let was = self.st.tray.iter().find(|o| o.pin_key == t.pin_key);
                    if was.is_some_and(|o| o.image != t.image) {
                        self.st.calls.flipped(&t.pin_key, now);
                    }
                }
                let keys: Vec<&str> = v.iter().map(|t| t.pin_key.as_str()).collect();
                self.st.calls.tidy(&keys, now);
                if self.st.cfg.bar.tray == smooth_core::config::TrayShows::Windows {
                    self.st.promoted = tray::promoted();
                }
                self.calls_due(now);
                let mut icons = self.st.icons.borrow_mut();
                icons.retain(|k, _| !k.starts_with("tray:"));
                for (i, t) in v.iter().enumerate() {
                    let b = t.image.as_ref().map(|p| Bitmap::new(p.w, p.h, p.bgra.clone()));
                    icons.insert(format!("tray:{i}"), b);
                }
                drop(icons);
                self.st.tray = v;
                self.dirty |= topic::TRAY;
            }
            tray::Event::Balloon { hwnd, title, body } => {
                let now = util::now_ms() as u64;
                if let Some(k) = self.st.tray.iter().find(|i| i.hwnd == hwnd).map(|i| i.pin_key.clone()) {
                    self.st.calls.called(&k, now);
                    self.calls_due(now);
                    self.dirty |= topic::TRAY;
                }
                let exe = self.st.tray.iter().find(|i| i.hwnd == hwnd).and_then(|i| util::process_path(tray::owner_pid(i))).unwrap_or_default();
                let id = self.st.apps.iter().find(|a| a.target.eq_ignore_ascii_case(&exe)).map_or(exe, |a| a.id.clone());
                if !self.st.cfg.alerts.muted.contains(&id) {
                    let app = self.st.app_name(&id);
                    self.toast(notify::Note { id: 0, app, aumid: id, title, body, at: util::now(), face: None, link: None });
                }
            }
        }
    }
    /// The widgets the bar shows now on some screen. None while the bar is away, minimal, or without them.
    pub fn bar_widgets(&self) -> Vec<smooth_core::config::BarWidget> {
        let bar = self.visible && !self.game && self.screens.iter().any(|s| s.bar_here && s.side == Side::Here);
        if bar && crate::layout::on_bar(&self.st, Island::Widgets) {
            self.st.cfg.bar.widgets.clone()
        } else {
            vec![]
        }
    }
    /// Start what the widgets on the bar need while they are seen, and end it when they are not.
    fn bar_sources(&mut self) {
        use smooth_core::config::BarWidget as W;
        let seen = self.bar_widgets();
        let bin = seen.contains(&W::Bin);
        if bin != self.to.bin.is_some() {
            self.to.bin = if bin { os::bin::watch(self.host, win::BIN) } else { None };
            if bin {
                self.bin_looked = Some(Instant::now());
                self.st.barw.bin = os::bin::size();
            }
        }
        let gif = &self.st.cfg.bar.gif;
        if seen.contains(&W::Gif) && !gif.is_empty() && self.st.barw.gif.as_ref().is_none_or(|g| g.path != *gif) && self.gif_asked.as_deref() != Some(gif.as_str()) {
            self.gif_asked = Some(gif.clone());
            let k = self.screens.iter().map(|s| s.scale).fold(1.0f32, f32::max);
            jobs::gif(&self.link, gif.clone(), (crate::views::bar::GIF_H * k).round() as u32);
        }
        if !seen.contains(&W::Gif) && self.st.barw.gif.is_some() {
            // Its frames go with it.
            (self.st.barw.gif, self.gif_asked) = (None, None);
        }
        if seen.iter().any(|w| matches!(w, W::Batteries | W::Followers | W::Views)) && !self.waiting(Tick::BarData) {
            self.after(Tick::BarData, 0);
        }
    }
    /// Device batteries every ten minutes, followers and views once an hour, only while their widgets are seen.
    fn bar_data(&mut self) {
        use smooth_core::config::BarWidget as W;
        let seen = self.bar_widgets();
        if seen.contains(&W::Batteries) {
            let _ = self.to.net.send(net::Cmd::Scan);
        }
        let online = seen.iter().any(|w| matches!(w, W::Followers | W::Views));
        if online && self.st.barw.asked.is_none_or(|t| t.elapsed() >= Duration::from_secs(55 * 60)) {
            self.st.barw.asked = Some(Instant::now());
            let b = &self.st.cfg.bar;
            if seen.contains(&W::Followers) {
                jobs::followers(&self.link, &self.st.cfg.feeds.github);
            }
            if let Some(key) = os::secret::open(&b.youtube_key).filter(|_| !b.youtube.is_empty()) {
                jobs::youtube(&self.link, &b.youtube, key);
            }
        }
        if seen.iter().any(|w| matches!(w, W::Batteries | W::Followers | W::Views)) {
            self.after(Tick::BarData, 10 * 60_000);
        }
    }
    /// Look again when the next calling tray icon goes back behind the arrow, and not before.
    fn calls_due(&mut self, now: u64) {
        if let Some(ms) = self.st.calls.next(now) {
            self.after(Tick::TrayCall, ms + 20);
        }
    }
    /// Say when a limit is nearly used up, and when it is back.
    fn limits(&mut self) {
        let now = util::now();
        let seats = usage::seats(&self.st.cfg.ai, &self.st.accounts);
        let mut news = vec![];
        for (p, seat) in self.st.accounts.iter().zip(seats) {
            for w in &p.windows {
                let is = w.current(now);
                let was = self.used_up.insert((p.id.clone(), w.label.clone(), w.length), is.used);
                if let Some(t) = was.and_then(|was| usage::turn(was, is.used)).filter(|_| seat != Seat::Hidden) {
                    news.push((p.name.clone(), t, is));
                }
            }
        }
        if self.st.cfg.ai.warn && !self.quiet() {
            for (name, t, w) in news {
                let what = crate::views::widgets::window_name(&w);
                let limit = |used| crate::views::bar::limit(&self.st.cfg.ai, used);
                match t {
                    Turn::NearlyOut if w.resets_at > now => {
                        self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}, {} {}", limit(w.used), tr("resets in"), smooth_core::date::span(w.resets_at - now)))
                    }
                    Turn::NearlyOut => self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}", limit(w.used))),
                    Turn::Fresh => self.say(&format!("{name}: {}", tr("limit is back")), &what),
                }
            }
        }
    }
    /// T3 Code's threads were read again: they go through the board like every agent.
    fn agents(&mut self, now: Option<Vec<Agent>>) {
        self.st.agents = now;
        self.dirty |= topic::APPS | topic::PILL;
        self.t3_threads();
    }
    // New versions.

    /// The first moments of this copy. If it is an update, or one that had to be taken back, that is worth a word.
    fn arrived(&mut self) {
        let kept = file("timer.json");
        if kept.exists() {
            let t: KeptTimer = store::load(&kept);
            let _ = std::fs::remove_file(kept);
            if let Some(ms) = t.now(util::now()) {
                let left = Duration::from_millis(ms as u64);
                self.st.timer = Some(Timer { total: t.total, ends: Instant::now() + left, paused: t.paused.then_some(left), focus: t.focus });
            }
        }
        let was = self.memory.clone();
        let own = Version::own();
        let news = self.memory.begin(own);
        if self.memory != was {
            crate::install::refresh();
            let _ = store::save(&crate::update::memory_file(), &self.memory);
        }
        // Whoever has just updated may ask at once what is new. Otherwise there is no hurry, and maybe no network yet.
        if UPDATES {
            self.after(Tick::Update, if news == Some(News::Updated) || crate::update::TEST { 1000 } else { 40_000 });
        }
        // By then the old copy has seen that this one is well. Only if an update left something behind.
        if crate::update::leftovers() {
            self.after(Tick::Clean, 40_000);
        }
        let own = own.to_string();
        match news {
            Some(News::Updated) => self.say_update(&tr("Hyalo is now {}").replace("{}", &own), tr("Click to see what is new")),
            Some(News::Failed(v)) => self.say_update(&tr("Hyalo {} did not start").replace("{}", &v), &tr("So this is {} again").replace("{}", &own)),
            None => {}
        }
    }
    /// A word about a version; a click on it shows more.
    fn say_update(&mut self, title: &str, body: &str) {
        self.say_to(title, body, String::new(), To::Update);
        // There is more to it than to most messages.
        if let Some(s) = self.st.notices.showing.as_mut().filter(|s| matches!(&s.data, Said::Toast(t) if t.to == To::Update)) {
            s.until += 6000;
        }
    }
    /// Look up where this PC is; the answer sets the town while the town follows the PC.
    pub fn locate(&mut self) {
        if self.st.locating {
            return;
        }
        self.st.locating = true;
        self.dirty |= topic::VIEW;
        jobs::locate(&self.link);
    }
    pub fn look_for_update(&mut self) {
        if UPDATES && !self.st.update.busy() {
            self.st.update.stage = Stage::Looking;
            self.dirty |= topic::UPDATE;
            crate::update::look(&self.link);
        }
    }
    fn newest(&mut self, a: Answer) {
        let u = &mut self.st.update;
        if u.busy() {
            return;
        }
        let asked = u.stage == Stage::Looking;
        u.stage = Stage::Rest;
        match a {
            Answer::Newest(r) => (u.release, u.looked) = (Some(r), Some(util::local_now())),
            Answer::Nothing => u.looked = Some(util::local_now()),
            Answer::Silence => {
                if asked {
                    u.stage = Stage::Failed(tr("GitHub does not answer").into());
                }
                self.later(Tick::Update, 30 * 60_000);
            }
        }
        self.dirty |= topic::UPDATE;
        // Told once for each version, and not while somebody wants quiet. A later look tells it then.
        let Some(v) = self.st.update.newer().map(|r| r.version) else { return };
        if crate::update::TEST && self.memory.tell(v) {
            let _ = store::save(&crate::update::memory_file(), &self.memory);
            let at = self.keyboard();
            return self.act(Act::Update, at);
        }
        let looking = asked || matches!(self.panel(), Some(What::Update));
        if (looking || !self.quiet() && !self.game) && self.memory.tell(v) {
            let _ = store::save(&crate::update::memory_file(), &self.memory);
            if looking {
                return;
            }
            self.say_update(&tr("Hyalo {} is here").replace("{}", &v.to_string()), tr("Click to see what is new"));
        }
    }
    /// A timer goes on in the next copy.
    fn keep_timer(&self) {
        if let Some(t) = &self.st.timer {
            let t = KeptTimer { total: t.total, left: t.left().as_millis() as i64, at: util::now(), paused: t.paused.is_some(), focus: t.focus };
            let _ = store::save(&file("timer.json"), &t);
        }
    }

    fn timer_done(&mut self) {
        let Some(t) = self.st.timer.take() else { return };
        unsafe {
            let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
        }
        let len = smooth_core::date::exact(t.total);
        self.say(if t.focus { tr("Focus is over") } else { tr("Time is up") }, &len);
        self.dirty |= topic::TIMER;
    }

    // Settings and files.

    /// Change the settings and do whatever follows from the change.
    pub fn set(&mut self, f: impl FnOnce(&mut Config)) {
        let mut own = self.st.mine().clone();
        f(&mut own);
        own.repair();
        // A YouTube key typed in is kept only encrypted.
        if !own.bar.youtube_key_new.is_empty() {
            own.bar.youtube_key = os::secret::seal(&std::mem::take(&mut own.bar.youtube_key_new));
        }
        self.adopt(own);
    }
    /// Lite takes over on battery and gives back with the charger (`modes::Saving`).
    pub fn lite_on_battery(&mut self, tell: bool) {
        let s = self.st.saving.step(self.st.mine().general.lite_battery && self.cost.is_none(), self.st.battery.map(|b| b.plugged));
        let was = std::mem::replace(&mut self.st.saving, s);
        if was != s {
            self.dirty |= topic::VIEW;
        }
        if was.active != s.active {
            let own = self.st.mine().clone();
            // Nothing to lower, nothing to say.
            let lowers = smooth_core::modes::on_battery(&own) != own;
            self.adopt(own);
            if tell && s.active && lowers {
                self.say(tr("Lite on battery"), tr("Hyalo saves power until the charger is back. Settings › Performance can switch it off."));
            }
        }
    }
    /// Take these as the user's settings, lowered while the battery asks for it, and do what the change asks for.
    fn adopt(&mut self, own: Config) {
        if own != *self.st.mine() {
            self.unsaved.config = true;
            self.after(Tick::Save, 400);
            self.dirty |= topic::VIEW;
        }
        let was = self.st.cfg.clone();
        if self.st.saving.active {
            self.st.cfg = smooth_core::modes::on_battery(&own);
            self.st.own_cfg = Some(Box::new(own));
        } else {
            (self.st.cfg, self.st.own_cfg) = (own, None);
        }
        let now = self.st.cfg.clone();
        if was == now {
            return;
        }
        // What was switched off leaves memory behind that nobody needs.
        self.later(Tick::Trim, 5000);
        self.unsaved.history |= was.notices.keep_history != now.notices.keep_history;
        if was.look.hide_capture != now.look.hide_capture {
            self.screens.iter().flat_map(|s| [s.show, s.input]).for_each(|h| win::hide_from_capture(h, now.look.hide_capture));
        }
        if was.look != now.look || was.access != now.access {
            if was.look.font != now.look.font {
                self.gfx.shared.set_family(&now.look.font);
            }
            self.look();
            if was.look.surface != now.look.surface
                || was.look.surface_bar != now.look.surface_bar
                || was.look.surface_panels != now.look.surface_panels
                || was.look.video_still != now.look.video_still
            {
                self.wallpaper();
            }
            self.after(Tick::Restyle, 25);
        }
        if (&was.bar.youtube, &was.bar.youtube_key, &was.feeds.github) != (&now.bar.youtube, &now.bar.youtube_key, &now.feeds.github) {
            self.st.barw.asked = None;
        }
        let only = |c: &Config| smooth_core::features::effective(c, "bar.windows_only");
        let grown = self.screens.iter().any(|s| s.scale != s.m.scale * crate::overlay::growth(&self.st, &s.m));
        if grown || was.bar.edge != now.bar.edge || was.bar.all_screens != now.bar.all_screens || only(&was) != only(&now) {
            let open = self.shown.panel.clone();
            self.start_over();
            // Stay in the settings while trying things out.
            if let Some(p) = open {
                self.open(p.what, Some(p.monitor), None);
            }
        }
        let g = |c: &Config| {
            let g = &c.general;
            (g.replace_taskbar, g.win_key, g.alt_tab, g.media_keys, g.clips_key && c.feeds.clipboard, c.bar.reserve_space, c.bar.hide())
        };
        let placing = |c: &Config| {
            let i = &c.island;
            (i.alone, i.position, i.shape, i.gap.to_bits(), i.corner_gap.to_bits(), i.side_height.to_bits(), i.screen, i.chosen.clone(), i.autohide, i.over_max, i.rules.clone())
        };
        if placing(&was) != placing(&now) {
            self.st.isles.clear();
            for s in &mut self.screens {
                s.isle_to(&self.st, self.motion, smooth_core::island::Show::Full);
            }
            self.place_isles();
            // Another choice of screens may need overlays on other screens, or fewer.
            self.rebuild();
            self.dirty = topic::ALL;
            self.after(Tick::Look, 0);
        }
        if was.bar.hide() != now.bar.hide() || was.bar.solid() != now.bar.solid() || was.bar.side_hides != now.bar.side_hides || was.games.step_aside != now.games.step_aside {
            self.after(Tick::Look, 0);
        }
        if g(&was) != g(&now) {
            self.take_over();
            self.look_around();
        }
        self.services();
        self.register_keys();
        if !now.alerts.shots || !now.feeds.clipboard {
            self.drop_shot();
        }
        if was.weather.town != now.weather.town {
            self.st.weather = None;
            self.st.towns.clear();
            // What is still on its way is about the town before.
            jobs::WEATHER.next();
            jobs::TOWNS.next();
            self.later(Tick::Weather, 0);
        }
        if was.feeds.calendars != now.feeds.calendars {
            self.st.events.clear();
            jobs::CALENDARS.next();
            self.later(Tick::Calendars, 0);
        }
        if was.live != now.live {
            if was.live.on != now.live.on {
                self.reserve();
            }
            self.live_update();
        }
        if was.alerts.agents != now.alerts.agents {
            self.after(Tick::Agents, 0);
        }
        if was.ai != now.ai || was.bar.order.contains(&Island::Ai) != now.bar.order.contains(&Island::Ai) {
            self.after(Tick::Limits, 0);
        }
        if now.general.updates && !was.general.updates {
            self.look_for_update();
        }
        if was.widgets != now.widgets {
            self.desk_sync();
            self.widgets_tidy();
        }
        if was.feeds.github != now.feeds.github {
            self.st.github.clear();
            jobs::GITHUB.next();
            self.later(Tick::Github, 0);
        }
        if was.bar.pins != now.bar.pins || was.bar.hidden_apps != now.bar.hidden_apps {
            self.windows();
        }
        if was.bar.pins != now.bar.pins || was.bar.start_pins != now.bar.start_pins {
            crate::search::pins_changed(&mut self.st);
        }
        if was.bar.icons != now.bar.icons || was.bar.magnify != now.bar.magnify || was.bar.icon_size != now.bar.icon_size || was.bar.grow != now.bar.grow {
            self.after(Tick::Restyle, 0);
        }
        self.dirty = topic::ALL;
    }

    /// Start the threads that switched-on features need, and end those of features that are off.
    /// Hand the hook the shortcuts it should leave alone, and register the rest with Windows. Nothing is
    /// registered while no shortcut needs it, or while a game has the keyboard.
    pub fn register_keys(&mut self) {
        use smooth_core::shortcuts;
        keys::OFF.store(shortcuts::hook_off(&self.st.cfg), Relaxed);
        let want = if self.game { vec![] } else { shortcuts::hotkeys(&self.st.cfg) };
        if self.hot_for.as_ref() == Some(&want) {
            return;
        }
        for id in self.hot.drain(..) {
            win::unhotkey(self.host, id);
        }
        self.st.taken.clear();
        for (i, combo) in &want {
            let Some((mods, vk)) = shortcuts::hotkey(combo) else { continue };
            let id = *i as i32 + 1;
            if win::hotkey(self.host, id, mods, vk) {
                self.hot.push(id);
            } else {
                self.st.taken.push(shortcuts::ALL[*i].id);
            }
        }
        self.hot_for = Some(want);
        self.dirty |= topic::VIEW;
    }
    /// Keys registered for a shortcut were pressed.
    fn hotkey(&mut self, id: i32) {
        let Some(s) = (id as usize).checked_sub(1).and_then(|i| smooth_core::shortcuts::ALL.get(i)) else { return };
        let toggle = |a: &mut App, w: What| {
            if a.panel() == Some(&w) && !a.soft {
                a.close(true)
            } else {
                a.open(w, Some(a.here()), None)
            }
        };
        let at = self.keyboard();
        match s.id {
            "quick" => self.key(keys::Key::Quick),
            "background" => self.key(keys::Key::Tray),
            "search" => self.key(keys::Key::Search),
            "clips" => self.key(keys::Key::Clips),
            "island.open" | "island.calendar" | "island.notifications" => toggle(self, What::Home),
            "island.todo" => {
                self.open(What::Home, Some(self.here()), None);
                self.act(Act::Tab(Tab::Todo), at);
            }
            "island.play" => self.act(Act::Media(media::Cmd::Toggle), at),
            "island.next" => self.act(Act::Media(media::Cmd::Next), at),
            "island.previous" => self.act(Act::Media(media::Cmd::Prev), at),
            "island.timer" => {
                let s = self.st.cfg.home.focus_minutes * 60;
                self.act(Act::Timer(s), at);
            }
            "island.focus" => self.act(Act::Focus, at),
            "island.dnd" => self.set(|c| c.alerts.do_not_disturb ^= true),
            "settings.open" => self.open(What::Settings(self.st.last_page()), None, None),
            "mic.mute" => self.act(Act::MicToggle, at),
            "lyrics.open" => self.toggle_lyrics(),
            _ => {}
        }
    }

    /// The soft picture behind the music card, once per song and theme.
    pub fn soften(&mut self) {
        let st = &mut self.st;
        let want = st.cover.as_ref().filter(|_| st.cfg.music.back == smooth_core::config::MusicBack::Cover || st.cfg.music.lyrics_back == smooth_core::config::MusicBack::Cover);
        let dark = st.pals[2].dark;
        st.soft = match want {
            Some(c) if st.soft.as_ref().is_some_and(|s| s.0 == std::sync::Arc::as_ptr(&c.0) as usize && s.1 == dark) => st.soft.take(),
            Some(c) => Some((std::sync::Arc::as_ptr(&c.0) as usize, dark, Rc::new(smooth_core::music::soft_backdrop(&c.0.rgba(), c.0.w, c.0.h, dark)))),
            None => None,
        };
    }
    /// Tell the lyrics job which song plays, once per song.
    pub fn tell_lyrics(&mut self) {
        let Some(job) = &self.lyrics_job else { return };
        let song = self.st.song();
        let key = song.as_ref().map(|s| s.0.clone());
        if key != self.lyrics_told {
            self.lyrics_told = key;
            let _ = job.send(crate::lyrics::Ask::Song(song));
        }
    }
    pub fn services(&mut self) {
        use smooth_core::features::effective;
        // Lyrics are asked for only while allowed: switched on and agreed to. Off, the thread is gone.
        let lyrics = smooth_core::lyrics::allowed(&self.st.cfg);
        if lyrics != self.lyrics_job.is_some() {
            self.lyrics_job = lyrics.then(|| crate::lyrics::start(&self.link));
            self.lyrics_told = None;
            if !lyrics {
                (self.st.sung, self.st.unsung) = (None, None);
                self.dirty |= topic::MEDIA;
            }
            self.tell_lyrics();
        }
        // The microphone is watched while its key or the call timer is on.
        let mic = self.st.cfg.mic.key || self.st.cfg.mic.call_timer;
        if mic != self.mic.is_some() {
            if let Some(m) = self.mic.take() {
                let _ = m.send(smooth_platform::mic::Cmd::Stop);
                self.st.mic = Default::default();
            } else {
                self.mic = Some(smooth_platform::mic::start(self.link.post(Msg::Mic)));
            }
            self.dirty |= topic::PRIVACY | topic::PILL;
        }
        self.soften();
        let c = &self.st.cfg;
        let notes = ["alerts.in_pill", "home.notifications", "alerts.codes"].iter().any(|id| effective(c, id));
        let music = effective(c, "home.media");
        let clips = effective(c, "feeds.clipboard");
        let copied = c.notices.copied;
        let bt = c.notices.bluetooth;
        if bt != self.to.bluetooth.is_some() {
            self.to.bluetooth = if bt { net::watch_bluetooth(self.link.post(Msg::Bluetooth)) } else { None };
        }
        let downloads = c.notices.downloads;
        if downloads != self.to.downloads.is_some() {
            self.to.downloads = if downloads { os::downloads::watch(self.link.post(Msg::Downloads)) } else { None };
            self.st.downloads = Default::default();
        }
        let light = c.notices.brightness;
        if light != self.to.light_events.is_some() {
            self.to.light_events = light.then(|| power::watch_brightness(self.link.post(Msg::Light)));
        }
        if notes != self.to.notes.is_some() {
            self.to.notes = notes.then(|| notify::start(self.link.post(Msg::Notes)));
            if !notes {
                (self.st.notes, self.st.code) = (vec![], None);
                self.st.untoast(|_| true);
                self.dirty |= topic::NOTES | topic::PILL;
            }
        }
        if music != self.to.media.is_some() {
            if let Some(m) = self.to.media.take() {
                let _ = m.send(media::Cmd::Stop);
                (self.st.track, self.st.cover) = (None, None);
                self.st.players.clear();
                self.dirty |= topic::MEDIA | topic::PLAYERS | topic::PILL;
            } else {
                self.to.media = Some(media::start(self.link.post(Msg::Track), self.link.post(Msg::Players)));
            }
        }
        if let Some(m) = &self.to.media {
            let f = (self.st.cfg.music.from, self.st.cfg.music.apps.clone());
            if self.media_filter.as_ref() != Some(&f) {
                let _ = m.send(media::Cmd::Filter(f.0, f.1.clone()));
                self.media_filter = Some(f);
            }
        } else {
            self.media_filter = None;
        }
        if clips != self.to.clips.is_some() {
            self.to.clips = clips.then(|| jobs::clips(&self.link));
            if clips {
                self.stash_on();
            }
        }
        self.stash_rules();
        self.shelf_services();
        self.tiles_services();
        // "Copied" needs to hear of copies, but not to read them.
        let watch = clips || copied;
        if watch != self.clip_watch {
            self.clip_watch = watch;
            if watch {
                os::clipboard::watch(self.host);
            } else {
                os::clipboard::unwatch(self.host);
            }
        }
    }

    /// What runs now: threads by name, timers, and which services are up. Written to `probe.txt`.
    fn probe(&mut self) {
        if self.run.probe == 2 {
            self.run.probe = 3;
            self.set(smooth_core::features::all_off);
            // Give threads that were told to end a moment to do so.
            self.after(Tick::Probe, 30_000);
            return;
        }
        let mut threads = util::threads();
        threads.sort();
        let timers: Vec<String> = self.timers.iter().map(|(t, at)| format!("{t:?} in {} ms", at.saturating_duration_since(Instant::now()).as_millis())).collect();
        let up = |b: bool| if b { "on" } else { "off" };
        let s = &self.to;
        let text = format!(
            "{} {}, {}\nthreads: {}\n  {}\ntimers: {}\n  {}\nservices: notifications {}, music {}, clipboard {}, stats {}, keys {}, tray {}\nlistening ports: {:?}, phone server {}, tiles pipe {}\n",
            smooth_core::APP,
            env!("CARGO_PKG_VERSION"),
            if self.run.probe == 3 { "after switching everything off" } else { "as started" },
            threads.len(),
            threads.join("\n  "),
            timers.len(),
            timers.join("\n  "),
            up(s.notes.is_some()),
            up(s.media.is_some()),
            up(s.clips.is_some()),
            up(s.stats.is_some()),
            up(keys::running()),
            up(tray::running()),
            os::lan::listening_ports(),
            up(self.phone.is_some()),
            up(self.tiles_pipe.is_some()),
        );
        let seen = self.seen_widgets();
        let text = format!(
            "{text}widgets: desktop windows {}, copies {}, seen {}, sources asked {}, sound listener {}
",
            self.desks.len() * 2,
            self.st.cfg.widgets.items.len(),
            seen.len(),
            self.st.gadgets.polite.len(),
            up(self.listening),
        );
        let _ = std::fs::write(file("probe.txt"), &text);
        println!("{text}");
        self.quit();
    }

    pub fn save(&mut self) {
        let u = std::mem::take(&mut self.unsaved);
        let st = &self.st;
        let mut ok = true;
        if u.config {
            ok &= st.mine().save(&file("config.toml")).is_ok();
        }
        if u.todos {
            ok &= store::save(&file("todos.json"), &st.todos).is_ok();
        }
        if u.own {
            ok &= store::save(&file("events.json"), &st.own).is_ok();
        }
        // A list that was never read is never written over.
        if u.stash && self.stash_loaded {
            ok &= smooth_core::vault::save(&util::data_dir(), &os::secret::Dpapi, &st.stash).is_ok();
        }
        if u.shelf && self.shelf_loaded {
            ok &= crate::shelf::save_shelf(&st.shelf, st.cfg.shelf.keep);
        }
        if u.screen {
            ok &= store::save(&file("screen.json"), &st.screen).is_ok();
        }
        if u.history {
            // Kept over a restart only when asked for; otherwise there is no file at all.
            let f = file("history.json");
            ok &= if st.cfg.notices.keep_history { store::save(&f, &st.history).is_ok() } else { std::fs::remove_file(&f).is_ok() || !f.exists() };
        }
        if !ok {
            // The disk may be full or busy; what is not written yet is not forgotten.
            self.unsaved = u;
            self.later(Tick::Save, 30_000);
        }
    }

    /// Why the bar is away, for the drills.
    pub fn away_why(&self) -> String {
        format!("covered {:?}, hide {:?}, reached {:?}, side hides {}, revealed {:?}", self.covered, self.st.cfg.bar.hide(), self.reached, self.side_hides(), self.revealed)
    }
    /// Repaint what changed at once, for the drills.
    pub fn paint_now(&mut self) {
        if self.dirty != 0 {
            self.aside();
            let dirty = std::mem::take(&mut self.dirty);
            self.refresh(dirty);
        }
    }
    pub fn quit(&mut self) {
        self.quit = true;
    }
    fn leave(&mut self) {
        // From now on nobody is told that this copy is running, so another one can take its place.
        win::destroy(self.host);
        self.live_quit();
        self.screen_time();
        self.leave_clips();
        self.leave_shelf();
        self.phone_stop();
        self.save();
        audio::stop_listening();
        keys::stop();
        tray::stop();
        self.screens.clear();
        if !self.run.trial {
            taskbar::give_back(Duration::from_secs(2));
        }
    }

    // For the parts of the program that live in other files.

    pub fn link_host(&self) -> isize {
        self.host
    }
    /// Whose keyboard it was before a panel took it, or 0.
    pub fn before(&self) -> isize {
        self.before
    }
}

/// Start the interface and stay in it until the end.
pub fn start(run: Run) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    // Animations need it for as long as the thread runs.
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    // For dragging things onto the bar.
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    let mut app = App::new(run)?;
    if run.settings {
        app.show_settings(app.st.last_page());
    }
    app.main_loop();
    Ok(())
}
