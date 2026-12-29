//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(
    /// The edge of the screen the bar sits on (T3).
    Edge { Bottom, Top, Left, Right }
);
impl Edge {
    /// On the left or the right the bar runs downwards.
    pub fn upright(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
    /// The bar is at the far end of its axis: the bottom or the right, where things open towards smaller numbers.
    pub fn far(self) -> bool {
        matches!(self, Edge::Bottom | Edge::Right)
    }
}
choice!(
    /// The bars beside the cover (A8).
    Visualizer { Bars, Pixels, Off }
);
choice!(
    /// How the place in the song is drawn (A14).
    Progress { Wave, Pixels, Comet, Shape, Simple, Hearts }
);
choice!(
    /// Behind the music card (A13): the cover's colours, softly blurred, or the plain surface.
    MusicBack { Cover, Plain }
);
choice!(
    /// Which apps the music card follows (I21).
    MusicFrom { All, Only, Except }
);
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own, Windows }
);
choice!(
    /// How the bar looks (T2): islands floating apart, one floating bar, or a bar attached to the edge.
    BarStyle { Islands, Joined, Attached }
);
choice!(
    /// What the bar does while a window is maximised or reaches it (T7, T24): turn nearly solid, stay as it is, or hide.
    Covered { Solid, Stay, Hide }
);
choice!(
    /// How fast the bar shows and hides (T8). `Off` jumps.
    BarSpeed { Normal, Slow, Fast, Off }
);
choice!(
    /// Which notification-area icons the bar shows (T21): the chosen ones with the rest behind an arrow, all of
    /// them, or the ones Windows itself shows on its taskbar.
    TrayShows { Chosen, All, Windows }
);
choice!(
    /// A small widget on the bar (T19).
    BarWidget { Song, Ai, Github, Batteries, Gif, Followers, Views, Mic, Storage, Bin }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(
    /// How smooth movements are: Full at the screen's rate, Balanced full when plugged in, Saver shorter and simpler.
    Rate { Balanced, Full, Saver }
);
/// How much larger the bar, the island and the panels are drawn: the size the user chose, times the size of text, on a
/// screen this high (in units of its own scale). Everything grows together, so nothing is cut off; at most 160 percent,
/// and never so much that a panel no longer fits, unless the user chose that size themselves.
pub fn growth(size: f32, text: f32, high: f32) -> f32 {
    let most = (high / 640.0).min(1.6).max(size);
    (size * text).clamp(0.7, most.max(0.7))
}
impl Rate {
    /// Are movements to be shorter and simpler now?
    pub fn spares(self, on_battery: bool) -> bool {
        self == Rate::Saver || self == Rate::Balanced && on_battery
    }
}
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });
choice!(
    /// How much the app does: Lite costs least, Full does everything.
    Tier { Balanced, Lite, Full }
);
choice!(
    /// How the window switcher lays out the windows.
    SwitchStyle { Grid, Ring, Fan, Flip }
);
choice!(
    /// Follow a setting of Windows, or decide here.
    Follow { Windows, On, Off }
);
choice!(
    /// Where the island sits when it is on its own: along the top, or upright on a side.
    Spot { Centre, Left, Right, SideLeft, SideRight }
);
choice!(
    /// A floating island, or a notch attached to the edge.
    Shape { Island, Notch }
);
choice!(
    /// What the resting island shows when nothing else is going on.
    Resting { Clock, Nothing, Date, Weather, Battery, Pet }
);
choice!(
    /// How much of a notification the island shows: who and what, only who, or only that a message came.
    Reveal { All, Sender, Nothing }
);
choice!(
    /// The animal on the resting island (A4).
    PetKind { Hedgehog, Bird, Cat }
);
choice!(
    /// A number the island can show at rest, and as a ring when open.
    Stat { Cpu, Memory, Disk, Network }
);
choice!(
    /// What the island does over a maximised window: shrink to a thin line, hide until something happens, or stay.
    OverMax { Line, Hide, Stay }
);
choice!(
    /// What the island does while a window of one app is in front.
    Rule { Usual, Hide, Line }
);
choice!(
    /// Which screens have an island.
    Screens { Main, All, Chosen }
);
choice!(
    /// Which tab the open island starts on.
    FirstTab { Last, Music }
);
choice!(
    /// The tabs of the open island.
    CardTab { Music, Widgets, Notes, Files, Clips, Todo, Controls, Agents }
);

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    /// The clock and the date, with the weather when there is a town.
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    /// The song on the taskbar (T13), while the island is on its own and the switch is on. Never in the order.
    Song,
    /// The running timer on the taskbar (T13), the same way.
    Timer,
    /// Network, volume and battery; a click opens quick settings (T13).
    Quick,
    /// The notifications bell with how many there are (T13).
    Bell,
    /// The keyboard language, only with two or more (T17).
    Lang,
    /// Up to three small widgets (T19).
    Widgets,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Bell,
        Island::Status,
        Island::Quick,
        Island::Lang,
        Island::Tray,
        Island::Widgets,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
    ];
    /// The pill and the apps (with Start) are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub access: Access,
    pub live: Live,
    pub island: IslandCfg,
    pub notices: Notices,
    pub music: Music,
    pub mic: Mic,
    pub widgets: crate::widgets::WidgetsCfg,
    pub clip: ClipCfg,
    pub shelf: ShelfCfg,
    pub phone: PhoneCfg,
    pub tiles: TilesCfg,
    /// Shortcut id → keys, such as `win+shift+s`. Empty means cleared; missing means the default.
    pub keys: BTreeMap<String, String>,
    /// Settings of the registry that have no field of their own yet, by id.
    pub more: BTreeMap<String, toml::Value>,
}

