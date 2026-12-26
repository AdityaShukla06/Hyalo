//! Everything that wants the island for a moment, and who gets it. One queue with plain rules:
//!
//! - A higher priority beats a lower one; the one it interrupts waits and comes back with the time it had left.
//! - The newest of the same kind replaces the older one, showing or waiting. Steps of the same thing (volume,
//!   brightness, messages from one chat) are joined into one notice; messages are counted.
//! - What only matters now (a song change, a lock key) does not wait long: if it cannot show soon, it is dropped.
//! - Resting the pointer on a notice keeps it; it leaves a moment after the pointer does.
//! - Do not disturb and focus silence everything but alarms.
//!
//! Times are milliseconds on any clock that only goes forward. Nothing here waits or polls: `next_wake` says when
//! something changes, so the caller sets one timer for then.

use crate::i18n::{plural, tr};

/// What a notice is about. Each kind has its own switch, picture and movement in the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// An alarm or a timer that ran out.
    Alarm,
    /// The battery reached a limit the user set.
    BatteryLow,
    /// An incoming call.
    Call,
    /// A notification from another program.
    Message,
    /// The volume, and which device.
    Volume,
    /// The brightness of a screen.
    Brightness,
    /// Caps, Num or Scroll Lock.
    Lock,
    /// Something was copied.
    Copied,
    /// The charger was plugged in or out.
    Power,
    /// A Bluetooth device came or went.
    Bluetooth,
    /// A download finished.
    Download,
    /// Another song started.
    Song,
    /// The microphone was muted or unmuted by its key or from elsewhere (I25).
    Mic,
}

/// Who wins: higher first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low,
    Normal,
    High,
    /// Answers to what the user just did: a key, a slider. It is never kept waiting by a message.
    Feedback,
    Urgent,
}

impl Kind {
    pub const ALL: [Kind; 13] =
        [Kind::Alarm, Kind::BatteryLow, Kind::Call, Kind::Message, Kind::Volume, Kind::Brightness, Kind::Lock, Kind::Copied, Kind::Power, Kind::Bluetooth, Kind::Download, Kind::Song, Kind::Mic];

    pub fn priority(self) -> Priority {
        match self {
            Kind::Alarm | Kind::BatteryLow => Priority::Urgent,
            Kind::Call | Kind::Message => Priority::High,
            Kind::Volume | Kind::Brightness | Kind::Lock | Kind::Copied | Kind::Mic => Priority::Feedback,
            Kind::Power | Kind::Bluetooth | Kind::Download => Priority::Normal,
            Kind::Song => Priority::Low,
        }
    }
    /// How long it shows, before C4 doubles it. Messages use the user's own length (P2).
    pub fn length(self, message_ms: i64) -> i64 {
        match self {
            Kind::Alarm => 30_000,
            Kind::Call => 20_000,
            Kind::BatteryLow => 6_000,
            Kind::Message => message_ms.clamp(2_000, 20_000),
            Kind::Volume | Kind::Brightness => 1_500,
            Kind::Lock | Kind::Copied => 1_200,
            Kind::Mic => 1_600,
            Kind::Power | Kind::Bluetooth => 3_000,
            Kind::Download => 5_000,
            Kind::Song => 3_000,
        }
    }
    /// How long it may wait for its turn before it is no longer worth showing; `None` waits as long as it takes.
    pub fn patience(self) -> Option<i64> {
        match self {
            Kind::Song | Kind::Lock | Kind::Copied | Kind::Mic => Some(1_500),
            Kind::Volume | Kind::Brightness => Some(500),
            Kind::Power | Kind::Bluetooth => Some(10_000),
            Kind::Alarm | Kind::BatteryLow | Kind::Call | Kind::Message | Kind::Download => None,
        }
    }
    /// Steps of it are one notice: the newest value, and for messages a count.
    fn joins(self) -> bool {
        matches!(self, Kind::Volume | Kind::Brightness | Kind::Message | Kind::Download)
    }
    /// Whether two of this kind are the same thing: one volume, one screen's brightness, one chat.
    fn same(self, a: &str, b: &str) -> bool {
        match self {
            // Ten volume steps on two devices are still the volume.
            Kind::Volume | Kind::Lock | Kind::Song | Kind::Copied | Kind::Power | Kind::BatteryLow | Kind::Mic => true,
            _ => a == b,
        }
    }
}

/// One thing the island says, with what the shell needs to show it (`data`; the newest wins when two are joined).
#[derive(Clone, Debug, PartialEq)]
pub struct Notice<T = ()> {
    pub kind: Kind,
    /// What makes two of a kind the same thing: a device, a screen, an app and chat, a file.
    pub key: String,
    /// A line of text.
    pub text: String,
    /// A value from 0 to 1, for a bar or a ring.
    pub value: Option<f32>,
    /// How many were joined into this one.
    pub count: u32,
    /// When it came, and when it leaves (unless it is held).
    pub since: i64,
    pub until: i64,
    pub data: T,
    /// Time it still had when something more important came in front of it.
    left: Option<i64>,
}

impl Notice<()> {
    pub fn new(kind: Kind, key: &str, text: &str, value: Option<f32>) -> Notice {
        Notice::with(kind, key, text, value, ())
    }
}
impl<T> Notice<T> {
    pub fn with(kind: Kind, key: &str, text: &str, value: Option<f32>, data: T) -> Notice<T> {
        Notice { kind, key: key.into(), text: text.into(), value, count: 1, since: 0, until: 0, data, left: None }
    }
}

