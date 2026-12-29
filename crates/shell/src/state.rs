//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::Agent;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, AppsOn, Config, Island, Tier};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::ics::Event;
use smooth_core::notices::{self, Kind};
use smooth_core::release::{Release, Version};
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::Plan;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    Settings(Page),
    Welcome(u8),
    /// The lyrics window (I20).
    Lyrics,
    /// A widget on the desktop, by the id of its copy.
    Desk(u32),
    /// The bar of arrange mode on the desktop: undo and done.
    Arrange,
    /// The code for the phone, while the server for it runs (P8).
    Phone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    StartApp(String),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    Power,
    Stash(u64),
    /// A thing on the file shelf.
    Shelf(u32),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
    /// A widget on the desktop.
    Desk(u32),
    /// The keyboard languages, to choose one.
    Lang,
    /// Empty the Recycle Bin?
    Bin,
    /// A widget on the bar: pause, remove, its settings.
    BarWidget(smooth_core::config::BarWidget),
}

pub use smooth_core::features::{Page, Value};

/// What to do with a saved profile.
#[derive(Clone, Debug, PartialEq)]
pub enum Prof {
    Use(String),
    Copy(String),
    Delete(String),
    /// To the name in the profile field.
    Rename(String),
    /// Keep the current settings under the name in the field.
    Save,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
    /// The file shelf (P6).
    Files,
    /// Live tiles and agent sessions (D6).
    Agents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    /// The accent, as a hex code.
    Accent,
    Filter,
    /// The search in what was copied.
    Clips,
    /// The search in the settings.
    Settings,
    /// The name of a profile.
    Profile,
    /// What is written in a widget: a note, a sum, an option of a copy (`id * 16 + option`).
    Widget(u32),
    /// The name of a new agent of one's own (D4).
    OwnAgent,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    /// A slider of the registry.
    Feature(&'static str),
    /// Where the song of the preview is.
    Preview,
}

/// What the island in the preview can be asked to do. It plays made-up songs and touches nothing real.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pv {
    Open(bool),
    Play,
    Next,
    Prev,
}

