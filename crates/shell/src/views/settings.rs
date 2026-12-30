//! Settings. Every row comes from the registry in `smooth_core::features`; a few settings have a control
//! of their own (lists, profiles, shortcuts). Every change applies at once.
use super::bar::{limit, utc};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::features::{self as reg, Feature, Kind as K};
use smooth_core::i18n::{plural, tr};
use smooth_core::release::{Version, UPDATES};
use smooth_core::shortcuts;
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 900.0;
pub const H: f32 = 640.0;
const NAV: f32 = 224.0;
const PAD: f32 = 16.0;
const ROUND: f32 = 14.0;

fn glyph(p: Page) -> char {
    match p {
        Page::General => g::SETTINGS,
        Page::Accessibility => g::ACCESS,
        Page::Look => g::BRUSH,
        Page::Island => g::HOME,
        Page::Taskbar => g::APPS,
        Page::Panels => g::BELL,
        Page::Widgets => g::GLOBE,
        Page::Wallpaper => g::PICTURE,
        Page::Microphone => g::MIC,
        Page::Agents => g::BOLT,
        Page::Keys => g::KEYBOARD,
        Page::Performance => g::SPEED,
        Page::Privacy => g::SHIELD,
        Page::About => g::INFO,
        Page::All => g::MORE,
    }
}

/// How large text is, from the accessibility settings.
pub fn text_scale(st: &State) -> f32 {
    match st.mine().access.text {
        0 => st.look.text_scale,
        n => n as f32 / 100.0,
    }
    .clamp(0.9, 2.0)
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let t = text_scale(ui.st);
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(40.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(smooth_core::APP, top, 15.0, 600, c.text);
    let search = nav.cut_top(40.0 * t.min(1.3)).inset(0.0, 3.0);
    ui.field(search, Field::Settings, tr("Find a setting"), Some(g::SEARCH), 13.0 * t.min(1.25));
    nav.cut_top(6.0);
    let row = (34.0 * t).max(34.0).min(nav.h / Page::ALL.len() as f32);
    for x in Page::ALL {
        let r = nav.cut_top(row).inset(0.0, 1.0);
        let on = x == p && ui.st.draft(Field::Settings).trim().is_empty();
        if on {
            ui.out.ring = Some((r, 11.0));
        }
        let name = tr(x.title());
        ui.spot(r, name, 11.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(glyph(x), q.cut_left(18.0), 14.0, if on { c.accent } else { c.dim });
        q.cut_left(11.0);
        ui.text(name, q, (12.5 * t).min(row * 0.48), if on { 600 } else { 400 }, c.text);
        if x == Page::About && ui.st.update.newer().is_some() {
            ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
        }
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let head = a.cut_top(42.0 * t.min(1.4));
    let q = ui.st.draft(Field::Settings).trim().to_string();
    let title = if q.is_empty() { tr(p.title()).to_string() } else { format!("{} “{q}”", tr("Settings for")) };
    ui.text(&title, head, 20.0 * t, 600, c.text);
    a.cut_top(8.0);
    // Measure the page by laying it out without painting.
    let h = {
        let mut l = List { ui, a: rect(0.0, 0.0, a.w, 1e5), dry: true, t };
        rows(&mut l, p);
        1e5 - l.a.h
    };
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    let t = text_scale(ui.st);
    rows(&mut List { ui, a, dry: false, t }, p);
}

pub(super) struct List<'u, 'a, 'p> {
    pub(super) ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
    /// Text scale.
    t: f32,
}

pub(super) type Pick<'x> = (&'x str, bool, Act);

/// A row's parts besides its title and description.
#[derive(Default)]
pub(super) struct Extra<'x> {
    /// Small labels after the title.
    pub(super) tags: Vec<&'x str>,
    /// Greyed out, with the reason under the description.
    pub(super) why_not: Option<String>,
    pub(super) lit: bool,
}

