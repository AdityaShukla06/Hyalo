//! Widgets: what each one is, where its copies are, which data they need and when they change next.
//!
//! One widget is one entry of [`SPECS`] here and one drawing function in the shell. The same widget works on the
//! island card and on the desktop. A copy has its own size, look and options, so there can be several clocks for
//! several cities. Nothing here starts anything: the shell asks [`topics`] what the widgets that can be seen need,
//! and [`plan`] when the next of them changes.
use crate::rect;
use crate::Rect;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

macro_rules! kinds {
    ($($v:ident = $s:literal),+ $(,)?) => {
        /// Every widget there is.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum Kind { $($v),+ }
        impl Kind {
            pub const ALL: &'static [Kind] = &[$(Kind::$v),+];
            /// A stable name, for the settings file and for `--render`.
            pub fn key(self) -> &'static str {
                match self { $(Kind::$v => $s),+ }
            }
            pub fn from_key(k: &str) -> Option<Kind> {
                match k { $($s => Some(Kind::$v),)+ _ => None }
            }
        }
    };
}
kinds!(
    DayClock = "day-clock",
    Today = "today",
    Focus = "focus",
    Weather = "weather",
    Stats = "stats",
    Clock = "clock",
    Todo = "todo",
    Photo = "photo",
    Analogue = "analogue",
    Text = "text",
    Note = "note",
    Countdown = "countdown",
    Calc = "calc",
    Currency = "currency",
    Website = "website",
    Ping = "ping",
    PlayTime = "play-time",
    ScreenTime = "screen-time",
    Air = "air",
    SunMoon = "sun-moon",
    Progress = "progress",
    Cover = "cover",
    Record = "record",
    Visualizer = "visualizer",
    Screens = "screens",
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Size {
    S,
    #[default]
    M,
    L,
}
impl Size {
    pub const ALL: [Size; 3] = [Size::S, Size::M, Size::L];
    fn index(self) -> usize {
        self as usize
    }
    /// One step bigger or smaller, staying within the three.
    pub fn step(self, up: bool) -> Size {
        let i = self.index() as i32 + if up { 1 } else { -1 };
        Size::ALL[i.clamp(0, 2) as usize]
    }
    pub fn name(self) -> &'static str {
        match self {
            Size::S => "Small",
            Size::M => "Medium",
            Size::L => "Large",
        }
    }
}

/// How a copy on the desktop looks: a card of the current surface, or bare text on the wallpaper with a soft shadow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Look {
    #[default]
    Card,
    Bare,
}

/// Data a widget needs. The frame starts a source only while a widget that needs it can be seen, once for all.
pub mod topic {
    pub const STATS: u32 = 1;
    pub const WEATHER: u32 = 1 << 1;
    pub const AGENDA: u32 = 1 << 2;
    pub const TODO: u32 = 1 << 3;
    pub const TIMER: u32 = 1 << 4;
    pub const MEDIA: u32 = 1 << 5;
    /// The sound bands of the shared listener.
    pub const LEVELS: u32 = 1 << 6;
    pub const SCREEN_TIME: u32 = 1 << 7;
    pub const PHOTO: u32 = 1 << 8;
    pub const RATES: u32 = 1 << 9;
    pub const SITES: u32 = 1 << 10;
    pub const PING: u32 = 1 << 11;
    pub const AIR: u32 = 1 << 12;
    pub const SCREENS: u32 = 1 << 13;
    /// Time zones other than the local one.
    pub const ZONES: u32 = 1 << 14;
}

/// How often a widget changes by itself, apart from its data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Every {
    /// Only when its data says so.
    Event,
    Minute,
    Second,
}

/// Where a widget can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Places {
    pub island: bool,
    pub desk: bool,
}
const BOTH: Places = Places { island: true, desk: true };
const DESK: Places = Places { island: false, desk: true };

pub struct Spec {
    pub kind: Kind,
    /// The id of its switch in the settings registry.
    pub id: &'static str,
    /// English; the shell translates it.
    pub title: &'static str,
    pub desc: &'static str,
    /// Sizes in units of the interface: small, medium, large.
    pub sizes: [(f32, f32); 3],
    pub topics: u32,
    pub every: Every,
    pub online: bool,
    pub places: Places,
    pub parity: &'static str,
}

const SQUARE: [(f32, f32); 3] = [(164.0, 164.0), (344.0, 164.0), (344.0, 344.0)];
const WIDE: [(f32, f32); 3] = [(220.0, 110.0), (344.0, 164.0), (460.0, 220.0)];