/// How the user wants it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    /// Do not disturb, or a focus session.
    pub quiet: bool,
    /// C4: everything stays twice as long.
    pub longer: bool,
    /// P2: how long a message shows.
    pub message_ms: i64,
    /// Messages from one chat this close together are one notice with a count.
    pub join_ms: i64,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { quiet: false, longer: false, message_ms: 5_000, join_ms: 30_000 }
    }
}

impl Rules {
    fn length(&self, k: Kind) -> i64 {
        k.length(self.message_ms) * if self.longer { 2 } else { 1 }
    }
}

/// What happened to a notice that was offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Took {
    /// It shows now.
    Shown,
    /// It was joined into the one that shows, or replaced it.
    Joined,
    /// It waits its turn.
    Waits,
    /// Silenced by do not disturb or focus.
    Silenced,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Queue<T = ()> {
    pub showing: Option<Notice<T>>,
    waiting: Vec<Notice<T>>,
    /// The pointer rests on what shows.
    held: bool,
}
impl<T> Default for Queue<T> {
    fn default() -> Self {
        Queue { showing: None, waiting: vec![], held: false }
    }
}

/// How long a notice stays after the pointer leaves it.
const AFTER_HOLD: i64 = 1_500;

impl<T> Queue<T> {
    pub fn waiting(&self) -> &[Notice<T>] {
        &self.waiting
    }

    /// Offer a notice at `now`.
    pub fn push(&mut self, mut n: Notice<T>, now: i64, r: &Rules) -> Took {
        if r.quiet && n.kind != Kind::Alarm {
            return Took::Silenced;
        }
        n.since = now;
        n.until = now + r.length(n.kind);
        // The same thing again: the one showing takes the news.
        if let Some(s) = self.showing.as_mut().filter(|s| s.kind == n.kind && s.kind.same(&s.key, &n.key)) {
            let count = if n.kind.joins() && n.kind == Kind::Message && now - s.since <= r.join_ms { s.count + n.count } else { n.count };
            let since = if n.kind.joins() { s.since } else { now };
            *s = Notice { count, since, left: None, ..n };
            return Took::Joined;
        }
        // The newest of the same kind replaces the one waiting.
        if let Some(k) = self.waiting.iter().position(|w| w.kind == n.kind && w.kind.same(&w.key, &n.key)) {
            let w = self.waiting.remove(k);
            if n.kind == Kind::Message && now - w.since <= r.join_ms {
                n.count += w.count;
                n.since = w.since;
            }
        } else if n.kind != Kind::Message && n.kind != Kind::Download {
            // Of most kinds only the newest matters at all, whatever it is about.
            self.waiting.retain(|w| w.kind != n.kind);
        }
        match &self.showing {
            None => {
                self.showing = Some(n);
                Took::Shown
            }
            Some(s) if n.kind.priority() > s.kind.priority() => {
                // It comes in front; the other one waits with the time it had left, unless it was only for now.
                let mut s = self.showing.take().unwrap();
                if s.kind.patience().is_none() || s.kind.priority() >= Priority::Feedback {
                    s.left = Some((s.until - now).max(AFTER_HOLD));
                    s.since = now;
                    self.wait(s);
                }
                self.showing = Some(n);
                self.held = false;
                Took::Shown
            }
            Some(_) => {
                self.wait(n);
                Took::Waits
            }
        }
    }

    /// In by priority, after the others of the same priority.
    fn wait(&mut self, n: Notice<T>) {
        let at = self.waiting.iter().position(|w| w.kind.priority() < n.kind.priority()).unwrap_or(self.waiting.len());
        self.waiting.insert(at, n);
    }

    /// The pointer rests on what shows (`true`) or has left it.
    pub fn hold(&mut self, on: bool, now: i64) {
        if self.held && !on {
            if let Some(s) = &mut self.showing {
                s.until = s.until.max(now + AFTER_HOLD);
            }
        }
        self.held = on && self.showing.is_some();
    }

    /// Bring the queue up to `now`: what has had its time leaves, and the next one shows. Returns whether what
    /// shows changed.
    pub fn tick(&mut self, now: i64, r: &Rules) -> bool {
        let gone = self.showing.as_ref().is_some_and(|s| !self.held && s.until <= now);
        if !gone && self.showing.is_some() {
            return false;
        }
        let had = self.showing.take();
        self.held = false;
        // What only mattered then is dropped.
        self.waiting.retain(|w| w.kind.patience().is_none_or(|p| now - w.since <= p));
        if !self.waiting.is_empty() {
            let mut n = self.waiting.remove(0);
            n.until = now + n.left.take().unwrap_or_else(|| r.length(n.kind));
            self.showing = Some(n);
        }
        had.is_some() || self.showing.is_some()
    }

    /// Take a notice away now, as when it was clicked or dismissed.
    pub fn dismiss(&mut self, now: i64, r: &Rules) {
        if let Some(s) = &mut self.showing {
            s.until = now;
        }
        self.held = false;
        self.tick(now, r);
    }

    /// Take away what matches, showing or waiting, as when its program took it back.
    pub fn remove(&mut self, gone: impl Fn(&Notice<T>) -> bool, now: i64, r: &Rules) {
        self.waiting.retain(|w| !gone(w));
        if self.showing.as_ref().is_some_and(&gone) {
            self.showing = None;
            self.held = false;
            self.tick(now, r);
        }
    }
    /// Whether the pointer rests on what shows.
    pub fn held(&self) -> bool {
        self.held
    }