/// What the island tells for a moment, and what it follows while it goes on (prompt 06).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notices {
    pub brightness: bool,
    /// Charging, unplugged, and the two limits below (I12).
    pub battery: bool,
    /// Percent: the first word that the battery runs low, and the second.
    pub low: u32,
    pub very_low: u32,
    /// Windows' estimate of the time left, when it has one (I22).
    pub battery_time: bool,
    pub bluetooth: bool,
    pub locks: bool,
    /// "Copied", without what (P11).
    pub copied: bool,
    pub downloads: bool,
    /// Hide the volume and brightness pop-ups of Windows (I10).
    pub hide_popups: bool,
    pub reveal: Reveal,
    /// By app id, where it differs from `reveal`.
    pub reveal_by_app: BTreeMap<String, Reveal>,
    /// The list of what the island said stays over a restart (P4).
    pub keep_history: bool,
    /// Clock times instead of "22 min ago" (P5).
    pub clock_times: bool,
    /// A dot in the island while a program uses the microphone, the camera or captures the screen (I16).
    pub dot: bool,
    /// Programs that never light it: file names such as `zoom.exe`, or app ids (I17).
    pub dot_ignore: Vec<String>,
}
impl Default for Notices {
    fn default() -> Self {
        Self {
            brightness: true,
            battery: true,
            low: 20,
            very_low: 10,
            battery_time: true,
            bluetooth: true,
            locks: true,
            copied: false,
            downloads: true,
            hide_popups: false,
            reveal: Reveal::All,
            reveal_by_app: BTreeMap::new(),
            keep_history: false,
            clock_times: false,
            dot: true,
            dot_ignore: vec![],
        }
    }
}
impl Notices {
    /// How much a notification of that app shows.
    pub fn reveal_for(&self, app: &str) -> Reveal {
        self.reveal_by_app.get(app).copied().unwrap_or(self.reveal)
    }
    /// Whether a program (a path or an app id) may light the dot.
    pub fn lights_dot(&self, program: &str) -> bool {
        let p = program.to_lowercase();
        let file = p.rsplit(['\\', '/']).next().unwrap_or(&p);
        !self.dot_ignore.iter().any(|i| {
            let i = i.to_lowercase();
            i == p || i == file
        })
    }
}

/// The music card, its lyrics and which apps it follows (prompt 07).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Music {
    pub visualizer: Visualizer,
    pub progress: Progress,
    pub back: MusicBack,
    /// Title, and artist if there is room, in the resting island (I19).
    pub song_title: bool,
    pub from: MusicFrom,
    /// Player ids meant by `from`.
    pub apps: Vec<String>,
    /// Synced lyrics from LRCLIB (I18). Off until switched on, and asked about once.
    pub lyrics: bool,
    /// The user read what is sent and said yes.
    pub lyrics_agreed: bool,
    /// The line being sung also on the resting island.
    pub lyrics_resting: bool,
    /// Behind the lyrics window (I20): the blurred cover, or the island's surface.
    pub lyrics_back: MusicBack,
    /// The lyrics window stays above other windows.
    pub lyrics_pinned: bool,
    /// Seconds; positive shows lines sooner. In steps of 0.1.
    pub lyrics_offset: f32,
    /// Per player id, added to `lyrics_offset`.
    pub lyrics_offsets: BTreeMap<String, f32>,
}
impl Default for Music {
    fn default() -> Self {
        Self {
            visualizer: Visualizer::Bars,
            progress: Progress::Wave,
            back: MusicBack::Cover,
            song_title: false,
            from: MusicFrom::All,
            apps: vec![],
            lyrics: false,
            lyrics_agreed: false,
            lyrics_resting: false,
            lyrics_back: MusicBack::Cover,
            lyrics_pinned: false,
            lyrics_offset: 0.0,
            lyrics_offsets: BTreeMap::new(),
        }
    }
}

