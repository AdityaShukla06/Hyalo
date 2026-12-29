//! The data of the widgets. A source runs only while a widget that needs it can be seen, and once for all of
//! them; nothing has a timer of its own: one wake-up is planned for the next thing that changes. Everything that
//! goes online goes through one polite fetcher and asks nothing while the computer is offline.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::views::topic;
use smooth_compose::Bitmap;
use smooth_core::feeds::{self, Air, Rates};
use smooth_core::widgets::{self as w, opt, topic as t, Kind};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use smooth_platform::util::thread;
use std::time::Instant;

/// What came back from a source.
pub enum Got {
    /// A photo widget's picture, from which file.
    Photo(u32, String, Option<Pixels>),
    /// Rates for a base, or the wait the server asked for after an error.
    Rates(String, Result<Rates, Option<u64>>),
    /// An address of a website check: its status and time, or nothing in time.
    Site(String, Option<(u16, u32)>),
    Ping(String, Option<f32>),
    Air(Result<Air, Option<u64>>),
    /// A picture or folder was chosen for a photo widget.
    Picked(u32, String),
}

/// Seconds on a clock that only goes forward.
fn steady() -> f64 {
    crate::state::clock() as f64 / 1000.0
}
const AGENT: &str = concat!("Hyalo/", env!("CARGO_PKG_VERSION"));

/// Pictures a photo widget can show.
fn pictures(dir: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "bmp" | "webp" | "gif")))
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

