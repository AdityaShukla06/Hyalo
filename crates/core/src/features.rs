//! Every setting the app has, in one table. The settings pages, their search, the shortcuts page, profiles,
//! the backup file and the resource page are all made from it: a setting that is not here does not exist.
//!
//! An entry reads and writes a field of [`Config`]. Settings that are not built yet are *planned*: they keep
//! their value in `Config::more` under their id, are hidden in release builds and shown as "Coming" in
//! debug builds. The prompt that builds one gives it a field and removes `planned`.
use crate::config::Island as Isl;
use crate::config::*;
use crate::widgets::Kind as Wk;
use serde::de::DeserializeOwned;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    General,
    Accessibility,
    Look,
    Island,
    Taskbar,
    Panels,
    Widgets,
    Wallpaper,
    Microphone,
    Agents,
    Keys,
    Performance,
    Privacy,
    About,
    /// Every feature with its switch, by group.
    All,
}

impl Page {
    pub const ALL: [Page; 15] = [
        Page::General,
        Page::Accessibility,
        Page::Look,
        Page::Island,
        Page::Taskbar,
        Page::Panels,
        Page::Widgets,
        Page::Wallpaper,
        Page::Microphone,
        Page::Agents,
        Page::Keys,
        Page::Performance,
        Page::Privacy,
        Page::About,
        Page::All,
    ];
    /// English; the shell translates it.
    pub fn title(self) -> &'static str {
        match self {
            Page::General => "General",
            Page::Accessibility => "Accessibility",
            Page::Look => "Look",
            Page::Island => "Island",
            Page::Taskbar => "Taskbar",
            Page::Panels => "Panels",
            Page::Widgets => "Widgets",
            Page::Wallpaper => "Wallpaper",
            Page::Microphone => "Microphone",
            Page::Agents => "Agents",
            Page::Keys => "Keys",
            Page::Performance => "Performance",
            Page::Privacy => "Privacy",
            Page::About => "About",
            Page::All => "All features",
        }
    }
    /// A stable name, for the config file.
    pub fn key(self) -> &'static str {
        match self {
            Page::General => "general",
            Page::Accessibility => "accessibility",
            Page::Look => "look",
            Page::Island => "island",
            Page::Taskbar => "taskbar",
            Page::Panels => "panels",
            Page::Widgets => "widgets",
            Page::Wallpaper => "wallpaper",
            Page::Microphone => "microphone",
            Page::Agents => "agents",
            Page::Keys => "keys",
            Page::Performance => "performance",
            Page::Privacy => "privacy",
            Page::About => "about",
            Page::All => "all",
        }
    }
    pub fn from_key(k: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|p| p.key() == k)
    }
}

/// What kind of control a setting has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Switch,
    /// Value id and its English label.
    Choice(&'static [(&'static str, &'static str)]),
    Slider {
        min: f32,
        max: f32,
        step: f32,
        unit: &'static str,
    },
    /// `#rrggbb`, or a word such as "windows"; empty for automatic.
    Colour,
    Text,
    /// A town as JSON, or empty.
    Place,
    List,
    /// Several of these at once, at most `max`, in the order picked.
    Many(&'static [(&'static str, &'static str)], usize),
    /// A button; it has no value.
    Action,
}

/// What a setting costs while it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cost {
    None,
    Low,
    High,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Pick(String),
    Num(f32),
    Text(String),
    List(Vec<String>),
    Nothing,
}

impl Value {
    fn to_toml(&self) -> Option<toml::Value> {
        Some(match self {
            Value::Bool(b) => toml::Value::Boolean(*b),
            Value::Pick(s) | Value::Text(s) => toml::Value::String(s.clone()),
            Value::Num(n) => toml::Value::Float(*n as f64),
            Value::List(v) => toml::Value::Array(v.iter().cloned().map(toml::Value::String).collect()),
            Value::Nothing => return None,
        })
    }
}

/// A default that can live in a static.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Def {
    B(bool),
    P(&'static str),
    N(f32),
    T(&'static str),
    /// An empty list.
    L,
    /// A list of these.
    M(&'static [&'static str]),
    /// No value.
    X,
}
impl Def {
    pub fn value(self) -> Value {
        match self {
            Def::B(b) => Value::Bool(b),
            Def::P(s) => Value::Pick(s.into()),
            Def::N(n) => Value::Num(n),
            Def::T(s) => Value::Text(s.into()),
            Def::L => Value::List(vec![]),
            Def::M(v) => Value::List(v.iter().map(|s| s.to_string()).collect()),
            Def::X => Value::Nothing,
        }
    }
}

type Io = (fn(&Config) -> Value, fn(&mut Config, &Value));

pub struct Feature {
    /// Stable: profiles and backups use it.
    pub id: &'static str,
    pub page: Page,
    pub section: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    /// More words search should know it by.
    pub words: &'static str,
    pub kind: Kind,
    /// For Lite, Balanced and Full.
    pub def: [Def; 3],
    pub cost: Cost,
    /// What it costs or sends, in a few words.
    pub note: &'static str,
    pub online: bool,
    /// Ids of settings that must be on for this one to work.
    pub needs: &'static [&'static str],
    /// Rows of prompts/PARITY.md.
    pub parity: &'static [&'static str],
    /// The value that switches it fully off; `X` for a setting that is not a feature.
    pub off: Def,
    pub planned: bool,
    io: Option<Io>,
}

const fn f(id: &'static str, page: Page, section: &'static str, title: &'static str, desc: &'static str) -> Feature {
    Feature {
        id,
        page,
        section,
        title,
        desc,
        words: "",
        kind: Kind::Action,
        def: [Def::X; 3],
        cost: Cost::None,
        note: "",
        online: false,
        needs: &[],
        parity: &[],
        off: Def::X,
        planned: false,
        io: None,
    }
}

impl Feature {
    const fn switch(mut self, on: bool) -> Self {
        self.kind = Kind::Switch;
        self.def = [Def::B(on); 3];
        self
    }
    const fn choice(mut self, opts: &'static [(&'static str, &'static str)], d: &'static str) -> Self {
        self.kind = Kind::Choice(opts);
        self.def = [Def::P(d); 3];
        self
    }
    const fn slider(mut self, min: f32, max: f32, step: f32, unit: &'static str, d: f32) -> Self {
        self.kind = Kind::Slider { min, max, step, unit };
        self.def = [Def::N(d); 3];
        self
    }
    const fn colour(mut self, d: &'static str) -> Self {
        self.kind = Kind::Colour;
        self.def = [Def::T(d); 3];
        self
    }
    const fn text(mut self, d: &'static str) -> Self {
        self.kind = Kind::Text;
        self.def = [Def::T(d); 3];
        self
    }
    const fn place(mut self) -> Self {
        self.kind = Kind::Place;
        self.def = [Def::T(""); 3];
        self
    }
    const fn many(mut self, opts: &'static [(&'static str, &'static str)], max: usize, d: &'static [&'static str]) -> Self {
        self.kind = Kind::Many(opts, max);
        self.def = [Def::M(d); 3];
        self
    }
    const fn list(mut self) -> Self {
        self.kind = Kind::List;
        self.def = [Def::L; 3];
        self
    }
    const fn lite(mut self, d: Def) -> Self {
        self.def[0] = d;
        self
    }
    const fn full(mut self, d: Def) -> Self {
        self.def[2] = d;
        self
    }
    const fn io(mut self, io: Io) -> Self {
        self.io = Some(io);
        self
    }
    /// It can be fully off: off is `false` for a switch.
    const fn feature(mut self) -> Self {
        self.off = Def::B(false);
        self
    }
    /// It can be fully off with this value.
    const fn off(mut self, d: Def) -> Self {
        self.off = d;
        self
    }
    const fn online(mut self) -> Self {
        self.online = true;
        self
    }
    const fn cost(mut self, c: Cost, note: &'static str) -> Self {
        self.cost = c;
        self.note = note;
        self
    }
    const fn needs(mut self, n: &'static [&'static str]) -> Self {
        self.needs = n;
        self
    }
    const fn parity(mut self, p: &'static [&'static str]) -> Self {
        self.parity = p;
        self
    }
    const fn planned(mut self) -> Self {
        self.planned = true;
        self
    }
    const fn words(mut self, w: &'static str) -> Self {
        self.words = w;
        self
    }

    pub fn is_feature(&self) -> bool {
        self.off != Def::X
    }
    pub fn default(&self, t: Tier) -> Value {
        self.def[tier_index(t)].value()
    }
    pub fn get(&self, c: &Config) -> Value {
        if self.kind == Kind::Action {
            return Value::Nothing;
        }
        if let Some((g, _)) = self.io {
            return g(c);
        }
        let d = self.default(Tier::Balanced);
        let Some(v) = c.more.get(self.id) else { return d };
        let read = match (&d, v) {
            (Value::Bool(_), toml::Value::Boolean(b)) => Some(Value::Bool(*b)),
            (Value::Pick(_), toml::Value::String(s)) => Some(Value::Pick(s.clone())),
            (Value::Text(_), toml::Value::String(s)) => Some(Value::Text(s.clone())),
            (Value::Num(_), toml::Value::Float(n)) => Some(Value::Num(*n as f32)),
            (Value::Num(_), toml::Value::Integer(n)) => Some(Value::Num(*n as f32)),
            (Value::List(_), toml::Value::Array(a)) => Some(Value::List(a.iter().filter_map(|x| x.as_str().map(String::from)).collect())),
            _ => None,
        };
        read.filter(|v| self.valid(v)).unwrap_or(d)
    }
    /// Whether a value fits this setting.
    pub fn valid(&self, v: &Value) -> bool {
        match (self.kind, v) {
            (Kind::Switch, Value::Bool(_)) => true,
            (Kind::Choice(o), Value::Pick(s)) => o.iter().any(|(k, _)| k == s),
            (Kind::Slider { min, max, .. }, Value::Num(n)) => n.is_finite() && *n >= min - 1e-4 && *n <= max + 1e-4,
            (Kind::Colour | Kind::Text | Kind::Place, Value::Text(_)) => true,
            (Kind::List, Value::List(_)) => true,
            (Kind::Many(o, max), Value::List(v)) => v.len() <= max && v.iter().all(|x| o.iter().any(|(k, _)| k == x)) && v.iter().enumerate().all(|(i, x)| !v[..i].contains(x)),
            (Kind::Action, Value::Nothing) => true,
            _ => false,
        }
    }
    pub fn set(&self, c: &mut Config, v: &Value) {
        if !self.valid(v) {
            return;
        }
        match self.io {
            Some((_, s)) => s(c, v),
            None => {
                if let Some(t) = v.to_toml() {
                    if *v == self.default(Tier::Balanced) {
                        c.more.remove(self.id);
                    } else {
                        c.more.insert(self.id.into(), t);
                    }
                }
            }
        }
    }
    /// On by its own value, without looking at what it needs.
    pub fn on(&self, c: &Config) -> bool {
        match self.off {
            // A switch that is not a feature of its own, such as the island on its own, is still off when it is off.
            Def::X => self.kind != Kind::Switch || self.get(c) == Value::Bool(true),
            off => self.get(c) != off.value(),
        }
    }
    /// Shown to the user: planned ones only in debug builds.
    pub fn shown(&self) -> bool {
        !self.planned || cfg!(debug_assertions)
    }
}

fn tier_index(t: Tier) -> usize {
    match t {
        Tier::Lite => 0,
        Tier::Balanced => 1,
        Tier::Full => 2,
    }
}

fn pick<T: Serialize>(t: &T) -> Value {
    Value::Pick(toml::Value::try_from(t).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default())
}
fn picked<T: DeserializeOwned>(v: &Value) -> Option<T> {
    match v {
        Value::Pick(s) => toml::Value::String(s.clone()).try_into().ok(),
        _ => None,
    }
}