/// The song the preview plays.
#[derive(Clone, Copy, Debug)]
pub struct Preview {
    pub open: bool,
    pub playing: bool,
    pub song: usize,
    /// Seconds into the song at `at`.
    pub position: f64,
    pub at: Instant,
}
impl Default for Preview {
    fn default() -> Self {
        Preview { open: false, playing: true, song: 0, position: 83.0, at: Instant::now() }
    }
}
/// Made-up songs: title, artist, length in seconds.
pub const SONGS: [(&str, &str, f64); 3] = [("Northern Lights", "The Quiet Hours", 214.0), ("Paper Boats", "Low Tide Club", 187.0), ("Slow Orbit", "Mira Vale", 242.0)];
impl Preview {
    /// Seconds into the song now.
    pub fn now(&self) -> f64 {
        let len = SONGS[self.song % SONGS.len()].2;
        let p = if self.playing { self.position + self.at.elapsed().as_secs_f64() } else { self.position };
        p.rem_euclid(len)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    Launch(String),
    Admin(String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    Window(isize),
    CloseWindow(isize),
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    Tab(Tab),
    /// A tab of the open island on its own.
    Card(smooth_core::config::CardTab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    /// Things on the file shelf, by number.
    ShelfOpen(u32),
    ShelfReveal(u32),
    ShelfCopy(u32),
    ShelfRemove(u32),
    ShelfClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    /// A live tile or agent was clicked: its window, its link or the list (D6).
    TileOpen(String),
    /// Open the link of a tile, which only a click may do.
    TileLink(String),
    TileDismiss(String),
    /// Every tile that is over.
    TilesClear,
    TileTest,
    /// Connecting a coding tool: show what changes, then yes or no; and disconnecting (D3).
    ToolConnect(smooth_core::tiles::Tool),
    ToolConnecting(bool),
    ToolDisconnect(smooth_core::tiles::Tool),
    /// hyaloctl in the PATH: ask, yes or no, and take it out again.
    PathAsk,
    PathAnswer(bool),
    PathRemove,
    OwnAgentRemove(String),
    NoteDismiss(u32),
    NotesClear,
    /// A line of what the island said: open it, dismiss it, or mute its app (by index into the history).
    HeardOpen(usize),
    HeardDismiss(usize),
    HeardMute(usize),
    CopyCode,
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    Bluetooth(bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Mixer,
    Mute,
    MuteApp(String, bool),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    /// Set a setting of the registry.
    Feature(&'static str, Value),
    /// Go to a setting and light it up.
    Mark(Page, &'static str),
    /// Every feature off.
    AllOff,
    /// Take this mode, after its changes were shown; `None` leaves everything as it is.
    Level(Option<Tier>),
    /// Not now: no Lite until the charger was in again; or have it after all.
    LiteOnBattery(bool),
    /// Copy a short report of what the program uses.
    UsageReport,
    /// Every setting as Balanced has it.
    Defaults,
    Profile(Prof),
    /// Take back the last profile, restore or reset.
    Undo,
    Backup,
    Restore,
    /// Choose videos for the live wallpaper.
    AddVideo,
    /// The pet was clicked.
    Pet,
    /// Choose a program file for a rule of the island (G4).
    RuleFromFile,
    /// Pick a program that never lights the privacy dot.
    DotIgnoreFromFile,
    /// Pick a program whose copies are never read.
    ClipIgnoreFromFile,
    /// Forget all the clipboard history kept, pinned things and files too.
    StashWipe,
    /// Yes or no to the restore that was read.
    Restoring(bool),
    /// Wait for keys for a shortcut; `None` stops waiting.
    Record(Option<&'static str>),
    ClearKey(&'static str),
    ResetKey(&'static str),
    /// Something done to the island in the preview of the settings.
    Preview(Pv),
    Autostart(bool),
    ClaudeSetup,
    /// Take the town from where this PC is, and keep following it.
    Locate,
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    Quit,
    RestartExplorer,
    /// Mute or unmute the microphone (I25).
    MicToggle,
    /// Open or close the lyrics window.
    LyricsWindow,
    /// Forget the lyrics kept on disk.
    LyricsClear,
    /// The answer to "send song names to LRCLIB?".
    LyricsAllow(bool),
    /// Put a widget on the desktop of the screen it was asked from.
    DeskAdd(smooth_core::widgets::Kind),
    /// Arrange mode on the desktop, on or off; and take back the last move there.
    Arrange(bool),
    ArrangeUndo,
    /// A minute more or less on the running timer.
    TimerAdd(i64),
    /// A timer of so many minutes; focus or a break.
    TimerFor(i64, bool),
    /// Choose a picture or a folder for a photo widget.
    PhotoPick(u32, bool),
    /// Open the island on its notifications, or close it (T13).
    Bell,
    /// The keyboard language so many places on (T17).
    NextLang(i32),
    /// This keyboard language for the window in front.
    Lang(isize),
    /// Pause or play the GIF on the bar.
    GifPause,
    /// Empty the Recycle Bin; asked first by its menu.
    EmptyBin,
    /// Start the server for the phone, once the note about Windows Firewall was read.
    PhoneStart,
    /// Another phone may use the code, or not.
    PhoneLetIn(String, bool),
    /// A phone may send files, or not.
    PhoneSend(String, bool),
}

/// What the phone panel shows (P8).
#[derive(Default)]
pub struct PhoneView {
    /// The address in the QR code, and the code.
    pub url: String,
    pub qr: Option<Rc<smooth_core::qr::Qr>>,
    pub problem: Option<PhoneProblem>,
    /// The note about Windows Firewall is shown first, before anything listens.
    pub first: bool,
    /// Other phones that want to use the code, and phones that want to send.
    pub knocks: Vec<String>,
    pub asks: Vec<String>,
    /// Transfers: number, name, done, total, towards the PC.
    pub jobs: Vec<(u32, String, u64, u64, bool)>,
    /// What arrived, newest first.
    pub received: Vec<String>,
    pub phones: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub enum PhoneProblem {
    /// Switched off in the settings.
    Off,
    /// No network.
    Offline,
    /// Windows calls this network public: its name.
    Public(String),
    /// Five minutes without use.
    Idle,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// A message the pill says for a few seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub note: os::notify::Note,
    /// Where a click leads.
    pub to: To,
}

/// What a notice in the island carries besides its kind, its line and its value.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Plain,
    Toast(Toast),
    /// A download that is done: its full path.
    File(String),
}

/// Milliseconds on the clock the notices go by, which only goes forward.
pub fn clock() -> i64 {
    start().elapsed().as_millis() as i64
}
/// That clock's time as an instant, for a timer.
pub fn instant(ms: i64) -> Instant {
    start() + Duration::from_millis(ms.max(0) as u64)
}
fn start() -> Instant {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *START.get_or_init(Instant::now)
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    /// A live tile or an agent's tile.
    Tile(String),
    Update,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Live tiles and agents (D1, D5).
    Tiles,
    Volume,
    Toast,
    /// Something from the queue of notices that is not the volume or a message.
    Notice,
    Shot,
    Code,
    Timer,
    /// An app uses the microphone, and the call timer is on (I25).
    Call,
    Media,
    Next(usize),
    Idle,
}

/// Live tiles and agents (prompt 12).
#[derive(Default)]
pub struct TilesView {
    pub board: smooth_core::tiles::Board,
    /// For an agent's tile: the processes its hooks ran from, nearest first, and the window in front when it
    /// was first heard. A click looks for its terminal there.
    pub homes: HashMap<String, (Vec<u32>, isize)>,
    /// Why the pipe could not be opened.
    pub problem: Option<String>,
    /// How each coding tool stands, while the Agents page has looked.
    pub tools: Vec<crate::tiles::ToolState>,
    /// A connection waiting for yes or no.
    pub asking: Option<crate::tiles::Plan>,
    /// What the last connect or disconnect said, for that tool.
    pub said: Option<(smooth_core::tiles::Tool, String)>,
    pub in_path: bool,
    pub path_asking: bool,
}

/// Lyrics of the song that plays.
#[derive(Clone, Debug)]
pub struct Sung {
    /// The song they belong to (`lyrics::key`).
    pub key: String,
    pub lyrics: smooth_core::lyrics::Lyrics,
}

/// What the widgets on the bar know that is not kept elsewhere (T19).
#[derive(Default)]
pub struct BarData {
    /// Bytes and items in the Recycle Bin.
    pub bin: Option<(u64, u64)>,
    /// Followers on GitHub.
    pub followers: Option<u64>,
    /// Subscribers (none when the channel hides them) and views on YouTube.
    pub youtube: Option<(Option<u64>, u64)>,
    /// The last question to YouTube failed: a wrong key or channel, or no quota left.
    pub youtube_failed: bool,
    pub gif: Option<Gif>,
    pub gif_paused: bool,
    /// When the online counts were asked for last.
    pub asked: Option<Instant>,
}
/// The frames of the GIF widget side by side in one strip.
pub struct Gif {
    pub path: String,
    pub sheet: Rc<Bitmap>,
    pub frames: u32,
    /// One frame, in pixels.
    pub w: u32,
    pub h: u32,
    pub ms: u32,
}

/// What the widgets show that is not kept elsewhere in the state.
#[derive(Default)]
pub struct Gadgets {
    /// Rules of other time zones for this year, by Windows id.
    pub zones: HashMap<String, smooth_core::zones::Rule>,
    /// The picture each photo widget shows, by copy, with which file it is and when it came.
    pub photos: HashMap<u32, (String, Rc<smooth_compose::Bitmap>, Instant)>,
    /// Exchange rates by base.
    pub rates: HashMap<String, smooth_core::feeds::Rates>,
    pub sites: Vec<smooth_core::widgets::Site>,
    /// The last answers of each pinged address, newest last.
    pub pings: HashMap<String, VecDeque<Option<f32>>>,
    pub air: Option<smooth_core::feeds::Air>,
    pub displays: Vec<os::gadgets::Display>,
    /// How each online source is being asked, by key.
    pub polite: HashMap<String, smooth_core::fetch::Polite>,
    /// Sources whose last answer failed, by key.
    pub failed: HashSet<String>,
    /// Arrange mode, and how to take moves back.
    pub arranging: bool,
    pub undo: Vec<Vec<(u32, Option<smooth_core::widgets::Spot>, smooth_core::widgets::Size)>>,
    /// Show desktop (Win+D) brought the desktop to the front.
    pub desktop_front: bool,
    /// Local time minus UTC, in seconds.
    pub offset: i64,
    /// Pictures only: the colour every widget writes in, for the shadow of bare lettering.
    pub ink: std::cell::Cell<Option<Color>>,
}

pub struct State {
    /// The settings that count now. While Lite has taken over on battery they are lower than the user's own: see `mine`.
    pub cfg: Config,
    /// The user's own settings while `cfg` is lowered. Only these are saved.
    pub own_cfg: Option<Box<Config>>,
    /// Lite on battery.
    pub saving: smooth_core::modes::Saving,
    /// A mode was picked and its changes are shown, waiting for a yes.
    pub level: Option<Tier>,
    /// What our processes use, while the resource page is open.
    pub usage: Vec<(Proc, os::own::Usage)>,
    pub look: os::util::SystemLook,
    /// The colours of the theme, for windows; glass uses `pals`.
    pub pal: Palette,
    /// Colours of the island, the bar and the panels, each from its own surface.
    pub pals: [Palette; 3],
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: Vec<f32>,
    /// The soft picture behind the card (A13): for which cover (its address), in which theme, and its pixels.
    pub soft: Option<(usize, bool, Rc<Vec<u8>>)>,
    /// Lyrics of what plays, once known; `None` while asking or when there are none.
    pub sung: Option<Sung>,
    /// Songs (by key) for which there are no lyrics.
    pub unsung: Option<String>,
    /// The default microphone (I25).
    pub mic: os::mic::Mic,
    /// The question before lyrics go online is showing.
    pub lyrics_asking: bool,
    /// The lyrics window is open.
    pub lyrics_open: bool,
    /// Apps that have played something since the start, for the music filter (I21).
    pub played: Vec<String>,
    pub sound: os::audio::Sound,
    pub mixer: bool,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    /// What the island says for a moment, and what waits its turn.
    pub notices: notices::Queue<Said>,
    /// What the island said lately, also what came in quietly (P4).
    pub history: notices::History,
    /// Downloads coming in (I15).
    pub downloads: notices::Downloads,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    /// Live tiles and agents (prompt 12).
    pub tiles: TilesView,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub tray: Vec<os::tray::Icon>,
    /// What Windows' own taskbar is set to show on each screen, for "as in Windows" (T5).
    pub windows_apps: AppsOn,
    /// Tray icons that blink or showed a balloon, and the programs Windows shows on its own taskbar (T21).
    pub calls: smooth_core::taskbar::Calls,
    pub promoted: Vec<String>,
    /// Keyboard languages, while the bar shows them (T17).
    pub langs: Vec<os::lang::Layout>,
    pub barw: BarData,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    /// Files kept on the island, and the numbers of those whose file is gone (P6).
    pub shelf: smooth_core::shelf::Shelf,
    pub shelf_gone: HashSet<u32>,
    pub phone: PhoneView,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    /// What is known about the live wallpaper and its videos.
    pub live: crate::live::LiveInfo,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    /// Which way the open card's content comes in when its tab changes: -1 from the left, 1 from the right.
    pub slide: i8,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    pub claude_ready: bool,
    pub autostart: bool,
    /// This PC, for the first start to suggest a mode.
    pub pc: smooth_core::modes::Pc,
    /// Shortcuts whose keys Windows would not give us, because something else has them.
    pub taken: Vec<&'static str>,
    // The settings window.
    /// The setting a search led to, lit up.
    pub mark: Option<&'static str>,
    pub preview: Preview,
    /// The settings before the last profile, restore or reset, and how many changed.
    pub undo: Option<(Config, usize)>,
    pub profiles: smooth_core::profiles::Profiles,
    /// The shortcut waiting for its keys.
    pub recording: Option<&'static str>,
    /// A copy that was read, waiting for a yes, and how many settings it changes.
    pub restoring: Option<(Config, usize)>,
    /// What the last action in the settings came to.
    pub said: Option<String>,
    // The island on its own.
    /// How it shows on each screen; a screen that is not listed shows it fully.
    pub isles: HashMap<isize, smooth_core::island::Show>,
    /// The screens with an island; empty means the main one.
    pub isle_screens: Vec<isize>,
    /// Another screen touches the left, the right side of a screen.
    pub neighbours: HashMap<isize, (bool, bool)>,
    /// Why the island is not where its setting says, on the main screen.
    pub island_moved: Option<smooth_core::island::Moved>,
    pub gadgets: Gadgets,
    /// Where this PC is being looked up; why the last look failed.
    pub locating: bool,
    pub place_problem: Option<os::gadgets::NoPlace>,
}

/// Which part of the interface a view belongs to, for its surface.
pub fn part(w: &What) -> smooth_core::surface::Part {
    use smooth_core::surface::Part;
    match w {
        What::Island(Island::Pill) => Part::Island,
        What::Island(_) => Part::Bar,
        _ => Part::Panels,
    }
}

/// What one of our processes is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proc {
    Shell,
    Wallpaper,
    Guard,
}

impl State {
    /// The settings as the user has them, whatever the battery lowers. What is shown, changed and saved is these.
    pub fn mine(&self) -> &Config {
        self.own_cfg.as_deref().unwrap_or(&self.cfg)
    }
    /// The island is on its own, away from the bar.
    pub fn alone(&self) -> bool {
        self.cfg.island.alone
    }
    /// The edge the bar takes on a screen: the chosen one, unless another screen touches that side (T3).
    pub fn bar_edge(&self, monitor: isize) -> smooth_core::config::Edge {
        let (left, right) = self.neighbours.get(&monitor).copied().unwrap_or_default();
        smooth_core::taskbar::edge_on(self.cfg.bar.edge, left, right)
    }
    /// How the island shows on a screen.
    pub fn isle(&self, monitor: isize) -> smooth_core::island::Show {
        self.isles.get(&monitor).copied().unwrap_or(smooth_core::island::Show::Full)
    }
    /// Does this screen have an island of its own? With the island in the bar, every bar has its pill.
    pub fn has_isle(&self, monitor: isize) -> bool {
        !self.alone() || if self.isle_screens.is_empty() { monitor == self.main || self.main == 0 } else { self.isle_screens.contains(&monitor) }
    }
    /// The colours a view is drawn in.
    pub fn pal_for(&self, w: &What) -> Palette {
        self.pals[part(w) as usize]
    }

    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            pals: [Palette::new(true, accent, cfg.look.tint); 3],
            cfg,
            own_cfg: None,
            saving: Default::default(),
            level: None,
            usage: vec![],
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tiles: TilesView::default(),
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            players: vec![],
            cover: None,
            levels: vec![],
            soft: None,
            sung: None,
            unsung: None,
            mic: Default::default(),
            played: vec![],
            lyrics_asking: false,
            lyrics_open: false,
            sound: Default::default(),
            mixer: false,
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            notes_denied: false,
            notices: Default::default(),
            history: Default::default(),
            downloads: Default::default(),
            code: None,
            shot: None,
            tray: vec![],
            langs: vec![],
            barw: Default::default(),
            calls: Default::default(),
            promoted: vec![],
            windows_apps: AppsOn::Everywhere,
            weather: None,
            towns: vec![],
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            shelf: Default::default(),
            shelf_gone: Default::default(),
            phone: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            live: Default::default(),
            recent: vec![],
            timer: None,
            tab: Tab::Stash,
            slide: 0,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            main: 0,
            claude_ready: false,
            autostart: false,
            pc: Default::default(),
            taken: vec![],
            mark: None,
            preview: Preview::default(),
            undo: None,
            profiles: Default::default(),
            recording: None,
            restoring: None,
            said: None,
            isles: Default::default(),
            isle_screens: vec![],
            neighbours: Default::default(),
            island_moved: None,
            gadgets: Gadgets::default(),
            locating: false,
            place_problem: None,
        }
    }
    /// How long a notice stays: twice as long when the settings ask for it.
    pub fn notice(&self, d: Duration) -> Duration {
        if self.cfg.access.longer {
            d * 2
        } else {
            d
        }
    }
    /// How long a notification stays.
    /// How the notices go: do not disturb and focus, longer times, how long a message stays.
    pub fn rules(&self) -> notices::Rules {
        let quiet = self.cfg.alerts.do_not_disturb || self.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none());
        notices::Rules { quiet, longer: self.cfg.access.longer, message_ms: self.cfg.alerts.seconds as i64 * 1000, ..Default::default() }
    }
    /// Offer the island something to say.
    pub fn tell(&mut self, n: notices::Notice<Said>) -> notices::Took {
        let r = self.rules();
        self.notices.push(n, clock(), &r)
    }
    /// Take back what matches, showing or waiting.
    pub fn untell(&mut self, gone: impl Fn(&notices::Notice<Said>) -> bool) {
        let r = self.rules();
        self.notices.remove(gone, clock(), &r);
    }
    /// Take back the messages that match.
    pub fn untoast(&mut self, gone: impl Fn(&Toast) -> bool) {
        self.untell(|n| matches!(&n.data, Said::Toast(t) if gone(t)));
    }
    /// The message the pill shows now.
    pub fn toast(&self) -> Option<&Toast> {
        match &self.notices.showing.as_ref()?.data {
            Said::Toast(t) => Some(t),
            Said::Plain | Said::File(_) => None,
        }
    }
    pub fn note_time(&self) -> Duration {
        self.notice(Duration::from_secs(self.cfg.alerts.seconds as u64))
    }
    /// The settings page used last.
    pub fn last_page(&self) -> Page {
        Page::from_key(&self.cfg.general.last_page).unwrap_or(Page::General)
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    /// Load a picture again next time it is asked for: its file has changed.
    pub fn forget_icon(&self, key: &str) {
        self.icons.borrow_mut().remove(key);
    }
    /// What an app's icon is looked up by: the one the user chose for it, or its own.
    pub fn icon_key<'a>(&'a self, id: &'a str) -> &'a str {
        self.cfg.bar.icons.get(id).map_or(id, |s| s.as_str())
    }
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    /// What a screen reader says for a window: some have no title, and "option" alone says nothing.
    pub fn window_name(&self, w: &os::wins::Win) -> String {
        if w.title.trim().is_empty() {
            self.owner.get(&w.hwnd).map(|id| self.app_name(id)).filter(|n| !n.is_empty()).unwrap_or_else(|| smooth_core::i18n::tr("Window without a title").into())
        } else {
            w.title.clone()
        }
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        let on = b.apps_on.resolve(self.windows_apps);
        b.all_screens && (on == AppsOn::Own || on == AppsOn::MainAndOwn && monitor != self.main)
    }
    /// Which tray icons stand on the bar of a screen `w` wide, in their order, and which wait behind the arrow (T21).
    pub fn tray_split(&self, w: f32) -> (Vec<usize>, Vec<usize>) {
        let now = os::util::now_ms() as u64;
        let list: Vec<usize> = self.tray.iter().enumerate().filter(|(_, t)| t.available()).map(|(i, _)| i).collect();
        let icons: Vec<smooth_core::taskbar::TrayIcon> = list
            .iter()
            .map(|i| {
                let t = &self.tray[*i];
                smooth_core::taskbar::TrayIcon { key: t.pin_key.clone(), promoted: !t.exe.is_empty() && self.promoted.contains(&t.exe), calling: self.calls.calling(&t.pin_key, now) }
            })
            .collect();
        let slots = ((w * 0.18 / 32.0) as usize).max(2);
        let (bar, rest) = smooth_core::taskbar::tray_split(&icons, &self.cfg.bar.tray_pins, self.cfg.bar.tray, slots);
        (bar.into_iter().map(|i| list[i]).collect(), rest.into_iter().map(|i| list[i]).collect())
    }
    /// The app buttons of one screen.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return self.tasks.clone();
        }
        smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && w.monitor == monitor))
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| w.monitor == monitor).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let shot = self.shot.is_some_and(|s| s.until > now);
        let said = self.notices.showing.as_ref().map(|s| s.kind);
        // A screenshot is the user's own doing: only what answers a key or cannot wait comes before it.
        let first = said.is_some_and(|k| k.priority() >= notices::Priority::Feedback);
        if let Some(k) = said.filter(|_| first || !shot) {
            match k {
                Kind::Volume => Pill::Volume,
                Kind::Message if self.toast().is_some() => Pill::Toast,
                _ => Pill::Notice,
            }
        } else if shot {
            Pill::Shot
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.timer.is_some() {
            Pill::Timer
        } else if self.call().is_some() {
            Pill::Call
        } else if self.island_tiles().first().is_some_and(|t| t.state != smooth_core::tiles::State::Running) {
            // Needs an answer, failed, or just finished: before the music.
            Pill::Tiles
        } else if self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some(i) = self.next_event() {
            Pill::Next(i)
        } else if !self.island_tiles().is_empty() {
            Pill::Tiles
        } else if self.track.is_some() {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// The app that uses the microphone and since when (seconds, UTC), when the call timer is on.
    pub fn call(&self) -> Option<(&String, Option<i64>)> {
        if !self.cfg.mic.call_timer {
            return None;
        }
        let u = &self.in_use;
        let p = u.microphone.iter().find(|p| self.cfg.notices.lights_dot(p))?;
        Some((p, u.since.iter().find(|s| s.0 == *p).map(|s| s.1)))
    }
    /// The song that plays, as the lyrics service is asked about it; `None` for what is not worth asking about.
    pub fn song(&self) -> Option<(String, smooth_core::lyrics::Song)> {
        let t = self.track.as_ref()?;
        let s = smooth_core::lyrics::Song { title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), duration: t.duration, video: t.video, genres: t.genres.clone() };
        smooth_core::lyrics::worth_asking(&s).then(|| (smooth_core::lyrics::key(&s), s))
    }
    /// Lyrics of the song that plays now.
    pub fn lyrics_now(&self) -> Option<&Sung> {
        let s = self.sung.as_ref()?;
        (self.song()?.0 == s.key).then_some(s)
    }
    /// Seconds into the song as the lyrics count them: the player's place plus the offsets.
    pub fn lyric_time(&self) -> Option<f64> {
        let t = self.track.as_ref()?;
        Some(t.now() + smooth_core::lyrics::offset(self.cfg.music.lyrics_offset, &self.cfg.music.lyrics_offsets, &t.app))
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The tiles the resting island shows, most important first: live tiles while they are on, agents as the
    /// settings say (D1).
    pub fn island_tiles(&self) -> Vec<&smooth_core::tiles::Tile> {
        use smooth_core::tiles::State as S;
        let times = self.cfg.tiles.times();
        let now = crate::tiles::ms();
        self.tiles
            .board
            .island(now, &times)
            .into_iter()
            .filter(|t| match &t.agent {
                None => self.cfg.tiles.on,
                Some(_) => match self.cfg.alerts.agents {
                    Agents::Off => false,
                    Agents::Needed => matches!(t.state, S::Asks | S::Failed),
                    Agents::All => true,
                },
            })
            .collect()
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// An event starting within the hour.
    fn next_event(&self) -> Option<usize> {
        self.events.iter().position(|e| !e.all_day && e.start >= self.now - 300 && e.start <= self.now + 3600)
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    pub fn unread(&self) -> usize {
        self.history.items.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false });
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // "As in Windows" takes Windows' own setting of its taskbars (T5).
        st.cfg.bar.apps_on = AppsOn::Windows;
        st.windows_apps = AppsOn::from_windows(2);
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        st.windows_apps = AppsOn::from_windows(1);
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        st.windows_apps = AppsOn::from_windows(0);
        assert_eq!(shown(&st, 2), "pin0 a2 b1");
        // With a single bar nothing may go missing.
        st.cfg.bar.apps_on = AppsOn::Own;
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn longer_notices_stay_twice_as_long() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false });
        assert_eq!(st.note_time(), Duration::from_secs(5));
        st.cfg.access.longer = true;
        assert_eq!((st.note_time(), st.notice(Duration::from_millis(1500))), (Duration::from_secs(10), Duration::from_secs(3)));
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
}