impl List<'_, '_, '_> {
    /// The island as it looks with these settings.
    fn preview(&mut self) {
        let h = super::preview::height(self.ui.st, self.ui.p.shared(), self.a.w - 32.0);
        let r = self.a.cut_top(h + 6.0);
        if !self.dry {
            super::preview::draw(self.ui, rect(r.x, r.y, r.w, h));
        }
    }
    pub(super) fn section(&mut self, s: &str) {
        self.a.cut_top(10.0);
        let r = self.a.cut_top(26.0 * self.t);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5 * self.t, 600, self.ui.c.dim);
        }
    }
    /// A card with title and description on the left and room for a control. `ctl`: its width; when the text
    /// would have too little room, the control goes below the text, `below` high. Returns the card and the
    /// place for the control.
    fn card(&mut self, title: &str, sub: &str, ctl: f32, below: f32, x: &Extra) -> Option<(Rect, Rect)> {
        let t = self.t;
        let w = self.a.w - 2.0 * PAD;
        let under = ctl > w * 0.5;
        let text_w = if under { w } else { w - ctl - 16.0 };
        let sh = self.ui.p.shared();
        let tags_w: f32 = x.tags.iter().map(|s| sh.measure(s, 11.0 * t, 600, None).0 + 18.0).sum();
        let title_h = sh.measure(title, 13.5 * t, 500, Some((text_w - tags_w).max(40.0))).1.max(18.0 * t);
        let mut sub = sub.to_string();
        if let Some(why) = &x.why_not {
            sub = if sub.is_empty() { why.clone() } else { format!("{sub} {why}") };
        }
        let sub_h = if sub.is_empty() { 0.0 } else { sh.measure(&sub, 12.0 * t, 400, Some(text_w)).1 + 3.0 };
        let text_h = title_h + sub_h;
        let h = if under { 14.0 + text_h + 8.0 + below + 12.0 } else { (text_h + 26.0).max(52.0 * t.min(1.2)) };
        let r = self.a.cut_top(h + 6.0).inset(0.0, 3.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROUND, c.card);
        if x.lit {
            self.ui.out.ring = Some((r, ROUND));
        }
        let q = r.inset(PAD, 0.0);
        let top = if under { r.y + 14.0 } else { r.y + (r.h - text_h) / 2.0 };
        let dim = x.why_not.is_some();
        let tc = if dim { c.faint } else { c.text };
        self.ui.p.text(
            title,
            rect(q.x, top, text_w - tags_w, title_h + 2.0),
            smooth_compose::painter::TextStyle { size: 13.5 * t, weight: 500, align: smooth_compose::painter::Align::Left, color: tc, wrap: true },
        );
        let mut tx = q.x + sh.measure(title, 13.5 * t, 500, None).0.min(text_w - tags_w) + 8.0;
        for tag in &x.tags {
            let tw = sh.measure(tag, 11.0 * t, 600, None).0 + 12.0;
            let tr_ = rect(tx, top + (title_h.min(20.0 * t) - 18.0 * t) / 2.0, tw, 18.0 * t);
            self.ui.p.fill(tr_, 6.0, c.track);
            self.ui.center(tag, tr_, 11.0 * t, 600, c.dim);
            tx += tw + 6.0;
        }
        if !sub.is_empty() {
            self.ui.para(&sub, rect(q.x, top + title_h + 3.0, text_w, sub_h + 2.0), 12.0 * t, if dim { c.faint } else { c.dim });
        }
        let place = if under { rect(q.x, r.bottom() - 12.0 - below, w, below) } else { rect(q.right() - ctl, r.y, ctl, r.h) };
        Some((r, place))
    }
    pub(super) fn note(&mut self, s: &str) {
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5 * self.t, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5 * self.t, self.ui.c.dim);
        }
    }
    /// One thing and its value, close together: for lists that are read, not used.
    pub(super) fn line(&mut self, title: &str, value: &str) {
        self.line_about(title, "", value);
    }
    pub(super) fn line_about(&mut self, title: &str, about: &str, value: &str) {
        let t = self.t;
        let sh = self.ui.p.shared();
        let vw = sh.measure(value, 12.5 * t, 500, None).0.min(self.a.w * 0.6).ceil() + 2.0;
        let w = self.a.w - 2.0 * PAD - vw - 12.0;
        let h = if about.is_empty() { 0.0 } else { sh.measure(about, 11.5 * t, 400, Some(w)).1 + 2.0 };
        let r = self.a.cut_top(24.0 * t + h + 4.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        let q = r.inset(PAD, 2.0);
        self.ui.text(title, rect(q.x, q.y, w, 20.0 * t), 12.5 * t, 500, c.text);
        self.ui.right(value, rect(q.right() - vw, q.y, vw, 20.0 * t), 12.5 * t, 500, c.dim);
        if !about.is_empty() {
            self.ui.para(about, rect(q.x, q.y + 20.0 * t, w, h), 11.5 * t, c.dim);
        }
    }
    pub(super) fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act, x: &Extra) {
        if let Some((r, _)) = self.card(title, sub, 44.0, 0.0, x) {
            let act = if x.why_not.is_some() { Act::None } else { act };
            self.ui.toggle(r, PAD, ROUND, on, title, act);
        }
    }
    /// Choice buttons; they wrap below the text when there are many.
    pub(super) fn pick(&mut self, title: &str, sub: &str, items: &[Pick], x: &Extra) {
        let t = self.t;
        let one = items.iter().map(|i| self.ui.p.measure(i.0, 12.5 * t, 600)).fold(0.0, f32::max) + 26.0;
        let all = one * items.len() as f32;
        let full = self.a.w - 2.0 * PAD;
        let row_h = 34.0 * t.min(1.5);
        let (ctl, below, per_line) = if all <= full * 0.5 {
            (all, row_h, items.len())
        } else {
            let per = ((full / one).floor() as usize).clamp(1, items.len());
            (full, row_h * items.len().div_ceil(per) as f32 + 4.0 * (items.len().div_ceil(per) - 1) as f32, per)
        };
        let Some((_, place)) = self.card(title, sub, ctl, below, x) else { return };
        let dead = x.why_not.is_some();
        let from = self.ui.out.spots.len();
        for (n, chunk) in items.chunks(per_line).enumerate() {
            let w = if per_line == items.len() { ctl } else { one * chunk.len() as f32 };
            let r = if below > row_h || ctl >= full * 0.5 { rect(place.x, place.y + n as f32 * (row_h + 4.0), w, row_h) } else { rect(place.right() - w, place.cy() - row_h / 2.0, w, row_h) };
            let v: Vec<_> = chunk.iter().map(|(l, on, a)| (l.to_string(), *on, if dead { Act::None } else { a.clone() })).collect();
            self.ui.segments_sized(r, &v, 12.5 * t);
        }
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    pub(super) fn button(&mut self, title: &str, sub: &str, label: &str, act: Act, x: &Extra) {
        let w = self.ui.p.measure(label, 13.0 * self.t, 600) + 32.0;
        if let Some((_, q)) = self.card(title, sub, w, 32.0 * self.t.min(1.4), x) {
            let r = rect(q.right() - w, q.cy() - 16.0 * self.t.min(1.4), w, 32.0 * self.t.min(1.4));
            let act = if x.why_not.is_some() { Act::None } else { act };
            self.ui.button(r, None, label, Kind::Normal, act).detail = [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    /// Several buttons in one row.
    pub(super) fn buttons(&mut self, title: &str, sub: &str, list: &[(&str, Act)], x: &Extra) {
        let t = self.t.min(1.4);
        let ws: Vec<f32> = list.iter().map(|(l, _)| self.ui.p.measure(l, 13.0 * self.t, 600) + 28.0).collect();
        let total = ws.iter().sum::<f32>() + 8.0 * (list.len().saturating_sub(1)) as f32;
        if let Some((_, q)) = self.card(title, sub, total, 32.0 * t, x) {
            let mut at = q.right() - total;
            if total > (self.a.w - 2.0 * PAD) * 0.5 {
                at = q.x;
            }
            for ((label, act), w) in list.iter().zip(ws) {
                let r = rect(at, q.cy() - 16.0 * t, w, 32.0 * t);
                self.ui.button(r, None, label, Kind::Normal, act.clone()).detail = title.into();
                at += w + 8.0;
            }
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str, x: &Extra) {
        let w = (self.a.w - 2.0 * PAD) * 0.36;
        if let Some((_, q)) = self.card(title, sub, w, 34.0 * self.t.min(1.4), x) {
            let h = 34.0 * self.t.min(1.4);
            self.ui.field(rect(q.right() - w, q.cy() - h / 2.0, w, h), f, hint, None, 13.0 * self.t);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn slider(&mut self, title: &str, sub: &str, f: &'static Feature, x: &Extra) {
        let K::Slider { min, max, unit, .. } = f.kind else { return };
        let v = match f.get(self.ui.st.mine()) {
            Value::Num(n) => n,
            _ => min,
        };
        if let Some((_, q)) = self.card(title, sub, 250.0, 28.0, x) {
            let r = rect(q.right() - 198.0, q.cy() - 14.0, 132.0, 28.0);
            let k = (v - min) / (max - min);
            if x.why_not.is_some() {
                self.ui.p.fill(r, 14.0, self.ui.c.track);
            } else {
                self.ui.slider(r, k, None, title, Slide::Feature(f.id));
            }
            let shown = if unit == "%" && max <= 1.0 { format!("{}%", (v * 100.0).round()) } else { format!("{} {unit}", v.round()) };
            let color = self.ui.c.text;
            self.ui.right(&shown, rect(q.right() - 58.0, q.y, 58.0, q.h), 12.5 * self.t, 400, color);
        }
    }
}

/// The parts of a registry row that do not depend on its control.
pub(super) fn extra(st: &State, f: &Feature) -> Extra<'static> {
    let mut x = Extra { lit: st.mark == Some(f.id), ..Default::default() };
    if f.id == "island.hide_popups" {
        // Looked for on Windows 11 build 26300: no window of its own to hide.
        x.why_not = Some(tr("This version of Windows draws them inside its own shell. They cannot be hidden without changing Windows, so they show along with the island.").into());
    } else if f.planned {
        x.tags.push(tr("Coming"));
        x.why_not = Some(tr("Not built yet.").into());
    } else if let Some(n) = reg::blocked_by(st.mine(), f.id) {
        x.why_not = Some(format!("{} “{}”.", tr("Needs"), tr(n.title)));
    } else if let Some(why) = smooth_core::taskbar::why_not(st.mine(), f.id) {
        x.why_not = Some(tr(why).into());
    } else if f.id == "bar.pour" && smooth_platform::wins::minimise_animated() {
        x.why_not = Some(tr("Windows animates minimised windows itself, and the two would show at once. Turn off “Animate windows when minimising and maximising” in Windows (System › About › Advanced system settings › Performance) to use this.").into());
    }
    if f.online {
        x.tags.push(tr("Uses internet"));
    }
    if smooth_core::costs::of(f.id).is_some_and(|c| smooth_core::costs::weight(&c.rest) >= 30.0) {
        x.tags.push(tr("Costs more"));
    }
    // The row shows the user's own setting; what counts now is lower.
    if st.saving.active && f.get(&st.cfg) != f.get(st.mine()) {
        x.tags.push(tr("Lower on battery"));
    }
    if f.id == "general.software" {
        x.why_not = Some(tr("The shell always draws this way.").into());
    }
    if f.id == "general.install" && crate::install::installed() {
        x.why_not = Some(tr("Hyalo is installed already.").into());
    }
    if f.id == "general.updates" && !UPDATES {
        x.why_not = Some(tr("Switched off in this build.").into());
    }
    x
}

/// The chosen video can only be decoded by the processor.
fn needs_processor(st: &State) -> bool {
    let v = &st.mine().live.video;
    st.live.videos.get(v).is_some_and(|i| i.ok == Some(true) && !i.hardware)
}

/// The live wallpaper's videos: a grid with pictures, what is known about the chosen one, and where to find more.
fn library(l: &mut List, f: &'static Feature) {
    let st = l.ui.st;
    let live = &st.mine().live;
    let x = extra(st, f);
    let sub = format!("{} {}", tr(f.desc), tr("You can also drop them here."));
    l.buttons(tr(f.title), &sub, &[(tr("Add video"), Act::AddVideo)], &x);
    let t = l.t.min(1.4);
    let per = if l.a.w > 760.0 { 4 } else { 3 };
    if !live.videos.is_empty() {
        l.a.cut_top(4.0);
    }
    for chunk in live.videos.chunks(per) {
        let w = (l.a.w - 8.0 * (per - 1) as f32) / per as f32;
        let pic = w * 9.0 / 16.0;
        let h = pic + 44.0 * t;
        let row = l.a.cut_top(h + 8.0);
        if l.dry {
            continue;
        }
        for (i, v) in chunk.iter().enumerate() {
            let r = rect(row.x + i as f32 * (w + 8.0), row.y, w, h);
            let c = l.ui.c;
            l.ui.p.fill(r, ROUND, c.card);
            let p = rect(r.x + 8.0, r.y + 8.0, r.w - 16.0, pic - 8.0);
            let info = st.live.videos.get(v);
            let missing = !std::path::Path::new(v).is_file();
            match info.filter(|i| !i.thumb.is_empty()).and_then(|i| st.icon(&format!("wall:{}", i.thumb))) {
                Some(b) if !missing => l.ui.p.image(&b, p, ROUND - 4.0, 1.0),
                _ => l.ui.p.fill(p, ROUND - 4.0, c.track),
            }
            let name = smooth_platform::util::file_stem(v);
            let state = if missing {
                tr("Missing").to_string()
            } else {
                match info.and_then(|i| i.ok) {
                    None => tr("Looking…").into(),
                    Some(false) => tr("Cannot play").into(),
                    Some(true) => {
                        let i = info.unwrap();
                        format!("{}×{}", i.size[0], i.size[1])
                    }
                }
            };
            let chosen = *v == live.video;
            l.ui.text(&name, rect(p.x + 4.0, p.bottom() + 6.0, p.w - 4.0, 18.0 * t), 12.5 * t, if chosen { 600 } else { 500 }, if missing { c.faint } else { c.text });
            l.ui.text(&state, rect(p.x + 4.0, p.bottom() + 6.0 + 17.0 * t, p.w - 4.0, 16.0 * t), 11.0 * t, 400, c.dim);
            if chosen {
                l.ui.p.stroke(r.inset(1.0, 1.0), ROUND, 2.0, c.accent);
            }
            let k = v.clone();
            let label = format!("{name}, {state}{}", if chosen { format!(", {}", tr("chosen")) } else { String::new() });
            l.ui.spot(r, &label, ROUND, Act::Set(Rc::new(move |c| c.live.video = k.clone())));
        }
    }
    // What is known about the chosen one.
    let v = live.video.clone();
    if !v.is_empty() {
        let name = smooth_platform::util::file_stem(&v);
        let info = st.live.videos.get(&v);
        let mut sub = vec![];
        if !std::path::Path::new(&v).is_file() {
            sub.push(tr("The file is not there any more. Put it back or remove it here.").to_string());
        } else if let Some(i) = info {
            if i.ok == Some(false) {
                sub.push(smooth_core::i18n::tr_any(&i.why));
            } else if i.ok == Some(true) {
                sub.push(if i.hardware { tr("Decoded by the graphics card.") } else { tr("The graphics card cannot decode it: the processor would, which uses much more power.") }.to_string());
                let big = st.live.monitors.iter().any(|(_, w, h)| smooth_core::video::larger_than((i.size[0], i.size[1]), (*w, *h)));
                if big {
                    sub.push(tr("It is larger than your screen: it costs more and looks the same. A video of your screen's size is enough.").to_string());
                }
            }
        }
        let k = v.clone();
        let gone = Rc::new(move |c: &mut Config| {
            c.live.videos.retain(|x| *x != k);
            c.live.screens.retain(|l| !l.ends_with(&format!("={k}")));
            if c.live.video == k {
                c.live.video = c.live.videos.first().cloned().unwrap_or_default();
            }
        });
        l.buttons(
            &name,
            &sub.join(" "),
            &[(tr("Remove"), Act::Set(gone)), (tr("Show in folder"), Act::Url(std::path::Path::new(&v).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()))],
            &Extra::default(),
        );
    }
    l.note(tr("Hyalo comes with no videos. Pexels, Pixabay and Coverr have free ones; check the licence of each video before you use it."));
    l.buttons(
        tr("Find videos"),
        "",
        &[("Pexels", Act::Url("https://www.pexels.com/videos/".into())), ("Pixabay", Act::Url("https://pixabay.com/videos/".into())), ("Coverr", Act::Url("https://coverr.co/".into()))],
        &Extra::default(),
    );
}

/// Each screen's own video, when not all show the same.
fn per_screen(l: &mut List, f: &'static Feature) {
    let st = l.ui.st;
    let live = &st.mine().live;
    let x = extra(st, f);
    for (n, (name, sw, sh)) in st.live.monitors.iter().enumerate() {
        let own = live.video_for(name).to_string();
        let mut items: Vec<Pick> = vec![];
        let id = name.clone();
        let same = Rc::new({
            let id = id.clone();
            move |c: &mut Config| c.live.set_screen(&id, "")
        });
        items.push((tr("Like the others"), !live.screens.iter().any(|l| l.starts_with(&format!("{id}="))), Act::Set(same)));
        for v in live.videos.iter().take(6) {
            let (id, v2) = (id.clone(), v.clone());
            let name: &str = Box::leak(smooth_platform::util::file_stem(v).into_boxed_str());
            items.push((name, own == *v && live.screens.iter().any(|l| l.starts_with(&format!("{id}="))), Act::Set(Rc::new(move |c: &mut Config| c.live.set_screen(&id, &v2)))));
        }
        let title = format!("{} {} · {}×{}", tr("Screen"), n + 1, sw, sh);
        l.pick(&title, if n == 0 { tr(f.desc) } else { "" }, &items, &x);
    }
}

/// One row of the registry, with the control its kind has.
fn row(l: &mut List, f: &'static Feature) {
    let st = l.ui.st;
    if custom(l, f) {
        return;
    }
    let x = extra(st, f);
    let (title, mut desc) = (tr(f.title), tr(f.desc).to_string());
    // The island is not where the setting says: say why.
    if let Some(m) = st.island_moved.filter(|_| f.id == "island.position") {
        desc = format!("{desc} {}", tr(m.why()));
    }
    let desc = desc.as_str();
    match f.kind {
        K::Switch => {
            let on = f.get(st.mine()) == Value::Bool(true);
            l.switch(title, desc, on, Act::Feature(f.id, Value::Bool(!on)), &x);
        }
        K::Choice(opts) => {
            let cur = f.get(st.mine());
            let items: Vec<Pick> = opts.iter().map(|(k, label)| (tr(label), cur == Value::Pick((*k).into()), Act::Feature(f.id, Value::Pick((*k).into())))).collect();
            l.pick(title, desc, &items, &x);
        }
        K::Slider { .. } => l.slider(title, desc, f, &x),
        K::Colour => {
            accent(l, f, &x);
            let now = &st.mine().look.accent;
            wheel(l, if now == "windows" { "" } else { now }, Field::Accent, move |hex| Act::Feature(f.id, Value::Text(hex)));
        }
        K::Text => match f.id {
            "general.name" => l.field(title, desc, Field::Name, st.user.split(' ').next().unwrap_or(""), &x),
            "look.font" => l.field(title, desc, Field::Font, "Segoe UI Variable", &x),
            "feeds.github" => l.field(title, desc, Field::Github, tr("User name"), &x),
            _ => drop(l.card(title, desc, 0.0, 0.0, &x)),
        },
        K::Many(opts, max) => many(l, f, opts, max, &x),
        K::Place | K::List | K::Action => drop(l.card(title, desc, 0.0, 0.0, &x)),
    }
}

/// Several choices at once: each one is switched on or off; past the most allowed, the oldest gives way.
fn many(l: &mut List, f: &'static Feature, opts: &'static [(&'static str, &'static str)], max: usize, x: &Extra) {
    let cur = match f.get(l.ui.st.mine()) {
        Value::List(v) => v,
        _ => vec![],
    };
    let items: Vec<Pick> = opts
        .iter()
        .map(|(k, label)| {
            let on = cur.iter().any(|c| c == k);
            let mut next = cur.clone();
            if on {
                next.retain(|c| c != k);
            } else {
                if next.len() >= max {
                    next.remove(0);
                }
                next.push((*k).to_string());
            }
            (tr(label), on, Act::Feature(f.id, Value::List(next)))
        })
        .collect();
    l.pick(tr(f.title), tr(f.desc), &items, x);
}

/// Rules for one app: each with its choice and a way to remove it, then the programs running now to add.
fn rules(l: &mut List, f: &'static Feature, x: &Extra) {
    use smooth_core::config::Rule;
    use smooth_core::island::{rule_for, set_rule};
    let st = l.ui.st;
    l.card(tr(f.title), tr(f.desc), 0.0, 0.0, x);
    if x.why_not.is_some() {
        return;
    }
    let rules = st.mine().island.rules.clone();
    for line in &rules {
        let Some((exe, _)) = line.rsplit_once('=') else { continue };
        let now = rule_for(&rules, exe);
        let choice = |r: Option<Rule>, label: &'static str| {
            let e = exe.to_string();
            (tr(label), now == r, Act::Set(Rc::new(move |c: &mut Config| set_rule(&mut c.island.rules, &e, r))))
        };
        let items = [choice(Some(Rule::Usual), "As usual"), choice(Some(Rule::Line), "Thin line"), choice(Some(Rule::Hide), "Hide"), choice(None, "Remove")];
        l.pick(exe, tr("While this app is in front"), &items, &Extra::default());
    }
    // Programs with a window now, not yet in the list.
    let mut seen: Vec<String> = vec![];
    for w in &st.wins {
        let name = w.exe.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
        if name.is_empty() || seen.contains(&name) || rule_for(&rules, &name).is_some() || name == "explorer.exe" {
            continue;
        }
        seen.push(name);
    }
    for name in seen.into_iter().take(8) {
        let e = name.clone();
        l.button(&name, tr("Running now"), tr("Hide over it"), Act::Set(Rc::new(move |c: &mut Config| set_rule(&mut c.island.rules, &e, Some(Rule::Hide)))), &Extra::default());
    }
    l.button(tr("Another program"), tr("Pick its program file."), tr("Choose a file"), Act::RuleFromFile, &Extra::default());
}

/// A row for each coding tool: how it stands, and a button to connect or disconnect it. Connecting first shows
/// the exact lines and the file they go into.
fn connect(l: &mut List, f: &'static Feature, x: &Extra) {
    use crate::tiles::Conn;
    use smooth_core::tiles::Tool;
    let st = l.ui.st;
    l.card(tr(f.title), tr(f.desc), 0.0, 0.0, x);
    if x.why_not.is_some() {
        return;
    }
    if st.tiles.tools.is_empty() {
        l.note(tr("Looking for the tools on this PC…"));
        return;
    }
    for ts in &st.tiles.tools {
        let t = ts.tool;
        let file = ts.file.display().to_string();
        let caveat = match t {
            Tool::Antigravity => format!(" {}", tr("Antigravity has no hook for when an agent waits for you, so the island shows its work and finished turns, but cannot say when it needs you.")),
            Tool::Codex => format!(" {}", tr("Codex asks you once to trust new hooks, in /hooks.")),
            Tool::Hermes => format!(" {}", tr("Hermes asks once for each new hook when it starts.")),
            Tool::Claude => String::new(),
        };
        let e = Extra::default();
        match &ts.conn {
            Conn::Connected => l.button(t.name(), &format!("{} · {file}", tr("Connected")), tr("Disconnect"), Act::ToolDisconnect(t), &e),
            Conn::NotConnected => l.button(t.name(), &format!("{} · {file}.{caveat}", tr("Not connected")), tr("Connect"), Act::ToolConnect(t), &e),
            Conn::NotFound => drop(l.card(t.name(), tr("Not found on this PC."), 0.0, 0.0, &e)),
            Conn::Older(v, min) => drop(l.card(t.name(), &format!("{} {v}. {} {min} {}", tr("Needs a newer version: this PC has"), tr("Hooks came with"), tr("and later.")), 0.0, 0.0, &e)),
            Conn::Unreadable(why) => drop(l.card(t.name(), &format!("{why} {} {file}", tr("Nothing will be changed in")), 0.0, 0.0, &e)),
            Conn::InToml => drop(l.card(
                t.name(),
                tr("Codex keeps its hooks in config.toml on this PC. A second file would make it warn at every start, so Hyalo leaves this one to you: see docs/tiles.md."),
                0.0,
                0.0,
                &e,
            )),
        }
        if let Some(p) = st.tiles.asking.as_ref().filter(|p| p.tool == t) {
            let what = if p.before.is_some() { tr("These lines are added to") } else { tr("This file is made:") };
            l.note(&format!("{what} {}", p.file.display()));
            for a in &p.added {
                l.note(a);
            }
            if p.before.is_some() {
                let mut copy = p.file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                copy.push_str(".hyalo-backup");
                l.note(&format!("{} {copy}. {}", tr("Everything else stays as it is. A copy of the file is kept beside it as"), tr("Disconnect removes exactly these lines again.")));
            }
            l.buttons(tr("Connect now?"), "", &[(tr("Connect"), Act::ToolConnecting(true)), (tr("Cancel"), Act::ToolConnecting(false))], &e);
        }
        if let Some((_, said)) = st.tiles.said.as_ref().filter(|s| s.0 == t) {
            l.note(said);
        }
    }
    l.note(tr("A hook only tells Hyalo what happened; it never answers, approves or sends anything to an agent. It ends at once, with success, also when Hyalo is not running."));
}

/// Settings whose control is more than one value. Returns false for the ordinary ones.
fn custom(l: &mut List, f: &'static Feature) -> bool {
    let st = l.ui.st;
    let cfg = st.mine();
    let x = extra(st, f);
    let (title, desc) = (tr(f.title), tr(f.desc));
    match f.id {
        "general.autostart" => l.switch(title, desc, st.autostart, Act::Autostart(!st.autostart), &x),
        "general.profiles" => profiles(l, f),
        "general.backup" => l.button(title, desc, tr("Save a copy"), Act::Backup, &x),
        "general.restore" => match &st.restoring {
            Some((_, n)) => {
                let sub = format!("{} {}", plural(*n as u64, "setting will change.", "settings will change."), tr("A copy of the current ones is kept."));
                l.buttons(tr("Restore this copy?"), &sub, &[(tr("Restore"), Act::Restoring(true)), (tr("Cancel"), Act::Restoring(false))], &x)
            }
            None => l.button(title, desc, tr("Choose a file"), Act::Restore, &x),
        },
        "general.search" => return true,
        "island.rules" => rules(l, f, &x),
        "general.first_start" => l.button(title, desc, tr("Show"), Act::Open(What::Welcome(0)), &x),
        "games.exes" if cfg.games.exes.is_empty() => return true,
        "bar.hidden_apps" => {
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))), &Extra::default());
            }
        }
        "bar.island.tray" => {
            let on = cfg.bar.order.contains(&Island::Tray);
            l.buttons(title, desc, &[(if on { tr("Hide") } else { tr("Show") }, Act::Feature(f.id, Value::Bool(!on))), (tr("Choose"), Act::Open(What::Quick(Quick::Tray)))], &x);
        }
        "alerts.muted" => {
            for id in &cfg.alerts.muted {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Muted"), tr("Unmute"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))), &Extra::default());
            }
            if st.notes_denied {
                l.button(
                    tr("Windows is not sharing notifications"),
                    tr("Allow access in Windows settings"),
                    tr("Open settings"),
                    Act::Url("ms-settings:privacy-notifications".into()),
                    &Extra::default(),
                );
            }
        }
        "clip.ignore" => {
            for id in &cfg.clip.ignore {
                let k = id.clone();
                l.button(&st.app_name(id), tr("What it copies is never read"), tr("Remove"), Act::Set(Rc::new(move |c| c.clip.ignore.retain(|x| *x != k))), &x);
            }
            l.button(title, desc, tr("Choose a file"), Act::ClipIgnoreFromFile, &x);
        }
        "phone.open" => l.button(title, desc, tr("Show the code"), Act::Open(What::Phone), &x),
        "clip.clear" => {
            let x = Extra { why_not: (!crate::clips::stash_on_disk()).then(|| tr("Nothing is kept now.").to_string()), ..x };
            l.button(title, desc, tr("Forget everything"), Act::StashWipe, &x);
        }
        "mic.ignore" => {
            for id in &cfg.notices.dot_ignore {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Never lights the dot"), tr("Remove"), Act::Set(Rc::new(move |c| c.notices.dot_ignore.retain(|x| *x != k))), &Extra::default());
            }
            // Those using something now, to add with one click.
            let u = &st.in_use;
            let mut seen: Vec<&String> = u.microphone.iter().chain(&u.camera).chain(&u.screen).filter(|p| cfg.notices.lights_dot(p)).collect();
            seen.dedup();
            for p in seen {
                let file = p.rsplit(['\\', '/']).next().unwrap_or(p).to_lowercase();
                l.button(&st.app_name(p), tr("Using it now"), tr("Never light the dot"), Act::Set(Rc::new(move |c| c.notices.dot_ignore.push(file.clone()))), &Extra::default());
            }
            l.button(tr("Another program"), tr("Pick its program file."), tr("Choose a file"), Act::DotIgnoreFromFile, &x);
        }
        "alerts.reveal_apps" => {
            use smooth_core::config::Reveal;
            let mut apps: Vec<String> = st.history.items.iter().map(|h| h.app.clone()).chain(cfg.notices.reveal_by_app.keys().cloned()).filter(|a| !a.is_empty()).collect();
            apps.sort();
            apps.dedup();
            for id in apps {
                let now = cfg.notices.reveal_for(&id);
                let pick = |r: Reveal, label: &'static str| {
                    let k = id.clone();
                    (
                        tr(label),
                        now == r,
                        Act::Set(Rc::new(move |c: &mut Config| {
                            c.notices.reveal_by_app.insert(k.clone(), r);
                        })),
                    )
                };
                let items = [pick(Reveal::All, "Sender and message"), pick(Reveal::Sender, "Sender only"), pick(Reveal::Nothing, "Just \"New message\"")];
                l.pick(&st.app_name(&id), "", &items, &x);
            }
        }
        "alerts.banners" => l.button(title, desc, tr("Open settings"), Act::Url("ms-settings:notifications".into()), &x),
        "weather.town" => {
            // Where the weather, the air and the sun are for: found by this PC, or chosen by hand.
            let auto = cfg.weather.auto;
            let how = if st.locating {
                tr("Looking up where this PC is…")
            } else if auto {
                tr("From this PC's location; it follows when you travel.")
            } else {
                tr("Chosen by hand.")
            };
            let mut acts: Vec<(&str, Act)> = vec![];
            if !auto {
                acts.push((tr("Use this PC's location"), Act::Locate));
            }
            acts.push((tr("Change town"), Act::Field(Field::Town)));
            match &cfg.weather.town {
                Some(t) => {
                    acts.push((
                        tr("Remove"),
                        Act::Set(Rc::new(|c| {
                            c.weather.town = None;
                            c.weather.auto = false;
                        })),
                    ));
                    l.buttons(&t.name, &format!("{} · {how}", t.region), &acts, &x);
                }
                None => {
                    acts.retain(|a| !matches!(a.1, Act::Field(_)));
                    l.buttons(title, if st.locating { how } else { desc }, &acts, &x);
                }
            }
            match st.place_problem {
                Some(smooth_platform::gadgets::NoPlace::Denied) => l.buttons(
                    tr("Location is off"),
                    tr("Windows does not let desktop apps know where this PC is. Switch on location and “Let desktop apps access your location”, or search for your town."),
                    &[(tr("Open location settings"), Act::Url("ms-settings:privacy-location".into()))],
                    &Extra::default(),
                ),
                Some(smooth_platform::gadgets::NoPlace::Unknown) => l.note(tr("Windows could not tell where this PC is right now. Try again in a moment, or search for your town.")),
                None => {}
            }
            if cfg.weather.town.is_none() || st.field == Some(Field::Town) {
                l.field(tr("Search for a town"), tr("Type its name; pick it from the list."), Field::Town, tr("Lucknow, Mumbai, London…"), &Extra::default());
                for t in st.towns.iter().take(6) {
                    l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()), &Extra::default());
                }
            }
            if auto || st.place_problem.is_some() {
                l.note(tr("Place names © OpenStreetMap contributors."));
            }
        }
        "feeds.calendars" => {
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                let gone = Rc::new(move |c: &mut Config| {
                    if i < c.feeds.calendars.len() {
                        c.feeds.calendars.remove(i);
                    }
                });
                l.button(&short_url(u), tr("Refreshes every half hour"), tr("Remove"), Act::Set(gone), &Extra::default());
            }
            l.field(tr("Add a calendar"), desc, Field::Calendar, "https://…", &x);
        }
        "ai.claude" => {
            if st.claude_ready {
                l.card(title, tr("Connected: limits update while you use it"), 0.0, 0.0, &x);
            } else {
                l.button(title, desc, tr("Connect"), Act::ClaudeSetup, &x);
            }
        }
        "ai.t3" if st.found.t3.is_none() => drop(l.card(title, tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0, 0.0, &x)),
        "ai.sources" => {
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits"),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))), &Extra::default());
            }
            l.field(title, desc, Field::Limits, "C:\\…\\limits.json", &x);
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()), &Extra::default());
            if !st.accounts.is_empty() {
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
                    let to = |s: Seat| {
                        let id = p.id.clone();
                        Act::Set(Rc::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        }))
                    };
                    let items = [(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s)));
                    l.pick(&p.name, &sub, &items, &Extra::default());
                }
            }
        }
        "agents.connect" => connect(l, f, &x),
        "agents.own" => {
            l.field(title, desc, Field::OwnAgent, tr("my-agent"), &x);
            for name in &cfg.tiles.own {
                let n = name.clone();
                let mut acts: Vec<(&str, Act)> = crate::tiles::snippets(name).into_iter().map(|(lang, code)| (lang, Act::Copy(code))).collect();
                acts.push((tr("Remove"), Act::OwnAgentRemove(n)));
                l.buttons(name, tr("Copy the lines for your language and call them where your agent works, waits or ends."), &acts, &Extra::default());
            }
        }
        "agents.tiles" => {
            let on = cfg.tiles.on;
            let sub = match &st.tiles.problem {
                Some(p) if on => format!("{desc} {p}"),
                _ => desc.to_string(),
            };
            l.switch(title, &sub, on, Act::Feature(f.id, Value::Bool(!on)), &x);
        }
        "tiles.path" => {
            if st.tiles.in_path {
                l.button(title, tr("hyaloctl works in every new terminal."), tr("Remove from PATH"), Act::PathRemove, &x);
            } else if st.tiles.path_asking {
                let dir = crate::ctl::place().and_then(|c| c.parent().map(|d| d.display().to_string())).unwrap_or_default();
                let sub = format!("{} {dir} {}", tr("Adds"), tr("to your own PATH, nobody else's. Terminals that are open now do not see it; new ones do. Uninstalling Hyalo takes it out again."));
                l.buttons(tr("Add hyaloctl to your PATH?"), &sub, &[(tr("Add"), Act::PathAnswer(true)), (tr("Cancel"), Act::PathAnswer(false))], &x);
            } else {
                l.button(title, desc, tr("Add to PATH"), Act::PathAsk, &x);
            }
        }
        "tiles.test" => l.button(title, desc, tr("Send"), Act::TileTest, &x),
        "keys.table" => keys(l),
        "wallpaper.library" => library(l, f),
        // Chosen in the library.
        "wallpaper.file" => return true,
        "wallpaper.screens" if cfg.live.same || st.live.monitors.len() < 2 => return true,
        "wallpaper.screens" => per_screen(l, f),
        "wallpaper.as_made" => l.button(title, desc, tr("As made"), Act::Set(Rc::new(|c| c.live.colours = Default::default())), &x),
        // Only asked when Windows shows a slideshow or Spotlight.
        "wallpaper.replace" if !cfg.live.replace => {
            let what = if st.live.own_kind == 3 { tr("Your Windows Spotlight pictures") } else { tr("Your slideshow") };
            let sub = format!("{} {}", what, tr("will be replaced by a still picture of the video until you switch the live wallpaper off. Then it comes back."));
            l.buttons(tr("Replace with a still picture?"), &sub, &[(tr("Replace"), Act::Feature(f.id, Value::Bool(true)))], &x);
        }
        // Only asked when the graphics card cannot decode the chosen video.
        "privacy.data" => {
            l.button(title, desc, tr("Open folder"), Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()), &x);
            if UPDATES {
                l.note(tr("GitHub is asked for new versions, unless you switch that off. Everything else that goes online is marked “Uses internet” and is off until you switch it on or fill it in."));
            } else {
                l.note(tr("Nothing goes online unless you switch it on or fill it in. Those settings are marked “Uses internet”. Web searches open in your browser."));
            }
            for c in smooth_core::online::CALLS {
                let name = if c.host.is_empty() { tr(c.what).to_string() } else { format!("{} · {}", tr(c.what), c.host) };
                let state = if (c.on)(cfg) { tr("On") } else { tr("Off") };
                l.line_about(&name, tr(c.how), state);
            }
        }
        "general.updates" if UPDATES => {
            let u = &st.update;
            let v = format!("{} {}", tr("Version"), Version::own());
            let last = || u.looked.map_or(String::new(), |t| format!("{} {}", tr("looked at"), st.clock(minutes(t))));
            let e = Extra::default();
            match (&u.stage, u.newer()) {
                (Stage::Fetching(_) | Stage::Ready, _) => drop(l.card(&v, tr("Fetching the new version"), 0.0, 0.0, &e)),
                (_, Some(r)) => l.button(&v, &tr("Hyalo {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update), &e),
                (Stage::Looking, _) => drop(l.card(&v, tr("Looking for a new version…"), 0.0, 0.0, &e)),
                (Stage::Failed(err), _) => l.button(&v, err, tr("Look again"), Act::LookForUpdate, &e),
                (Stage::Rest, None) if u.looked.is_some() => l.button(&v, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate, &e),
                (Stage::Rest, None) => l.button(&v, "", tr("Look for a new one"), Act::LookForUpdate, &e),
            }
            return false;
        }
        "general.updates" => {
            l.card(&format!("{} {}", tr("Version"), Version::own()), tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."), 0.0, 0.0, &Extra::default());
        }
        // Lyrics go online, so they are asked for once.
        "island.lyrics" if st.lyrics_asking => l.buttons(
            tr("Look up lyrics online?"),
            tr("For each song, its title, artist, album and length are sent to LRCLIB (lrclib.net). Nothing else is sent. You can switch it off at any time."),
            &[(tr("Allow"), Act::LyricsAllow(true)), (tr("Not now"), Act::LyricsAllow(false))],
            &x,
        ),
        "island.lyrics_window" => l.button(title, desc, if st.lyrics_open { tr("Close") } else { tr("Open") }, Act::LyricsWindow, &x),
        "island.lyrics_clear" => {
            let kb = crate::lyrics::kept_bytes().div_ceil(1024);
            let sub = format!("{desc} {}", if kb == 0 { tr("Nothing is kept.").to_string() } else { format!("{} {kb} KB.", tr("Kept now:")) });
            l.button(title, &sub, tr("Clear"), Act::LyricsClear, &x);
        }
        "island.music_apps" => {
            for id in &cfg.music.apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Picked"), tr("Remove"), Act::Set(Rc::new(move |c| c.music.apps.retain(|x| *x != k))), &x);
            }
            let fresh: Vec<&String> = st.played.iter().filter(|p| !cfg.music.apps.iter().any(|a| smooth_core::music::same_app(a, p))).collect();
            if cfg.music.apps.is_empty() && fresh.is_empty() {
                l.button(title, tr("Play something in an app, and it shows here to pick."), tr("Choose"), Act::None, &x);
            }
            for p in fresh {
                let k = p.clone();
                l.button(&st.app_name(p), tr("Played something"), tr("Pick"), Act::Set(Rc::new(move |c| c.music.apps.push(k.clone()))), &x);
            }
        }
        "general.install" => l.button(title, desc, tr("Install"), Act::Install, &x),
        "about.quit" => l.button(title, desc, tr("Quit"), Act::Quit, &x),
        "widgets.gallery" => {
            l.note(tr(f.desc));
            gallery(l);
            copies(l);
        }
        "widgets.arrange" => {
            let any = !st.mine().widgets.items.iter().all(|c| c.desk.is_none());
            let x = Extra { why_not: (!any).then(|| tr("Put a widget on the desktop first.").to_string()), ..x };
            l.button(title, desc, if st.gadgets.arranging { tr("Done") } else { tr("Arrange") }, Act::Arrange(!st.gadgets.arranging), &x)
        }
        "general.tier" => super::resources::mode(l, f),
        "perf.lite_battery" => super::resources::battery(l, f),
        "perf.resources" => super::resources::usage(l, f),
        _ => return false,
    }
    true
}