macro_rules! b {
    ($($p:ident).+) => {
        (|c: &Config| Value::Bool(c.$($p).+), |c: &mut Config, v: &Value| if let Value::Bool(x) = v { c.$($p).+ = *x })
    };
}
macro_rules! e {
    ($($p:ident).+) => {
        (|c: &Config| pick(&c.$($p).+), |c: &mut Config, v: &Value| if let Some(x) = picked(v) { c.$($p).+ = x })
    };
}
/// A number shown as a choice.
macro_rules! n {
    ($($p:ident).+) => {
        (|c: &Config| Value::Pick(c.$($p).+.to_string()), |c: &mut Config, v: &Value| if let Value::Pick(s) = v { if let Ok(x) = s.parse() { c.$($p).+ = x } })
    };
}
macro_rules! s {
    ($($p:ident).+) => {
        (|c: &Config| Value::Text(c.$($p).+.clone()), |c: &mut Config, v: &Value| if let Value::Text(x) = v { c.$($p).+ = x.clone() })
    };
}
/// Text shown as a choice.
macro_rules! p {
    ($($p:ident).+) => {
        (|c: &Config| Value::Pick(c.$($p).+.clone()), |c: &mut Config, v: &Value| if let Value::Pick(x) = v { c.$($p).+ = x.clone() })
    };
}
macro_rules! l {
    ($($p:ident).+) => {
        (|c: &Config| Value::List(c.$($p).+.clone()), |c: &mut Config, v: &Value| if let Value::List(x) = v { c.$($p).+ = x.clone() })
    };
}
macro_rules! num {
    ($($p:ident).+) => {
        (|c: &Config| Value::Num(c.$($p).+), |c: &mut Config, v: &Value| if let Value::Num(x) = v { c.$($p).+ = *x })
    };
}
/// A whole number shown on a slider.
macro_rules! n32 {
    ($($p:ident).+) => {
        (|c: &Config| Value::Num(c.$($p).+ as f32), |c: &mut Config, v: &Value| if let Value::Num(x) = v { c.$($p).+ = x.round().max(0.0) as u32 })
    };
}
/// A number kept as a fraction and shown in percent; `base` is the value at 100 % for those that start there.
macro_rules! pct {
    ($($p:ident).+, $base:expr) => {
        (
            |c: &Config| Value::Num(c.$($p).+ * 100.0),
            |c: &mut Config, v: &Value| {
                if let Value::Num(x) = v {
                    c.$($p).+ = *x / 100.0;
                    let _ = $base;
                }
            },
        )
    };
}

/// A kind of widget allowed or not; its copies are kept either way.
macro_rules! wk {
    ($k:expr) => {
        (
            |c: &Config| Value::Bool(!c.widgets.off.contains(&$k)),
            |c: &mut Config, v: &Value| {
                if let Value::Bool(on) = v {
                    c.widgets.off.retain(|x| *x != $k);
                    if !on {
                        c.widgets.off.push($k);
                    }
                }
            },
        )
    };
}

macro_rules! isl {
    ($i:expr) => {
        (
            |c: &Config| Value::Bool(c.bar.order.contains(&$i)),
            |c: &mut Config, v: &Value| match v {
                Value::Bool(true) if !c.bar.order.contains(&$i) => c.bar.order.push($i),
                Value::Bool(false) => c.bar.order.retain(|x| *x != $i),
                _ => {}
            },
        )
    };
}

/// The widgets of the bar (T19), in the order of `BarWidget::ALL` (a test checks it).
const BAR_WIDGETS: &[(&str, &str)] = &[
    ("song", "Song"),
    ("ai", "AI use"),
    ("github", "GitHub"),
    ("batteries", "Device batteries"),
    ("gif", "GIF"),
    ("followers", "Followers"),
    ("views", "Views"),
    ("mic", "Microphone"),
    ("storage", "Storage"),
    ("bin", "Recycle Bin"),
];
/// The key is never shown again; what is typed is encrypted by the shell.
fn youtube_key_get(_: &Config) -> Value {
    Value::Text(String::new())
}
fn youtube_key_set(c: &mut Config, v: &Value) {
    if let Value::Text(k) = v {
        c.bar.youtube_key_new = k.trim().to_string();
    }
}
fn widgets_get(c: &Config) -> Value {
    Value::List(c.bar.widgets.iter().filter_map(|w| if let Value::Pick(s) = pick(w) { Some(s) } else { None }).collect())
}
fn widgets_set(c: &mut Config, v: &Value) {
    if let Value::List(l) = v {
        c.bar.widgets = l.iter().filter_map(|s| picked(&Value::Pick(s.clone()))).collect();
    }
}
/// Win+1 to 9 and 0 (T16) are the shortcuts for opening an app and a new window: cleared, or back to their default.
fn number_keys_get(c: &Config) -> Value {
    Value::Bool(c.keys.get("apps").is_none_or(|k| !k.is_empty()))
}
fn number_keys_set(c: &mut Config, v: &Value) {
    for id in ["apps", "new_window"] {
        match v {
            Value::Bool(true) => {
                c.keys.remove(id);
            }
            Value::Bool(false) => {
                c.keys.insert(id.into(), String::new());
            }
            _ => {}
        }
    }
}

/// The surfaces of `surface::ALL`, in the same order (a test checks it).
const SURFACES: &[(&str, &str)] = &[
    ("frosted", "Frosted"),
    ("wallpaper", "Wallpaper glass"),
    ("clear", "Clear"),
    ("liquid", "Liquid glass"),
    ("black", "Black"),
    ("pure-black", "Pure black"),
    ("graphite", "Graphite"),
    ("white", "White"),
    ("steel", "Steel"),
    ("silver", "Silver"),
    ("apricot", "Apricot"),
    ("mint", "Mint"),
    ("lavender", "Lavender"),
    ("sky", "Sky"),
    ("aurora", "Aurora"),
    ("snowfall", "Snowfall"),
];
const SURFACES_OR_SAME: &[(&str, &str)] = &[
    ("", "Same as the island"),
    ("frosted", "Frosted"),
    ("wallpaper", "Wallpaper glass"),
    ("clear", "Clear"),
    ("liquid", "Liquid glass"),
    ("black", "Black"),
    ("pure-black", "Pure black"),
    ("graphite", "Graphite"),
    ("white", "White"),
    ("steel", "Steel"),
    ("silver", "Silver"),
    ("apricot", "Apricot"),
    ("mint", "Mint"),
    ("lavender", "Lavender"),
    ("sky", "Sky"),
    ("aurora", "Aurora"),
    ("snowfall", "Snowfall"),
];
const ON_OFF_WINDOWS: &[(&str, &str)] = &[("windows", "Like Windows"), ("on", "On"), ("off", "Off")];

use Page::*;