impl App {
    /// Start what the widgets that can be seen need and plan the next wake-up. Returns whether they need the
    /// system stats, which the frame measures together with the island.
    pub fn widget_sources(&mut self) -> bool {
        let seen = self.seen_widgets();
        let need = w::topics(&seen);
        let now = steady();
        let online = self.st.net.online;
        let battery = self.st.battery.as_ref().is_some_and(|b| !b.plugged);
        let mut due: Vec<f64> = vec![];
        if need & t::ZONES != 0 {
            let year = smooth_core::date::Date::of(self.st.now).y;
            for c in seen.iter().filter(|c| c.kind == Kind::Clock) {
                let id = c.get(opt::ZONE).to_string();
                if !id.is_empty() && !self.st.gadgets.zones.contains_key(&id) {
                    if let Some(r) = os::gadgets::zone(&id, year) {
                        self.st.gadgets.zones.insert(id, r);
                        self.dirty |= topic::WIDGETS;
                    }
                }
            }
        }
        if need & t::SCREENS != 0 && self.st.gadgets.displays.is_empty() {
            self.st.gadgets.displays = os::gadgets::displays();
            self.dirty |= topic::WIDGETS;
        }
        if need & t::PHOTO != 0 {
            for c in seen.iter().filter(|c| c.kind == Kind::Photo) {
                due.extend(self.photo(c, now));
            }
        }
        if need & t::RATES != 0 {
            due.extend(self.rates(&seen, now, online));
        }
        if need & t::SITES != 0 {
            let every = w::interval(t::SITES, battery).unwrap_or(300.0);
            let urls: Vec<String> = seen.iter().filter(|c| c.kind == Kind::Website).flat_map(|c| w::sites(c.get(opt::SITES))).collect();
            self.st.gadgets.sites.retain(|s| urls.contains(&s.url));
            for u in urls {
                if !self.st.gadgets.sites.iter().any(|s| s.url == u) {
                    self.st.gadgets.sites.push(w::Site { url: u.clone(), ..Default::default() });
                }
                due.extend(self.ask(&format!("site:{u}"), every, now, online, move |link| {
                    let r = os::web::probe(&u);
                    link.send(Msg::Gadget(Got::Site(u, r)));
                }));
            }
        }
        if need & t::PING != 0 {
            let hosts: Vec<String> = seen.iter().filter(|c| c.kind == Kind::Ping).map(|c| if c.get(opt::HOST).is_empty() { "1.1.1.1".into() } else { c.get(opt::HOST).trim().to_string() }).collect();
            for h in hosts {
                due.extend(self.ask(&format!("ping:{h}"), 2.0, now, online, move |link| {
                    let r = os::gadgets::ping(&h);
                    link.send(Msg::Gadget(Got::Ping(h, r)));
                }));
            }
        }
        if need & t::AIR != 0 {
            if let Some(town) = self.st.cfg.weather.town.clone() {
                let every = w::interval(t::AIR, battery).unwrap_or(3600.0);
                due.extend(self.ask("air", every, now, online, move |link| {
                    let url = format!("https://air-quality-api.open-meteo.com/v1/air-quality?latitude={:.3}&longitude={:.3}&current=us_aqi,european_aqi,pm2_5&timezone=auto", town.lat, town.lon);
                    let r = match os::web::ask(&url, AGENT) {
                        Ok(r) if r.code == 200 => feeds::air(&String::from_utf8_lossy(&r.body)).ok_or(None),
                        Ok(r) => Err(r.retry_after),
                        Err(_) => Err(None),
                    };
                    link.send(Msg::Gadget(Got::Air(r)));
                }));
            }
        }
        // One wake-up: the next second for a clock with seconds, or the next source that is due.
        let local = self.st.now as f64 + (smooth_platform::util::now_ms().rem_euclid(1000)) as f64 / 1000.0;
        let seconds = seen.iter().map(|c| c.every()).filter(|e| *e == w::Every::Second);
        let next = w::plan(local, seconds, due.iter().map(|d| local + (d - now)));
        self.cancel(Tick::Widgets);
        if let Some(at) = next {
            self.after(Tick::Widgets, ((at - local) * 1000.0).clamp(5.0, 3_600_000.0) as u64);
        }
        need & t::STATS != 0
    }
    /// Ask an online source through the polite fetcher if it is due; returns when it is due next.
    fn ask(&mut self, key: &str, every: f64, now: f64, online: bool, job: impl FnOnce(crate::jobs::Link) + Send + 'static) -> Option<f64> {
        // Measurements use made-up data and never go online.
        if self.cost.is_some() {
            return None;
        }
        let p = self.st.gadgets.polite.entry(key.to_string()).or_default();
        if p.due(now, every, online) {
            p.start(now);
            let link = self.link.clone();
            thread("widget", move || job(link));
            return None;
        }
        // Offline, there is nothing to plan for: the network says when it is back.
        p.next(every).filter(|_| online)
    }
    fn photo(&mut self, c: &w::Widget, now: f64) -> Option<f64> {
        let path = c.get(opt::PATH).to_string();
        if path.is_empty() {
            return None;
        }
        let minutes = c.num(opt::MINUTES, 5.0).max(5.0) as i64;
        let folder = std::path::Path::new(&path).is_dir();
        let every = if folder { minutes as f64 * 60.0 } else { 1e9 };
        let key = format!("photo:{}", c.id);
        let have = self.st.gadgets.photos.get(&c.id).map(|p| p.0.clone());
        let p = self.st.gadgets.polite.entry(key).or_default();
        // A picture of another file than chosen now is replaced at once.
        let changed = have.as_ref().is_some_and(|h| !folder && *h != path);
        if p.busy || !(changed || have.is_none() || p.due(now, every, true)) {
            return p.next(every).filter(|_| folder);
        }
        p.start(now);
        let id = c.id;
        let (w, h) = c.dims();
        // Loaded at the size it is shown, on the sharpest screen there is.
        let k = smooth_platform::util::monitors().iter().map(|m| m.scale).fold(1.0, f32::max) * self.st.cfg.general.scale;
        let side = (w.max(h) * k).ceil() as u32;
        let slot = (smooth_platform::util::now() / (minutes * 60)) as usize;
        let link = self.link.clone();
        thread("photo", move || {
            let file = if folder {
                let all = pictures(&path);
                if all.is_empty() {
                    None
                } else {
                    Some(all[slot % all.len()].clone())
                }
            } else {
                Some(path)
            };
            let px = file.as_ref().and_then(|f| os::image::load(f, side).ok());
            link.send(Msg::Gadget(Got::Photo(id, file.unwrap_or_default(), px)));
        });
        None
    }
    fn rates(&mut self, seen: &[w::Widget], now: f64, online: bool) -> Vec<f64> {
        let mut want: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for c in seen.iter().filter(|c| c.kind == Kind::Currency) {
            let base = feeds::currencies(c.get(opt::BASE)).first().cloned().unwrap_or("EUR".into());
            let q = feeds::currencies(if c.get(opt::QUOTES).is_empty() { "USD,INR,GBP" } else { c.get(opt::QUOTES) });
            want.entry(base).or_default().extend(q);
        }
        let utc = smooth_platform::util::now();
        let mut due = vec![];
        for (base, mut quotes) in want {
            quotes.retain(|q| *q != base);
            quotes.sort();
            quotes.dedup();
            let have = self.st.gadgets.rates.get(&base);
            // Once a day is enough: only when the bank has published newer ones, or other currencies are wanted.
            let missing = have.is_none_or(|r| quotes.iter().any(|q| !r.rates.iter().any(|x| &x.0 == q)));
            let stale = have.is_some_and(|r| feeds::rates_stale(r.date, utc));
            let every = if missing || stale { 1800.0 } else { 6.0 * 3600.0 };
            if !(missing || stale) {
                // Look again when the next rates should be out.
                continue;
            }
            let key = format!("rates:{base}");
            let b = base.clone();
            due.extend(self.ask(&key, every, now, online, move |link| {
                let url = format!("https://api.frankfurter.dev/v1/latest?base={b}&symbols={}", quotes.join(","));
                let r = match os::web::ask(&url, AGENT) {
                    Ok(r) if r.code == 200 => feeds::rates(&String::from_utf8_lossy(&r.body)).ok_or(None),
                    Ok(r) => Err(r.retry_after),
                    Err(_) => Err(None),
                };
                link.send(Msg::Gadget(Got::Rates(b, r)));
            }));
        }
        due
    }