fn profiles(l: &mut List, f: &'static Feature) {
    let st = l.ui.st;
    let x = extra(st, f);
    l.field(tr(f.title), tr(f.desc), Field::Profile, tr("Name for the current settings"), &x);
    let named = !st.draft(Field::Profile).trim().is_empty();
    if named {
        l.buttons(tr("Keep the current settings"), &format!("{} “{}”", tr("As"), st.draft(Field::Profile).trim()), &[(tr("Save"), Act::Profile(Prof::Save))], &Extra::default());
    }
    for p in &st.profiles.list {
        let n = smooth_core::profiles::count(st.mine(), &st.profiles.using(&p.name, st.mine()).unwrap_or_default());
        let sub = if n == 0 { tr("Like the settings now").to_string() } else { plural(n as u64, "setting would change", "settings would change") };
        let mut list = vec![(tr("Use"), Act::Profile(Prof::Use(p.name.clone()))), (tr("Copy"), Act::Profile(Prof::Copy(p.name.clone())))];
        if named {
            list.push((tr("Rename"), Act::Profile(Prof::Rename(p.name.clone()))));
        }
        list.push((tr("Delete"), Act::Profile(Prof::Delete(p.name.clone()))));
        l.buttons(&p.name, &sub, &list, &Extra::default());
    }
}