use topic::*;
/// The table, in the order of the gallery.
pub static SPECS: &[Spec] = &[
    Spec {
        kind: Kind::DayClock,
        id: "widgets.day_clock",
        title: "Day clock",
        desc: "Large lettering with the time and the day, straight on the wallpaper. Five styles, any size and any colour.",
        sizes: [(300.0, 130.0), (460.0, 190.0), (680.0, 270.0)],
        topics: 0,
        every: Every::Minute,
        online: false,
        places: DESK,
        parity: "W1",
    },
    Spec {
        kind: Kind::Today,
        id: "widgets.today",
        title: "Today",
        desc: "The date, the week number, the week as a row and what is planned next.",
        sizes: SQUARE,
        topics: AGENDA,
        every: Every::Minute,
        online: false,
        places: BOTH,
        parity: "W2",
    },
    Spec {
        kind: Kind::Focus,
        id: "widgets.focus",
        title: "Focus timer",
        desc: "Work and break lengths, start, pause, a minute more or less. The same timer as the island.",
        sizes: SQUARE,
        topics: TIMER,
        every: Every::Event,
        online: false,
        places: BOTH,
        parity: "W3",
    },
    Spec {
        kind: Kind::Weather,
        id: "widgets.weather",
        title: "Weather",
        desc: "The weather of your town as a card, or as a line of plain text. Uses the weather the island already fetches.",
        sizes: SQUARE,
        topics: WEATHER,
        every: Every::Event,
        online: true,
        places: BOTH,
        parity: "W4",
    },
    Spec {
        kind: Kind::Stats,
        id: "widgets.stats",
        title: "System stats",
        desc: "Processor, graphics, memory and network, every two seconds while you can see it.",
        sizes: SQUARE,
        topics: STATS,
        every: Every::Event,
        online: false,
        places: BOTH,
        parity: "W5",
    },
    Spec {
        kind: Kind::Clock,
        id: "widgets.clock",
        title: "Clock",
        desc: "The time here and in a second city, with daylight saving from Windows' own time zone data.",
        sizes: WIDE,
        topics: ZONES,
        every: Every::Minute,
        online: false,
        places: BOTH,
        parity: "W6",
    },
    Spec {
        kind: Kind::Todo,
        id: "widgets.todo",
        title: "To-do",
        desc: "Add things and tick them off. The same list as on the island.",
        sizes: SQUARE,
        topics: TODO,
        every: Every::Event,
        online: false,
        places: BOTH,
        parity: "W7",
    },
    Spec {
        kind: Kind::Photo,
        id: "widgets.photo",
        title: "Photo",
        desc: "One picture, or a folder of them taking turns. The picture is loaded at the size it is shown.",
        sizes: SQUARE,
        topics: PHOTO,
        every: Every::Event,
        online: false,
        places: BOTH,
        parity: "W8",
    },
    Spec {
        kind: Kind::Analogue,
        id: "widgets.analogue",
        title: "Analogue clock",
        desc: "A clock with hands. On the desktop only the face, and no second hand unless you want one.",
        sizes: [(140.0, 140.0), (220.0, 220.0), (320.0, 320.0)],
        topics: 0,
        every: Every::Minute,
        online: false,
        places: BOTH,
        parity: "W9",
    },
    Spec {
        kind: Kind::Text,
        id: "widgets.text",
        title: "Own text",
        desc: "Your own words in one of a few decorative styles.",
        sizes: WIDE,
        topics: 0,
        every: Every::Event,
        online: false,
        places: BOTH,
        parity: "W10",
    },
    Spec {
        kind: Kind::Note,
        id: "widgets.note",
        title: "Note",
        desc: "Click and write. Saved as you type.",
        sizes: SQUARE,
        topics: 0,
        every: Every::Event,
        online: false,
        places: BOTH,
        parity: "W11",
    },
    Spec {
        kind: Kind::Countdown,
        id: "widgets.countdown",
        title: "Countdown",
        desc: "The days left until a date you name, and the hours on the last day.",
        sizes: WIDE,
        topics: 0,
        every: Every::Minute,
        online: false,
        places: BOTH,
        parity: "W12",
    },
    Spec {
        kind: Kind::Calc,
        id: "widgets.calc",
        title: "Calculator",
        desc: "Sums with percentages, and units of length, weight, temperature, data and time.",
        sizes: SQUARE,
        topics: 0,
        every: Every::Event,
        online: false,
        places: BOTH,
        parity: "W13",
    },
    Spec {
        kind: Kind::Currency,
        id: "widgets.currency",
        title: "Currency rates",
        desc: "Reference rates of the European Central Bank through Frankfurter, once a day, with the date they are from.",
        sizes: SQUARE,
        topics: RATES,
        every: Every::Event,
        online: true,
        places: BOTH,
        parity: "W14",
    },
    Spec {
        kind: Kind::Website,
        id: "widgets.website",
        title: "Website check",
        desc: "Whether the addresses you add answer, how fast, and since when. A small request every five minutes while you can see it.",
        sizes: SQUARE,
        topics: SITES,
        every: Every::Event,
        online: true,
        places: BOTH,
        parity: "W15",
    },
    Spec {
        kind: Kind::Ping,
        id: "widgets.ping",
        title: "Ping",
        desc: "Delay, jitter and loss to an address you choose, every two seconds while you can see it.",
        sizes: WIDE,
        topics: PING,
        every: Every::Event,
        online: true,
        places: BOTH,
        parity: "W16",
    },
    Spec {
        kind: Kind::PlayTime,
        id: "widgets.play_time",
        title: "Play time",
        desc: "How long you played today, from the screen time this PC already keeps and your list of games.",
        sizes: WIDE,
        topics: SCREEN_TIME,
        every: Every::Minute,
        online: false,
        places: BOTH,
        parity: "W17",
    },
    Spec {
        kind: Kind::ScreenTime,
        id: "widgets.screen_time",
        title: "Screen time",
        desc: "How long you used this PC today and on which apps. It stays on this PC.",
        sizes: SQUARE,
        topics: SCREEN_TIME,
        every: Every::Minute,
        online: false,
        places: BOTH,
        parity: "W18",
    },
    Spec {
        kind: Kind::Air,
        id: "widgets.air",
        title: "Air quality",
        desc: "The air quality index of your weather town from Open-Meteo, the US or the European one.",
        sizes: WIDE,
        topics: AIR,
        every: Every::Event,
        online: true,
        places: BOTH,
        parity: "W19",
    },
    Spec {
        kind: Kind::SunMoon,
        id: "widgets.sun_moon",
        title: "Sun and moon",
        desc: "Sunrise, sunset, the length of the day and the phase of the moon, worked out on this PC for your town.",
        sizes: WIDE,
        topics: 0,
        every: Every::Minute,
        online: false,
        places: BOTH,
        parity: "W20",
    },
    Spec {
        kind: Kind::Progress,
        id: "widgets.progress",
        title: "Progress",
        desc: "How much of the day, the week, the month and the year has gone by.",
        sizes: WIDE,
        topics: 0,
        every: Every::Minute,
        online: false,
        places: BOTH,
        parity: "W21",
    },
    Spec {
        kind: Kind::Cover,
        id: "widgets.cover",
        title: "Big cover",
        desc: "What is playing as a large cover, with the title, the place in the song and the controls on it.",
        sizes: [(200.0, 200.0), (300.0, 300.0), (420.0, 420.0)],
        topics: MEDIA,
        every: Every::Event,
        online: false,
        places: BOTH,
        parity: "W22",
    },
    Spec {
        kind: Kind::Record,
        id: "widgets.record",
        title: "Spinning record",
        desc: "The cover on a record that turns while music plays.",
        sizes: [(180.0, 180.0), (260.0, 260.0), (380.0, 380.0)],
        topics: MEDIA,
        every: Every::Event,
        online: false,
        places: BOTH,
        parity: "W23",
    },
    Spec {
        kind: Kind::Visualizer,
        id: "widgets.visualizer",
        title: "Visualizer",
        desc: "Bars, a line or a ring that move with the music, and fade out when it stops.",
        sizes: [(260.0, 90.0), (420.0, 140.0), (640.0, 200.0)],
        topics: MEDIA | LEVELS,
        every: Every::Event,
        online: false,
        places: DESK,
        parity: "W24",
    },
    Spec {
        kind: Kind::Screens,
        id: "widgets.screens",
        title: "Screens",
        desc: "The name, size, scaling and refresh rate of each screen.",
        sizes: SQUARE,
        topics: SCREENS,
        every: Every::Event,
        online: false,
        places: BOTH,
        parity: "W25",
    },
];