/// The microphone key and what the island says about it (I25).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mic {
    /// The key mutes the default microphone for every app, and the island shows it.
    pub key: bool,
    /// The key mutes every microphone, not only the default one.
    pub all: bool,
    /// While an app uses the microphone, the island shows for how long, with a mute button.
    pub call_timer: bool,
}
impl Default for Mic {
    fn default() -> Self {
        Self { key: true, all: false, call_timer: false }
    }
}

/// The island on its own (prompt 05). With `alone` off it is the pill in the middle of the bar, as before.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IslandCfg {
    /// On its own, away from the bar. Lite keeps it in the bar.
    pub alone: bool,
    pub position: Spot,
    pub shape: Shape,
    /// Distance from the edge, in units of the interface (A2).
    pub gap: f32,
    /// Distance from the corner for left and right (I2).
    pub corner_gap: f32,
    /// Height on a side, 0 – 100 % (I3).
    pub side_height: f32,
    pub screen: Screens,
    /// The device name of the chosen screen.
    pub chosen: String,
    /// Nothing on the screen until the pointer rests on the edge (I5).
    pub autohide: bool,
    /// While music or a video plays, the resting island stays in sight, also over a maximised window.
    pub show_playing: bool,
    /// Resting the pointer opens the island; otherwise only a click does.
    pub open_hover: bool,
    /// Milliseconds the pointer rests on the island before it opens (I6).
    pub open_delay: f32,
    pub reverse_wheel: bool,
    /// Size of the open island, 80 – 140 % (A6).
    pub open_size: f32,
    pub resting: Resting,
    /// Which animal, when it rests with the pet.
    pub pet: PetKind,
    /// Up to three numbers beside what the resting island shows.
    pub stats: Vec<Stat>,
    pub over_max: OverMax,
    /// `program.exe=hide`, `program.exe=line` or `program.exe=usual`.
    pub rules: Vec<String>,
    pub first_tab: FirstTab,
    pub last_tab: CardTab,
    /// The tabs that are on, in their order.
    pub tabs: Vec<CardTab>,
    /// Which layout decision the file has seen; older files are moved to the current one once.
    pub layout: u32,
}
impl Default for IslandCfg {
    fn default() -> Self {
        Self {
            alone: true,
            position: Spot::Centre,
            shape: Shape::Island,
            gap: 6.0,
            corner_gap: 24.0,
            side_height: 50.0,
            screen: Screens::Main,
            chosen: String::new(),
            autohide: false,
            show_playing: true,
            open_hover: false,
            open_delay: 150.0,
            reverse_wheel: false,
            open_size: 100.0,
            resting: Resting::Clock,
            pet: PetKind::Hedgehog,
            stats: vec![Stat::Cpu, Stat::Memory, Stat::Disk],
            over_max: OverMax::Line,
            rules: vec![],
            first_tab: FirstTab::Last,
            last_tab: CardTab::Music,
            tabs: CardTab::ALL.to_vec(),
            layout: IslandCfg::LAYOUT,
        }
    }
}
impl IslandCfg {
    /// The current layout decision: the island on its own at the top centre, stats in the island, the stat
    /// pills and the bar's song and timer off (1); the clock island split into its parts (2).
    pub const LAYOUT: u32 = 2;
}