fn keys(l: &mut List) {
    let st = l.ui.st;
    let clashes = shortcuts::clashes(st.mine());
    for s in shortcuts::ALL {
        let now = shortcuts::current(st.mine(), s.id);
        let waiting = st.recording == Some(s.id);
        let mut sub = tr(s.desc).to_string();
        if let Some((a, b)) = clashes.iter().find(|(a, b)| *a == s.id || *b == s.id) {
            let other = if *a == s.id { b } else { a };
            sub = format!("{sub} {} “{}”.", tr("Same keys as"), shortcuts::find(other).map_or("", |o| tr(o.title)));
        } else if st.taken.contains(&s.id) {
            sub = format!("{sub} {}", tr("Windows or another program already uses these keys, so they do nothing now."));
        } else if now.as_deref().is_some_and(shortcuts::windows_owns) {
            sub = format!("{sub} {}", tr("Windows uses these keys too."));
        }
        let mut x = Extra::default();
        if !s.needs.is_empty() && !reg::effective(st.mine(), s.needs) {
            x.why_not = Some(format!("{} “{}”.", tr("Needs"), reg::find(s.needs).map_or("", |f| tr(f.title))));
        }
        let shown = if waiting { tr("Press the keys…").to_string() } else { now.unwrap_or_else(|| tr("None").to_string()) };
        let mut list: Vec<(&str, Act)> = vec![];
        if !s.family {
            list.push(if waiting { (tr("Stop"), Act::Record(None)) } else { (tr("Record"), Act::Record(Some(s.id))) });
        }
        if !s.local {
            if shortcuts::current(st.mine(), s.id).is_some() {
                list.push((tr("Clear"), Act::ClearKey(s.id)));
            }
            if shortcuts::changed(st.mine(), s.id) {
                list.push((tr("Reset"), Act::ResetKey(s.id)));
            }
        }
        let t = l.t;
        let key_w = l.ui.p.measure(&shown, 12.5 * t, 600) + 20.0;
        let btn_w: f32 = list.iter().map(|(b, _)| l.ui.p.measure(b, 13.0 * t, 600) + 28.0 + 8.0).sum::<f32>() - 8.0;
        let Some((_, q)) = l.card(tr(s.title), &sub, key_w + 10.0 + btn_w, 30.0, &x) else { continue };
        let mut at = q.right() - key_w - 10.0 - btn_w;
        if key_w + btn_w > (l.a.w - 2.0 * PAD) * 0.5 {
            at = q.x;
        }
        let kr = rect(at, q.cy() - 13.0, key_w, 26.0);
        l.ui.p.fill(kr, 8.0, if waiting { l.ui.c.accent } else { l.ui.c.track });
        l.ui.center(&shown, kr, 12.5 * t, 600, if waiting { l.ui.c.on_accent } else { l.ui.c.dim });
        at += key_w + 10.0;
        for (label, act) in list {
            let w = l.ui.p.measure(label, 13.0 * t, 600) + 28.0;
            let act = if x.why_not.is_some() { Act::None } else { act };
            l.ui.button(rect(at, q.cy() - 15.0, w, 30.0), None, label, Kind::Normal, act).detail = tr(s.title).into();
            at += w + 8.0;
        }
    }
    l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
}