pub fn spec(k: Kind) -> &'static Spec {
    SPECS.iter().find(|s| s.kind == k).expect("every kind is in the table")
}

/// The corner of a screen a desktop widget keeps its distance to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Where a copy sits on the desktop: on which screen, and how far from its nearest corner, in units of the
/// interface. Units follow the scaling and a corner follows the resolution, so both changes keep it in place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    /// The device name of the screen, such as `\\.\DISPLAY1`.
    pub screen: String,
    pub corner: Corner,
    pub dx: f32,
    pub dy: f32,
}

/// One copy of a widget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    pub id: u32,
    pub kind: Kind,
    pub size: Size,
    pub look: Look,
    /// On the desktop, and where.
    pub desk: Option<Spot>,
    /// What the user chose for this copy; see the keys in [`opt`]. A value that does not fit falls back alone.
    pub opts: BTreeMap<String, String>,
}
impl Default for Widget {
    fn default() -> Self {
        Widget { id: 0, kind: Kind::Today, size: Size::M, look: Look::Card, desk: None, opts: BTreeMap::new() }
    }
}
impl Widget {
    pub fn get(&self, k: &str) -> &str {
        self.opts.get(k).map_or("", |s| s.as_str())
    }
    pub fn num(&self, k: &str, d: f32) -> f32 {
        self.opts.get(k).and_then(|s| s.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(d)
    }
    pub fn flag(&self, k: &str) -> bool {
        self.get(k) == "1"
    }
    pub fn set(&mut self, k: &str, v: &str) {
        if v.is_empty() {
            self.opts.remove(k);
        } else {
            self.opts.insert(k.into(), v.into());
        }
    }
    /// Its size in units of the interface.
    pub fn dims(&self) -> (f32, f32) {
        let s = spec(self.kind).sizes[self.size.index()];
        // The day clock's lettering can be any size in between too.
        if self.kind == Kind::DayClock {
            let k = self.num(opt::SCALE, 1.0).clamp(0.6, 1.6);
            return ((s.0 * k).round(), (s.1 * k).round());
        }
        s
    }
    /// How often it changes by itself, with its options.
    pub fn every(&self) -> Every {
        match self.kind {
            Kind::Analogue if self.flag(opt::SECONDS) => Every::Second,
            Kind::Clock if self.flag(opt::SECONDS) => Every::Second,
            k => spec(k).every,
        }
    }
    pub fn topics(&self) -> u32 {
        let t = spec(self.kind).topics;
        // A clock with only the local time needs no other zone.
        if self.kind == Kind::Clock && self.get(opt::ZONE).is_empty() {
            return t & !ZONES;
        }
        t
    }
}

/// The keys of the options of a copy.
pub mod opt {
    /// Day clock: one of the five styles.
    pub const STYLE: &str = "style";
    /// `#rrggbb`, or empty for the text colour of the surface.
    pub const COLOUR: &str = "colour";
    /// Day clock: size between the steps, 0.6–1.6.
    pub const SCALE: &str = "scale";
    /// Clock: the Windows id of the second time zone, and the name of its city.
    pub const ZONE: &str = "zone";
    pub const CITY: &str = "city";
    /// Clocks: show seconds.
    pub const SECONDS: &str = "seconds";
    /// Weather: `text` for one line of plain text.
    pub const PLAIN: &str = "plain";
    /// Photo: a picture or a folder.
    pub const PATH: &str = "path";
    /// Photo: minutes between pictures, at least five.
    pub const MINUTES: &str = "minutes";
    /// Own text, note: the words.
    pub const TEXT: &str = "text";
    /// Countdown: `yyyy-mm-dd` and a name.
    pub const DATE: &str = "date";
    pub const NAME: &str = "name";
    /// Currency: base and the others, such as `EUR` and `USD,INR,GBP`.
    pub const BASE: &str = "base";
    pub const QUOTES: &str = "quotes";
    /// Website check: addresses, one per line.
    pub const SITES: &str = "sites";
    /// Ping: the address.
    pub const HOST: &str = "host";
    /// Air quality: `us` or `eu`.
    pub const INDEX: &str = "index";
    /// Visualizer: `bars`, `line` or `ring`, and 16, 32 or 64 bands.
    pub const SHAPE: &str = "shape";
    pub const BANDS: &str = "bands";
    /// Focus: work and break minutes.
    pub const WORK: &str = "work";
    pub const BREAK: &str = "break";
}

/// The five styles of the day clock.
pub const DAY_STYLES: [(&str, &str); 5] = [("spaced", "Weekday and time"), ("day", "Large day number"), ("stacked", "Three lines"), ("outline", "Outlined"), ("digits", "Even digits")];

/// Most widgets on the island card at once.
pub const ISLAND_MAX: usize = 4;

/// The widgets of the settings file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetsCfg {
    pub items: Vec<Widget>,
    /// Copies on the island card, in their order.
    pub island: Vec<u32>,
    /// Kinds switched off: their copies wait and cost nothing.
    pub off: Vec<Kind>,
    /// The copies on the desktop are shown; off, they wait where they are.
    pub desktop: bool,
    /// Nothing on the desktop moves or changes size by accident.
    pub lock: bool,
    pub next: u32,
}
impl Default for WidgetsCfg {
    /// The island card starts with today, as it had before there were widgets.
    fn default() -> Self {
        WidgetsCfg { items: vec![Widget { id: 1, kind: Kind::Today, ..Default::default() }], island: vec![1], off: vec![], desktop: true, lock: false, next: 2 }
    }
}
impl WidgetsCfg {
    pub fn get(&self, id: u32) -> Option<&Widget> {
        self.items.iter().find(|c| c.id == id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Widget> {
        self.items.iter_mut().find(|c| c.id == id)
    }
    pub fn allowed(&self, k: Kind) -> bool {
        !self.off.contains(&k)
    }
    fn fresh(&mut self, kind: Kind) -> u32 {
        let id = self.next.max(self.items.iter().map(|c| c.id).max().unwrap_or(0) + 1);
        self.next = id + 1;
        let mut c = Widget { id, kind, ..Default::default() };
        // Lettering and a clock face look best straight on the wallpaper.
        if matches!(kind, Kind::DayClock | Kind::Analogue) {
            c.look = Look::Bare;
        }
        self.items.push(c);
        id
    }
    /// Put a new copy on the desktop, at a free place of that screen. Returns its id.
    pub fn add_desk(&mut self, kind: Kind, screen: &str, area: (f32, f32)) -> u32 {
        let id = self.fresh(kind);
        let taken: Vec<Rect> = self.on_screen(screen, area).into_iter().map(|(_, r)| r).collect();
        let c = self.get_mut(id).unwrap();
        let (w, h) = c.dims();
        let r = free_place((w, h), area, &taken);
        c.desk = Some(spot_of(r, screen, area));
        id
    }
    /// The copy of this kind on the island, or a new one there. `None` when the card is full.
    pub fn add_island(&mut self, kind: Kind) -> Option<u32> {
        if let Some(id) = self.island.iter().copied().find(|id| self.get(*id).is_some_and(|c| c.kind == kind)) {
            return Some(id);
        }
        if self.island.len() >= ISLAND_MAX {
            return None;
        }
        // A copy that is nowhere is used again.
        let spare = self.items.iter().find(|c| c.kind == kind && c.desk.is_none() && !self.island.contains(&c.id)).map(|c| c.id);
        let id = spare.unwrap_or_else(|| self.fresh(kind));
        self.island.push(id);
        Some(id)
    }
    pub fn off_island(&mut self, id: u32) {
        self.island.retain(|x| *x != id);
        self.tidy();
    }
    pub fn off_desk(&mut self, id: u32) {
        if let Some(c) = self.get_mut(id) {
            c.desk = None;
        }
        self.tidy();
    }
    /// Copies that are neither on the island nor on the desktop go, unless they hold words of the user's.
    pub fn tidy(&mut self) {
        let island = self.island.clone();
        self.items.retain(|c| c.desk.is_some() || island.contains(&c.id) || (c.kind == Kind::Note && !c.get(opt::TEXT).is_empty()));
        let ids: Vec<u32> = self.items.iter().map(|c| c.id).collect();
        self.island.retain(|id| ids.contains(id));
        self.island.truncate(ISLAND_MAX);
    }
    /// Move a copy on the island card from one place to another.
    pub fn reorder(&mut self, from: usize, to: usize) {
        if from < self.island.len() {
            let id = self.island.remove(from);
            self.island.insert(to.min(self.island.len()), id);
        }
    }
    /// The copies on the island that can be shown.
    pub fn island_copies(&self) -> Vec<&Widget> {
        self.island.iter().filter_map(|id| self.get(*id)).filter(|c| self.allowed(c.kind) && spec(c.kind).places.island).collect()
    }
    /// The copies on the desktop of one screen, with where they are.
    pub fn on_screen(&self, screen: &str, area: (f32, f32)) -> Vec<(u32, Rect)> {
        self.items
            .iter()
            .filter(|c| self.allowed(c.kind))
            .filter_map(|c| {
                let s = c.desk.as_ref().filter(|s| s.screen == screen)?;
                Some((c.id, place(s, c.dims(), area)))
            })
            .collect()
    }
    /// Is any copy on the desktop (of a screen that is there)?
    pub fn any_desk(&self, screens: &[&str]) -> bool {
        self.desktop && self.items.iter().any(|c| self.allowed(c.kind) && c.desk.as_ref().is_some_and(|s| screens.contains(&s.screen.as_str())))
    }
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.items.retain(|c| c.id != 0 && seen.insert(c.id));
        let mut seen = std::collections::HashSet::new();
        self.island.retain(|i| seen.insert(*i));
        let mut seen = std::collections::HashSet::new();
        self.off.retain(|k| seen.insert(*k));
        for c in &mut self.items {
            if let Some(s) = &mut c.desk {
                let fit = |v: f32| if v.is_finite() { v.clamp(0.0, 20_000.0) } else { 0.0 };
                (s.dx, s.dy) = (fit(s.dx), fit(s.dy));
            }
            if !spec(c.kind).places.desk {
                c.desk = None;
            }
        }
        let max = self.items.iter().map(|c| c.id).max().unwrap_or(0);
        self.next = self.next.max(max + 1);
        self.tidy();
    }
}

/// Where a copy is on a screen `area` units large. It stays wholly on the screen.
pub fn place(s: &Spot, (w, h): (f32, f32), (sw, sh): (f32, f32)) -> Rect {
    let (x, y) = match s.corner {
        Corner::TopLeft => (s.dx, s.dy),
        Corner::TopRight => (sw - w - s.dx, s.dy),
        Corner::BottomLeft => (s.dx, sh - h - s.dy),
        Corner::BottomRight => (sw - w - s.dx, sh - h - s.dy),
    };
    rect(x.clamp(0.0, (sw - w).max(0.0)).round(), y.clamp(0.0, (sh - h).max(0.0)).round(), w, h)
}
/// The other way: a place on a screen as a corner and a distance.
pub fn spot_of(r: Rect, screen: &str, (sw, sh): (f32, f32)) -> Spot {
    let right = r.cx() > sw / 2.0;
    let bottom = r.cy() > sh / 2.0;
    let corner = match (right, bottom) {
        (false, false) => Corner::TopLeft,
        (true, false) => Corner::TopRight,
        (false, true) => Corner::BottomLeft,
        (true, true) => Corner::BottomRight,
    };
    let dx = if right { sw - r.right() } else { r.x };
    let dy = if bottom { sh - r.bottom() } else { r.y };
    Spot { screen: screen.into(), corner, dx: dx.max(0.0).round(), dy: dy.max(0.0).round() }
}

/// Room left around widgets and at the edges of the screen.
pub const GAP: f32 = 16.0;
/// The grid of arrange mode.
pub const GRID: f32 = 24.0;
/// How close an edge must come to snap.
pub const REACH: f32 = 10.0;

/// The first free place for a new widget: down the right side of the screen, then the next column to the left.
pub fn free_place((w, h): (f32, f32), (sw, sh): (f32, f32), taken: &[Rect]) -> Rect {
    let mut x = sw - GAP * 3.0 - w;
    while x >= 0.0 {
        let mut y = GAP * 3.0;
        while y + h <= sh - GAP * 3.0 {
            let r = rect(x, y, w, h);
            match taken.iter().find(|t| overlaps(r, **t, GAP)) {
                None => return r,
                Some(t) => y = t.bottom() + GAP,
            }
        }
        x -= w.min(160.0);
    }
    rect((sw - w) / 2.0, (sh - h) / 2.0, w, h)
}
fn overlaps(a: Rect, b: Rect, gap: f32) -> bool {
    a.x < b.right() + gap && b.x < a.right() + gap && a.y < b.bottom() + gap && b.y < a.bottom() + gap
}

/// Snap a widget being moved: to the edges of the screen at the gap, to the edges of the others (side by side
/// with the gap between them, or lined up), and in arrange mode to the grid. Each axis snaps on its own.
pub fn snap(r: Rect, others: &[Rect], (sw, sh): (f32, f32), grid: bool) -> Rect {
    let axis = |pos: f32, len: f32, screen: f32, edges: &[(f32, f32)]| -> f32 {
        let mut best: Option<(f32, f32)> = None;
        let mut offer = |to: f32| {
            let d = (pos - to).abs();
            if d <= REACH && best.is_none_or(|b| d < b.0) {
                best = Some((d, to));
            }
        };
        offer(GAP);
        offer(screen - GAP - len);
        for (a, b) in edges {
            offer(*a);
            offer(b - len);
            offer(b + GAP);
            offer(a - GAP - len);
        }
        match best {
            Some((_, to)) => to,
            None if grid => (pos / GRID).round() * GRID,
            None => pos,
        }
    };
    // Only the others that are beside it on the other axis count, or a widget far away would pull.
    let xs: Vec<(f32, f32)> = others.iter().filter(|o| o.y < r.bottom() + GAP * 4.0 && r.y < o.bottom() + GAP * 4.0).map(|o| (o.x, o.right())).collect();
    let ys: Vec<(f32, f32)> = others.iter().filter(|o| o.x < r.right() + GAP * 4.0 && r.x < o.right() + GAP * 4.0).map(|o| (o.y, o.bottom())).collect();
    let x = axis(r.x, r.w, sw, &xs).clamp(0.0, (sw - r.w).max(0.0));
    let y = axis(r.y, r.h, sh, &ys).clamp(0.0, (sh - r.h).max(0.0));
    rect(x, y, r.w, r.h)
}

/// What the widgets that can be seen need.
pub fn topics<'a>(seen: impl IntoIterator<Item = &'a Widget>) -> u32 {
    seen.into_iter().fold(0, |t, c| t | c.topics())
}