/// The table. Order within a page is the order of the rows.
pub static ALL: &[Feature] = &[
    // General.
    f("general.name", General, "Basics", "What to call you", "The name used in greetings. Empty uses your Windows name.").text("").io(s!(general.name)),
    f("general.clock", General, "Basics", "Clock", "Show times with 24 hours or with AM and PM. Automatic follows Windows.")
        .choice(&[("auto", "Automatic"), ("h24", "24 h"), ("h12", "12 h")], "auto")
        .io(e!(general.clock))
        .words("time format hours"),
    f("general.week_starts_monday", General, "Basics", "Week starts on Monday", "Calendars begin their weeks on Monday instead of Sunday.").switch(true).io(b!(general.week_starts_monday)),
    f("general.autostart", General, "Windows", "Start with Windows", "Starts by itself when you sign in to Windows. Nothing runs before you sign in.")
        .switch(false)
        .io(b!(general.autostart))
        .parity(&["G2"])
        .words("startup login boot autostart"),
    f("games.step_aside", General, "Windows", "Step aside for games", "Hides everything and lets go of the keyboard while a game runs full screen.")
        .switch(true)
        .io(b!(games.step_aside))
        .feature()
        .words("game fullscreen"),
    f("games.exes", General, "Windows", "Also treat as games", "Programs that count as games even when they are not full screen.").list().io(l!(games.exes)).needs(&["games.step_aside"]),
    f(
        "general.software",
        General,
        "Windows",
        "Draw with the processor",
        "Pictures are drawn by the processor, which also works with broken graphics drivers. The movement is still done by Windows. Always on.",
    )
    .switch(true)
    .parity(&["G6"])
    .words("gpu graphics driver warp"),
    f("general.preview", General, "Settings", "Live preview", "Shows the island at the top of the Accessibility, Look and Island pages, so that you see each change at once.")
        .switch(true)
        .io(b!(general.preview))
        .feature()
        .parity(&["G10"]),
    f("general.profiles", General, "Settings", "Profiles", "Keep all settings under a name and switch between them. Your to-dos, notes, pins, clipboard and accounts stay as they are.")
        .parity(&["G7"])
        .words("preset save switch"),
    f("general.backup", General, "Settings", "Save a copy", "Write all settings, rules and lists to one readable file, to restore later or on another PC. Passwords and keys are never in it.")
        .parity(&["G8"])
        .words("export import backup restore file"),
    f("general.restore", General, "Settings", "Restore from a copy", "Read a saved copy. You see what will change first, and the current settings are kept as a copy.").parity(&["G8"]).words("import"),
    f("general.search", General, "Settings", "Search in the settings", "The field at the top of the list finds a setting by its title, its description or a few other words.")
        .parity(&["G9"])
        .words("find"),
    f("general.first_start", General, "Settings", "First start again", "Shows the three steps of the first start again: how much the app should do, and whether it replaces the taskbar."),
    // Accessibility.
    f("access.text", Accessibility, "Text", "Text size", "How large all text is. Like Windows follows the text size in the accessibility settings of Windows. Rows grow with the text.")
        .choice(&[("0", "Like Windows"), ("90", "90%"), ("100", "100%"), ("110", "110%"), ("125", "125%"), ("150", "150%"), ("175", "175%"), ("200", "200%")], "0")
        .io(n!(access.text))
        .parity(&["C1"])
        .words("font bigger larger zoom scale"),
    f("access.contrast", Accessibility, "Text", "Higher contrast text", "Makes secondary text brighter and borders clearer. Like Windows follows its contrast themes.")
        .choice(ON_OFF_WINDOWS, "windows")
        .io(e!(access.contrast))
        .parity(&["C2"])
        .words("readable visibility"),
    f("access.motion", Accessibility, "Motion", "Reduce motion", "No swinging and no pulsing, only short fades. Like Windows follows its setting for animation effects.")
        .choice(ON_OFF_WINDOWS, "windows")
        .io(e!(access.motion))
        .parity(&["C3"])
        .words("animation reduce calm"),
    f("access.longer", Accessibility, "Motion", "Keep notices longer", "Notifications, volume and other notices stay twice as long before they go.")
        .switch(false)
        .io(b!(access.longer))
        .parity(&["C4"])
        .words("time duration"),
    // Look.
    f("look.theme", Look, "Colours", "Theme", "Dark or light glass. Like Windows follows the app mode of Windows.")
        .choice(&[("dark", "Dark"), ("light", "Light"), ("auto", "Like Windows")], "auto")
        .io(e!(look.theme))
        .words("dark mode light mode"),
    f(
        "look.surface",
        Look,
        "Surface",
        "Surface",
        "What the island, the bar and the panels are made of. Frosted blurs what is behind; wallpaper glass uses a picture and costs less; plain ones cost nothing.",
    )
    .choice(SURFACES, "frosted")
    .io(p!(look.surface))
    .cost(Cost::Low, "Live blur is drawn by Windows on the graphics card")
    .parity(&["A11"])
    .words("blur transparency acrylic frosted glass theme metal snow pastel oled black white"),
    f("look.surface_bar", Look, "Surface", "Surface of the bar", "The bar can have its own surface. Same as the island keeps them alike.")
        .choice(SURFACES_OR_SAME, "")
        .io(p!(look.surface_bar))
        .parity(&["A11"]),
    f("look.surface_panels", Look, "Surface", "Surface of the panels", "Quick settings, menus and the open islands can have their own surface.")
        .choice(SURFACES_OR_SAME, "")
        .io(p!(look.surface_panels))
        .parity(&["A11"]),
    f("look.tint", Look, "Surface", "Tint", "How strongly see-through glass is coloured. At the least, text is still readable over any background.")
        .slider(0.3, 0.95, 0.05, "%", 0.62)
        .io(num!(look.tint))
        .words("opacity"),
    f("look.blur", Look, "Surface", "Blur", "How strongly frosted glass blurs what is behind it. 100 percent is the blur of Windows; more adds a little work for the graphics card.")
        .slider(100.0, 300.0, 10.0, "%", 100.0)
        .io(pct!(look.blur, 1.0))
        .parity(&["A11"]),
    f("look.saturation", Look, "Surface", "Colour behind the glass", "How colourful what shows through blurred glass is.")
        .slider(50.0, 150.0, 5.0, "%", 100.0)
        .io(pct!(look.saturation, 1.0))
        .parity(&["A11"]),
    f("look.rim", Look, "Surface", "Rim", "How bright the thin light edge of the glass is.").slider(0.0, 200.0, 5.0, "%", 100.0).io(pct!(look.rim, 1.0)).parity(&["A11"]).words("border edge outline"),
    f("look.video_still", Look, "Surface", "Save power over live wallpaper", "Over a playing video, glass uses its still picture instead of blurring every frame. It looks nearly the same.")
        .switch(true)
        .io(b!(look.video_still))
        .needs(&["wallpaper.video"]),
    f("look.accent", Look, "Colours", "Accent", "The colour of switches, rings and highlights. Automatic takes it from the wallpaper.")
        .colour("")
        .io(s!(look.accent))
        .parity(&["A12"])
        .words("color colour highlight"),
    f("look.font", Look, "Text", "Font", "Segoe UI Variable is the font of Windows. The others come with Hyalo, or type the name of any installed font.")
        .text("")
        .io(s!(look.font))
        .parity(&["A9"])
        .words("typeface"),
    f("general.scale", Look, "Size", "Size of everything", "Makes the bar, its islands and panels smaller or larger, from 70 to 160 percent.")
        .slider(70.0, 160.0, 5.0, "%", 100.0)
        .io(pct!(general.scale, 1.0))
        .parity(&["A5"])
        .words("scale zoom"),
    f("look.corners", Look, "Size", "Corners", "From square corners to fully round ones, for islands, cards, drawers and the bar.")
        .slider(0.0, 100.0, 5.0, "%", 100.0)
        .io(pct!(look.corners, 1.0))
        .parity(&["A10"])
        .words("radius round"),
    f("look.style", Look, "Motion", "Character", "Springy movements swing a little. Calm ones settle without swinging.")
        .choice(&[("springy", "Springy"), ("calm", "Calm")], "springy")
        .io(e!(look.style))
        .words("animation bounce"),
    f("look.speed", Look, "Motion", "Animation speed", "How fast things open, close and move.")
        .choice(&[("relaxed", "Relaxed"), ("normal", "Normal"), ("snappy", "Quick")], "normal")
        .io(e!(look.speed))
        .parity(&["I8"]),
    f("look.marquee", Look, "Motion", "Scroll long titles", "Titles that do not fit move slowly sideways so they can be read.").switch(true).io(b!(look.marquee)).feature(),
    f("look.album_colour", Look, "Music", "Colour from the album cover", "Bars, buttons and the progress line take the cover's colour, made light or dark enough to read. Off uses the accent.")
        .switch(true)
        .io(b!(look.album_colour)),
    f("look.music_back", Look, "Music", "Behind the music card", "The cover's colours as a soft blurred picture, made once per song, or the plain surface. The button in the card's corner switches it too.")
        .choice(&[("cover", "Cover colours"), ("plain", "Plain")], "cover")
        .io(e!(music.back))
        .parity(&["A13"])
        .words("background album art blur"),
    f("look.shape", Look, "Island", "Shape", "A floating island, or a notch attached to the edge of the screen. Only for the island on its own.")
        .choice(&[("island", "Island"), ("notch", "Notch")], "island")
        .io(e!(island.shape))
        .needs(&["island.alone"])
        .parity(&["A1"]),
    f("look.gap", Look, "Island", "Distance from the edge", "How far the island on its own floats from the edge of the screen. A notch always touches it.")
        .slider(0.0, 24.0, 1.0, "px", 6.0)
        .io(num!(island.gap))
        .needs(&["island.alone"])
        .parity(&["A2"]),
    f("look.resting", Look, "Island", "Resting island shows", "What the closed island shows when nothing else is going on. Music, timers and notices take over.")
        .choice(&[("nothing", "Nothing"), ("clock", "Clock"), ("date", "Date"), ("weather", "Weather"), ("battery", "Battery"), ("pet", "Pet")], "clock")
        .io(e!(island.resting))
        .parity(&["A3", "A4"]),
    f("island.stats", Look, "Island", "Stats in the resting island", "Up to three of processor, memory, storage and network. While something plays they show only if there is room.")
        .many(&[("cpu", "Processor"), ("memory", "Memory"), ("disk", "Storage"), ("network", "Network")], 3, &["cpu", "memory", "disk"])
        .io((
            |c: &Config| {
                Value::List(
                    c.island
                        .stats
                        .iter()
                        .map(|s| match pick(s) {
                            Value::Pick(p) => p,
                            _ => String::new(),
                        })
                        .collect(),
                )
            },
            |c: &mut Config, v: &Value| {
                if let Value::List(l) = v {
                    c.island.stats = l.iter().filter_map(|s| picked(&Value::Pick(s.clone()))).collect();
                }
            },
        ))
        .cost(Cost::Low, "Measures every two seconds while shown")
        .parity(&["A3", "I27"])
        .words("cpu ram disk storage network stats"),
    f("look.pet", Look, "Island", "Pet", "Which animal lives on the resting island when it shows the pet. It walks a little, blinks and naps, and hops when clicked.")
        .choice(&[("hedgehog", "Hedgehog"), ("bird", "Bird"), ("cat", "Cat")], "hedgehog")
        .io(e!(island.pet))
        .needs(&["island.alone"])
        .parity(&["A4"]),
    f("look.open_size", Look, "Island", "Size of the open island", "Makes the open island smaller or larger without changing the rest.")
        .slider(80.0, 140.0, 5.0, "%", 100.0)
        .io(num!(island.open_size))
        .parity(&["A6"]),
    f(
        "look.rate",
        Look,
        "Motion",
        "Motion quality",
        "Windows always moves things at the screen's rate. Full uses every movement as made; battery saver makes them shorter and simpler; balanced does that only on battery.",
    )
    .choice(&[("full", "Full"), ("balanced", "Balanced"), ("saver", "Battery saver")], "balanced")
    .io(e!(look.rate))
    .lite(Def::P("saver"))
    .full(Def::P("full"))
    .parity(&["A7"]),
    f("look.visualizer", Look, "Music", "Visualizer", "The bars beside the cover that move with what you hear: round bars or square pixels. They listen to the sound only while they are on screen.")
        .choice(&[("bars", "Round bars"), ("pixels", "Square pixels"), ("off", "Off")], "bars")
        .io(e!(music.visualizer))
        .off(Def::P("off"))
        .cost(Cost::Low, "Listens to the sound while something plays and the bars are seen")
        .parity(&["A8"])
        .words("equalizer bars spectrum"),
    f(
        "look.progress",
        Look,
        "Music",
        "Progress bar",
        "How the place in the song is drawn. Each style lies flat and quiet while paused. Song shape is decorative: Windows does not give the real waveform, so it is made from the song's name.",
    )
    .choice(&[("wave", "Wave"), ("pixels", "Pixels"), ("comet", "Comet"), ("shape", "Song shape"), ("simple", "Simple"), ("hearts", "Hearts")], "wave")
    .io(e!(music.progress))
    .parity(&["A14"])
    .words("seek bar slider"),
    // Island.
    f("home.media", Island, "Open island", "Music", "Shows what is playing, with its cover and controls, and lets you switch between players.")
        .switch(true)
        .io(b!(home.media))
        .feature()
        .words("song player spotify media"),
    f("home.timer", Island, "Open island", "Timer and focus", "A timer and focus sessions. During focus, notifications wait quietly.").switch(true).io(b!(home.timer)).feature().parity(&["W3"]),
    f("home.stash", Island, "Open island", "Clipboard shelf", "Shows what you copied in the island, to paste or drag somewhere else.")
        .switch(true)
        .io(b!(home.stash))
        .feature()
        .needs(&["feeds.clipboard"]),
    f("home.todo", Island, "Open island", "To-do", "A short list of things to do, kept on this PC.").switch(true).io(b!(home.todo)).feature().parity(&["W7"]),
    f("home.notifications", Island, "Open island", "Notifications", "The notifications that came in, to open or dismiss.").switch(true).io(b!(home.notifications)).feature().parity(&["P4"]),
    f("home.calendar", Island, "Open island", "Calendar", "The month and what is planned today, from your own events and the calendars you add.")
        .switch(true)
        .io(b!(home.calendar))
        .feature()
        .parity(&["W2"]),
    f("island.controls", Island, "Open island", "Controls", "A tab with brightness, volume, Wi-Fi, Bluetooth, night light, focus assist, microphone and power mode. Only for the island on its own.")
        .switch(true)
        .io((
            |c: &Config| Value::Bool(c.island.tabs.contains(&CardTab::Controls)),
            |c: &mut Config, v: &Value| match v {
                Value::Bool(true) if !c.island.tabs.contains(&CardTab::Controls) => c.island.tabs.push(CardTab::Controls),
                Value::Bool(false) => c.island.tabs.retain(|t| *t != CardTab::Controls),
                _ => {}
            },
        ))
        .feature()
        .needs(&["island.alone"]),
    f("home.focus_minutes", Island, "Open island", "Focus length", "How long one focus session lasts, in minutes.")
        .choice(&[("15", "15"), ("25", "25"), ("45", "45"), ("60", "60"), ("90", "90")], "25")
        .io(n!(home.focus_minutes))
        .needs(&["home.timer"]),
    f("alerts.shots", Island, "Notices", "Screenshots", "A new screenshot waits in the island for a moment, to be dragged where you need it.")
        .switch(true)
        .io(b!(alerts.shots))
        .feature()
        .needs(&["feeds.clipboard"])
        .parity(&["P7"]),
    f("island.alone", Island, "Place", "Island on its own", "The island sits on its own at the top of the screen. Music, timers and notices show there. Off puts it in the middle of the bar.")
        .switch(true)
        .io(b!(island.alone))
        .lite(Def::B(false))
        .parity(&["I1", "I26"])
        .words("notch pill separate top"),
    f("island.position", Island, "Place", "Position", "Where the island sits: top left, centre or right, or upright on the left or right side.")
        .choice(&[("left", "Top left"), ("centre", "Centre"), ("right", "Top right"), ("side-left", "Left side"), ("side-right", "Right side")], "centre")
        .io(e!(island.position))
        .needs(&["island.alone"])
        .parity(&["I1"]),
    f("island.corner_gap", Island, "Place", "Distance from the corner", "How far from the corner the island sits when it is on the left or right.")
        .slider(0.0, 200.0, 4.0, "px", 24.0)
        .io(num!(island.corner_gap))
        .needs(&["island.alone"])
        .parity(&["I2"]),
    f("island.side_height", Island, "Place", "Height on the side", "Where along the side the upright island sits.")
        .slider(0.0, 100.0, 5.0, "%", 50.0)
        .io(num!(island.side_height))
        .needs(&["island.alone"])
        .parity(&["I3"]),
    f("island.screen", Island, "Place", "Screen", "Show the island on the main screen, on all of them or on one you choose. If that one is unplugged, the main one takes over.")
        .choice(&[("main", "Main"), ("all", "All"), ("chosen", "Chosen")], "main")
        .io(e!(island.screen))
        .needs(&["island.alone"])
        .parity(&["I4"]),
    f("island.autohide", Island, "Place", "Hidden until pointed at", "The island stays out of sight until the pointer rests on the edge. Notices still appear.")
        .switch(false)
        .io(b!(island.autohide))
        .feature()
        .needs(&["island.alone"])
        .parity(&["I5"]),
    f("island.show_playing", Island, "Place", "Show while something plays", "While music or a video plays, the island stays in its resting shape with the cover and the sound bars, also over a maximised window or when it is hidden until pointed at. Never over something full screen, and an app's own rule still counts.")
        .switch(true)
        .io(b!(island.show_playing))
        .needs(&["island.alone"])
        .words("music video resting"),
    f("island.over_max", Island, "Place", "Over a maximised window", "Shrink to a thin line that opens when you rest the pointer on it, hide until something happens, or stay as it is.")
        .choice(&[("line", "Thin line"), ("hide", "Hide"), ("stay", "Stay")], "line")
        .io(e!(island.over_max))
        .needs(&["island.alone"])
        .parity(&["G3"])
        .words("maximized fullscreen"),
    f("island.rules", Island, "Place", "Rules for apps", "For one app: hide the island, show only the thin line, or as usual, while that app is in front on its screen.")
        .list()
        .io(l!(island.rules))
        .needs(&["island.alone"])
        .parity(&["G4"])
        .words("exceptions programs"),
    f("island.open_hover", Island, "Behaviour", "Open by pointing", "Resting the pointer on the island opens it. Off, only a click opens it, so a notice can be read and a screenshot dragged without the island growing.")
        .switch(false)
        .io(b!(island.open_hover))
        .needs(&["island.alone"])
        .parity(&["I6"]),
    f("island.open_delay", Island, "Behaviour", "Open delay", "How long the pointer rests on the island before it opens. Over title bars and tabs it waits longer.")
        .slider(0.0, 800.0, 25.0, "ms", 150.0)
        .io(num!(island.open_delay))
        .needs(&["island.open_hover"])
        .parity(&["I6"]),
    f("island.first_tab", Island, "Behaviour", "Island opens on", "Open on the tab used last, or always on music, or on widgets when nothing plays.")
        .choice(&[("last", "Last tab"), ("music", "Music")], "last")
        .io(e!(island.first_tab))
        .needs(&["island.alone"])
        .parity(&["G5"]),
    f("island.reverse_wheel", Island, "Behaviour", "Reverse the wheel", "Turns the direction of the mouse wheel around while over the island.")
        .switch(false)
        .io(b!(island.reverse_wheel))
        .parity(&["I7"]),
    f("island.hide_popups", Island, "Notices", "Hide the Windows pop-ups", "Hides the volume and brightness pop-ups of Windows while the island shows its own.")
        .switch(false)
        .io(b!(notices.hide_popups))
        .parity(&["I10"]),
    f("island.brightness", Island, "Notices", "Brightness", "The island shows the brightness when it changes, by key or by another program.")
        .switch(true)
        .io(b!(notices.brightness))
        .feature()
        .parity(&["I11"]),
    f("island.battery", Island, "Notices", "Battery", "The island says when charging starts, when the charger is pulled and when the battery runs low.")
        .switch(true)
        .io(b!(notices.battery))
        .feature()
        .parity(&["I12"]),
    f("island.battery_low", Island, "Notices", "Low battery", "The first warning that the battery runs low, in percent.")
        .choice(&[("10", "10%"), ("15", "15%"), ("20", "20%"), ("25", "25%"), ("30", "30%")], "20")
        .io(n!(notices.low))
        .needs(&["island.battery"])
        .parity(&["I12"]),
    f("island.battery_very_low", Island, "Notices", "Very low battery", "The second warning, in percent.")
        .choice(&[("5", "5%"), ("7", "7%"), ("10", "10%"), ("15", "15%")], "10")
        .io(n!(notices.very_low))
        .needs(&["island.battery"])
        .parity(&["I12"]),
    f("island.bluetooth", Island, "Notices", "Bluetooth devices", "The island says when a Bluetooth device connects or goes, with its battery level if it has one.")
        .switch(true)
        .io(b!(notices.bluetooth))
        .feature()
        .parity(&["I13"]),
    f("island.locks", Island, "Notices", "Caps Lock and Num Lock", "The island shows Caps Lock, Num Lock and Scroll Lock when they change.")
        .switch(true)
        .io(b!(notices.locks))
        .feature()
        .parity(&["I14"]),
    f("island.downloads", Island, "Live", "Downloads", "Shows files arriving in your Downloads folder while they come in. Only names and sizes are read, never what is in them.")
        .switch(true)
        .io(b!(notices.downloads))
        .feature()
        .parity(&["I15"]),
    f(
        "island.lyrics",
        Island,
        "Music",
        "Lyrics",
        "Shows the line being sung under the progress bar. Lyrics come from LRCLIB, a free community service. For each song it is sent the title, artist, album and length, nothing else. While this is off nothing is sent.",
    )
    .switch(false)
    .io(b!(music.lyrics))
    .feature()
    .online()
    .cost(Cost::Low, "One request per song, two seconds after it starts; kept on disk, at most 20 MB")
    .needs(&["home.media"])
    .parity(&["I18"])
    .words("lyrics karaoke words lrclib"),
    f("island.lyrics_resting", Island, "Music", "Lyrics in the closed island", "The line being sung also shows in the closed island, in place of the artist.")
        .switch(false)
        .io(b!(music.lyrics_resting))
        .needs(&["island.lyrics"])
        .parity(&["I18"]),
    f("island.song_title", Island, "Music", "Song title in the closed island", "The closed island grows a little to show the title of what is playing, and the artist if there is room.")
        .switch(false)
        .io(b!(music.song_title))
        .feature()
        .needs(&["home.media"])
        .parity(&["I19"]),
    f("island.lyrics_window", Island, "Music", "Lyrics window", "A window of its own with all lines, the one being sung in front. It can stay open, be resized and kept on top. A click on a line jumps there if the player allows it.")
        .needs(&["island.lyrics"])
        .parity(&["I20"]),
    f("island.lyrics_back", Island, "Music", "Behind the lyrics", "The blurred cover, or the island's surface.")
        .choice(&[("cover", "Cover"), ("plain", "Surface")], "cover")
        .io(e!(music.lyrics_back))
        .needs(&["island.lyrics"])
        .parity(&["I20"]),
    f("island.lyrics_pinned", Island, "Music", "Keep the lyrics window on top", "The lyrics window stays above other windows. The pin in the window switches it too.")
        .switch(false)
        .io(b!(music.lyrics_pinned))
        .needs(&["island.lyrics"])
        .parity(&["I20"]),
    f("island.lyrics_offset", Island, "Music", "Lyrics timing", "Moves all lines sooner (more) or later (less), in tenths of a second. Each player can have its own in the lyrics window.")
        .slider(-5.0, 5.0, 0.1, "s", 0.0)
        .io(num!(music.lyrics_offset))
        .needs(&["island.lyrics"])
        .parity(&["I18"])
        .words("offset delay sync"),
    f("island.lyrics_clear", Island, "Music", "Saved lyrics", "Lyrics found before are kept on this PC, at most 20 MB, oldest out first. Clear them here.")
        .needs(&["island.lyrics"])
        .parity(&["I18"]),
    f("island.music_from", Island, "Music", "Music from", "Which apps the music card follows: every app, only the ones you pick, or all but those. If the one playing is not allowed, the next allowed one shows, or nothing.")
        .choice(&[("all", "Every app"), ("only", "Only these"), ("except", "All but these")], "all")
        .io(e!(music.from))
        .needs(&["home.media"])
        .parity(&["I21"])
        .words("spotify browser filter player"),
    f("island.music_apps", Island, "Music", "Those apps", "Pick from the apps that have played something since Hyalo started.").list().io(l!(music.apps)).needs(&["home.media"]).parity(&["I21"]),
    f("island.battery_time", Island, "Notices", "Battery time left", "Shows how long Windows expects the battery to last, when it knows.")
        .switch(true)
        .io(b!(notices.battery_time))
        .feature()
        .needs(&["island.battery"])
        .parity(&["I22"]),
    f("island.no_capture", Island, "Privacy", "Hide from screenshots", "The island does not appear in screenshots and screen recordings.").switch(false).parity(&["I23"]).planned(),
    f("island.glass_capture", Island, "Privacy", "Liquid glass in recordings", "Recordings show the liquid glass as it looks, which costs a little more while recording.")
        .switch(false)
        .parity(&["I24"])
        .planned(),
    // Taskbar.
    f(
        "general.replace_taskbar",
        Taskbar,
        "Taskbar",
        "Replace the taskbar",
        "Our bar takes the place of the Windows taskbar. The Windows taskbar always comes back when this app ends, however it ends.",
    )
    .switch(true)
    .io(b!(general.replace_taskbar))
    .feature()
    .parity(&["T1"]),
    f("bar.edge", Taskbar, "Place", "Position", "The edge of the screen the bar sits on. On the left or right the icons run downwards. A side that touches another screen keeps the bar at the bottom of that screen, because the pointer would slide past it.").choice(&[("bottom", "Bottom"), ("top", "Top"), ("left", "Left"), ("right", "Right")], "bottom").io(e!(bar.edge)).parity(&["T3"]),
    f("bar.all_screens", Taskbar, "Place", "On every screen", "Shows a bar on each screen instead of only the main one.").switch(true).io(b!(bar.all_screens)).parity(&["T4"]).words("monitor"),
    f("bar.apps_on", Taskbar, "Place", "Open apps on each bar", "As Windows' own taskbar is set, all apps everywhere, all on the main screen and its own elsewhere, or on each screen only the apps that are there.")
        .choice(&[("windows", "As in Windows"), ("everywhere", "All"), ("main-and-own", "All on main"), ("own", "Only its own")], "windows")
        .io(e!(bar.apps_on))
        .needs(&["bar.all_screens"])
        .parity(&["T5"]),
    f("bar.floating_panels", Taskbar, "Place", "Floating panels", "Panels open beside the bar without moving its islands.").switch(false).io(b!(bar.floating_panels)),
    f("bar.autohide", Taskbar, "Hiding", "Hide when not in use", "The bar slides away and comes back when the pointer touches the edge of the screen.")
        .switch(false)
        .io(b!(bar.autohide))
        .parity(&["T6"])
        .words("autohide"),
    f("bar.covered", Taskbar, "Hiding", "When a window reaches the bar", "While a window is maximised or touches the bar: the bar turns nearly solid, stays as it is, or hides until the pointer touches the edge.")
        .choice(&[("solid", "Turn solid"), ("stay", "Stay"), ("hide", "Hide")], "solid")
        .io(e!(bar.covered))
        .parity(&["T7", "T24"])
        .words("maximised maximized solid opaque autohide"),
    f("bar.speed", Taskbar, "Hiding", "Showing and hiding", "How fast the bar slides away and comes back, or without movement.")
        .choice(&[("slow", "Slow"), ("normal", "Normal"), ("fast", "Fast"), ("off", "No movement")], "normal")
        .io(e!(bar.speed))
        .parity(&["T8"])
        .words("animation speed"),
    f("bar.side_hides", Taskbar, "Hiding", "Hide while the island is on a side", "While the island stands upright on the left or right side, the bar hides by itself and comes back at the edge.")
        .switch(false)
        .io(b!(bar.side_hides))
        .feature()
        .needs(&["island.alone"])
        .parity(&["T23"]),
    f("bar.reserve_space", Taskbar, "Hiding", "Keep space for the bar", "Maximised windows end above the bar instead of under it. Only while the bar does not hide.")
        .switch(true)
        .io(b!(bar.reserve_space)),
    f("bar.island.memory", Taskbar, "Islands", "Memory", "A pill on the bar with the memory in use. Off by default: the island shows it. Measured every two seconds while shown.")
        .switch(false)
        .io(isl!(Isl::Memory))
        .feature()
        .cost(Cost::Low, "Measures every two seconds while shown")
        .parity(&["W5", "T25"])
        .words("ram"),
    f("bar.island.cpu", Taskbar, "Islands", "Processor", "A pill on the bar with the processor load. Off by default: the island shows it. Measured every two seconds while shown.")
        .switch(false)
        .io(isl!(Isl::Cpu))
        .feature()
        .cost(Cost::Low, "Measures every two seconds while shown")
        .parity(&["W5", "T25"])
        .words("cpu load"),
    f("bar.island.disk", Taskbar, "Islands", "Disks", "A pill on the bar with the free space or activity of your drives. Off by default: the island shows it.")
        .switch(false)
        .io(isl!(Isl::Disk))
        .feature()
        .parity(&["T25"])
        .cost(Cost::Low, "Measures every two seconds while shown")
        .words("drive storage ssd"),
    f("bar.disk", Taskbar, "Islands", "Disk island shows", "The space that is left on your drives, or how busy they are.")
        .choice(&[("free", "Free space"), ("activity", "Activity")], "free")
        .io(e!(bar.disk))
        .needs(&["bar.island.disk"]),
    f("bar.island.network", Taskbar, "Islands", "Network", "A pill on the bar with how fast data comes in and goes out. Off by default: the island shows it.")
        .switch(false)
        .io(isl!(Isl::Network))
        .feature()
        .parity(&["T25"])
        .cost(Cost::Low, "Measures every two seconds while shown")
        .words("internet speed traffic"),
    f("bar.island.ai", Taskbar, "Islands", "AI limits", "An island with how much of your AI plan limits is left.")
        .switch(true)
        .io(isl!(Isl::Ai))
        .feature()
        .lite(Def::B(false))
        .words("claude codex usage"),
    f("bar.island.github", Taskbar, "Islands", "GitHub", "An island with your public contributions on GitHub. Asks GitHub once an hour.")
        .switch(false)
        .io(isl!(Isl::Github))
        .feature()
        .online()
        .needs(&["feeds.github"])
        .words("contributions"),
    f("bar.island.screen_time", Taskbar, "Islands", "Screen time", "An island with how long you used the PC today, and which apps.").switch(false).io(isl!(Isl::ScreenTime)).feature().parity(&["W18"]),
    f("bar.island.tray", Taskbar, "Tray icons", "Tray icons", "The icons programs put in the notification area. Drag them between the bar and the arrow.")
        .switch(true)
        .io(isl!(Isl::Tray))
        .feature()
        .parity(&["T21"])
        .words("notification area systray"),
    f("bar.middle_click_closes", Taskbar, "Apps", "Middle-click closes an app", "A middle click on an app closes all its windows instead of opening a new one.")
        .switch(false)
        .io(b!(bar.middle_click_closes)),
    f("bar.icon_size", Taskbar, "Apps", "App icon size", "The size of the app icons on the bar.").slider(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX, 1.0, "px", 26.0).io(num!(bar.icon_size)),
    f("bar.magnify", Taskbar, "Apps", "Growing icons", "Icons grow under the pointer, and their neighbours a little.")
        .switch(true)
        .io(b!(bar.magnify))
        .feature()
        .parity(&["T18"])
        .words("magnify dock zoom"),
    f("bar.labels", Taskbar, "Apps", "Names while pointing", "Shows the name of an app while the pointer is on it.").switch(true).io(b!(bar.labels)).words("tooltip"),
    f("bar.hidden_apps", Taskbar, "Apps", "Hidden apps", "Apps you took off the bar. They come back when you show them again.").list().io(l!(bar.hidden_apps)),
    f("bar.style", Taskbar, "Place", "Style", "Islands floating apart, one floating bar, or a bar attached to the edge of the screen. The content is the same.")
        .choice(&[("islands", "Islands"), ("joined", "One bar"), ("attached", "Attached")], "islands")
        .io(e!(bar.style))
        .parity(&["T2"])
        .words("dock floating attached edge"),
    f("bar.minimal", Taskbar, "Parts", "Minimal", "Only Start and the apps. Your other parts keep their switches and come back when this is off.")
        .switch(false)
        .io(b!(bar.minimal))
        .parity(&["T12"]),
    f("bar.island.quick", Taskbar, "Parts", "Quick settings", "Network, volume and battery. A click opens quick settings.")
        .switch(true)
        .io(isl!(Isl::Quick))
        .feature()
        .parity(&["T13"])
        .words("wifi sound volume battery"),
    f("bar.battery_percent", Taskbar, "Parts", "Battery percentage", "The charge of the battery as a number beside its icon.")
        .switch(false)
        .io(b!(bar.battery_percent))
        .feature()
        .needs(&["bar.island.quick"])
        .parity(&["T9"]),
    f("bar.island.clock", Taskbar, "Parts", "Clock and date", "The time and the day, and the weather when a town is set. A click opens the calendar.")
        .switch(true)
        .io(isl!(Isl::Status))
        .feature()
        .parity(&["T13"])
        .words("time calendar weather"),
    f("bar.island.bell", Taskbar, "Parts", "Notifications", "A bell with how many notifications there are. A click, or Win+N, opens them.")
        .switch(true)
        .io(isl!(Isl::Bell))
        .feature()
        .parity(&["T13"])
        .words("bell count"),
    f("bar.island.lang", Taskbar, "Parts", "Keyboard language", "Shows the keyboard language when there are two or more. Click for the next, turn the wheel, or right-click for a list.")
        .switch(true)
        .io(isl!(Isl::Lang))
        .feature()
        .parity(&["T17"])
        .words("input layout keyboard language"),
    f("bar.island.widgets", Taskbar, "Widgets", "Widgets on the bar", "Up to three small widgets between the apps and the tray icons.")
        .switch(true)
        .io(isl!(Isl::Widgets))
        .feature()
        .parity(&["T19"]),
    f("bar.widgets", Taskbar, "Widgets", "Which widgets", "Pick up to three, in the order they stand on the bar.")
        .many(BAR_WIDGETS, crate::taskbar::WIDGETS, &[])
        .io((widgets_get, widgets_set))
        .needs(&["bar.island.widgets"])
        .parity(&["T19"])
        .words("gif song github battery recycle bin microphone storage followers views"),
    f("bar.gif", Taskbar, "Widgets", "GIF", "The path of a GIF of your own, shown at bar height. Its frames take at most 4 MB, it plays only while it can be seen, never on battery saver, and a click pauses it.")
        .text("")
        .io(s!(bar.gif))
        .needs(&["bar.island.widgets"])
        .parity(&["T19"])
        .words("animation picture"),
    f("bar.youtube", Taskbar, "Widgets", "YouTube channel", "The id of your channel, starting with UC, for the followers and views widgets. Asked once an hour with your own key.")
        .text("")
        .io(s!(bar.youtube))
        .needs(&["bar.island.widgets"])
        .online()
        .parity(&["T19"])
        .words("subscribers views"),
    f("bar.youtube_key", Taskbar, "Widgets", "YouTube API key", "Your own key for the YouTube Data API. It is kept encrypted for your Windows account and sent only to Google's API. Leave the field empty to keep the saved one.")
        .text("")
        .io((youtube_key_get, youtube_key_set))
        .needs(&["bar.island.widgets"])
        .online()
        .parity(&["T19"]),
    f("bar.previews", Taskbar, "Apps", "Live window previews", "Pointing at an app shows live pictures of its windows. Without them, a click on an app with several windows goes to the next one.")
        .switch(true)
        .io(b!(bar.previews))
        .feature()
        .parity(&["T14"])
        .words("thumbnails"),
    f("bar.grow", Taskbar, "Apps", "How much icons grow", "How large an icon gets under the pointer.")
        .slider(100.0, 200.0, 10.0, "%", 140.0)
        .io(num!(bar.grow))
        .needs(&["bar.magnify"])
        .parity(&["T18"])
        .words("magnify zoom"),
    f("bar.number_keys", Taskbar, "Apps", "Windows key with a number", "Win+1 to 9 and Win+0 open the apps on the bar. Off gives these keys back to Windows.")
        .switch(true)
        .io((number_keys_get, number_keys_set))
        .needs(&["general.win_key"])
        .parity(&["T16"])
        .words("shortcut hotkey digit"),
    f("bar.tray", Taskbar, "Tray icons", "Which tray icons", "The icons you chose with the rest behind an arrow, all of them, or the ones Windows shows on its own taskbar.")
        .choice(&[("chosen", "Chosen"), ("all", "All"), ("windows", "As in Windows")], "chosen")
        .io(e!(bar.tray))
        .needs(&["bar.island.tray"])
        .parity(&["T21"])
        .words("notification area systray overflow"),
    f("bar.windows_only", Taskbar, "Taskbar", "Only hide the Windows taskbar", "Hides the Windows taskbar and shows none of ours. Start still opens with the Windows key, and settings with the island. The Windows taskbar comes back when this app ends.")
        .switch(false)
        .io(b!(bar.windows_only))
        .feature()
        .needs(&["island.alone", "general.replace_taskbar"])
        .parity(&["T22"]),
    f("search.engine", Taskbar, "Start and search", "Search the web with", "The search engine used when you search the web from Start.")
        .choice(&[("google", "Google"), ("duck-duck-go", "DuckDuckGo"), ("bing", "Bing"), ("brave", "Brave")], "google")
        .io(e!(search.engine)),
    f("search.files", Taskbar, "Start and search", "Find files", "Start also finds files, with the index Windows already keeps.").switch(true).io(b!(search.files)).feature(),
    f("search.recent", Taskbar, "Start and search", "Recent files", "Start shows the files you opened last.").switch(true).io(b!(search.recent)).feature(),
    f("search.all_apps", Taskbar, "Start and search", "All apps in Start", "Every app below the pinned ones. Without it search still finds everything.").switch(true).io(b!(search.all_apps)),
    f("bar.drop", Taskbar, "Motion", "Rise like a drop", "Start, menus and hidden icons rise out of the bar like a drop, and are pulled back in when they close. Off, or with fewer animations, they simply fade.")
        .switch(true)
        .io(b!(bar.drop))
        .parity(&["T10"])
        .words("liquid animation blob"),
    // Why only from the bar and only without Windows' own animation: docs/liquid-minimise.md.
    f("bar.pour", Taskbar, "Motion", "Minimise into the button", "A window you put away by clicking its button on the bar pours into that button. Experimental.")
        .switch(false)
        .io(b!(bar.pour))
        .feature()
        .parity(&["T11"])
        .words("liquid animation genie"),
    f("bar.song", Taskbar, "Islands", "Song on the bar", "What is playing, with a small cover, on the bar. Off by default while the island is on its own, because the island shows it.")
        .switch(false)
        .io(b!(bar.song))
        .feature()
        .parity(&["T13"])
        .needs(&["island.alone"]),
    f("bar.timer", Taskbar, "Islands", "Timer on the bar", "A running timer on the bar. Off by default while the island is on its own, because the island shows it.")
        .switch(false)
        .io(b!(bar.timer))
        .feature()
        .parity(&["T13"])
        .needs(&["island.alone"]),
    // Panels.
    f("alerts.in_pill", Panels, "Notifications", "Show in the island", "New notifications appear in the island. A click opens the app that sent them.")
        .switch(true)
        .io(b!(alerts.in_pill))
        .feature()
        .parity(&["P1"])
        .words("toast banner"),
    f("alerts.seconds", Panels, "Notifications", "How long they stay", "How many seconds a notification stays in the island.")
        .choice(&[("4", "4 s"), ("5", "5 s"), ("6", "6 s"), ("10", "10 s"), ("20", "20 s")], "5")
        .io(n!(alerts.seconds))
        .needs(&["alerts.in_pill"])
        .parity(&["P2"])
        .words("duration time"),
    f("alerts.do_not_disturb", Panels, "Notifications", "Do not disturb", "New notifications wait quietly in the open island instead of showing.")
        .switch(false)
        .io(b!(alerts.do_not_disturb))
        .words("quiet silent dnd"),
    f("alerts.codes", Panels, "Notifications", "Offer login codes", "A code from a message is one click away from the clipboard.")
        .switch(true)
        .io(b!(alerts.codes))
        .feature()
        .words("2fa otp verification"),
    f("alerts.muted", Panels, "Notifications", "Muted apps", "Apps whose notifications never show in the island.").list().io(l!(alerts.muted)),
    f(
        "alerts.banners",
        Panels,
        "Notifications",
        "Windows banners",
        "Windows shows its own banners as well. In its settings, switch off “Show notification banners” for the apps the island already shows.",
    )
    .parity(&["P3"]),
    f("alerts.reveal_apps", Panels, "Notifications", "What each app shows", "For an app that has sent something: who and what, only who, or only that a message came.")
        .list()
        .needs(&["alerts.in_pill"]),
    f(
        "feeds.clipboard",
        Panels,
        "Clipboard",
        "Remember what I copy",
        "Keeps what you copy, with pictures, encrypted for your Windows account on this PC. Copies that apps mark as private, such as passwords, are never kept.",
    )
    .switch(true)
    .io(b!(feeds.clipboard))
    .feature()
    .parity(&["P10"])
    .words("history clipboard encrypted"),
    f("clip.count", Panels, "Clipboard", "How many to keep", "Texts, links and files kept before the oldest go. Pictures get two fifths of this. Pinned things do not count.")
        .slider(10.0, 500.0, 10.0, "", 150.0)
        .io((|c: &Config| Value::Num(c.clip.count as f32), |c: &mut Config, v: &Value| if let Value::Num(x) = v { c.clip.count = x.round() as u32 }))
        .needs(&["feeds.clipboard"])
        .words("history limit number"),
    f("clip.days", Panels, "Clipboard", "How long to keep", "Things older than this are forgotten. Pinned things stay.")
        .choice(&[("0", "Until they fall out"), ("1", "A day"), ("7", "A week"), ("30", "A month")], "0")
        .io(n!(clip.days))
        .needs(&["feeds.clipboard"])
        .words("history age expire"),
    f("clip.pictures", Panels, "Clipboard", "Keep pictures", "Copied pictures and screenshots are kept too. Off, only texts, links and files are.")
        .switch(true)
        .io(b!(clip.pictures))
        .needs(&["feeds.clipboard"])
        .words("images screenshots"),
    f("clip.forget_at_exit", Panels, "Clipboard", "Forget when Hyalo ends", "Everything that is not pinned is forgotten when Hyalo ends or Windows shuts down.")
        .switch(false)
        .io(b!(clip.forget_at_exit))
        .needs(&["feeds.clipboard"])
        .words("history exit quit"),
    f("clip.ignore", Panels, "Clipboard", "Apps to ignore", "What these programs copy is never read, whatever they mark it as.").list().io(l!(clip.ignore)).needs(&["feeds.clipboard"]).words("exclude password manager"),
    f("clip.clear", Panels, "Clipboard", "Forget everything", "Deletes all that the history kept, pinned things too. This also works while the history is switched off.").words("delete wipe clear history"),
    f("panels.copied", Panels, "Clipboard", "Say Copied", "The island says Copied for a moment when you copy something. What you copied is not shown.")
        .switch(false)
        .io(b!(notices.copied))
        .parity(&["P11"]),
    f("panels.clock_times", Panels, "Notifications", "Show the time", "Shows the time a notification came instead of how long ago.").switch(false).io(b!(notices.clock_times)).parity(&["P5"]),
    f("alerts.reveal", Panels, "Notifications", "What a notification shows", "Who sent it and what it says, only who sent it, or only that a message came. You can choose this for each app too.")
        .choice(&[("all", "Sender and message"), ("sender", "Sender only"), ("nothing", "Just \"New message\"")], "all")
        .io(e!(notices.reveal))
        .needs(&["alerts.in_pill"])
        .words("privacy hide content"),
    f("alerts.keep_history", Panels, "Notifications", "Keep the list over a restart", "The last 24 things the island said are still there after Hyalo starts again.")
        .switch(false)
        .io(b!(notices.keep_history))
        .needs(&["home.notifications"])
        .parity(&["P4"]),
    f("panels.files", Panels, "Files", "Files tab", "Drop files, folders, links or text on the island to keep them there, and drag them out again. Only where they are is kept, never copies.")
        .switch(true)
        .io(b!(shelf.on))
        .feature()
        .parity(&["P6"])
        .words("shelf drop drag tray"),
    f("shelf.keep", Panels, "Files", "Keep over a restart", "What is on the shelf is still there after Hyalo starts again. Off, it is emptied when Hyalo ends.")
        .switch(true)
        .io(b!(shelf.keep))
        .needs(&["panels.files"]),
    f("shelf.shots", Panels, "Files", "Screenshots and recordings", "New screenshots and screen recordings that Windows saves land on the shelf, ready to drag somewhere.")
        .switch(true)
        .io(b!(shelf.shots))
        .needs(&["panels.files"])
        .parity(&["P7"])
        .words("capture snip recording"),
    f(
        "panels.phone",
        Panels,
        "Phone",
        "Send to the phone",
        "Files of the shelf to the phone and back, with a QR code and no app. Only on a private Wi-Fi, only while the code is shown. Not encrypted: others on that Wi-Fi could see it.",
    )
    .switch(false)
    .io(b!(phone.on))
    .feature()
    .parity(&["P8"])
    .words("qr mobile transfer wifi share"),
    f("phone.open", Panels, "Phone", "Show the code", "Opens the code for the phone. Nothing listens before this, and closing it stops everything.").needs(&["panels.phone"]).words("qr start"),
    f("phone.max_mb", Panels, "Phone", "Largest file from the phone", "Files the phone sends may be up to this size. The PC also checks there is enough free space first.")
        .slider(100.0, 20000.0, 100.0, "MB", 4096.0)
        .io((|c: &Config| Value::Num(c.phone.max_mb as f32), |c: &mut Config, v: &Value| if let Value::Num(x) = v { c.phone.max_mb = x.round() as u32 }))
        .needs(&["panels.phone"])
        .words("size limit upload"),
    f("panels.phone_texts", Panels, "Phone", "Copied texts on the phone", "The phone page also lists the last texts you copied, with a copy button. Never private copies, and only while the code is shown.")
        .switch(false)
        .io(b!(phone.texts))
        .needs(&["panels.phone", "feeds.clipboard"])
        .parity(&["P9"])
        .words("clipboard"),
    // Widgets.
    f("widgets.gallery", Widgets, "Gallery", "All widgets", "Put a widget on the island card (up to four) or on the desktop. Each copy has its own options.").words("add widget desktop island"),
    f("widgets.arrange", Widgets, "On the desktop", "Arrange", "Shows a light grid over the desktop. Widgets snap to it, to the edges and to each other, and each move can be undone.").words("move grid snap layout"),
    f("widgets.lock", Widgets, "On the desktop", "Lock in place", "Widgets on the desktop cannot be moved or resized by accident. Right click still opens their options.").switch(false).io(b!(widgets.lock)),
    f("weather.town", Widgets, "Weather", "Town", "Weather comes from Open-Meteo for the town you choose, every half hour. Only the town's position is sent.")
        .place()
        .io((
            |c: &Config| Value::Text(c.weather.town.as_ref().and_then(|t| serde_json::to_string(t).ok()).unwrap_or_default()),
            |c: &mut Config, v: &Value| {
                if let Value::Text(s) = v {
                    c.weather.town = serde_json::from_str(s).ok();
                }
            },
        ))
        .off(Def::T(""))
        .online()
        .parity(&["W4"])
        .words("weather forecast"),
    f("weather.auto", Widgets, "Weather", "Follow this PC's location", "The town comes from Windows' location service, and changes when you travel. Its name is looked up once at OpenStreetMap; only the position is sent.")
        .switch(false)
        .io(b!(weather.auto))
        .online()
        .words("location gps auto detect current place where"),
    f("weather.units", Widgets, "Weather", "Units", "Temperatures in degrees Celsius or Fahrenheit.").choice(&[("celsius", "°C"), ("fahrenheit", "°F")], "celsius").io(e!(weather.units)),
    f("feeds.calendars", Widgets, "Calendars", "Calendars", "Private .ics addresses from Google, Outlook or Apple. Each is asked every half hour.")
        .list()
        .io(l!(feeds.calendars))
        .off(Def::L)
        .online()
        .parity(&["W2"])
        .words("ics google outlook events"),
    f("feeds.github", Widgets, "Accounts", "GitHub user", "Shows the public contributions of this GitHub user. Asks GitHub once an hour.").text("").io(s!(feeds.github)).off(Def::T("")).online(),
    f("widgets.day_clock", Widgets, "Available widgets", "Day clock", "Large lettering with the time and the day, straight on the wallpaper. Five styles, any size and any colour.").switch(true).io(wk!(Wk::DayClock)).feature().parity(&["W1"]),
    f("widgets.today", Widgets, "Available widgets", "Today", "The date, the week number, the week as a row and what is planned next.").switch(true).io(wk!(Wk::Today)).feature().parity(&["W2"]),
    f("widgets.focus", Widgets, "Available widgets", "Focus timer", "Work and break lengths, start, pause, a minute more or less. The same timer as the island.").switch(true).io(wk!(Wk::Focus)).feature().parity(&["W3"]),
    f("widgets.weather", Widgets, "Available widgets", "Weather", "The weather of your town as a card, or as a line of plain text. Uses the weather the island already fetches.").switch(true).io(wk!(Wk::Weather)).feature().online().parity(&["W4"]),
    f("widgets.stats", Widgets, "Available widgets", "System stats", "Processor, graphics, memory and network, every two seconds while you can see it.").switch(true).io(wk!(Wk::Stats)).feature().parity(&["W5"]),
    f("widgets.clock", Widgets, "Available widgets", "Clock", "The time here and in a second city, with daylight saving from Windows' own time zone data.").switch(true).io(wk!(Wk::Clock)).feature().parity(&["W6"]),
    f("widgets.todo", Widgets, "Available widgets", "To-do", "Add things and tick them off. The same list as on the island.").switch(true).io(wk!(Wk::Todo)).feature().parity(&["W7"]),
    f("widgets.photo", Widgets, "Available widgets", "Photo", "One picture, or a folder of them taking turns. The picture is loaded at the size it is shown.").switch(true).io(wk!(Wk::Photo)).feature().parity(&["W8"]),
    f("widgets.analogue", Widgets, "Available widgets", "Analogue clock", "A clock with hands. On the desktop only the face, and no second hand unless you want one.").switch(true).io(wk!(Wk::Analogue)).feature().parity(&["W9"]),
    f("widgets.text", Widgets, "Available widgets", "Own text", "Your own words in one of a few decorative styles.").switch(true).io(wk!(Wk::Text)).feature().parity(&["W10"]),
    f("widgets.note", Widgets, "Available widgets", "Note", "Click and write. Saved as you type.").switch(true).io(wk!(Wk::Note)).feature().parity(&["W11"]),
    f("widgets.countdown", Widgets, "Available widgets", "Countdown", "The days left until a date you name, and the hours on the last day.").switch(true).io(wk!(Wk::Countdown)).feature().parity(&["W12"]),
    f("widgets.calc", Widgets, "Available widgets", "Calculator", "Sums with percentages, and units of length, weight, temperature, data and time.").switch(true).io(wk!(Wk::Calc)).feature().parity(&["W13"]),
    f("widgets.currency", Widgets, "Available widgets", "Currency rates", "Reference rates of the European Central Bank through Frankfurter, once a day, with the date they are from.").switch(true).io(wk!(Wk::Currency)).feature().online().parity(&["W14"]),
    f("widgets.website", Widgets, "Available widgets", "Website check", "Whether the addresses you add answer, how fast, and since when. A small request every five minutes while you can see it.").switch(true).io(wk!(Wk::Website)).feature().online().parity(&["W15"]),
    f("widgets.ping", Widgets, "Available widgets", "Ping", "Delay, jitter and loss to an address you choose, every two seconds while you can see it.").switch(true).io(wk!(Wk::Ping)).feature().online().parity(&["W16"]),
    f("widgets.play_time", Widgets, "Available widgets", "Play time", "How long you played today, from the screen time this PC already keeps and your list of games.").switch(true).io(wk!(Wk::PlayTime)).feature().parity(&["W17"]),
    f("widgets.screen_time", Widgets, "Available widgets", "Screen time", "How long you used this PC today and on which apps. It stays on this PC.").switch(true).io(wk!(Wk::ScreenTime)).feature().parity(&["W18"]),
    f("widgets.air", Widgets, "Available widgets", "Air quality", "The air quality index of your weather town from Open-Meteo, the US or the European one.").switch(true).io(wk!(Wk::Air)).feature().online().parity(&["W19"]),
    f("widgets.sun_moon", Widgets, "Available widgets", "Sun and moon", "Sunrise, sunset, the length of the day and the phase of the moon, worked out on this PC for your town.").switch(true).io(wk!(Wk::SunMoon)).feature().parity(&["W20"]),
    f("widgets.progress", Widgets, "Available widgets", "Progress", "How much of the day, the week, the month and the year has gone by.").switch(true).io(wk!(Wk::Progress)).feature().parity(&["W21"]),
    f("widgets.cover", Widgets, "Available widgets", "Big cover", "What is playing as a large cover, with the title, the place in the song and the controls on it.").switch(true).io(wk!(Wk::Cover)).feature().parity(&["W22"]),
    f("widgets.record", Widgets, "Available widgets", "Spinning record", "The cover on a record that turns while music plays.").switch(true).io(wk!(Wk::Record)).feature().parity(&["W23"]),
    f("widgets.visualizer", Widgets, "Available widgets", "Visualizer", "Bars, a line or a ring that move with the music, and fade out when it stops.").switch(true).io(wk!(Wk::Visualizer)).feature().parity(&["W24"]),
    f("widgets.screens", Widgets, "Available widgets", "Screens", "The name, size, scaling and refresh rate of each screen.").switch(true).io(wk!(Wk::Screens)).feature().parity(&["W25"]),
    // Wallpaper.
    f("bar.island.wallpaper", Wallpaper, "Wallpaper", "Wallpaper island", "An island to pick one of your pictures as the wallpaper.").switch(false).io(isl!(Isl::Wallpaper)).feature(),
    f("wallpaper.video", Wallpaper, "Live wallpaper", "Video wallpaper", "A video behind the desktop icons. It pauses when it cannot be seen and frees its memory after a minute.")
        .switch(false)
        .io(b!(live.on))
        .feature()
        .cost(Cost::High, "Decodes video on the graphics card while it can be seen")
        .parity(&["L1"])
        .words("live animated moving video background"),
    f("wallpaper.library", Wallpaper, "Live wallpaper", "Your videos", "MP4, MOV, MKV, WebM, WMV or AVI. They stay where they are.").list().io(l!(live.videos)).parity(&["L2"]).words("add video file"),
    f("wallpaper.file", Wallpaper, "Live wallpaper", "Video", "The video on every screen.").text("").io(s!(live.video)).needs(&["wallpaper.video"]),
    f("wallpaper.same", Wallpaper, "Live wallpaper", "Same video on every screen", "Off gives each screen its own choice. The same video on two screens is decoded once.")
        .switch(true)
        .io(b!(live.same))
        .needs(&["wallpaper.video"]),
    f("wallpaper.screens", Wallpaper, "Live wallpaper", "Video per screen", "Which video each screen shows.").list().io(l!(live.screens)).needs(&["wallpaper.video"]),
    f("wallpaper.fit", Wallpaper, "Live wallpaper", "Fit", "Fill covers the screen and cuts off what sticks out. Fit shows all of it with bars. Stretch changes its shape.")
        .choice(&[("fill", "Fill"), ("fit", "Fit"), ("stretch", "Stretch")], "fill")
        .io(e!(live.fit))
        .needs(&["wallpaper.video"]),
    f("wallpaper.fps", Wallpaper, "Live wallpaper", "Frames a second at most", "Never more than the video has. 30 costs less.")
        .choice(&[("30", "30"), ("60", "60")], "30")
        .io(n!(live.fps))
        .needs(&["wallpaper.video"])
        .words("fps frame rate smooth"),
    f("wallpaper.battery", Wallpaper, "Live wallpaper", "Pause on battery", "The video stands still while the PC runs on its battery. With battery saver it always does.")
        .switch(true)
        .full(Def::B(false))
        .io(b!(live.battery))
        .needs(&["wallpaper.video"]),
    f("wallpaper.hue", Wallpaper, "Colour", "Hue", "Turns all colours of the video around the colour wheel.")
        .slider(-180.0, 180.0, 1.0, "°", 0.0)
        .io(num!(live.colours.hue))
        .needs(&["wallpaper.video"])
        .parity(&["L3"]),
    f("wallpaper.saturation", Wallpaper, "Colour", "Saturation", "Less makes the video greyer, more makes it more colourful.")
        .slider(0.0, 200.0, 1.0, "%", 100.0)
        .io(pct!(live.colours.saturation, 1.0))
        .needs(&["wallpaper.video"])
        .parity(&["L3"]),
    f("wallpaper.brightness", Wallpaper, "Colour", "Brightness", "Makes the whole video darker or lighter.")
        .slider(-100.0, 100.0, 1.0, "%", 0.0)
        .io(pct!(live.colours.brightness, 0.0))
        .needs(&["wallpaper.video"])
        .parity(&["L3"]),
    f("wallpaper.contrast", Wallpaper, "Colour", "Contrast", "Less is flatter, more makes darks darker and lights lighter.")
        .slider(0.0, 200.0, 1.0, "%", 100.0)
        .io(pct!(live.colours.contrast, 1.0))
        .needs(&["wallpaper.video"])
        .parity(&["L3"]),
    f("wallpaper.as_made", Wallpaper, "Colour", "As made", "Puts all four back to how the video was made.").needs(&["wallpaper.video"]).parity(&["L3"]).words("reset colours"),
    f(
        "wallpaper.replace",
        Wallpaper,
        "When needed",
        "Replace a slideshow or Spotlight",
        "When the video stops, a still picture of it becomes the Windows wallpaper, so that nothing jumps. Your own wallpaper comes back when you switch the video off.",
    )
    .switch(false)
    .io(b!(live.replace))
    .needs(&["wallpaper.video"]),
    f("wallpaper.software", Wallpaper, "When needed", "Play without hardware decoding", "When the graphics card cannot decode a video, the processor does it. That uses much more power.")
        .switch(false)
        .io(b!(live.software))
        .needs(&["wallpaper.video"]),
    // Microphone.
    f(
        "mic.dot",
        Microphone,
        "Privacy dot",
        "Privacy dot",
        "A dot in the island while an app uses the microphone (orange), the camera (green) or captures the screen (red square). Resting on it says which app and since when.",
    )
    .switch(true)
    .io(b!(notices.dot))
    .parity(&["I16"]),
    f(
        "mic.ignore",
        Microphone,
        "Privacy dot",
        "Apps that never light the dot",
        "Apps you trust with the microphone, the camera and the screen. Add one that is using them now, or pick its program file.",
    )
    .list()
    .io(l!(notices.dot_ignore))
    .needs(&["mic.dot"])
    .parity(&["I17"]),
    f(
        "mic.mute",
        Microphone,
        "Mute",
        "Microphone key",
        "A shortcut mutes the default microphone for every app, the same switch as in Windows. The island shows it, and a small mark stays while muted and an app wants the microphone. The keys are on the Keys page.",
    )
    .switch(true)
    .io(b!(mic.key))
    .feature()
    .parity(&["I25"])
    .words("mute microphone hotkey ctrl alt m"),
    f("mic.all", Microphone, "Mute", "Mute every microphone", "The key mutes all microphones, not only the default one, and unmutes them together.")
        .switch(false)
        .io(b!(mic.all))
        .needs(&["mic.mute"])
        .parity(&["I25"]),
    f("mic.call_timer", Microphone, "Mute", "Call timer", "While an app uses the microphone, the island shows for how long, with a mute button.")
        .switch(false)
        .io(b!(mic.call_timer))
        .feature()
        .parity(&["I25"])
        .words("meeting zoom teams"),
    // Agents.
    f("alerts.agents", Agents, "Agents", "Agents in the island", "Shows what your coding agents are doing: only when one needs you, or also while they work and when they finish.")
        .choice(&[("off", "Off"), ("needed", "When one needs me"), ("all", "Also while they work")], "all")
        .io(e!(alerts.agents))
        .off(Def::P("off"))
        .parity(&["D1"])
        .words("t3 code claude codex antigravity hermes needs answer permission"),
    f("agents.finished", Agents, "Agents", "Say when one finishes", "A notice when an agent finishes its turn, or stops because of an error.")
        .switch(true)
        .io(b!(tiles.finished))
        .feature()
        .needs(&["alerts.agents"])
        .parity(&["D2"])
        .words("done finished turn"),
    f("agents.tab", Agents, "Agents", "Agents tab", "A tab in the open island with every agent session and live tile. A click on an agent brings its terminal or window forward.")
        .switch(true)
        .io(b!(tiles.tab))
        .feature()
        .parity(&["D6"])
        .words("sessions list"),
    f("agents.say", Agents, "Agents", "Show what it says", "Shows the prompt, command or file an agent works on. Off, only the tool's name, the project folder and what kind of step it takes are shown, and nothing of what it says is kept.")
        .switch(false)
        .io(b!(tiles.say))
        .words("privacy prompt command"),
    f("agents.connect", Agents, "Connect agents", "Connect agents", "Adds a small hook to the settings of Claude Code, Codex, Antigravity or Hermes, so the island hears what the agent does. You see exactly what changes first; a copy of the file is kept and Disconnect removes only these lines.")
        .parity(&["D3"])
        .words("hooks claude code codex antigravity hermes"),
    f("agents.own", Agents, "Connect agents", "Own agents", "Agents of your own, by name. Each gets lines to paste into PowerShell, Python or Node. Only names on this list are heard.")
        .list()
        .io(l!(tiles.own))
        .parity(&["D4"]),
    f("agents.tiles", Agents, "Live tiles", "Live tiles", "Any script or build can show its progress in the island with hyaloctl. Off, the pipe it talks to does not exist.")
        .switch(true)
        .io(b!(tiles.on))
        .feature()
        .cost(Cost::Low, "a pipe only you can open")
        .parity(&["D5"])
        .words("hyaloctl progress build script pipe"),
    f("tiles.done_seconds", Agents, "Live tiles", "Finished tiles stay", "How long a tile stays after it finished. A failed one stays until you have seen it.")
        .slider(3.0, 60.0, 1.0, "s", 8.0)
        .io(n32!(tiles.done_seconds))
        .needs(&["agents.tiles"]),
    f("tiles.grey_minutes", Agents, "Live tiles", "Grey without news after", "A tile that hears nothing for this long turns grey. A command started with hyaloctl run never does while it runs.")
        .slider(1.0, 60.0, 1.0, "min", 10.0)
        .io(n32!(tiles.grey_minutes))
        .needs(&["agents.tiles"]),
    f("tiles.leave_minutes", Agents, "Live tiles", "Gone without news after", "A tile that hears nothing for this long leaves.")
        .slider(10.0, 240.0, 5.0, "min", 60.0)
        .io(n32!(tiles.leave_minutes))
        .needs(&["agents.tiles"]),
    f("tiles.path", Agents, "Live tiles", "hyaloctl in the PATH", "Lets you type hyaloctl in any new terminal. Asks first, changes only your own PATH, and is undone when Hyalo is uninstalled.")
        .needs(&["agents.tiles"])
        .words("path terminal command line"),
    f("tiles.test", Agents, "Live tiles", "Send a test tile", "Shows a tile that counts to ten, then finishes.").needs(&["agents.tiles"]),
    f("ai.claude", Agents, "AI limits", "Claude Code", "Reads your limits from the status line of Claude Code, never your account.").parity(&["D3"]),
    f("ai.t3", Agents, "AI limits", "T3 Code", "Reads the limits T3 Code knows of all accounts you use in it.").switch(true).io(b!(ai.t3)).feature(),
    f("ai.codex", Agents, "AI limits", "Codex", "Reads what Codex writes down on this PC about its limits.").switch(true).io(b!(ai.codex)).feature(),
    f("ai.sources", Agents, "AI limits", "Other sources", "JSON files or https addresses with limits of your own. Addresses are asked every minute or ten.").list().io(l!(ai.sources)),
    f("ai.detail", Agents, "AI limits", "How much to show", "Only rings, numbers too, or names too. A click always shows everything.")
        .choice(&[("rings", "Only rings"), ("numbers", "Numbers"), ("names", "Names too")], "rings")
        .io(e!(ai.detail)),
    f("ai.count", Agents, "AI limits", "Numbers and rings show", "What is left of a limit, or what is used.").choice(&[("left", "What is left"), ("used", "What is used")], "left").io(e!(ai.count)),
    f("ai.number", Agents, "AI limits", "Which limit", "The limit that stands for an account: the most used, the session or the week.")
        .choice(&[("fullest", "The most used"), ("session", "Session"), ("week", "Week")], "fullest")
        .io(e!(ai.number)),
    f("ai.warn", Agents, "AI limits", "Tell me about my limits", "The island says when a limit is nearly used up, and when it is back.").switch(true).io(b!(ai.warn)).feature(),
    // Keys.
    f("general.win_key", Keys, "Taken over from Windows", "Windows key", "Opens our Start, and Win+1 to 9 open the apps on the bar.")
        .switch(true)
        .io(b!(general.win_key))
        .feature()
        .parity(&["T15", "T16"])
        .words("start menu"),
    f("general.alt_tab", Keys, "Taken over from Windows", "Alt+Tab", "Our window switcher with live pictures. Type to filter, Delete closes a window.")
        .switch(true)
        .io(b!(general.alt_tab))
        .feature()
        .parity(&["T20"])
        .words("switcher"),
    f("general.media_keys", Keys, "Taken over from Windows", "Volume keys", "The island shows the volume instead of the Windows pop-up.")
        .switch(true)
        .io(b!(general.media_keys))
        .feature()
        .parity(&["I9"])
        .words("sound volume"),
    f("general.clips_key", Keys, "Taken over from Windows", "Win+V", "Opens what you copied, with pictures and a search.")
        .switch(true)
        .io(b!(general.clips_key))
        .feature()
        .needs(&["feeds.clipboard"])
        .words("clipboard paste"),
    f("keys.table", Keys, "All shortcuts", "Shortcuts", "Every shortcut, to record, clear or reset. Clashes with other shortcuts are shown.").parity(&["K1"]).words("hotkey keyboard"),
    f("keys.alt_tab_style", Keys, "Taken over from Windows", "Alt+Tab style", "How the switcher lays out the windows: grid, ring, fan or flip.")
        .choice(&[("grid", "Grid"), ("ring", "Ring"), ("fan", "Fan"), ("flip", "Flip")], "grid")
        .io(e!(general.alt_tab_style))
        .needs(&["general.alt_tab"])
        .parity(&["T20"])
        .words("switcher carousel"),
    // Performance.
    f("general.tier", Performance, "How much it does", "Level", "Lite does the least and costs the least memory. Full does everything. Choosing one sets the other settings to fit it.")
        .choice(&[("lite", "Lite"), ("balanced", "Balanced"), ("full", "Full")], "balanced")
        .io(e!(general.tier))
        .lite(Def::P("lite"))
        .full(Def::P("full"))
        .parity(&["E1"])
        .words("performance memory battery"),
    f("perf.resources", Performance, "Resources", "What it uses", "Memory, processor and network use of each part, live.").parity(&["E2"]).planned(),
    // Privacy.
    f(
        "look.hide_capture",
        Privacy,
        "Screenshots",
        "Hide from screenshots and recordings",
        "The island, the bar and the panels are left out of screenshots, recordings and screen sharing. You still see them.",
    )
    .switch(false)
    .io(b!(look.hide_capture))
    .parity(&["I23"])
    .words("privacy capture share record screenshot"),
    f("privacy.data", Privacy, "What stays here", "Your data", "Notes, to-dos, the clipboard and screen time live in one folder on this PC and are never sent anywhere.").words("folder files"),
    // About.
    f("general.updates", About, "Updates", "Look for new versions", "Asks GitHub a few times a day. Nothing is installed by itself.").switch(true).io(b!(general.updates)).feature().online(),
    f("about.quit", About, "Hyalo", "Quit", "Ends the app. The Windows taskbar comes back at once.").words("exit close"),
];