    /// A source answered.
    pub fn got(&mut self, g: Got) {
        let now = steady();
        let mut done = |key: &str, ok: bool, wait: Option<u64>| {
            let p = self.st.gadgets.polite.entry(key.to_string()).or_default();
            if ok {
                p.ok();
                self.st.gadgets.failed.remove(key);
            } else {
                p.failed(now, wait);
                self.st.gadgets.failed.insert(key.to_string());
            }
        };
        match g {
            Got::Photo(id, file, px) => {
                done(&format!("photo:{id}"), px.is_some(), None);
                match px {
                    Some(p) => {
                        self.st.gadgets.photos.insert(id, (file, Bitmap::new(p.w, p.h, p.bgra), Instant::now()));
                    }
                    None => {
                        self.st.gadgets.photos.remove(&id);
                    }
                }
            }
            Got::Rates(base, r) => {
                let ok = r.is_ok();
                let wait = r.as_ref().err().copied().flatten();
                done(&format!("rates:{base}"), ok, wait);
                if let Ok(r) = r {
                    self.st.gadgets.rates.insert(base, r);
                }
            }
            Got::Site(url, r) => {
                done(&format!("site:{url}"), true, None);
                let utc = smooth_platform::util::now();
                if let Some(s) = self.st.gadgets.sites.iter_mut().find(|s| s.url == url) {
                    s.heard(r.map(|x| x.0), r.map(|x| x.1), utc);
                }
            }
            Got::Ping(host, ms) => {
                done(&format!("ping:{host}"), true, None);
                let v = self.st.gadgets.pings.entry(host).or_default();
                v.push_back(ms);
                while v.len() > 30 {
                    v.pop_front();
                }
            }
            Got::Picked(id, path) => {
                self.st.gadgets.photos.remove(&id);
                self.st.gadgets.polite.remove(&format!("photo:{id}"));
                self.set(move |c| {
                    if let Some(x) = c.widgets.get_mut(id) {
                        x.set(opt::PATH, &path);
                    }
                });
            }
            Got::Air(r) => {
                let ok = r.is_ok();
                done("air", ok, r.as_ref().err().copied().flatten());
                if let Ok(a) = r {
                    self.st.gadgets.air = Some(a);
                }
            }
        }
        self.dirty |= topic::WIDGETS;
    }
    /// Forget what was fetched for widgets that are gone, so their memory goes too.
    pub fn widgets_tidy(&mut self) {
        let ids: Vec<u32> = self.st.cfg.widgets.items.iter().map(|c| c.id).collect();
        self.st.gadgets.photos.retain(|id, _| ids.contains(id));
        let any = |k: Kind| self.st.cfg.widgets.items.iter().any(|c| c.kind == k);
        if !any(Kind::Currency) {
            self.st.gadgets.rates.clear();
        }
        if !any(Kind::Ping) {
            self.st.gadgets.pings.clear();
        }
        if !any(Kind::Website) {
            self.st.gadgets.sites.clear();
        }
        if !any(Kind::Air) {
            self.st.gadgets.air = None;
        }
    }
}