/// The search, or one page.
fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    if let Some((_, n)) = &st.undo {
        let sub = plural(*n as u64, "setting changed.", "settings changed.");
        l.buttons(tr("Done"), &sub, &[(tr("Undo"), Act::Undo)], &Extra::default());
    }
    if let Some(s) = &st.said {
        l.note(s);
    }
    let q = st.draft(Field::Settings).trim().to_string();
    if !q.is_empty() {
        let hits = reg::search(&q, tr);
        if hits.is_empty() {
            l.note(tr("No setting has these words. Try another word, such as “blur”, “mute” or “startup”."));
        }
        for f in hits.into_iter().take(40) {
            let x = Extra { tags: vec![tr(f.page.title())], ..extra(st, f) };
            l.button(tr(f.title), tr(f.desc), tr("Show"), Act::Mark(f.page, f.id), &x);
        }
        return;
    }
    if p == Page::All {
        return all(l);
    }
    if super::preview::shows(st, p) {
        l.preview();
    }
    let mut section = "";
    for f in reg::page(p).filter(|f| !hidden(st, f)) {
        if f.section != section {
            section = f.section;
            l.section(tr(section));
        }
        row(l, f);
    }
    if p == Page::Look && !l.ui.st.look.animations {
        l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
    }
}

/// Rows that are only shown when they apply.
fn hidden(st: &State, f: &Feature) -> bool {
    match f.id {
        // Only asked when Windows shows a slideshow or Spotlight.
        "wallpaper.replace" => st.live.own_kind < 2,
        // Only asked when the graphics card cannot decode the chosen video.
        "wallpaper.software" => !needs_processor(st),
        _ => false,
    }
}