    /// Do not disturb or focus came on: everything but alarms goes quiet at once.
    pub fn hush(&mut self, now: i64, r: &Rules) {
        self.waiting.retain(|w| w.kind == Kind::Alarm);
        if self.showing.as_ref().is_some_and(|s| s.kind != Kind::Alarm) {
            self.showing = None;
            self.held = false;
            self.tick(now, r);
        }
    }

    /// When to look again: when what shows leaves, or when something waiting gets too old. `None`: nothing will
    /// change by itself.
    pub fn next_wake(&self) -> Option<i64> {
        let leave = self.showing.as_ref().filter(|_| !self.held).map(|s| s.until);
        let stale = self.waiting.iter().filter_map(|w| w.kind.patience().map(|p| w.since + p)).min();
        match (leave, stale) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
}

// What the island said (P4).

/// One line of the list of what the island said. Messages of one chat close together are one line with a count.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Heard {
    /// The app's id, for muting it and for its picture; empty for Hyalo itself.
    pub app: String,
    /// The app's name.
    pub name: String,
    pub title: String,
    pub text: String,
    /// Seconds since 1970, UTC, of the newest.
    pub at: i64,
    pub count: u32,
    /// The notification in Windows, to open or dismiss it there; 0 for none.
    pub id: u32,
    /// Where a click leads, when the program said so.
    pub link: Option<String>,
}
impl Default for Heard {
    fn default() -> Self {
        Heard { app: String::new(), name: String::new(), title: String::new(), text: String::new(), at: 0, count: 1, id: 0, link: None }
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct History {
    /// Newest first.
    pub items: Vec<Heard>,
}

/// How many lines the list keeps.
pub const HISTORY: usize = 24;

impl History {
    /// Add what was said. The same chat again within `join_s` seconds counts on the line it has.
    pub fn add(&mut self, h: Heard, join_s: i64) {
        if let Some(i) = self.items.iter().position(|o| o.app == h.app && o.title == h.title && h.at - o.at <= join_s) {
            let old = self.items.remove(i);
            self.items.insert(0, Heard { count: old.count + h.count, ..h });
        } else {
            self.items.insert(0, h);
            self.items.truncate(HISTORY);
        }
    }
    pub fn dismiss(&mut self, i: usize) -> Option<Heard> {
        (i < self.items.len()).then(|| self.items.remove(i))
    }
    /// Everything of one app goes, as when it is muted.
    pub fn forget_app(&mut self, app: &str) {
        self.items.retain(|h| h.app != app);
    }
    /// The lines grouped by app, the app heard from last first; within an app newest first. Indices into `items`.
    pub fn grouped(&self) -> Vec<usize> {
        let mut apps: Vec<&str> = vec![];
        for h in &self.items {
            if !apps.contains(&h.app.as_str()) {
                apps.push(&h.app);
            }
        }
        apps.iter().flat_map(|a| self.items.iter().enumerate().filter(move |(_, h)| h.app == *a).map(|(i, _)| i)).collect()
    }
}

// Downloads (I15).

/// The endings browsers and download tools give a file while it is still coming in.
const UNFINISHED: [&str; 9] = [".crdownload", ".part", ".partial", ".download", ".opdownload", ".tmp", ".!ut", ".!qb", ".aria2"];

/// Whether a file in the downloads folder is still being downloaded, from its name alone.
pub fn unfinished(name: &str) -> bool {
    let lower = name.to_lowercase();
    UNFINISHED.iter().any(|e| lower.ends_with(e)) || lower.starts_with("unconfirmed ") || (lower.starts_with(".com.google.chrome.") && !lower.contains('.'))
}

/// The name a download will have once it is finished, if the browser keeps it in the unfinished name.
/// Chrome's "Unconfirmed 123.crdownload" does not say it yet.
pub fn finished_name(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    if lower.starts_with("unconfirmed ") || lower.starts_with(".com.google.chrome.") {
        return None;
    }
    let cut = UNFINISHED.iter().find(|e| lower.ends_with(*e))?;
    let base = &name[..name.len() - cut.len()];
    // Firefox writes "name.ext.part"; some tools write "name.ext.12345.part".
    let base = match base.rsplit_once('.') {
        Some((head, tail)) if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) && head.contains('.') => head,
        _ => base,
    };
    (!base.is_empty()).then(|| base.to_string())
}

/// What the downloads folder said: a name was added, changed size, was renamed or went away.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Added(String),
    Grew(String, u64),
    Renamed(String, String),
    Removed(String),
}

/// What became of a download.
#[derive(Clone, Debug, PartialEq)]
pub enum Downloaded {
    /// Still coming in.
    Growing,
    /// Done, under its final name.
    Finished(String),
    /// Cancelled, or gone otherwise.
    Gone,
}

/// The downloads that are coming in, known by the unfinished names browsers give them. A file that simply appears
/// is not one of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Downloads {
    /// Unfinished name, the name it will have when known, size so far.
    pub live: Vec<(String, Option<String>, u64)>,
}