/// The options of a copy that are typed, by their place in a widget field's number.
pub const FIELDS: [&str; 9] = [opt::TEXT, opt::CITY, opt::DATE, opt::NAME, opt::BASE, opt::QUOTES, opt::SITES, opt::HOST, opt::COLOUR];
/// The field in which an option of a copy is typed.
pub fn field(id: u32, key: &str) -> crate::state::Field {
    crate::state::Field::Widget(id << 4 | FIELDS.iter().position(|k| *k == key).unwrap_or(0) as u32)
}
fn split(n: u32) -> (u32, &'static str) {
    (n >> 4, FIELDS[(n & 15) as usize % FIELDS.len()])
}

impl App {
    /// Start writing into a widget, or into one of its options: the field begins with what is there.
    pub fn widget_field(&mut self, n: u32) {
        let (id, key) = split(n);
        let now = self.st.cfg.widgets.get(id).map(|c| c.get(key).to_string()).unwrap_or_default();
        let f = crate::state::Field::Widget(n);
        if self.st.field != Some(f) {
            self.st.drafts.insert(f, smooth_core::edit::TextBox::new(if key == opt::CITY { "" } else { &now }));
        }
        self.set_field(Some(f));
    }
    /// Saved as it is typed: the words of a note or a text, a name, a date. Addresses wait for Enter.
    pub fn widget_typed(&mut self, n: u32) {
        let (id, key) = split(n);
        if matches!(key, k if k == opt::TEXT || k == opt::NAME || k == opt::DATE) {
            let text = self.st.draft(crate::state::Field::Widget(n)).to_string();
            self.set(move |c| {
                if let Some(x) = c.widgets.get_mut(id) {
                    x.set(key, &text);
                }
            });
        }
        self.dirty |= topic::EDIT;
    }
    /// Enter in a widget's field.
    pub fn widget_submit(&mut self, n: u32) {
        let (id, key) = split(n);
        let f = crate::state::Field::Widget(n);
        let text = self.st.draft(f).trim().to_string();
        if key == opt::CITY {
            let Some((city, zone)) = smooth_core::zones::find(&text).first().copied() else { return };
            self.st.drafts.insert(f, Default::default());
            self.set(move |c| {
                if let Some(x) = c.widgets.get_mut(id) {
                    x.set(opt::CITY, city);
                    x.set(opt::ZONE, zone);
                }
            });
        } else if key == opt::TEXT && self.st.cfg.widgets.get(id).is_some_and(|c| c.kind == Kind::Note) {
            // A note goes on to the next line.
            if let Some(t) = self.st.drafts.get_mut(&f) {
                t.insert("\n");
            }
            self.widget_typed(n);
            return;
        } else {
            self.save_widget_field(n);
        }
        self.set_field(None);
    }
    /// What a widget field holds becomes its option.
    pub fn save_widget_field(&mut self, n: u32) {
        let (id, key) = split(n);
        if key == opt::CITY {
            return;
        }
        let raw = self.st.draft(crate::state::Field::Widget(n)).to_string();
        let text = if key == opt::TEXT { raw } else { raw.trim().to_string() };
        // A colour that cannot be read is not kept.
        if key == opt::COLOUR && !text.is_empty() && smooth_core::color::Color::parse(&text).is_none() {
            return;
        }
        self.set(move |c| {
            if let Some(x) = c.widgets.get_mut(id) {
                x.set(key, &text);
            }
        });
    }
}