/// The live wallpaper.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    pub on: bool,
    /// The library: videos where they are. Files are never copied or moved.
    pub videos: Vec<String>,
    /// The video on every screen, or on those without one of their own when `same` is off.
    pub video: String,
    pub same: bool,
    /// `screen=path` for screens with their own video when `same` is off; the screen is its device name.
    pub screens: Vec<String>,
    pub fit: crate::video::Fit,
    /// Frames a second at most: 30 or 60.
    pub fps: u32,
    /// Pause while on battery.
    pub battery: bool,
    pub colours: crate::video::Colours,
    /// The user agreed that a still picture replaces their slideshow or Spotlight while this is on.
    pub replace: bool,
    /// The user agreed to play although the graphics card cannot decode the video.
    pub software: bool,
}
impl Default for Live {
    fn default() -> Self {
        Self {
            on: false,
            videos: vec![],
            video: String::new(),
            same: true,
            screens: vec![],
            fit: crate::video::Fit::Fill,
            fps: 30,
            battery: true,
            colours: Default::default(),
            replace: false,
            software: false,
        }
    }
}
impl Live {
    /// The video for one screen, empty for none.
    pub fn video_for(&self, screen: &str) -> &str {
        if !self.same {
            if let Some(v) = self.screens.iter().filter_map(|l| l.split_once('=')).find(|(k, v)| *k == screen && !v.is_empty()).map(|(_, v)| v) {
                return v;
            }
        }
        &self.video
    }
    /// Give one screen its own video, or none (empty) to show the common one.
    pub fn set_screen(&mut self, screen: &str, video: &str) {
        self.screens.retain(|l| l.split_once('=').is_none_or(|(k, _)| k != screen));
        if !video.is_empty() {
            self.screens.push(format!("{screen}={video}"));
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Access {
    /// Percent; 0 follows the text size of Windows.
    pub text: u32,
    pub contrast: Follow,
    /// `On` reduces motion.
    pub motion: Follow,
    /// Notices stay twice as long.
    pub longer: bool,
}
impl Default for Access {
    fn default() -> Self {
        Self { text: 0, contrast: Follow::Windows, motion: Follow::Windows, longer: false }
    }
}
impl Access {
    pub const TEXT: [u32; 8] = [0, 90, 100, 110, 125, 150, 175, 200];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub name: String,
    /// Only read, from older files: `scale` took its place.
    #[serde(skip_serializing)]
    pub size: Size,
    /// The size of everything, 0.7 – 1.6.
    pub scale: f32,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub alt_tab_style: SwitchStyle,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
    /// Start when Windows starts. Windows keeps the truth; this follows it.
    pub autostart: bool,
    pub tier: Tier,
    /// While on battery, lower what costs to what Lite allows (`modes::on_battery`).
    pub lite_battery: bool,
    /// Show the island in the settings.
    pub preview: bool,
    /// The settings page that was open last.
    pub last_page: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    /// Only read, from older files: `surface` took its place.
    #[serde(skip_serializing)]
    pub glass: Glass,
    /// An id from `surface::ALL`, for the island and, unless they have their own, the bar and the panels.
    pub surface: String,
    /// The bar's own surface; empty is the same as the island's.
    pub surface_bar: String,
    /// The panels' own surface; empty is the same as the island's.
    pub surface_panels: String,
    /// 0.3 (least) – 0.95 (nearly solid). Each surface keeps text readable even at the least.
    pub tint: f32,
    /// How strongly live glass blurs, 1 (Windows' own blur) – 3.
    pub blur: f32,
    /// How colourful blurred glass is, 0.5 – 1.5.
    pub saturation: f32,
    /// How bright the rim is, 0 – 2.
    pub rim: f32,
    /// Corners from square (0) to fully round (1), for islands, cards, drawers and the bar.
    pub corners: f32,
    pub rate: Rate,
    /// Only read, from older files: `bar.covered` took its place.
    #[serde(skip_serializing)]
    pub bar_solid: Option<bool>,
    /// Glass over a live wallpaper uses its still picture instead of blurring every frame.
    pub video_still: bool,
    /// Leave the island out of screenshots and recordings.
    pub hide_capture: bool,
    /// Liquid glass shows in recordings: frosted glass takes its place there.
    pub liquid_recordings: bool,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    /// Only read, from older files: `autohide` and `covered` took its place.
    #[serde(skip_serializing)]
    pub hide: Option<Hide>,
    /// Hides when not in use; touching the edge brings it back (T6).
    pub autohide: bool,
    /// What it does while a window is maximised or reaches it (T7, T24).
    pub covered: Covered,
    pub style: BarStyle,
    pub speed: BarSpeed,
    /// Only Start and the apps; the other parts keep their switches (T12).
    pub minimal: bool,
    /// Only hide the Windows taskbar and show none of ours (T22). Needs the island on its own.
    pub windows_only: bool,
    /// Hide while the island is upright on a side (T23).
    pub side_hides: bool,
    /// The battery's charge as a number beside its icon (T9).
    pub battery_percent: bool,
    /// Live pictures of an app's windows while pointing at it (T14).
    pub previews: bool,
    /// The keyboard language, with two or more (T17).
    pub language: bool,
    /// How much an icon grows under the pointer, 100 – 200 % (T18).
    pub grow: f32,
    /// Up to three, in their order (T19).
    pub widgets: Vec<BarWidget>,
    /// The GIF widget's picture.
    pub gif: String,
    /// A YouTube channel id for the followers and views widgets.
    pub youtube: String,
    /// The user's own YouTube API key, encrypted for this Windows account, as hex.
    pub youtube_key: String,
    /// A key just typed in, until the shell has encrypted it into `youtube_key`. Never written to the file.
    #[serde(skip)]
    pub youtube_key_new: String,
    pub tray: TrayShows,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    /// Start, menus and hidden icons rise out of the bar like a drop (T10).
    pub drop: bool,
    /// A window put away from the bar pours into its button (T11). Only while Windows itself does not animate it.
    pub pour: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned: `guid:…`, or what `tray_key` says.
    pub tray_pins: Vec<String>,
    /// The song and the timer as parts of the bar (T13). Off while the island is on its own; the island shows them.
    pub song: bool,
    pub timer: bool,
}

/// How a tray icon without a GUID is remembered: by its owner, such as `app:chat`, and the number it has there. Some
/// programs take the handle of a window or an address in memory for that number, and have another one after every start.
/// Nobody counts that far, so a large number is left out.
pub fn tray_key(owner: &str, number: u32) -> String {
    if number > 0xFFFF {
        format!("{owner}:any")
    } else {
        format!("{owner}:{number}")
    }
}
/// The same for one that was written down with such a number.
fn lasting(key: &str) -> String {
    let named = !key.starts_with("guid:");
    key.rsplit_once(':').filter(|_| named).and_then(|(owner, n)| Some(tray_key(owner, n.parse().ok()?))).unwrap_or_else(|| key.into())
}

impl Bar {
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            crate::taskbar::put(&mut self.order, Island::Tray);
        }
    }
    /// When the bar leaves by itself.
    pub fn hide(&self) -> Hide {
        match (self.autohide, self.covered) {
            (true, _) => Hide::Always,
            (_, Covered::Hide) => Hide::Covered,
            _ => Hide::Never,
        }
    }
    /// It turns nearly solid while a window reaches it.
    pub fn solid(&self) -> bool {
        !self.autohide && self.covered == Covered::Solid
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
    /// The town follows where this PC is, by Windows' location service.
    pub auto: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            name: String::new(),
            size: Size::Normal,
            scale: 1.0,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            alt_tab_style: SwitchStyle::Grid,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
            autostart: false,
            tier: Tier::Balanced,
            lite_battery: true,
            preview: true,
            last_page: String::new(),
        }
    }
}
impl Look {
    /// The surface of one part: its own, or the island's.
    pub fn surface_of(&self, part: crate::surface::Part) -> &'static crate::surface::Surface {
        use crate::surface::{get, Part};
        let own = match part {
            Part::Island => "",
            Part::Bar => &self.surface_bar,
            Part::Panels => &self.surface_panels,
        };
        get(if own.is_empty() { &self.surface } else { own })
    }
    /// The tint setting as 0 (least) – 1 (most).
    pub fn tint01(&self) -> f32 {
        ((self.tint - 0.3) / 0.65).clamp(0.0, 1.0)
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            surface: "frosted".into(),
            surface_bar: String::new(),
            surface_panels: String::new(),
            tint: 0.62,
            blur: 1.0,
            saturation: 1.0,
            rim: 1.0,
            corners: 1.0,
            rate: Rate::Balanced,
            bar_solid: None,
            video_still: true,
            hide_capture: false,
            liquid_recordings: false,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        Self {
            edge: Edge::Bottom,
            order: crate::taskbar::ORDER.to_vec(),
            all_screens: true,
            apps_on: AppsOn::Windows,
            floating_panels: false,
            hide: None,
            autohide: false,
            covered: Covered::Solid,
            style: BarStyle::Islands,
            speed: BarSpeed::Normal,
            minimal: false,
            windows_only: false,
            side_hides: false,
            battery_percent: false,
            previews: true,
            language: true,
            grow: 140.0,
            widgets: vec![],
            gif: String::new(),
            youtube: String::new(),
            youtube_key: String::new(),
            youtube_key_new: String::new(),
            tray: TrayShows::Chosen,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            drop: true,
            pour: false,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
            song: false,
            timer: false,
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius, auto: false }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 5, agents: Agents::All, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
/// What the clipboard history keeps (P10). Whether it keeps anything at all is `feeds.clipboard`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipCfg {
    /// How many things besides pictures; pictures get two fifths of it. Pinned ones do not count.
    pub count: u32,
    /// Days before a thing is forgotten; 0 keeps it until it falls out.
    pub days: u32,
    pub pictures: bool,
    /// Everything not pinned is forgotten when Hyalo ends.
    pub forget_at_exit: bool,
    /// Program files, such as `keepass.exe`, whose copies are never read.
    pub ignore: Vec<String>,
}
impl Default for ClipCfg {
    fn default() -> Self {
        Self { count: 150, days: 0, pictures: true, forget_at_exit: false, ignore: vec![] }
    }
}
impl ClipCfg {
    /// Copies of this program are not read. `program` is a path or a file name.
    pub fn ignores(&self, program: &str) -> bool {
        let name = program.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
        !name.is_empty() && self.ignore.iter().any(|i| i.to_lowercase() == name)
    }
}