pub fn find(id: &str) -> Option<&'static Feature> {
    ALL.iter().find(|f| f.id == id)
}

/// On, and everything it needs is on too. Planned settings are never on.
pub fn effective(c: &Config, id: &str) -> bool {
    fn go(c: &Config, id: &str, depth: u8) -> bool {
        let Some(f) = find(id) else { return false };
        depth < 16 && !f.planned && f.on(c) && f.needs.iter().all(|n| go(c, n, depth + 1))
    }
    go(c, id, 0)
}

/// The first setting this one needs that is off.
pub fn blocked_by(c: &Config, id: &str) -> Option<&'static Feature> {
    find(id)?.needs.iter().filter_map(|n| find(n)).find(|n| !effective(c, n.id))
}

/// Set a value by id. Returns false for an unknown id or a value that does not fit.
pub fn set(c: &mut Config, id: &str, v: &Value) -> bool {
    let Some(f) = find(id) else { return false };
    if !f.valid(v) {
        return false;
    }
    f.set(c, v);
    c.repair();
    true
}

/// Every feature fully off.
pub fn all_off(c: &mut Config) {
    for f in ALL.iter().filter(|f| f.is_feature() && !f.planned) {
        f.set(c, &f.off.value());
    }
    c.repair();
}

/// Every setting as a level would have it. Lists, names and places are left as they are.
pub fn apply_tier(c: &mut Config, t: Tier) {
    for f in ALL.iter().filter(|f| matches!(f.kind, Kind::Switch | Kind::Choice(_) | Kind::Slider { .. })) {
        f.set(c, &f.default(t));
    }
    c.general.tier = t;
    c.repair();
}