impl Downloads {
    pub fn change(&mut self, c: Change) -> Option<Downloaded> {
        match c {
            Change::Added(n) if unfinished(&n) => {
                if !self.live.iter().any(|l| l.0 == n) {
                    let fin = finished_name(&n);
                    self.live.push((n, fin, 0));
                }
                Some(Downloaded::Growing)
            }
            Change::Added(_) => None,
            Change::Grew(n, size) => {
                let l = self.live.iter_mut().find(|l| l.0 == n)?;
                l.2 = size;
                Some(Downloaded::Growing)
            }
            Change::Renamed(old, new) => {
                let i = self.live.iter().position(|l| l.0 == old);
                match i {
                    // From one unfinished name to another, as Chrome does once it knows the name.
                    Some(i) if unfinished(&new) => {
                        self.live[i].0 = new.clone();
                        self.live[i].1 = finished_name(&new).or(self.live[i].1.take());
                        Some(Downloaded::Growing)
                    }
                    Some(i) => {
                        self.live.remove(i);
                        Some(Downloaded::Finished(new))
                    }
                    // Renamed into an unfinished name: it starts being one.
                    None if unfinished(&new) => self.change(Change::Added(new)),
                    None => None,
                }
            }
            Change::Removed(n) => {
                let i = self.live.iter().position(|l| l.0 == n)?;
                self.live.remove(i);
                Some(Downloaded::Gone)
            }
        }
    }
    /// Their sizes, for `downloads_line`. A total is never known from the folder alone.
    pub fn sizes(&self) -> Vec<(u64, Option<u64>)> {
        self.live.iter().map(|l| (l.2, None)).collect()
    }
    /// The name to show for one download: the final one when known.
    pub fn name(&self) -> Option<&str> {
        let l = self.live.first()?;
        Some(l.1.as_deref().unwrap_or(&l.0))
    }
}

/// Several downloads at once: "3 downloads", and how far they are together when all their totals are known.
pub fn downloads_line(sizes: &[(u64, Option<u64>)]) -> (String, Option<f32>) {
    let got: u64 = sizes.iter().map(|s| s.0).sum();
    let total: Option<u64> = sizes.iter().map(|s| s.1).sum();
    let share = total.filter(|t| *t > 0).map(|t| (got as f32 / t as f32).clamp(0.0, 1.0));
    let n = sizes.len() as u64;
    (plural(n, "download", "downloads", ["pobieranie", "pobierania", "pobierań"]), share)
}

// The battery (I12, I22).

/// What changed about the battery that is worth a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Plugged,
    Unplugged,
    /// It went below the first limit, or the second, while on battery.
    Low,
    VeryLow,
}

/// From the battery before and now (percent, plugged in), and the two limits. The first look tells nothing.
pub fn power_news(was: Option<(u8, bool)>, now: (u8, bool), low: u8, very_low: u8) -> Option<Power> {
    let (p0, in0) = was?;
    let (p, on) = now;
    match (in0, on) {
        (false, true) => Some(Power::Plugged),
        (true, false) => Some(Power::Unplugged),
        (true, true) => None,
        (false, false) if p0 > very_low && p <= very_low => Some(Power::VeryLow),
        (false, false) if p0 > low && p <= low => Some(Power::Low),
        _ => None,
    }
}

/// "3 h 20 min", "45 min": Windows' estimate of the time left. Nothing while it does not know, or for a guess
/// beyond a day.
pub fn time_left(minutes: Option<u32>) -> Option<String> {
    let m = minutes.filter(|m| (1..24 * 60).contains(m))?;
    Some(match (m / 60, m % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    })
}

/// A size as people say it: "820 KB", "45 MB", "1.2 GB".
pub fn size(bytes: u64) -> String {
    const K: f64 = 1024.0;
    let b = bytes as f64;
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.0} KB", b / K),
        1_048_576..1_073_741_824 => format!("{:.0} MB", b / K / K),
        _ => format!("{:.1} GB", b / K / K / K),
    }
}

// Lock keys (I14).

/// Whether a lock key is on, from what `GetKeyState` says about it after the key was pressed: the lowest bit.
pub fn lock_on(key_state: i16) -> bool {
    key_state & 1 == 1
}

// Relative times (P5).

/// "now", "22 min ago", "3 h ago", "2 days ago", from how many seconds ago.
pub fn ago(seconds: i64) -> String {
    let s = seconds.max(0);
    match s {
        0..=59 => tr("now").into(),
        60..=3599 => format!("{} {}", s / 60, tr("min ago")),
        3600..=86399 => format!("{} {}", s / 3600, tr("h ago")),
        _ => {
            let d = (s / 86400) as u64;
            plural(d, "day ago", "days ago", ["dzień temu", "dni temu", "dni temu"])
        }
    }
}