/// Files kept on the island (P6, P7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShelfCfg {
    pub on: bool,
    /// What is on the shelf is still there after Hyalo starts again.
    pub keep: bool,
    /// New screenshots and screen recordings that Windows saves land on the shelf.
    pub shots: bool,
}
impl Default for ShelfCfg {
    fn default() -> Self {
        Self { on: true, keep: true, shots: true }
    }
}

/// Live tiles and agents (prompt 12).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TilesCfg {
    /// Scripts and builds may show tiles (D5): the pipe is open.
    pub on: bool,
    /// The Agents tab of the open island (D6).
    pub tab: bool,
    /// A notice when an agent finishes its turn (D2).
    pub finished: bool,
    /// Prompts, commands and files an agent names are shown, and kept while it runs.
    pub say: bool,
    /// Agents of one's own that are heard, by name (D4).
    pub own: Vec<String>,
    /// How long a finished tile stays.
    pub done_seconds: u32,
    /// Without news, grey after…
    pub grey_minutes: u32,
    /// …and gone after.
    pub leave_minutes: u32,
}
impl Default for TilesCfg {
    fn default() -> Self {
        Self { on: true, tab: true, finished: true, say: false, own: vec![], done_seconds: 8, grey_minutes: 10, leave_minutes: 60 }
    }
}
impl TilesCfg {
    pub fn times(&self) -> crate::tiles::Times {
        let grey = self.grey_minutes.clamp(1, 120) as u64 * 60_000;
        crate::tiles::Times { done: self.done_seconds.clamp(2, 120) as u64 * 1000, grey, leave: (self.leave_minutes.clamp(5, 24 * 60) as u64 * 60_000).max(grey) }
    }
}