/// The level to suggest at the first start: Lite with 8 GB of memory or less.
pub fn suggested_tier(ram: u64) -> Tier {
    // Windows reports a little less than what is built in.
    if ram != 0 && ram <= 8 * 1024 * 1024 * 1024 + 512 * 1024 * 1024 {
        Tier::Lite
    } else {
        Tier::Balanced
    }
}

/// The ids whose values differ.
pub fn changes(a: &Config, b: &Config) -> Vec<&'static str> {
    ALL.iter().filter(|f| f.kind != Kind::Action && f.get(a) != f.get(b)).map(|f| f.id).collect()
}

/// Settings that match a search, best first.
pub fn search(q: &str, tr: impl Fn(&'static str) -> &'static str) -> Vec<&'static Feature> {
    let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(i32, usize, &Feature)> = ALL
        .iter()
        .enumerate()
        .filter(|(_, f)| f.shown())
        .filter_map(|(n, f)| {
            let title = format!("{} {}", f.title, tr(f.title)).to_lowercase();
            let rest = format!("{} {} {} {} {}", f.desc, tr(f.desc), f.words, f.section, tr(f.section)).to_lowercase();
            let mut score = 0;
            for w in &words {
                score += if title.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(w.as_str())) {
                    10
                } else if title.contains(w.as_str()) {
                    6
                } else if rest.contains(w.as_str()) {
                    2
                } else {
                    return None;
                };
            }
            Some((score, n, f))
        })
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    hits.into_iter().map(|h| h.2).collect()
}