/// Every feature with its switch, by group.
fn all(l: &mut List) {
    l.buttons(
        tr("Everything at once"),
        tr("Turn every feature off, or put every setting back as it was at the start."),
        &[(tr("Turn everything off"), Act::AllOff), (tr("Back to defaults"), Act::Defaults)],
        &Extra::default(),
    );
    for p in Page::ALL {
        let list: Vec<_> = reg::page(p).filter(|f| f.is_feature()).collect();
        if list.is_empty() {
            continue;
        }
        l.section(tr(p.title()));
        for f in list {
            let x = extra(l.ui.st, f);
            let on = f.on(l.ui.st.mine());
            let act = match f.off.value() {
                Value::Bool(_) => Act::Feature(f.id, Value::Bool(!on)),
                off if on => Act::Feature(f.id, off),
                _ => Act::Mark(f.page, f.id),
            };
            l.switch(tr(f.title), tr(f.desc), on, act, &x);
        }
    }
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

fn accent(l: &mut List, f: &'static Feature, x: &Extra) {
    let st = l.ui.st;
    let cur = st.mine().look.accent.clone();
    let choices = ["", "windows", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf", "#38bdf8", "#e2e8f0", "#94a3b8", "#c084fc"];
    let need = 31.0 * choices.len() as f32;
    let Some((_, q)) = l.card(tr(f.title), tr(f.desc), need, 28.0, x) else { return };
    let c = l.ui.c;
    let mut px = if need > (l.a.w - 2.0 * PAD) * 0.5 { q.x + need } else { q.right() };
    for hex in choices.iter().rev() {
        let r = rect(px - 28.0, q.cy() - 13.0, 26.0, 26.0);
        px -= 31.0;
        let letter = match *hex {
            "" => "A",
            "windows" => "W",
            _ => "",
        };
        let own = st.look.accent.filter(|_| *hex == "windows").map(|c| smooth_core::color::readable(smooth_core::color::rgb(c)));
        let col = own.or(smooth_core::color::Color::parse(hex)).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if !letter.is_empty() {
            l.ui.center(letter, r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let name = match *hex {
            "" => tr("Automatic"),
            "windows" => tr("As in Windows"),
            _ => hex,
        };
        l.ui.spot(r, name, 13.0, Act::Feature(f.id, Value::Text(hex.to_string()))).role = Role::Radio(*hex == cur);
    }
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and date"),
        Island::Quick => tr("Quick settings"),
        Island::Bell => tr("Notifications"),
        Island::Lang => tr("Keyboard language"),
        Island::Widgets => tr("Widgets"),
        Island::Tray => tr("Tray icons"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::Song => tr("Song"),
        Island::Timer => tr("Timer"),
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}

/// The made-up state the gallery's pictures come from, made once for each theme.
fn sample(dark: bool, accent: smooth_core::color::Color) -> &'static State {
    thread_local! {
        static SAMPLES: std::cell::RefCell<Vec<(bool, u32, &'static State)>> = const { std::cell::RefCell::new(vec![]) };
    }
    let key = (accent.r * 255.0) as u32 * 65536 + (accent.g * 255.0) as u32 * 256 + (accent.b * 255.0) as u32;
    SAMPLES.with_borrow_mut(|v| {
        if let Some(s) = v.iter().find(|s| s.0 == dark && s.1 == key) {
            return s.2;
        }
        // Kept for as long as the program runs: two small states at most, one per theme.
        let st: &'static State = Box::leak(Box::new(crate::render::gallery_state(dark, accent)));
        v.retain(|s| s.0 != dark);
        v.push((dark, key, st));
        st
    })
}

/// Every widget as a card: a picture made from example data, its title and description, and the way onto the
/// island and the desktop. Painting it starts no data source.
fn gallery(l: &mut List) {
    use smooth_core::widgets::{self as w, Widget};
    let st = l.ui.st;
    let t = l.t.min(1.4);
    let per = if l.a.w > 700.0 { 3 } else { 2 };
    let gap = 10.0;
    let cw = (l.a.w - gap * (per - 1) as f32) / per as f32;
    let pic = 132.0;
    let ch = pic + 24.0 + 54.0 * t + 46.0;
    for row in w::SPECS.chunks(per) {
        let r = l.a.cut_top(ch + gap);
        if l.dry {
            continue;
        }
        for (i, s) in row.iter().enumerate() {
            let card = rect(r.x + i as f32 * (cw + gap), r.y, cw, ch);
            let c = l.ui.c;
            l.ui.p.fill(card, ROUND, c.card);
            let off = !st.mine().widgets.allowed(s.kind);
            // The picture, from the example data of the settings' own theme.
            let mut size = s.sizes[1];
            let box_ = rect(card.x + 10.0, card.y + 10.0, card.w - 20.0, pic);
            let k = (box_.w / size.0).min(box_.h / size.1).min(1.0);
            size = (size.0 * k, size.1 * k);
            let at = box_.center(size.0.max(1.0), size.1.max(1.0));
            l.ui.p.fill(box_, ROUND - 4.0, if s.kind == w::Kind::DayClock { smooth_core::color::rgb(0x34436a) } else { c.well });
            let demo = sample(c.dark, l.ui.st.accent);
            let mut copy = Widget { id: 0, kind: s.kind, size: w::Size::M, ..Default::default() };
            if s.kind == w::Kind::Clock {
                copy.set(w::opt::ZONE, "Tokyo Standard Time");
                copy.set(w::opt::CITY, "Tokyo");
            }
            if s.kind == w::Kind::DayClock {
                copy.look = w::Look::Bare;
            }
            picture(l, demo, &copy, at, k);
            let mut q = rect(card.x + 14.0, box_.bottom() + 10.0, card.w - 28.0, card.bottom() - box_.bottom() - 10.0);
            let title_h = 20.0 * t;
            let mut head = q.cut_top(title_h);
            if s.online {
                let tag = tr("Uses internet");
                let tw = l.ui.p.measure(tag, 10.5 * t, 600) + 12.0;
                let tr_ = head.cut_right(tw);
                l.ui.p.fill(tr_.center(tw, 17.0 * t), 6.0, c.track);
                l.ui.center(tag, tr_, 10.5 * t, 600, c.dim);
            }
            l.ui.text(tr(s.title), head, 13.5 * t, 600, if off { c.faint } else { c.text });
            let desc = q.cut_top(54.0 * t);
            l.ui.p.text(tr(s.desc), desc.inset(0.0, 2.0), smooth_compose::painter::TextStyle { size: 11.5 * t, weight: 400, align: smooth_compose::painter::Align::Left, color: c.dim, wrap: true });
            let buttons = rect(q.x, card.bottom() - 40.0, q.w, 30.0);
            let half = buttons.columns(2, 6.0);
            let kind = s.kind;
            if off {
                let id = s.id;
                l.ui.button(buttons, None, tr("Switched off: turn on"), Kind::Normal, Act::Feature(id, Value::Bool(true)));
                continue;
            }
            // On the island: its place among the four, or why it cannot go there.
            let on = st.mine().widgets.island_copies().iter().position(|x| x.kind == kind);
            let full = st.mine().widgets.island.len() >= w::ISLAND_MAX;
            match on {
                Some(n) => {
                    let id = st.mine().widgets.island[n];
                    let label = format!("{} {}/{}", tr("Island"), n + 1, st.mine().widgets.island.len());
                    l.ui.button(half[0], Some(g::CHECK), &label, Kind::Primary, Act::Set(Rc::new(move |c| c.widgets.off_island(id)))).label =
                        format!("{}, {}", tr("On the island"), tr("click to take it off"));
                }
                None if !s.places.island => {
                    l.ui.p.fill(half[0], 14.0, c.track.alpha(c.track.a * 0.5));
                    l.ui.center(tr("Desktop only"), half[0], 12.0, 600, c.faint);
                }
                None if full => {
                    l.ui.p.fill(half[0], 14.0, c.track.alpha(c.track.a * 0.5));
                    l.ui.center(tr("Island full"), half[0], 12.0, 600, c.faint);
                }
                None => {
                    l.ui.button(
                        half[0],
                        Some(g::HOME),
                        tr("Island"),
                        Kind::Normal,
                        Act::Set(Rc::new(move |c| {
                            let _ = c.widgets.add_island(kind);
                        })),
                    )
                    .label = tr("Put on the island").into();
                }
            }
            if s.places.desk {
                let n = st.mine().widgets.items.iter().filter(|x| x.kind == kind && x.desk.is_some()).count();
                let label = if n > 0 { format!("{} · {n}", tr("Desktop")) } else { tr("Desktop").to_string() };
                l.ui.button(half[1], Some(g::ADD), &label, Kind::Normal, Act::DeskAdd(kind)).label = tr("Put on the desktop").into();
            } else {
                l.ui.p.fill(half[1], 14.0, c.track.alpha(c.track.a * 0.5));
                l.ui.center(tr("Island only"), half[1], 12.0, 600, c.faint);
            }
        }
    }
}

/// One widget drawn from example data into `at`, scaled by `k` from its own size.
fn picture(l: &mut List, demo: &'static State, c: &smooth_core::widgets::Widget, at: Rect, k: f32) {
    let ctx = l.ui.ctx;
    let pal = l.ui.c;
    let size = c.dims();
    l.ui.p.inner(at, |p| {
        p.scale_by(k, |p| {
            let mut ui = Ui::new(p, demo, ctx);
            ui.c = pal;
            super::widget::draw(&mut ui, c, rect(0.0, 0.0, size.0, size.1), super::widget::Host::Gallery);
        });
    });
}

/// The copies there are, each with the options it has.
fn copies(l: &mut List) {
    use smooth_core::widgets::{self as w, opt, Kind as Wk, Look, Size};
    let st = l.ui.st;
    let items = st.mine().widgets.items.clone();
    if items.is_empty() {
        return;
    }
    l.section(tr("Your widgets"));
    let screens = smooth_platform::util::monitors();
    for c in items {
        let s = w::spec(c.kind);
        let id = c.id;
        let island = st.mine().widgets.island.contains(&id);
        let mut wh = vec![];
        if island {
            wh.push(tr("on the island").to_string());
        }
        if let Some(d) = &c.desk {
            let n = screens.iter().position(|m| m.name == d.screen);
            wh.push(match n {
                Some(n) if screens.len() > 1 => format!("{} {}", tr("on the desktop of screen"), n + 1),
                Some(_) => tr("on the desktop").to_string(),
                None => tr("waiting for its screen").to_string(),
            });
        }
        let title = format!("{} · {}", tr(s.title), wh.join(", "));
        let set = |f: Rc<dyn Fn(&mut w::Widget)>| -> Act {
            Act::Set(Rc::new(move |cfg: &mut Config| {
                if let Some(x) = cfg.widgets.get_mut(id) {
                    f(x)
                }
            }))
        };
        let x = Extra::default();
        let mut acts: Vec<(&str, Act)> = vec![];
        if c.desk.is_some() {
            acts.push((tr("Off the desktop"), Act::Set(Rc::new(move |cfg| cfg.widgets.off_desk(id)))));
        }
        if island {
            acts.push((tr("Off the island"), Act::Set(Rc::new(move |cfg| cfg.widgets.off_island(id)))));
        }
        l.buttons(&title, "", &acts, &x);
        if c.desk.is_some() {
            let sizes: Vec<Pick> = Size::ALL.iter().map(|z| (tr(z.name()), c.size == *z, set(Rc::new(move |x| x.size = *z)))).collect();
            l.pick(tr("Size"), tr("The wheel over the widget changes it too, unless widgets are locked."), &sizes, &x);
            let looks: Vec<Pick> = [(Look::Card, tr("Card")), (Look::Bare, tr("Bare on the wallpaper"))].into_iter().map(|(v, n)| (n, c.look == v, set(Rc::new(move |x| x.look = v)))).collect();
            l.pick(tr("Look"), tr("A card of the current surface, or only the lettering with a soft shadow."), &looks, &x);
        }
        match c.kind {
            Wk::DayClock => {
                let styles: Vec<Pick> =
                    w::DAY_STYLES.iter().map(|(k, n)| (tr(n), c.get(opt::STYLE) == *k || (c.get(opt::STYLE).is_empty() && *k == "spaced"), set(Rc::new(move |x| x.set(opt::STYLE, k))))).collect();
                l.pick(tr("Style"), "", &styles, &x);
                let scales: Vec<Pick> = [("0.8", "80%"), ("1", "100%"), ("1.2", "120%"), ("1.4", "140%"), ("1.6", "160%")]
                    .into_iter()
                    .map(|(v, n)| (n, (c.num(opt::SCALE, 1.0) - v.parse::<f32>().unwrap_or(1.0)).abs() < 0.01, set(Rc::new(move |x| x.set(opt::SCALE, v)))))
                    .collect();
                l.pick(tr("Lettering size"), tr("Between the steps of small, medium and large."), &scales, &x);
                wheel(l, c.get(opt::COLOUR), crate::gadgets::field(id, opt::COLOUR), move |hex| {
                    Act::Set(Rc::new(move |cfg: &mut Config| {
                        if let Some(x) = cfg.widgets.get_mut(id) {
                            x.set(opt::COLOUR, &hex);
                        }
                    }))
                });
            }
            Wk::Clock | Wk::Analogue => {
                if c.kind == Wk::Clock {
                    let city = if c.get(opt::CITY).is_empty() { tr("None").to_string() } else { c.get(opt::CITY).to_string() };
                    l.field(
                        &format!("{}: {city}", tr("Second city")),
                        tr("Type a city and press Enter. Daylight saving comes from Windows."),
                        crate::gadgets::field(id, opt::CITY),
                        tr("Tokyo, New York…"),
                        &x,
                    );
                    if st.field == Some(crate::gadgets::field(id, opt::CITY)) {
                        let q = st.draft(crate::gadgets::field(id, opt::CITY)).to_string();
                        let hits: Vec<(&str, Act)> = smooth_core::zones::find(&q)
                            .into_iter()
                            .map(|(city, zone)| {
                                (
                                    city,
                                    set(Rc::new(move |x| {
                                        x.set(opt::CITY, city);
                                        x.set(opt::ZONE, zone);
                                    })),
                                )
                            })
                            .collect();
                        if !hits.is_empty() {
                            l.buttons(tr("Matches"), "", &hits, &x);
                        }
                    }
                    if !c.get(opt::ZONE).is_empty() {
                        l.buttons(
                            tr("Only the time here"),
                            "",
                            &[(
                                tr("Remove the second city"),
                                set(Rc::new(|x| {
                                    x.set(opt::ZONE, "");
                                    x.set(opt::CITY, "");
                                })),
                            )],
                            &x,
                        );
                    }
                }
                let on = c.flag(opt::SECONDS);
                l.switch(tr("Seconds"), tr("Shown and moved once a second while the clock can be seen."), on, set(Rc::new(move |x| x.set(opt::SECONDS, if on { "" } else { "1" }))), &x);
            }
            Wk::Weather => {
                let on = c.get(opt::PLAIN) == "1";
                l.switch(tr("Plain text"), tr("One line instead of a card."), on, set(Rc::new(move |x| x.set(opt::PLAIN, if on { "" } else { "1" }))), &x);
            }
            Wk::Focus => {
                let work = c.num(opt::WORK, st.mine().home.focus_minutes as f32) as i64;
                let w_: Vec<Pick> =
                    [(15, "15 min"), (25, "25 min"), (45, "45 min"), (60, "60 min")].iter().map(|(m, n)| (*n, work == *m, set(Rc::new(move |x| x.set(opt::WORK, &m.to_string()))))).collect();
                l.pick(tr("Work"), "", &w_, &x);
                let rest = c.num(opt::BREAK, 5.0) as i64;
                let b: Vec<Pick> = [(5, "5 min"), (10, "10 min"), (15, "15 min")].iter().map(|(m, n)| (*n, rest == *m, set(Rc::new(move |x| x.set(opt::BREAK, &m.to_string()))))).collect();
                l.pick(tr("Break"), "", &b, &x);
            }
            Wk::Photo => {
                let what = if c.get(opt::PATH).is_empty() {
                    tr("Nothing chosen yet")
                } else if std::path::Path::new(c.get(opt::PATH)).is_dir() {
                    tr("A folder")
                } else {
                    tr("One picture")
                };
                // The path itself is never shown here or anywhere else.
                l.buttons(tr("Picture"), what, &[(tr("Choose a picture"), Act::PhotoPick(id, false)), (tr("Choose a folder"), Act::PhotoPick(id, true))], &x);
                let m = c.num(opt::MINUTES, 5.0) as i64;
                let p: Vec<Pick> =
                    [(5, "5 min"), (15, "15 min"), (30, "30 min"), (60, "60 min")].iter().map(|(v, n)| (*n, m == *v, set(Rc::new(move |x| x.set(opt::MINUTES, &v.to_string()))))).collect();
                l.pick(tr("Next picture of a folder after"), "", &p, &x);
            }
            _ => more_options(l, &c),
        }
    }
}

/// A wheel of colours with a row of brightness, and a field for any hex colour.
fn wheel(l: &mut List, now: &str, f: Field, set: impl Fn(String) -> Act) {
    use smooth_core::color::Color;
    let h = 150.0;
    let Some((_, q)) = l.card(tr("Colour"), tr("Any colour: pick one on the wheel, then its brightness, or type its hex code."), 0.0, 0.0, &Extra::default()) else {
        l.a.cut_top(h + 44.0);
        return;
    };
    let _ = q;
    let r = l.a.cut_top(h + 44.0);
    let c = l.ui.c;
    let current = Color::parse(now);
    let (cx, cy) = (r.x + h / 2.0 + 16.0, r.y + h / 2.0 + 4.0);
    // Three rings of hues, from full colour outside to pale inside, and white in the middle.
    for (ring, (rad, sat, light)) in [(h / 2.0 - 10.0, 0.9, 0.55), (h / 2.0 - 30.0, 0.7, 0.68), (h / 2.0 - 50.0, 0.5, 0.82)].into_iter().enumerate() {
        let n = 24 - ring * 6;
        for i in 0..n {
            let hue = i as f32 / n as f32 * 360.0;
            let col = Color::from_hsl(hue, sat, light);
            let a = (i as f32 + 0.5) / n as f32 * std::f32::consts::TAU;
            let (x, y) = (cx + rad * a.sin(), cy - rad * a.cos());
            let s = 9.0 - ring as f32;
            l.ui.p.circle(x, y, s, col);
            let hex = col.hex();
            if current.is_some_and(|c| c.hex() == hex) {
                l.ui.p.ring(x, y, s + 2.5, 1.6, 1.0, c.text, c.text);
            }
            l.ui.spot(rect(x - s - 1.0, y - s - 1.0, 2.0 * s + 2.0, 2.0 * s + 2.0), &hex, s + 1.0, set(hex.clone())).role = Role::Radio(current.is_some_and(|c| c.hex() == hex));
        }
    }
    l.ui.p.circle(cx, cy, 10.0, Color::WHITE);
    l.ui.spot(rect(cx - 11.0, cy - 11.0, 22.0, 22.0), "#ffffff", 11.0, set("#ffffff".into()));
    // The brightness of the chosen hue.
    let right = rect(r.x + h + 40.0, r.y + 14.0, r.w - h - 56.0, h);
    let base = current.unwrap_or(c.accent);
    let (hue, sat, _) = base.hsl();
    l.ui.text(tr("Brightness"), rect(right.x, right.y, right.w, 18.0), 12.0, 600, c.dim);
    let steps = 9;
    for (i, cell) in rect(right.x, right.y + 24.0, right.w.min(330.0), 28.0).columns(steps, 4.0).into_iter().enumerate() {
        let col = Color::from_hsl(hue, sat, 0.12 + 0.8 * i as f32 / (steps - 1) as f32);
        l.ui.p.fill(cell, 8.0, col);
        let hex = col.hex();
        l.ui.spot(cell, &hex, 8.0, set(hex.clone()));
    }
    let fr = rect(right.x, right.y + 66.0, 150.0, 32.0);
    l.ui.field(fr, f, if now.is_empty() { tr("Automatic") } else { now }, Some(g::COLOR), 12.5);
    l.ui.p.fill(rect(fr.right() + 10.0, fr.y + 4.0, 24.0, 24.0), 12.0, current.unwrap_or(Color::WHITE));
    l.ui.button(rect(right.x, right.y + 108.0, 150.0, 30.0), None, tr("Automatic"), Kind::Normal, set(String::new()));
}

fn more_options(l: &mut List, c: &smooth_core::widgets::Widget) {
    use crate::gadgets::field;
    use smooth_core::widgets::{opt, Kind as Wk, Widget};
    let id = c.id;
    let x = Extra::default();
    let set = |f: Rc<dyn Fn(&mut Widget)>| -> Act {
        Act::Set(Rc::new(move |cfg: &mut Config| {
            if let Some(w) = cfg.widgets.get_mut(id) {
                f(w)
            }
        }))
    };
    let now = |k: &str| if c.get(k).is_empty() { String::new() } else { format!(": {}", c.get(k)) };
    match c.kind {
        Wk::Text => {
            l.field(tr("Words"), tr("Saved as you type."), field(id, opt::TEXT), tr("Your words here"), &x);
            const STYLES: [(&str, &str); 5] = [("", "Plain"), ("spaced", "Spaced capitals"), ("outline", "Outlined"), ("stamp", "Stamp"), ("echo", "Echo")];
            let items: Vec<Pick> = STYLES.iter().map(|(k, n)| (tr(n), c.get(opt::STYLE) == *k, set(Rc::new(move |w| w.set(opt::STYLE, k))))).collect();
            l.pick(tr("Style"), "", &items, &x);
        }
        Wk::Note => {
            if !c.get(opt::TEXT).is_empty() {
                l.buttons(tr("Note"), tr("Written on the widget itself, and saved as you type."), &[(tr("Clear"), set(Rc::new(|w| w.set(opt::TEXT, ""))))], &x);
            }
        }
        Wk::Countdown => {
            l.field(tr("Name"), tr("What the day is."), field(id, opt::NAME), tr("Holiday"), &x);
            let ok = c.get(opt::DATE).is_empty() || smooth_core::date::Date::parse(c.get(opt::DATE)).is_some();
            let sub = if ok { tr("Year, month and day, such as 2027-06-21.") } else { tr("This is not a date yet: write it as 2027-06-21.") };
            l.field(tr("Date"), sub, field(id, opt::DATE), "2027-06-21", &x);
        }
        Wk::Currency => {
            l.field(&format!("{}{}", tr("From"), now(opt::BASE)), tr("The currency one unit of which is shown. Press Enter."), field(id, opt::BASE), "EUR", &x);
            l.field(&format!("{}{}", tr("To"), now(opt::QUOTES)), tr("Up to six codes, such as USD, INR, GBP. Press Enter."), field(id, opt::QUOTES), "USD, INR, GBP", &x);
            l.note(tr("Reference rates of the European Central Bank, through Frankfurter (frankfurter.dev), asked once a day. Nothing but the currency codes is sent."));
        }
        Wk::Website => {
            l.field(
                tr("Addresses"),
                tr("Separated by commas, at most eight. Each gets one small request every five minutes while the widget can be seen, every fifteen on battery. Press Enter."),
                field(id, opt::SITES),
                "example.com",
                &x,
            );
            if !c.get(opt::SITES).is_empty() {
                l.note(&c.get(opt::SITES).replace('\n', ", "));
            }
        }
        Wk::Ping => {
            l.field(
                &format!("{}{}", tr("Address"), now(opt::HOST)),
                tr("A name or an IP address. One echo every two seconds while the widget can be seen. Press Enter."),
                field(id, opt::HOST),
                "1.1.1.1",
                &x,
            );
        }
        Wk::Air => {
            let us = c.get(opt::INDEX) != "eu";
            let items: Vec<Pick> = vec![(tr("US index"), us, set(Rc::new(|w| w.set(opt::INDEX, "")))), (tr("European index"), !us, set(Rc::new(|w| w.set(opt::INDEX, "eu"))))];
            l.pick(tr("Index"), tr("The two use different scales; the widget says which one it shows. From Open-Meteo, for the town of the weather."), &items, &x);
        }
        Wk::Visualizer => {
            const SHAPES: [(&str, &str); 3] = [("", "Bars"), ("line", "Line"), ("ring", "Ring")];
            let items: Vec<Pick> = SHAPES.iter().map(|(k, n)| (tr(n), c.get(opt::SHAPE) == *k, set(Rc::new(move |w| w.set(opt::SHAPE, k))))).collect();
            l.pick(tr("Shape"), "", &items, &x);
            const BANDS: [(&str, &str); 3] = [("16", "16"), ("", "32"), ("64", "64")];
            let items: Vec<Pick> = BANDS.iter().map(|(k, n)| (*n, c.get(opt::BANDS) == *k, set(Rc::new(move |w| w.set(opt::BANDS, k))))).collect();
            l.pick(tr("Bands"), tr("Moved by the compositor. When the music stops it fades out and costs nothing."), &items, &x);
        }
        _ => {}
    }
}