/// How often a source is asked while a widget that needs it can be seen, in seconds. Slower on battery where
/// that makes no difference to anyone.
pub fn interval(t: u32, battery: bool) -> Option<f64> {
    Some(match t {
        STATS | PING => 2.0,
        SITES if battery => 900.0,
        SITES => 300.0,
        AIR => 3600.0,
        RATES => 6.0 * 3600.0,
        PHOTO => 300.0,
        _ => return None,
    })
}

/// When a clock that changes `every` so often shows something new, after `now` (seconds, local).
pub fn next_tick(now: f64, every: Every) -> Option<f64> {
    match every {
        Every::Event => None,
        Every::Minute => Some((now / 60.0).floor() * 60.0 + 60.0),
        Every::Second => Some(now.floor() + 1.0),
    }
}

/// The one wake-up for all widgets that can be seen: the earliest of their clocks and of their sources' next turn
/// (`due`, in the same seconds). Nothing when nothing will change by itself.
pub fn plan(now: f64, every: impl IntoIterator<Item = Every>, due: impl IntoIterator<Item = f64>) -> Option<f64> {
    every.into_iter().filter_map(|e| next_tick(now, e)).chain(due.into_iter().map(|d| d.max(now))).min_by(|a, b| a.total_cmp(b))
}

/// The days to a date and, on the last day, the hours. `now` is local seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    Days(i64),
    Hours(i64),
    Today,
    /// So many days ago.
    Past(i64),
}
pub fn left(to: crate::date::Date, now: i64) -> Left {
    let today = crate::date::Date::of(now);
    let days = to.days() - today.days();
    match days {
        d if d < 0 => Left::Past(-d),
        0 => Left::Today,
        // The last day before: the hours until midnight, rounded up so that a minute left is not zero hours.
        1 => Left::Hours(((to.at(0) - now) as f64 / 3600.0).ceil() as i64),
        d => Left::Days(d),
    }
}