/// The settings of one page, in order.
pub fn page(p: Page) -> impl Iterator<Item = &'static Feature> {
    ALL.iter().filter(move |f| f.page == p && f.shown())
}

#[cfg(test)]
mod tests {
    #[test]
    fn surface_choices_match_the_table() {
        let ids: Vec<_> = crate::surface::ALL.iter().map(|s| (s.id, s.title)).collect();
        assert_eq!(SURFACES, &ids[..]);
        assert_eq!(&SURFACES_OR_SAME[1..], &ids[..]);
    }

    use super::*;
    use std::collections::HashSet;

    #[test]
    fn small_pcs_are_offered_lite() {
        const GB: u64 = 1024 * 1024 * 1024;
        assert_eq!(suggested_tier(4 * GB), Tier::Lite);
        assert_eq!(suggested_tier(8 * GB - 300 * 1024 * 1024), Tier::Lite);
        assert_eq!(suggested_tier(16 * GB), Tier::Balanced);
        // Not known: nothing special.
        assert_eq!(suggested_tier(0), Tier::Balanced);
    }

    #[test]
    fn ids_are_unique_and_texts_fit() {
        let mut seen = HashSet::new();
        for f in ALL {
            assert!(seen.insert(f.id), "twice: {}", f.id);
            assert!((20..=240).contains(&f.desc.chars().count()), "description of {} has {} characters", f.id, f.desc.chars().count());
            assert!(!f.title.is_empty() && !f.section.is_empty(), "{}", f.id);
            assert!(f.page != Page::All, "{} belongs on a page of its own", f.id);
        }
    }