/// How long until a relative time reads differently, in seconds: the caller repaints then, and only while it is
/// seen.
pub fn ago_changes_in(seconds: i64) -> i64 {
    let s = seconds.max(0);
    match s {
        0..=59 => 60 - s,
        60..=3599 => 60 - s % 60,
        3600..=86399 => 3600 - s % 3600,
        _ => 86400 - s % 86400,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(kind: Kind, key: &str) -> Notice {
        Notice::new(kind, key, "", None)
    }
    fn r() -> Rules {
        Rules::default()
    }
    fn showing(q: &Queue) -> Option<Kind> {
        q.showing.as_ref().map(|s| s.kind)
    }

    #[test]
    fn the_first_one_shows() {
        let mut q = Queue::default();
        assert_eq!(q.push(n(Kind::Song, ""), 0, &r()), Took::Shown);
        assert_eq!(showing(&q), Some(Kind::Song));
    }
    #[test]
    fn it_leaves_after_its_time() {
        let mut q = Queue::default();
        q.push(n(Kind::Power, ""), 0, &r());
        assert!(!q.tick(2_999, &r()));
        assert!(q.tick(3_000, &r()));
        assert_eq!(q.showing, None);
    }
    #[test]
    fn an_alarm_beats_a_song() {
        let mut q = Queue::default();
        q.push(n(Kind::Song, ""), 0, &r());
        assert_eq!(q.push(n(Kind::Alarm, ""), 100, &r()), Took::Shown);
        assert_eq!(showing(&q), Some(Kind::Alarm));
    }
    #[test]
    fn low_battery_beats_a_song_change() {
        let mut q = Queue::default();
        q.push(n(Kind::BatteryLow, ""), 0, &r());
        assert_eq!(q.push(n(Kind::Song, ""), 100, &r()), Took::Waits);
        assert_eq!(showing(&q), Some(Kind::BatteryLow));
    }
    #[test]
    fn a_song_that_waits_too_long_is_dropped() {
        let mut q = Queue::default();
        q.push(n(Kind::BatteryLow, ""), 0, &r());
        q.push(n(Kind::Song, ""), 100, &r());
        q.tick(6_000, &r());
        assert_eq!(q.showing, None, "a song change six seconds late is not news");
    }
    #[test]
    fn a_message_waits_as_long_as_it_takes() {
        let mut q = Queue::default();
        q.push(n(Kind::Alarm, ""), 0, &r());
        q.push(n(Kind::Message, "chat"), 10, &r());
        q.tick(30_000, &r());
        assert_eq!(showing(&q), Some(Kind::Message));
    }
    #[test]
    fn ten_volume_steps_are_one_notice() {
        let mut q = Queue::default();
        for i in 0..10 {
            let took = q.push(Notice::new(Kind::Volume, "Speakers", "", Some(i as f32 / 10.0)), i * 50, &r());
            assert_eq!(took, if i == 0 { Took::Shown } else { Took::Joined });
        }
        let s = q.showing.as_ref().unwrap();
        assert_eq!(s.value, Some(0.9));
        assert_eq!(s.since, 0, "it stays the same notice");
        assert_eq!(s.until, 450 + 1_500, "each step extends it");
        assert!(q.waiting().is_empty());
    }
    #[test]
    fn volume_on_another_device_is_still_the_volume() {
        let mut q = Queue::default();
        q.push(Notice::new(Kind::Volume, "Speakers", "", Some(0.2)), 0, &r());
        assert_eq!(q.push(Notice::new(Kind::Volume, "Headphones", "", Some(0.5)), 10, &r()), Took::Joined);
        assert_eq!(q.showing.as_ref().unwrap().key, "Headphones");
    }
    #[test]
    fn brightness_of_two_screens_is_two_things() {
        let mut q = Queue::default();
        q.push(n(Kind::Brightness, "laptop"), 0, &r());
        assert_eq!(q.push(n(Kind::Brightness, "monitor"), 10, &r()), Took::Waits);
    }
    #[test]
    fn the_newest_of_a_kind_replaces_the_one_waiting() {
        let mut q = Queue::default();
        q.push(n(Kind::Alarm, ""), 0, &r());
        q.push(Notice::new(Kind::Power, "", "Charging", None), 10, &r());
        q.push(Notice::new(Kind::Power, "", "Unplugged", None), 20, &r());
        assert_eq!(q.waiting().len(), 1);
        assert_eq!(q.waiting()[0].text, "Unplugged");
    }
    #[test]
    fn the_newest_song_replaces_the_one_showing() {
        let mut q = Queue::default();
        q.push(Notice::new(Kind::Song, "", "One", None), 0, &r());
        q.push(Notice::new(Kind::Song, "", "Two", None), 500, &r());
        assert_eq!(q.showing.as_ref().unwrap().text, "Two");
        assert_eq!(q.showing.as_ref().unwrap().until, 3_500);
    }
    #[test]
    fn messages_from_one_chat_are_counted() {
        let mut q = Queue::default();
        for i in 0..4 {
            q.push(Notice::new(Kind::Message, "WhatsApp/Ola", &format!("text {i}"), None), i * 1_000, &r());
        }
        let s = q.showing.as_ref().unwrap();
        assert_eq!((s.count, s.text.as_str()), (4, "text 3"));
    }
    #[test]
    fn messages_far_apart_are_not_counted_together() {
        let mut q = Queue::default();
        let rules = Rules { message_ms: 60_000, ..r() };
        q.push(n(Kind::Message, "chat"), 0, &rules);
        q.push(n(Kind::Message, "chat"), 40_000, &rules);
        assert_eq!(q.showing.as_ref().unwrap().count, 1);
    }
    #[test]
    fn messages_from_two_chats_both_show() {
        let mut q = Queue::default();
        q.push(n(Kind::Message, "a"), 0, &r());
        assert_eq!(q.push(n(Kind::Message, "b"), 10, &r()), Took::Waits);
        q.tick(5_000, &r());
        assert_eq!(q.showing.as_ref().unwrap().key, "b");
    }
    #[test]
    fn waiting_messages_from_one_chat_are_counted_too() {
        let mut q = Queue::default();
        q.push(n(Kind::Alarm, ""), 0, &r());
        q.push(n(Kind::Message, "c"), 10, &r());
        q.push(n(Kind::Message, "c"), 20, &r());
        assert_eq!(q.waiting().len(), 1);
        assert_eq!(q.waiting()[0].count, 2);
    }
    #[test]
    fn a_key_interrupts_a_message_which_comes_back_with_its_time() {
        let mut q = Queue::default();
        q.push(n(Kind::Message, "c"), 0, &r());
        assert_eq!(q.push(n(Kind::Volume, ""), 1_000, &r()), Took::Shown, "turning the volume is answered at once");
        q.tick(2_500, &r());
        let s = q.showing.as_ref().unwrap();
        assert_eq!((s.kind, s.until), (Kind::Message, 2_500 + 4_000));
    }
    #[test]
    fn the_newest_data_wins_when_joined() {
        let mut q: Queue<u32> = Queue::default();
        q.push(Notice::with(Kind::Message, "c", "", None, 1), 0, &r());
        q.push(Notice::with(Kind::Message, "c", "", None, 2), 10, &r());
        assert_eq!(q.showing.as_ref().map(|s| (s.data, s.count)), Some((2, 2)));
    }
    #[test]
    fn taken_back_is_gone_showing_or_waiting() {
        let mut q = Queue::default();
        q.push(n(Kind::Message, "a"), 0, &r());
        q.push(n(Kind::Message, "b"), 0, &r());
        q.push(n(Kind::Message, "c"), 0, &r());
        q.remove(|n| n.key == "b", 10, &r());
        assert_eq!(q.waiting().len(), 1);
        q.remove(|n| n.key == "a", 20, &r());
        assert_eq!(q.showing.as_ref().unwrap().key, "c");
    }
    #[test]
    fn an_alarm_interrupts_a_message_which_comes_back() {
        let mut q = Queue::default();
        q.push(n(Kind::Message, "c"), 0, &r());
        q.push(n(Kind::Alarm, ""), 2_000, &r());
        q.dismiss(3_000, &r());
        let s = q.showing.as_ref().unwrap();
        assert_eq!(s.kind, Kind::Message);
        assert_eq!(s.until, 3_000 + 3_000, "the three seconds it still had");
    }
    #[test]
    fn something_interrupted_keeps_at_least_a_moment() {
        let mut q = Queue::default();
        q.push(n(Kind::Message, "c"), 0, &r());
        q.push(n(Kind::Alarm, ""), 4_900, &r());
        q.dismiss(5_000, &r());
        assert_eq!(q.showing.as_ref().unwrap().until, 5_000 + AFTER_HOLD);
    }
    #[test]
    fn an_interrupted_song_does_not_come_back() {
        let mut q = Queue::default();
        q.push(n(Kind::Song, ""), 0, &r());
        q.push(n(Kind::Message, "c"), 100, &r());
        q.tick(5_100, &r());
        assert_eq!(q.showing, None);
    }
    #[test]
    fn holding_keeps_it() {
        let mut q = Queue::default();
        q.push(n(Kind::Message, "c"), 0, &r());
        q.hold(true, 1_000);
        assert!(!q.tick(60_000, &r()));
        assert_eq!(q.next_wake(), None, "nothing to wake for while it is held");
        q.hold(false, 60_000);
        assert!(!q.tick(61_000, &r()));
        assert!(q.tick(60_000 + AFTER_HOLD, &r()));
    }
    #[test]
    fn holding_nothing_holds_nothing() {
        let mut q = Queue::default();
        q.hold(true, 0);
        q.push(n(Kind::Power, ""), 10, &r());
        assert!(q.tick(3_010, &r()));
    }
    #[test]
    fn something_important_breaks_a_hold() {
        let mut q = Queue::default();
        q.push(n(Kind::Message, "c"), 0, &r());
        q.hold(true, 100);
        q.push(n(Kind::Alarm, ""), 200, &r());
        assert_eq!(showing(&q), Some(Kind::Alarm));
        assert!(q.tick(30_200, &r()), "the alarm is not held by the old hold");
    }
    #[test]
    fn quiet_silences_all_but_alarms() {
        let mut q = Queue::default();
        let quiet = Rules { quiet: true, ..r() };
        for k in Kind::ALL {
            let took = q.push(n(k, ""), 0, &quiet);
            assert_eq!(took == Took::Silenced, k != Kind::Alarm, "{k:?}");
        }
    }
    #[test]
    fn going_quiet_clears_what_is_there() {
        let mut q = Queue::default();
        q.push(n(Kind::Message, "c"), 0, &r());
        q.push(n(Kind::Alarm, ""), 10, &r());
        q.push(n(Kind::Bluetooth, "buds"), 20, &r());
        q.hush(30, &r());
        assert_eq!(showing(&q), Some(Kind::Alarm));
        assert!(q.waiting().is_empty());
        q.push(n(Kind::Message, "c"), 40, &r());
        q.dismiss(50, &r());
        q.hush(60, &r());
        assert_eq!(q.showing, None);
    }
    #[test]
    fn longer_doubles_every_time() {
        let long = Rules { longer: true, ..r() };
        for k in Kind::ALL {
            assert_eq!(long.length(k), 2 * r().length(k), "{k:?}");
        }
    }
    #[test]
    fn message_length_stays_between_two_and_twenty_seconds() {
        assert_eq!(Kind::Message.length(500), 2_000);
        assert_eq!(Kind::Message.length(60_000), 20_000);
        assert_eq!(Kind::Message.length(7_000), 7_000);
    }
    #[test]
    fn waiting_goes_by_priority_then_by_arrival() {
        let mut q = Queue::default();
        q.push(n(Kind::Alarm, ""), 0, &r());
        q.push(n(Kind::Download, "a.zip"), 1, &r());
        q.push(n(Kind::Message, "x"), 2, &r());
        q.push(n(Kind::Download, "b.zip"), 3, &r());
        q.push(n(Kind::Message, "y"), 4, &r());
        let order: Vec<_> = q.waiting().iter().map(|w| w.key.as_str()).collect();
        assert_eq!(order, ["x", "y", "a.zip", "b.zip"]);
    }
    #[test]
    fn next_wake_is_the_sooner_of_leaving_and_going_stale() {
        let mut q = Queue::default();
        assert_eq!(q.next_wake(), None);
        q.push(n(Kind::Message, "c"), 0, &r());
        assert_eq!(q.next_wake(), Some(5_000));
        q.push(n(Kind::Song, ""), 100, &r());
        assert_eq!(q.next_wake(), Some(1_600));
    }
    #[test]
    fn a_hundred_messages_in_a_second_stay_calm() {
        let mut q = Queue::default();
        for i in 0..100 {
            q.push(Notice::new(Kind::Message, &format!("chat {}", i % 3), "", None), i * 10, &r());
        }
        // One shows, one waits for each other chat; nothing piles up.
        assert!(q.waiting().len() <= 2, "{}", q.waiting().len());
        let total: u32 = q.showing.iter().chain(q.waiting()).map(|n| n.count).sum();
        assert_eq!(total, 100, "every message is counted somewhere");
    }
    #[test]
    fn a_dismissed_notice_makes_room_at_once() {
        let mut q = Queue::default();
        q.push(n(Kind::Message, "a"), 0, &r());
        q.push(n(Kind::Message, "b"), 0, &r());
        q.dismiss(100, &r());
        assert_eq!(q.showing.as_ref().unwrap().key, "b");
        assert_eq!(q.showing.as_ref().unwrap().until, 100 + 5_000);
    }
    #[test]
    fn every_kind_has_a_length_and_a_place() {
        for k in Kind::ALL {
            assert!(k.length(5_000) >= 1_000, "{k:?}");
            if let Some(p) = k.patience() {
                assert!(p > 0 && k.priority() != Priority::Urgent && k.priority() != Priority::High, "{k:?}");
            }
        }
        assert!(Kind::Alarm.priority() > Kind::Volume.priority());
        assert!(Kind::Volume.priority() > Kind::Message.priority());
        assert!(Kind::Message.priority() > Kind::Download.priority());
        assert!(Kind::Download.priority() > Kind::Song.priority());
    }

    fn heard(app: &str, title: &str, at: i64) -> Heard {
        Heard { app: app.into(), name: app.into(), title: title.into(), at, ..Default::default() }
    }
    #[test]
    fn the_history_keeps_the_last_24() {
        let mut h = History::default();
        for i in 0..30 {
            h.add(heard("a", &format!("chat {i}"), i), 30);
        }
        assert_eq!(h.items.len(), HISTORY);
        assert_eq!(h.items[0].title, "chat 29");
    }
    #[test]
    fn the_history_counts_one_chat_together() {
        let mut h = History::default();
        for i in 0..100 {
            h.add(heard("wa", &format!("chat {}", i % 3), i / 100), 30);
        }
        assert_eq!(h.items.len(), 3);
        assert_eq!(h.items.iter().map(|x| x.count).sum::<u32>(), 100, "nothing is lost");
        h.add(heard("wa", "chat 0", 1000), 30);
        assert_eq!(h.items.len(), 4, "much later it is a line of its own");
    }
    #[test]
    fn the_history_is_grouped_by_app() {
        let mut h = History::default();
        h.add(heard("a", "1", 0), 0);
        h.add(heard("b", "2", 1), 0);
        h.add(heard("a", "3", 2), 0);
        h.add(heard("c", "4", 3), 0);
        let order: Vec<_> = h.grouped().into_iter().map(|i| h.items[i].title.as_str()).collect();
        assert_eq!(order, ["4", "3", "1", "2"]);
        h.forget_app("a");
        assert_eq!(h.items.len(), 2);
        assert_eq!(h.dismiss(5), None);
        assert_eq!(h.dismiss(0).map(|x| x.title), Some("4".to_string()));
    }
    #[test]
    fn the_history_survives_a_restart_as_json() {
        let mut h = History::default();
        h.add(Heard { link: Some("x://y".into()), ..heard("a", "t", 5) }, 0);
        let back: History = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back, h);
        assert_eq!(serde_json::from_str::<History>("{}").unwrap(), History::default());
    }
    #[test]
    fn unfinished_download_names() {
        for name in ["setup.exe.crdownload", "Unconfirmed 123456.crdownload", "movie.mkv.part", "a.zip.PART", "file.opdownload", "x.iso.partial", "y.zip.download", "z.tmp", "t.!ut", "w.aria2"] {
            assert!(unfinished(name), "{name}");
        }
        for name in ["setup.exe", "partition.txt", "notes.md", "photo.jpg", "report.pdf", "crdownload.txt"] {
            assert!(!unfinished(name), "{name}");
        }
    }
    #[test]
    fn finished_names_from_unfinished_ones() {
        assert_eq!(finished_name("setup.exe.crdownload").as_deref(), Some("setup.exe"));
        assert_eq!(finished_name("movie.mkv.part").as_deref(), Some("movie.mkv"));
        assert_eq!(finished_name("movie.mkv.82737.part").as_deref(), Some("movie.mkv"));
        assert_eq!(finished_name("Unconfirmed 123456.crdownload"), None);
        assert_eq!(finished_name("setup.exe"), None);
        assert_eq!(finished_name(".part"), None);
    }
    #[test]
    fn a_chrome_download_from_start_to_end() {
        let mut d = Downloads::default();
        assert_eq!(d.change(Change::Added("Unconfirmed 1234.crdownload".into())), Some(Downloaded::Growing));
        assert_eq!(d.name(), Some("Unconfirmed 1234.crdownload"));
        d.change(Change::Renamed("Unconfirmed 1234.crdownload".into(), "setup.exe.crdownload".into()));
        assert_eq!(d.name(), Some("setup.exe"));
        assert_eq!(d.change(Change::Grew("setup.exe.crdownload".into(), 5_000)), Some(Downloaded::Growing));
        assert_eq!(d.sizes(), [(5_000, None)]);
        assert_eq!(d.change(Change::Renamed("setup.exe.crdownload".into(), "setup.exe".into())), Some(Downloaded::Finished("setup.exe".into())));
        assert!(d.live.is_empty());
    }
    #[test]
    fn a_cancelled_download_is_gone() {
        let mut d = Downloads::default();
        d.change(Change::Added("movie.mkv.part".into()));
        assert_eq!(d.change(Change::Removed("movie.mkv.part".into())), Some(Downloaded::Gone));
        assert!(d.live.is_empty());
    }
    #[test]
    fn files_that_just_appear_are_not_downloads() {
        let mut d = Downloads::default();
        assert_eq!(d.change(Change::Added("photo.jpg".into())), None);
        assert_eq!(d.change(Change::Grew("photo.jpg".into(), 10)), None);
        assert_eq!(d.change(Change::Renamed("photo.jpg".into(), "photo2.jpg".into())), None);
        assert_eq!(d.change(Change::Removed("photo2.jpg".into())), None);
        assert!(d.live.is_empty());
    }
    #[test]
    fn several_downloads_are_counted_together() {
        let mut d = Downloads::default();
        d.change(Change::Added("a.zip.crdownload".into()));
        d.change(Change::Added("b.zip.part".into()));
        d.change(Change::Added("a.zip.crdownload".into()));
        assert_eq!(d.live.len(), 2, "the same name twice is one download");
        assert_eq!(downloads_line(&d.sizes()).0, "2 downloads");
    }
    #[test]
    fn several_downloads_in_one_line() {
        let (line, share) = downloads_line(&[(50, Some(100))]);
        assert_eq!((line.as_str(), share), ("1 download", Some(0.5)));
        let (line, share) = downloads_line(&[(50, Some(100)), (25, Some(100)), (0, Some(100))]);
        assert_eq!((line.as_str(), share), ("3 downloads", Some(0.25)));
        // One total unknown: no progress, only that it grows.
        assert_eq!(downloads_line(&[(50, Some(100)), (10, None)]).1, None);
    }
    #[test]
    fn power_news_from_before_and_now() {
        assert_eq!(power_news(None, (50, true), 20, 10), None, "the first look says nothing");
        assert_eq!(power_news(Some((50, false)), (50, true), 20, 10), Some(Power::Plugged));
        assert_eq!(power_news(Some((50, true)), (50, false), 20, 10), Some(Power::Unplugged));
        assert_eq!(power_news(Some((21, false)), (20, false), 20, 10), Some(Power::Low));
        assert_eq!(power_news(Some((20, false)), (19, false), 20, 10), None, "said once, not at every step");
        assert_eq!(power_news(Some((11, false)), (10, false), 20, 10), Some(Power::VeryLow));
        assert_eq!(power_news(Some((25, false)), (8, false), 20, 10), Some(Power::VeryLow), "a jump past both says the worse");
        assert_eq!(power_news(Some((19, true)), (20, true), 20, 10), None);
        assert_eq!(power_news(Some((30, true)), (15, true), 20, 10), None, "plugged in it is not low");
    }
    #[test]
    fn time_left_only_when_known() {
        assert_eq!(time_left(None), None);
        assert_eq!(time_left(Some(0)), None);
        assert_eq!(time_left(Some(45)).as_deref(), Some("45 min"));
        assert_eq!(time_left(Some(120)).as_deref(), Some("2 h"));
        assert_eq!(time_left(Some(200)).as_deref(), Some("3 h 20 min"));
        assert_eq!(time_left(Some(5000)), None, "a guess of days is not an estimate");
    }
    #[test]
    fn sizes_as_people_say_them() {
        assert_eq!(size(500), "500 B");
        assert_eq!(size(820 * 1024), "820 KB");
        assert_eq!(size(45 * 1024 * 1024), "45 MB");
        assert_eq!(size(1288 * 1024 * 1024), "1.3 GB");
    }
    #[test]
    fn lock_key_states() {
        assert!(lock_on(0x0001));
        assert!(lock_on(-127)); // held down and on: 0xff81
        assert!(!lock_on(0x0000));
        assert!(!lock_on(-128)); // held down, off: 0xff80
    }
    #[test]
    fn relative_times() {
        assert_eq!(ago(0), "now");
        assert_eq!(ago(-5), "now");
        assert_eq!(ago(59), "now");
        assert_eq!(ago(60), "1 min ago");
        assert_eq!(ago(22 * 60 + 30), "22 min ago");
        assert_eq!(ago(3 * 3600 + 10), "3 h ago");
        assert_eq!(ago(86400), "1 day ago");
        assert_eq!(ago(3 * 86400), "3 days ago");
    }
    #[test]
    fn relative_times_change_on_time() {
        assert_eq!(ago_changes_in(0), 60);
        assert_eq!(ago_changes_in(59), 1);
        assert_eq!(ago_changes_in(61), 59);
        assert_eq!(ago_changes_in(3600), 3600);
        for s in [0, 30, 59, 60, 119, 3599, 3600, 7199, 86399, 86400] {
            let d = ago_changes_in(s);
            assert!(d > 0 && ago(s + d) != ago(s) || ago(s + d - 1) == ago(s), "{s}");
            assert_eq!(ago(s + d - 1), ago(s), "{s} still reads the same just before");
        }
    }
}