/// How much of the day, the week, the month and the year has gone by, 0–1.
pub fn progress(now: i64, monday: bool) -> [f32; 4] {
    use crate::date::{Date, DAY};
    let d = Date::of(now);
    let sec = now.rem_euclid(DAY) as f64;
    let week = (d.days() - d.week_start(monday).days()) as f64;
    let first = Date::new(d.y, 1, 1);
    let year_len = (Date::new(d.y + 1, 1, 1).days() - first.days()) as f64;
    let year = (d.days() - first.days()) as f64;
    [
        sec / DAY as f64,
        (week * DAY as f64 + sec) / (7.0 * DAY as f64),
        ((d.d as f64 - 1.0) * DAY as f64 + sec) / (d.month_len() as f64 * DAY as f64),
        (year * DAY as f64 + sec) / (year_len * DAY as f64),
    ]
    .map(|v| v.clamp(0.0, 1.0) as f32)
}

/// The ISO week number of a date.
pub fn week_number(d: crate::date::Date) -> u32 {
    use crate::date::Date;
    // The Thursday of the same week decides the year.
    let thursday = d.add(3 - d.weekday() as i64);
    let first = Date::new(thursday.y, 1, 1);
    ((thursday.days() - first.days()) / 7 + 1) as u32
}

/// Delay, jitter and loss from the answers of a ping: each answer in milliseconds, or `None` for none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PingStats {
    pub delay: Option<f32>,
    pub jitter: Option<f32>,
    /// 0–1.
    pub loss: f32,
}
pub fn ping_stats(samples: &[Option<f32>]) -> PingStats {
    if samples.is_empty() {
        return PingStats::default();
    }
    let ok: Vec<f32> = samples.iter().flatten().copied().collect();
    let loss = 1.0 - ok.len() as f32 / samples.len() as f32;
    let delay = (!ok.is_empty()).then(|| ok.iter().sum::<f32>() / ok.len() as f32);
    // Jitter as the mean difference between answers one after another (RFC 3550 in spirit).
    let jitter = (ok.len() >= 2).then(|| ok.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / (ok.len() - 1) as f32);
    PingStats { delay, jitter, loss }
}