    #[test]
    fn needs_exist_and_have_no_circles() {
        fn walk(id: &str, path: &mut Vec<&'static str>) {
            let f = find(id).unwrap_or_else(|| panic!("unknown need {id}"));
            assert!(!path.contains(&f.id), "circle: {path:?} → {}", f.id);
            path.push(f.id);
            for n in f.needs {
                walk(n, path);
            }
            path.pop();
        }
        for f in ALL {
            walk(f.id, &mut vec![]);
        }
    }

    #[test]
    fn defaults_fit_and_match_the_config() {
        let c = Config::default();
        for f in ALL {
            for t in [Tier::Lite, Tier::Balanced, Tier::Full] {
                assert!(f.valid(&f.default(t)), "{}: default for {t:?} does not fit", f.id);
            }
            assert_eq!(f.get(&c), f.default(Tier::Balanced), "{}: the config's default is not Balanced", f.id);
            if f.is_feature() {
                assert!(f.valid(&f.off.value()), "{}: off value does not fit", f.id);
            }
        }
    }

    #[test]
    fn set_then_get_agrees() {
        let samples = |f: &Feature| -> Vec<Value> {
            match f.kind {
                Kind::Switch => vec![Value::Bool(true), Value::Bool(false)],
                Kind::Choice(o) => o.iter().map(|(k, _)| Value::Pick((*k).into())).collect(),
                Kind::Slider { min, max, .. } => vec![Value::Num(min), Value::Num(max)],
                Kind::Colour => vec![Value::Text("#123456".into()), Value::Text("".into()), Value::Text("windows".into())],
                Kind::Text => vec![Value::Text("x y".into()), Value::Text("".into())],
                Kind::Place => vec![Value::Text(r#"{"name":"Łódź","region":"PL","lat":51.75,"lon":19.5}"#.into()), Value::Text("".into())],
                Kind::List => vec![Value::List(vec!["a".into(), "b".into()]), Value::List(vec![])],
                Kind::Many(o, max) => vec![Value::List(o.iter().take(max).map(|(k, _)| k.to_string()).collect()), Value::List(vec![])],
                Kind::Action => vec![Value::Nothing],
            }
        };
        // A key that is never shown again: what is typed waits for the shell to encrypt it.
        let mut c = Config::default();
        assert!(set(&mut c, "bar.youtube_key", &Value::Text(" k ".into())));
        assert_eq!((c.bar.youtube_key_new.as_str(), find("bar.youtube_key").unwrap().get(&c)), ("k", Value::Text(String::new())));
        assert!(!toml::to_string_pretty(&c).unwrap().contains("youtube_key_new"));
        for f in ALL.iter().filter(|f| f.id != "bar.youtube_key") {
            for v in samples(f) {
                let mut c = Config::default();
                assert!(set(&mut c, f.id, &v), "{} refused {v:?}", f.id);
                assert_eq!(f.get(&c), v, "{}", f.id);
                // And it survives the file.
                let back = Config::parse(&toml::to_string_pretty(&c).unwrap());
                assert_eq!(f.get(&back), v, "{} after saving", f.id);
            }
        }
    }

    #[test]
    fn every_parity_row_has_an_entry() {
        let text = include_str!("../../../prompts/PARITY.md");
        let rows: Vec<&str> = text
            .lines()
            .filter(|l| !l.ends_with("| removed |"))
            .filter_map(|l| l.strip_prefix("| ")?.split(" |").next())
            .filter(|id| id.len() <= 4 && id.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && id[1..].chars().all(|c| c.is_ascii_digit()))
            .collect();
        assert!(rows.len() > 120, "found only {} rows", rows.len());
        for r in rows {
            assert!(ALL.iter().any(|f| f.parity.contains(&r)), "no entry for {r}");
        }
        for f in ALL {
            for p in f.parity {
                assert!(text.contains(&format!("| {p} |")), "{} names an unknown row {p}", f.id);
            }
        }
    }

    #[test]
    fn needs_switch_things_off() {
        let mut c = Config::default();
        assert!(effective(&c, "home.stash"));
        c.feeds.clipboard = false;
        assert!(!effective(&c, "home.stash") && !effective(&c, "general.clips_key"));
        assert_eq!(blocked_by(&c, "home.stash").map(|f| f.id), Some("feeds.clipboard"));
        assert!(!effective(&c, "island.lyrics"), "planned is never on");
    }

    #[test]
    fn everything_off_and_back() {
        let mut c = Config::default();
        all_off(&mut c);
        for f in ALL.iter().filter(|f| f.is_feature() && !f.planned) {
            assert!(!f.on(&c), "{} is still on", f.id);
        }
        // The bar itself stays.
        assert!(c.bar.order.contains(&Isl::Pill));
        apply_tier(&mut c, Tier::Balanced);
        let d = Config::default();
        let left: Vec<_> = changes(&c, &d);
        assert!(left.is_empty(), "not back to defaults: {left:?}");
    }

    #[test]
    fn the_layout_decision_is_the_default() {
        // Lite keeps the island in the bar; Balanced and Full put it on its own. The bar's song, timer and stat
        // pills are off in every level.
        for (t, alone) in [(Tier::Lite, false), (Tier::Balanced, true), (Tier::Full, true)] {
            let mut c = Config::default();
            apply_tier(&mut c, t);
            assert_eq!(c.island.alone, alone, "{t:?}");
            assert!(!c.bar.song && !c.bar.timer, "{t:?}");
            for i in [crate::config::Island::Memory, crate::config::Island::Cpu, crate::config::Island::Disk] {
                assert!(!c.bar.order.contains(&i), "{i:?} in {t:?}");
            }
        }
    }
    #[test]
    fn levels_differ() {
        let mut c = Config::default();
        apply_tier(&mut c, Tier::Lite);
        assert!(!c.bar.order.contains(&Isl::Cpu));
        assert_eq!(c.general.tier, Tier::Lite);
        assert!(!changes(&c, &Config::default()).is_empty());
    }

    #[test]
    fn search_finds_by_title_description_and_words() {
        let ids = |q| search(q, |s| s).iter().map(|f| f.id).collect::<Vec<_>>();
        assert!(ids("blur").contains(&"look.surface"));
        assert!(ids("mute").iter().any(|i| ["alerts.muted", "mic.mute"].contains(i)));
        assert_eq!(ids("startup").first(), Some(&"general.autostart"));
        assert!(ids("text size").contains(&"access.text"));
        assert!(ids("zzzz").is_empty());
    }

    #[test]
    fn planned_values_keep_their_place() {
        let mut c = Config::default();
        let f = find("island.no_capture").unwrap();
        assert!(f.planned);
        assert!(set(&mut c, "island.no_capture", &Value::Bool(true)));
        assert_eq!(f.get(&c), Value::Bool(true));
        assert!(!set(&mut c, "island.no_capture", &Value::Pick("yes".into())), "not a switch");
        assert!(set(&mut c, "island.no_capture", &Value::Bool(false)));
        assert!(c.more.is_empty(), "a default is not written down");
        // A wrong value in the file falls back alone.
        let c = Config::parse("[more]\n\"island.no_capture\" = 3\n\"island.glass_capture\" = true\n");
        assert_eq!((f.get(&c), find("island.glass_capture").unwrap().get(&c)), (Value::Bool(false), Value::Bool(true)));
    }

    #[test]
    fn music_settings_have_fields() {
        let mut c = Config::default();
        assert!(set(&mut c, "look.progress", &Value::Pick("comet".into())));
        assert_eq!(c.music.progress, Progress::Comet);
        assert!(set(&mut c, "island.music_from", &Value::Pick("only".into())));
        assert_eq!(c.music.from, MusicFrom::Only);
        assert!(set(&mut c, "island.lyrics_offset", &Value::Num(-0.3)));
        assert!((c.music.lyrics_offset + 0.3).abs() < 1e-6);
        assert!(c.more.is_empty());
        assert!(!effective(&c, "island.lyrics"), "lyrics are off by default");
        assert!(effective(&c, "mic.mute"));
        assert!(!effective(&c, "mic.call_timer"));
    }

    #[test]
    fn old_config_files_load() {
        let old = "[general]\nlanguage = \"pl\"\nsize = \"large\"\n[look]\ntint = 0.5\n[bar]\norder = [\"pill\", \"apps\", \"status\"]\n";
        let c = Config::parse(old);
        // A setting that is gone, such as the language, is left out without harm.
        assert_eq!(c.general.scale, Size::Large.factor());
        assert_eq!(c.access, Access::default());
        assert!(c.keys.is_empty() && c.more.is_empty());
    }
}