/// Sending files to the phone and back over the own network (P8, P9).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneCfg {
    pub on: bool,
    /// The last copied texts on the phone page.
    pub texts: bool,
    /// The largest file the phone may send, in megabytes.
    pub max_mb: u32,
    /// The note about Windows Firewall was shown once.
    pub told: bool,
}
impl Default for PhoneCfg {
    fn default() -> Self {
        Self { on: false, texts: false, max_mb: 4096, told: false }
    }
}

impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest. A list only loses the entries that do not.
            let one = |k: &str, v: &toml::Value| toml::Value::Table(toml::Table::from_iter([(k.to_string(), v.clone())]));
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let fits = |v: &toml::Value| one(key, v).try_into::<T>().is_ok();
                let mut val = val.clone();
                if !fits(&val) {
                    match &mut val {
                        toml::Value::Array(a) => a.retain(|x| fits(&toml::Value::Array(vec![x.clone()]))),
                        toml::Value::Table(t) => t.retain(|k, x| fits(&one(k, x))),
                        _ => continue,
                    }
                    // With nothing left it says nothing.
                    if val.as_array().is_some_and(|a| a.is_empty()) || !fits(&val) {
                        continue;
                    }
                }
                good.insert(key.clone(), val);
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            access: section(&t, "access"),
            live: section(&t, "live"),
            island: section(&t, "island"),
            notices: section(&t, "notices"),
            music: section(&t, "music"),
            mic: section(&t, "mic"),
            widgets: section(&t, "widgets"),
            clip: section(&t, "clip"),
            shelf: section(&t, "shelf"),
            phone: section(&t, "phone"),
            tiles: section(&t, "tiles"),
            keys: section(&t, "keys"),
            more: section(&t, "more"),
        };
        // Older files had a kind of glass and a size in steps.
        let has = |sec: &str, k: &str| t.get(sec).and_then(|v| v.as_table()).is_some_and(|v| v.contains_key(k));
        if !has("look", "surface") {
            c.look.surface = match (c.look.glass, c.look.theme) {
                (Glass::Live, _) => "frosted",
                (Glass::Wallpaper, _) => "wallpaper",
                (Glass::Solid, Theme::Light) => "white",
                (Glass::Solid, _) => "black",
            }
            .into();
        }
        if !has("general", "scale") {
            c.general.scale = c.general.size.factor();
        }
        if !t.is_empty() && !has("island", "layout") {
            c.island.layout = 0;
        }
        // Older files had one choice for hiding, and the solid bar among the looks.
        if let Some(h) = c.bar.hide.take() {
            c.bar.autohide = h == Hide::Always;
            if h == Hide::Covered {
                c.bar.covered = Covered::Hide;
            }
        }
        if c.look.bar_solid.take() == Some(false) && c.bar.covered == Covered::Solid {
            c.bar.covered = Covered::Stay;
        }
        crate::island::migrate(&mut c);
        c.repair();
        c
    }
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        // The song and the timer come and go by themselves; they never stand in the order.
        self.bar.order.retain(|i| seen.insert(*i) && !matches!(i, Island::Song | Island::Timer));
        for must in [Island::Pill, Island::Apps] {
            crate::taskbar::put(&mut self.bar.order, must);
        }
        let mut seen = std::collections::HashSet::new();
        self.bar.tray_pins = self.bar.tray_pins.iter().map(|k| lasting(k)).filter(|k| seen.insert(k.clone())).collect();
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        let fit = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.bar.grow = fit(self.bar.grow, 100.0, 200.0, 140.0).round();
        let mut seen = std::collections::HashSet::new();
        self.bar.widgets.retain(|w| seen.insert(*w));
        self.bar.widgets.truncate(crate::taskbar::WIDGETS);
        self.look.blur = fit(self.look.blur, 1.0, 3.0, 1.0);
        self.look.saturation = fit(self.look.saturation, 0.5, 1.5, 1.0);
        self.look.rim = fit(self.look.rim, 0.0, 2.0, 1.0);
        self.look.corners = fit(self.look.corners, 0.0, 1.0, 1.0);
        self.general.scale = fit(self.general.scale, 0.7, 1.6, 1.0);
        // Lyrics move in tenths of a second, at most ten seconds either way.
        let tenth = |v: f32| (fit(v, -10.0, 10.0, 0.0) * 10.0).round() / 10.0;
        self.music.lyrics_offset = tenth(self.music.lyrics_offset);
        for v in self.music.lyrics_offsets.values_mut() {
            *v = tenth(*v);
        }
        self.music.lyrics_offsets.retain(|k, v| !k.trim().is_empty() && *v != 0.0);
        if crate::surface::find(&self.look.surface).is_none() {
            self.look.surface = "frosted".into();
        }
        for s in [&mut self.look.surface_bar, &mut self.look.surface_panels] {
            if crate::surface::find(s).is_none() {
                s.clear();
            }
        }
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
        if self.access.text != 0 {
            self.access.text = self.access.text.clamp(90, 200);
        }
        self.live.fps = if self.live.fps > 30 { 60 } else { 30 };
        let i = &mut self.island;
        i.gap = fit(i.gap, 0.0, 24.0, 6.0);
        i.corner_gap = fit(i.corner_gap, 0.0, 200.0, 24.0);
        i.side_height = fit(i.side_height, 0.0, 100.0, 50.0);
        i.open_delay = fit(i.open_delay, 0.0, 800.0, 150.0);
        i.open_size = fit(i.open_size, 80.0, 140.0, 100.0);
        let mut seen = std::collections::HashSet::new();
        i.stats.retain(|s| seen.insert(*s));
        i.stats.truncate(3);
        let mut seen = std::collections::HashSet::new();
        i.tabs.retain(|s| seen.insert(*s));
        self.widgets.repair();
        self.live.colours = self.live.colours.clamped();
        let mut seen = std::collections::HashSet::new();
        self.live.videos.retain(|v| !v.is_empty() && seen.insert(v.to_lowercase()));
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        let c = Config::parse(&t);
        match t.parse::<toml::Table>() {
            // A slip made by hand would otherwise be lost for good with the next change.
            Err(_) => drop(std::fs::copy(path, path.with_extension("broken.toml"))),
            // Written by a newer version, which may come back: what it knew and we do not would be lost the same way.
            Ok(all) if c.is_strange(&all) => drop(std::fs::copy(path, path.with_extension("newer.toml"))),
            Ok(_) => {}
        }
        c
    }
    /// Are there sections or settings in the file that this version does not have?
    fn is_strange(&self, all: &toml::Table) -> bool {
        let Ok(own) = toml::Table::try_from(self) else { return false };
        all.iter().any(|(k, v)| match (own.get(k), v) {
            (Some(toml::Value::Table(o)), toml::Value::Table(t)) => k != "more" && t.keys().any(|x| !o.contains_key(x)),
            (o, _) => o.is_none(),
        })
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_text_makes_everything_grow_as_far_as_it_fits() {
        assert_eq!(growth(1.0, 1.0, 1080.0), 1.0);
        assert_eq!(growth(1.0, 1.25, 1080.0), 1.25);
        assert_eq!(growth(1.0, 2.0, 1080.0), 1.6);
        assert_eq!(growth(1.0, 2.0, 720.0), 1.125, "a small screen has less room");
        assert_eq!(growth(1.4, 1.5, 720.0), 1.4, "what was chosen stays");
        assert_eq!(growth(0.7, 0.9, 1080.0), 0.7);
        assert_eq!(growth(1.0, 2.0, 100.0), 1.0);
    }
    #[test]
    fn motion_is_spared_when_asked_and_on_battery() {
        assert!(Rate::Saver.spares(false) && Rate::Saver.spares(true));
        assert!(!Rate::Balanced.spares(false) && Rate::Balanced.spares(true));
        assert!(!Rate::Full.spares(true));
    }
    #[test]
    fn settings_of_a_newer_version_are_kept_beside() {
        let d = std::env::temp_dir().join(format!("hyalo-newer-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (f, beside) = (d.join("config.toml"), d.join("config.newer.toml"));
        Config::default().save(&f).unwrap();
        Config::load(&f);
        assert!(!beside.exists(), "nothing strange in our own");
        let new = "[holograms]\non = true\n[look]\nplasma = 3\n";
        std::fs::write(&f, new).unwrap();
        assert_eq!(Config::load(&f), Config::parse(new));
        assert_eq!(std::fs::read_to_string(&beside).unwrap(), new);
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn a_tray_icon_is_known_again_after_a_restart() {
        assert_eq!(tray_key("app:chat", 1), "app:chat:1");
        assert_eq!(tray_key("app:chat", 0xFFFF), "app:chat:65535");
        assert_eq!(tray_key("app:synth", 0x000A_04D2), tray_key("app:synth", 0x0021_0B3C), "the handle of a window");
        // What earlier versions have written down, with a number for every start.
        let c = Config::parse("[bar]\ntray_pins = [\"app:synth:656594\", \"app:chat:1\", \"guid:00000000000000000000000000656594\", \"app:synth:2165564\"]\n");
        assert_eq!(c.bar.tray_pins, ["app:synth:any", "app:chat:1", "guid:00000000000000000000000000656594"]);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[island]\nlayout = 2\n[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Status, Island::Tray]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.retain(|i| *i != Island::Tray);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order, [Island::Pill, Island::Apps, Island::Status, Island::Tray]);
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn one_unknown_entry_does_not_cost_the_list() {
        // An island of a newer version, after going back to this one.
        let c = Config::parse("[island]\nlayout = 2\n[bar]\norder = [\"tray\", \"status\", \"from-tomorrow\", \"apps\", \"pill\"]\npins = [\"a\", 7, \"b\"]\n");
        assert_eq!(c.bar.order, [Island::Tray, Island::Status, Island::Apps, Island::Pill]);
        assert_eq!(c.bar.pins, Some(vec!["a".into(), "b".into()]));
        let c = Config::parse("[ai.accounts]\nclaude = \"hidden\"\ncodex = \"somewhere\"\n");
        assert_eq!(c.ai.accounts, BTreeMap::from([("claude".into(), Seat::Hidden)]));
        // Nothing in it makes sense, or it is only whole with all its parts.
        assert_eq!(Config::parse("[bar]\norder = [\"x\", 1]\n").bar.order, Bar::default().order);
        assert_eq!(Config::parse("[weather.town]\nname = \"Rome\"\nregion = \"\"\nlat = \"x\"\nlon = 1.0\n").weather.town, None);
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("hyalo-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