/// What a website check found last, and since when it has been that way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Site {
    pub url: String,
    /// `None` until asked once.
    pub up: Option<bool>,
    pub ms: Option<u32>,
    /// When it last went up or down, seconds since 1970.
    pub since: i64,
    /// The HTTP status, if there was an answer.
    pub code: Option<u16>,
}
impl Site {
    /// A new answer; `code` is `None` when nothing came back in time.
    pub fn heard(&mut self, code: Option<u16>, ms: Option<u32>, now: i64) {
        let up = code.is_some_and(|c| c < 500);
        if self.up != Some(up) {
            self.since = now;
        }
        (self.up, self.ms, self.code) = (Some(up), ms, code);
    }
}
/// The addresses of a website check, each made whole: `example.com` becomes `https://example.com/`.
pub fn sites(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in text.split(['\n', ',', ' ']).map(str::trim).filter(|l| !l.is_empty()) {
        let mut u = if l.starts_with("http://") || l.starts_with("https://") { l.to_string() } else { format!("https://{l}") };
        if u.matches('/').count() < 3 {
            u.push('/');
        }
        if !out.contains(&u) {
            out.push(u);
        }
    }
    out.truncate(8);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;

    #[test]
    fn every_kind_is_in_the_table_once_with_its_parity_row() {
        for (n, k) in Kind::ALL.iter().enumerate() {
            assert_eq!(SPECS.iter().filter(|s| s.kind == *k).count(), 1, "{k:?}");
            assert_eq!(Kind::from_key(k.key()), Some(*k));
            assert_eq!(spec(*k).parity, format!("W{}", n + 1));
        }
        assert_eq!(SPECS.len(), 25);
        for s in SPECS {
            assert!(s.sizes.windows(2).all(|w| w[0].0 <= w[1].0 && w[0].1 <= w[1].1), "{:?} grows with its size", s.kind);
            assert!(crate::features::find(s.id).is_some(), "{} is a setting", s.id);
        }
    }

    #[test]
    fn a_place_survives_another_resolution_and_scaling() {
        let screen = (1920.0, 1080.0);
        let r = rect(1500.0, 800.0, 344.0, 164.0);
        let s = spot_of(r, "D1", screen);
        assert_eq!((s.corner, s.dx, s.dy), (Corner::BottomRight, 76.0, 116.0));
        assert_eq!(place(&s, (344.0, 164.0), screen), r);
        // 2560×1440 at 100 %: the same distance from the same corner.
        let big = place(&s, (344.0, 164.0), (2560.0, 1440.0));
        assert_eq!((big.right(), big.bottom()), (2560.0 - 76.0, 1440.0 - 116.0));
        // 1920×1080 at 150 % is 1280×720 units: still in the corner, wholly on the screen.
        let small = place(&s, (344.0, 164.0), (1280.0, 720.0));
        assert_eq!((small.right(), small.bottom()), (1280.0 - 76.0, 720.0 - 116.0));
        // A screen too small for the distance keeps it on the screen.
        let tiny = place(&Spot { dx: 5000.0, ..s.clone() }, (344.0, 164.0), (800.0, 600.0));
        assert_eq!((tiny.x, tiny.bottom()), (0.0, 600.0 - 116.0));
        let tl = spot_of(rect(40.0, 30.0, 100.0, 100.0), "D1", screen);
        assert_eq!((tl.corner, tl.dx, tl.dy), (Corner::TopLeft, 40.0, 30.0));
    }

    #[test]
    fn snapping_meets_the_edges_the_others_and_the_grid() {
        let screen = (1920.0, 1080.0);
        // Near the left edge: to the gap.
        assert_eq!(snap(rect(20.0, 300.0, 100.0, 100.0), &[], screen, false).x, GAP);
        // Far from everything: where it is, or on the grid in arrange mode.
        let free = rect(503.0, 311.0, 100.0, 100.0);
        assert_eq!(snap(free, &[], screen, false), free);
        let g = snap(free, &[], screen, true);
        assert_eq!((g.x, g.y), (504.0, 312.0));
        // Beside another one: the gap between them, and the tops lined up.
        let other = rect(600.0, 300.0, 200.0, 200.0);
        let s = snap(rect(812.0, 306.0, 100.0, 100.0), &[other], screen, false);
        assert_eq!((s.x, s.y), (800.0 + GAP, 300.0));
        // One far below does not pull sideways.
        let low = rect(1000.0, 900.0, 100.0, 100.0);
        assert_eq!(snap(rect(1107.0, 100.0, 50.0, 50.0), &[low], screen, false).x, 1107.0);
        // Never off the screen.
        let edge = snap(rect(1900.0, 1070.0, 100.0, 100.0), &[], screen, true);
        assert!(edge.right() <= 1920.0 && edge.bottom() <= 1080.0);
    }

    #[test]
    fn a_new_widget_finds_room() {
        let screen = (1920.0, 1080.0);
        let a = free_place((300.0, 200.0), screen, &[]);
        assert_eq!((a.right(), a.y), (1920.0 - GAP * 3.0, GAP * 3.0));
        let b = free_place((300.0, 200.0), screen, &[a]);
        assert!(!overlaps(a, b, GAP - 0.1) && b.x == a.x && b.y > a.bottom());
        let mut c = WidgetsCfg::default();
        let one = c.add_desk(Kind::Clock, "D1", screen);
        let two = c.add_desk(Kind::Clock, "D1", screen);
        let r = c.on_screen("D1", screen);
        assert_eq!(r.len(), 2);
        assert!(!overlaps(r[0].1, r[1].1, 1.0) && one != two);
        assert!(c.on_screen("D2", screen).is_empty() && c.any_desk(&["D1"]) && !c.any_desk(&["D2"]));
    }

    #[test]
    fn the_island_holds_four_in_their_order_and_copies_go_when_unused() {
        let mut c = WidgetsCfg { items: vec![], island: vec![], ..Default::default() };
        for k in [Kind::Clock, Kind::Todo, Kind::Weather, Kind::Stats] {
            assert!(c.add_island(k).is_some());
        }
        assert_eq!(c.add_island(Kind::Note), None);
        assert_eq!(c.add_island(Kind::Todo), Some(c.island[1]), "the same kind twice is the same copy");
        let ids = c.island.clone();
        c.reorder(3, 0);
        assert_eq!(c.island, vec![ids[3], ids[0], ids[1], ids[2]]);
        c.off_island(ids[0]);
        assert_eq!((c.island.len(), c.items.len()), (3, 3));
        // A note with words stays even when it is nowhere.
        let n = c.add_island(Kind::Note).unwrap();
        c.get_mut(n).unwrap().set(opt::TEXT, "milk");
        c.off_island(n);
        assert!(c.get(n).is_some());
        assert_eq!(c.add_island(Kind::Note), Some(n));
        // A kind switched off is not shown, but kept.
        c.off.push(Kind::Note);
        assert!(c.island_copies().iter().all(|x| x.kind != Kind::Note) && c.get(n).is_some());
    }

    #[test]
    fn the_settings_file_keeps_copies_and_mends_them() {
        let mut c = WidgetsCfg::default();
        c.add_desk(Kind::DayClock, r"\\.\DISPLAY1", (1920.0, 1080.0));
        c.items.push(Widget { id: 1, ..Default::default() });
        c.items.push(Widget { id: 9, kind: Kind::Visualizer, ..Default::default() });
        c.items.last_mut().unwrap().desk = Some(Spot { dx: f32::NAN, ..Default::default() });
        c.repair();
        assert_eq!(c.items.iter().filter(|x| x.id == 1).count(), 1);
        assert_eq!(c.get(9).unwrap().desk.as_ref().unwrap().dx, 0.0);
        assert!(c.next > 9);
        let day = c.items.iter().find(|x| x.kind == Kind::DayClock).unwrap();
        assert_eq!(day.look, Look::Bare);
        let text = toml::to_string(&c).unwrap();
        assert_eq!(toml::from_str::<WidgetsCfg>(&text).unwrap(), c);
    }

    #[test]
    fn only_what_is_seen_asks_for_data() {
        let mut clock = Widget { kind: Kind::Clock, ..Default::default() };
        assert_eq!(clock.topics(), 0, "the local time needs nothing");
        clock.set(opt::ZONE, "Tokyo Standard Time");
        assert_eq!(clock.topics(), topic::ZONES);
        let stats = Widget { kind: Kind::Stats, ..Default::default() };
        let other = Widget { kind: Kind::Stats, id: 2, ..Default::default() };
        assert_eq!(topics([&stats, &other]), topic::STATS, "two widgets, one source");
        assert_eq!(topics([]), 0);
        assert_eq!(topics([&Widget { kind: Kind::Visualizer, ..Default::default() }]), topic::MEDIA | topic::LEVELS);
    }

    #[test]
    fn one_wake_up_for_everything_seen() {
        let now = 1000.25;
        assert_eq!(next_tick(now, Every::Minute), Some(1020.0));
        assert_eq!(next_tick(now, Every::Second), Some(1001.0));
        assert_eq!(next_tick(1020.0, Every::Minute), Some(1080.0), "on the minute, the next one");
        assert_eq!(plan(now, [Every::Event], []), None, "nothing changes by itself");
        assert_eq!(plan(now, [Every::Minute, Every::Event], [1010.0]), Some(1010.0));
        assert_eq!(plan(now, [Every::Minute, Every::Second], [1003.0]), Some(1001.0));
        assert_eq!(plan(now, [], [900.0]), Some(now), "a source that is late is due now");
        let mut a = Widget { kind: Kind::Analogue, ..Default::default() };
        assert_eq!(a.every(), Every::Minute, "no second hand by default");
        a.set(opt::SECONDS, "1");
        assert_eq!(a.every(), Every::Second);
        assert_eq!(interval(topic::SITES, true), Some(900.0));
        assert_eq!(interval(topic::TODO, false), None);
    }

    #[test]
    fn countdown_turns_to_hours_on_the_last_day() {
        let to = Date::new(2026, 12, 31);
        let at = |d: Date, h: i64, m: i64| d.at(h * 60 + m);
        assert_eq!(left(to, at(Date::new(2026, 12, 20), 9, 0)), Left::Days(11));
        assert_eq!(left(to, at(Date::new(2026, 12, 29), 23, 59)), Left::Days(2));
        // Midnight starts the last day: 24 hours.
        assert_eq!(left(to, at(Date::new(2026, 12, 30), 0, 0)), Left::Hours(24));
        assert_eq!(left(to, at(Date::new(2026, 12, 30), 23, 1)), Left::Hours(1));
        assert_eq!(left(to, at(Date::new(2026, 12, 30), 23, 59)), Left::Hours(1));
        assert_eq!(left(to, at(to, 0, 0)), Left::Today);
        assert_eq!(left(to, at(Date::new(2027, 1, 2), 8, 0)), Left::Past(2));
    }

    #[test]
    fn progress_and_week_numbers() {
        let d = Date::new(2026, 7, 2);
        let p = progress(d.at(12 * 60), true);
        assert!((p[0] - 0.5).abs() < 1e-4);
        // Thursday noon of a week that starts on Monday: 3.5 days of 7.
        assert!((p[1] - 0.5).abs() < 1e-4);
        assert!((p[2] - 1.5 / 31.0).abs() < 1e-4);
        assert!((p[3] - (182.5 / 365.0)).abs() < 1e-4);
        assert_eq!(progress(Date::new(2026, 1, 1).at(0), true)[3], 0.0);
        assert_eq!(week_number(Date::new(2026, 1, 1)), 1);
        assert_eq!(week_number(Date::new(2027, 1, 1)), 53);
        assert_eq!(week_number(Date::new(2024, 12, 30)), 1);
        assert_eq!(week_number(Date::new(2026, 12, 27)), 52);
    }

    #[test]
    fn ping_numbers() {
        let s = ping_stats(&[Some(10.0), Some(14.0), None, Some(12.0)]);
        assert_eq!(s.loss, 0.25);
        assert_eq!(s.delay, Some(12.0));
        assert_eq!(s.jitter, Some(3.0));
        assert_eq!(ping_stats(&[None, None]), PingStats { delay: None, jitter: None, loss: 1.0 });
        assert_eq!(ping_stats(&[]).loss, 0.0);
    }

    #[test]
    fn websites_say_when_they_changed() {
        let mut s = Site::default();
        s.heard(Some(200), Some(80), 100);
        assert_eq!((s.up, s.since), (Some(true), 100));
        s.heard(Some(301), Some(90), 400);
        assert_eq!(s.since, 100, "still up");
        s.heard(None, None, 700);
        assert_eq!((s.up, s.since), (Some(false), 700));
        s.heard(Some(503), Some(30), 900);
        assert_eq!((s.up, s.since), (Some(false), 700));
        assert_eq!(sites("example.com\nhttp://a.b/c, example.com"), vec!["https://example.com/".to_string(), "http://a.b/c".into()]);
    }
}
