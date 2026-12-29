//! The live wallpaper as the shell sees it. The video itself plays in a process of its own
//! (`hyalo --wallpaper-host`, see `smooth_platform::live`); here it is started and stopped, told what to show and
//! when to play, started again after a crash, and the still picture and the user's own wallpaper are looked after.
use crate::app::{App, Tick};
use crate::jobs::{Link, Msg};
use crate::views::topic;
use smooth_core::features;
use smooth_core::i18n::tr;
use smooth_core::live::{self, Answer, Before, Cmd, Restarts, Screen};
use smooth_core::playback::{self, Run, Timer};
use smooth_platform::{util, wallpaper, wins};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Instant;

/// What is known about one video of the library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoInfo {
    /// `None` until Windows was asked.
    pub ok: Option<bool>,
    pub size: [u32; 2],
    /// The graphics card decodes it.
    pub hardware: bool,
    /// Why it cannot be played, in English.
    pub why: String,
    /// A small picture of it.
    pub thumb: String,
}

/// What the settings show about the live wallpaper.
#[derive(Clone, Debug, Default)]
pub struct LiveInfo {
    pub videos: BTreeMap<String, VideoInfo>,
    /// The host runs.
    pub running: bool,
    /// The host crashed too often and the feature was switched off.
    pub crashed: bool,
    /// Windows shows a slideshow (2) or Spotlight (3) that a still picture would replace.
    pub own_kind: u32,
    /// The screens: device name, width and height in pixels.
    pub monitors: Vec<(String, u32, u32)>,
}

struct Host {
    child: Child,
    stdin: ChildStdin,
    pid: u32,
    /// Told to end: its going away is no crash.
    ending: bool,
}

#[derive(Default)]
pub struct Live {
    host: Option<Host>,
    restarts: Restarts,
    timers: BTreeMap<String, Timer>,
    /// What was last sent, so that nothing is sent twice.
    shown: String,
    played: BTreeMap<String, bool>,
    /// Where each video was when it last stopped, so that it goes on from there.
    at: BTreeMap<String, f64>,
    /// Stills still to come before the host may end.
    stills: usize,
    /// Which still file each screen uses next; two are kept so that Windows notices the change.
    flip: bool,
    /// Videos sent to the host to be checked and not answered yet.
    checking: Vec<String>,
    /// The still picture of the running video is the Windows wallpaper.
    still_set: bool,
    asked_kind: bool,
    /// The clock the pause timers count on; it never restarts.
    epoch: Option<Instant>,
}

impl Live {
    /// The process that plays the video, while there is one.
    pub fn pid(&self) -> Option<u32> {
        self.host.as_ref().map(|h| h.pid)
    }
}

fn dir() -> std::path::PathBuf {
    util::data_dir().join("live")
}
fn before_path() -> std::path::PathBuf {
    util::data_dir().join("wallpaper-before.json")
}
fn thumb_path(video: &str) -> String {
    let id = video.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    dir().join("thumbs").join(format!("{id:016x}.png")).to_string_lossy().into_owned()
}

/// Bring back the user's own wallpaper, if a still picture replaced it. For `--restore`, uninstalling, switching the
/// feature off and the guard.
pub fn restore_wallpaper() -> bool {
    let p = before_path();
    let Some(b) = std::fs::read_to_string(&p).ok().and_then(|s| Before::from_json(&s)) else { return false };
    let ok = wallpaper::restore(&b);
    if ok {
        let _ = std::fs::remove_file(&p);
    }
    ok
}

fn spawn(link: &Link) -> Option<Host> {
    let exe = std::env::current_exe().ok()?;
    let mut child = Command::new(exe).arg("--wallpaper-host").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let stdin = child.stdin.take()?;
    let stdout = child.stdout.take()?;
    let pid = child.id();
    let link = link.clone();
    util::thread("wallpaper-answers", move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if let Some(a) = Answer::parse(&line) {
                link.send(Msg::Live(pid, a));
            }
        }
        link.send(Msg::LiveEnded(pid));
    });
    Some(Host { child, stdin, pid, ending: false })
}

impl App {
    /// A live wallpaper plays now.
    pub fn live_playing(&self) -> bool {
        self.live.host.is_some() && self.live.played.values().any(|p| *p)
    }

    fn live_send(&mut self, c: &Cmd) {
        if let Some(h) = &mut self.live.host {
            if writeln!(h.stdin, "{}", c.line()).and_then(|_| h.stdin.flush()).is_err() {
                // It is going or gone; its end is reported by the reader.
            }
        }
    }

    fn live_start(&mut self) {
        if self.live.host.is_some() {
            return;
        }
        self.live.host = spawn(&self.link);
        self.live.shown.clear();
        self.live.played.clear();
        self.live.checking.clear();
        self.st.live.running = self.live.host.is_some();
        self.dirty |= topic::VIEW;
    }

    /// Let the host go: it ends when its input closes.
    fn live_end(&mut self) {
        if let Some(mut h) = self.live.host.take() {
            h.ending = true;
            drop(h.stdin);
            // It ends within a moment; if not, it is made to.
            let mut child = h.child;
            util::thread("wallpaper-end", move || {
                for _ in 0..40 {
                    if child.try_wait().ok().flatten().is_some() {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                let _ = child.kill();
                let _ = child.wait();
            });
        }
        self.live.stills = 0;
        self.live.checking.clear();
        // The pause timers stay: a screen that stopped stays stopped until it is seen again.
        self.st.live.running = false;
        self.cancel(Tick::LiveEnd);
        self.dirty |= topic::VIEW;
    }

    /// Whether the video should be on at all, and with which screens.
    fn live_screens(&self) -> Vec<Screen> {
        let c = &self.st.cfg;
        if !features::effective(c, "wallpaper.video") {
            return vec![];
        }
        let mut out = vec![];
        for s in &self.screens {
            let m = &s.m;
            let v = c.live.video_for(&m.name);
            if v.is_empty() || !std::path::Path::new(v).is_file() {
                continue;
            }
            match self.st.live.videos.get(v) {
                Some(i) if i.ok == Some(true) && (i.hardware || c.live.software) => {}
                _ => continue,
            }
            out.push(Screen { id: m.name.clone(), rect: [m.x, m.y, m.w, m.h], video: v.to_string() });
        }
        out
    }

    /// Ask Windows about videos nobody has asked about yet; this starts the host if needed.
    pub fn live_check(&mut self, videos: Vec<String>) {
        let todo: Vec<String> = videos.into_iter().filter(|v| !v.is_empty() && !self.live.checking.contains(v) && self.st.live.videos.get(v).is_none_or(|i| i.ok.is_none())).collect();
        if todo.is_empty() {
            return;
        }
        let _ = std::fs::create_dir_all(dir().join("thumbs"));
        for v in todo {
            if !std::path::Path::new(&v).is_file() {
                self.st.live.videos.insert(v, VideoInfo { ok: Some(false), why: "The file is not there any more.".into(), ..Default::default() });
                self.dirty |= topic::VIEW;
                continue;
            }
            self.live_start();
            let thumb = thumb_path(&v);
            self.live_send(&Cmd::Check { video: v.clone(), thumb, width: 320 });
            self.live.checking.push(v);
        }
    }

    /// Decide again: play, pause or stop, per screen. Called whenever something that matters changed.
    pub fn live_update(&mut self) {
        let monitors: Vec<(String, u32, u32)> = self.screens.iter().map(|s| (s.m.name.clone(), s.m.w as u32, s.m.h as u32)).collect();
        if monitors != self.st.live.monitors {
            self.st.live.monitors = monitors;
        }
        if features::effective(&self.st.cfg, "wallpaper.video") && self.st.live.own_kind == 0 && !self.live.asked_kind {
            // Whether a slideshow or Spotlight would be replaced, for the question in the settings.
            self.live.asked_kind = true;
            self.st.live.own_kind = wallpaper::before().map_or(0, |b| b.kind);
        }
        let screens = self.live_screens();
        let c = &self.st.cfg;
        // Videos the settings want to know about first.
        let mut unknown: Vec<String> = vec![];
        if features::effective(c, "wallpaper.video") {
            for s in &self.screens {
                let v = c.live.video_for(&s.m.name).to_string();
                if !v.is_empty() && self.st.live.videos.get(&v).is_none_or(|i| i.ok.is_none()) {
                    unknown.push(v);
                }
            }
        }
        if !unknown.is_empty() {
            self.live_check(unknown);
        }
        if screens.is_empty() {
            if self.live.host.is_some() && self.live.checking.is_empty() && self.live.stills == 0 {
                self.live_end();
            }
            self.live.timers.clear();
            self.cancel(Tick::Live);
            if !features::effective(&self.st.cfg, "wallpaper.video") && self.live.still_set {
                self.live.still_set = false;
                self.live.at.clear();
                if !self.run.trial {
                    restore_wallpaper();
                }
            }
            return;
        }
        // Per screen: is it seen?
        let b = self.st.battery;
        let sys = playback::System {
            locked: !self.visible,
            display_off: false,
            remote: util::remote_session(),
            saver: b.is_some_and(|b| b.saver),
            on_battery: b.is_some_and(|b| !b.plugged),
            pause_on_battery: self.st.cfg.live.battery,
        };
        let now = self.live_ms();
        let mut runs: BTreeMap<String, Run> = BTreeMap::new();
        let mut next: Option<u64> = None;
        for s in &screens {
            let Some(o) = self.screens.iter().find(|o| o.m.name == s.id) else { continue };
            let id = o.m.id;
            let front = wins::foreground();
            let top = self.st.wins.iter().find(|w| w.monitor == id && !w.minimized).map(|w| w.hwnd);
            let scr = playback::Screen {
                covered: self.st.wins.iter().filter(|w| w.monitor == id && !w.minimized).any(|w| wins::covers(w.hwnd, id)),
                fullscreen: [Some(front), top].into_iter().flatten().any(|h| wins::fullscreen(h) == Some(id)),
            };
            let (run, at) = self.live.timers.entry(s.id.clone()).or_default().decide(playback::unseen(&sys, &scr), now);
            runs.insert(s.id.clone(), run);
            if let Some(at) = at {
                next = Some(next.map_or(at, |n: u64| n.min(at)));
            }
        }
        self.live.timers.retain(|k, _| runs.contains_key(k));
        if let Some(at) = next {
            self.later(Tick::Live, at.saturating_sub(now) + 5);
        } else {
            self.cancel(Tick::Live);
        }
        let all: Vec<Run> = runs.values().copied().collect();
        if !playback::host_needed(&all) {
            if self.live.host.is_some() && self.live.stills == 0 {
                self.live_stop(&screens);
            }
            return;
        }
        if self.live.stills > 0 {
            // It was about to stop and is wanted again: stay.
            self.live.stills = 0;
            self.cancel(Tick::LiveEnd);
        }
        self.live_start();
        let c = &self.st.cfg.live;
        let show = Cmd::Show { screens: screens.clone(), fit: c.fit, colours: c.colours, fps: c.fps, at: self.live.at.clone() };
        let line = show.line();
        if line != self.live.shown {
            self.live_send(&show);
            self.live.shown = line;
            self.live.at.clear();
            self.live.played.clear();
        }
        let play: BTreeMap<String, bool> = runs.iter().map(|(k, r)| (k.clone(), *r == Run::Play)).collect();
        if play != self.live.played {
            self.live_send(&Cmd::Run { play: play.clone() });
            self.live.played = play;
            self.restyle_if_needed();
        }
    }

    fn live_ms(&mut self) -> u64 {
        self.live.epoch.get_or_insert_with(Instant::now).elapsed().as_millis() as u64
    }

    /// Paused for a minute: keep a still of each screen as the wallpaper, then let the host go.
    fn live_stop(&mut self, screens: &[Screen]) {
        let _ = std::fs::create_dir_all(dir());
        self.live.flip = !self.live.flip;
        self.live.stills = 0;
        for (i, s) in screens.iter().enumerate() {
            let to = dir().join(format!("still-{i}-{}.png", self.live.flip as u8)).to_string_lossy().into_owned();
            self.live_send(&Cmd::Still { screen: s.id.clone(), to });
            self.live.stills += 1;
        }
        // If the stills do not come, it ends anyway.
        self.later(Tick::LiveEnd, 3000);
    }

    /// The still pictures may replace the Windows wallpaper: not in a trial, and not a slideshow or Spotlight
    /// unless the user agreed.
    fn live_may_set(&mut self) -> bool {
        if self.run.trial {
            return false;
        }
        let path = before_path();
        if !path.is_file() {
            let Some(b) = wallpaper::before() else { return false };
            let ours = dir().to_string_lossy().into_owned();
            if b.pictures.values().any(|p| Before::is_ours(p, &ours)) {
                // Our own picture is up already (after a crash): there is nothing of the user's to keep.
            } else if smooth_core::store::write_atomic(&path, b.to_json().as_bytes()).is_err() {
                return false;
            }
            self.st.live.own_kind = b.kind;
        }
        self.st.live.own_kind < 2 || self.st.cfg.live.replace
    }

    pub fn live_tick(&mut self, t: Tick) {
        match t {
            Tick::Live => self.live_update(),
            Tick::LiveEnd => self.live_end(),
            Tick::LiveStill => {
                // Shortly after it started, a still becomes the wallpaper, so that the accent and the cheap glass
                // follow the video and nothing jumps when it stops.
                if self.live.host.is_some() && self.live.stills == 0 && !self.live.still_set && self.live_may_set() {
                    let screens = self.live_screens();
                    let _ = std::fs::create_dir_all(dir());
                    for (i, s) in screens.iter().enumerate() {
                        let to = dir().join(format!("still-{i}-{}.png", self.live.flip as u8)).to_string_lossy().into_owned();
                        self.live_send(&Cmd::Still { screen: s.id.clone(), to });
                    }
                }
            }
            _ => {}
        }
    }

    pub fn live_answer(&mut self, pid: u32, a: Answer) {
        if self.live.host.as_ref().is_none_or(|h| h.pid != pid) {
            return;
        }
        match a {
            Answer::Ready { .. } => {}
            Answer::Playing { .. } => {
                if !self.live.still_set {
                    self.later(Tick::LiveStill, 2500);
                }
            }
            Answer::Failed { video, why } => {
                if !video.is_empty() {
                    let i = self.st.live.videos.entry(video).or_default();
                    i.ok = Some(false);
                    i.why = why;
                    self.dirty |= topic::VIEW;
                    self.live_update();
                } else if self.live.stills > 0 {
                    self.live_still_done();
                }
            }
            Answer::Still { screen, to, at, video } => {
                self.live.at.insert(video, at);
                if self.live_may_set() {
                    if let Some(o) = self.screens.iter().find(|o| o.m.name == screen) {
                        let m = &o.m;
                        if wallpaper::set_on([m.x, m.y, m.w, m.h], &to) {
                            self.live.still_set = true;
                        }
                    }
                }
                if self.live.stills > 0 {
                    self.live_still_done();
                }
            }
            Answer::Checked { video, ok, size, hardware, why } => {
                self.live.checking.retain(|v| *v != video);
                let thumb = thumb_path(&video);
                self.st.forget_icon(&format!("wall:{thumb}"));
                self.st.live.videos.insert(video, VideoInfo { ok: Some(ok), size, hardware, why, thumb });
                self.dirty |= topic::VIEW;
                self.live_update();
            }
            Answer::Stats { .. } => {}
            Answer::Lost => {}
        }
    }

    fn live_still_done(&mut self) {
        self.live.stills = self.live.stills.saturating_sub(1);
        if self.live.stills == 0 {
            // Give Windows a moment to show the new wallpaper before our window goes.
            self.later(Tick::LiveEnd, if self.live.still_set { 1200 } else { 0 });
        }
    }

    pub fn live_ended(&mut self, pid: u32) {
        let Some(h) = self.live.host.as_mut().filter(|h| h.pid == pid) else { return };
        if h.ending {
            return;
        }
        let code = h.child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        self.live.host = None;
        self.st.live.running = false;
        self.live.checking.clear();
        if code == 0 {
            return;
        }
        if self.live.restarts.crashed(util::now().max(0) as u64) {
            self.live.shown.clear();
            self.live_update();
        } else {
            self.live.restarts.clear();
            self.st.live.crashed = true;
            self.set(|c| c.live.on = false);
            self.say(tr("Live wallpaper switched off"), tr("Its player stopped working three times in ten minutes."));
        }
    }

    /// Before leaving: let the host go.
    pub fn live_quit(&mut self) {
        self.live_end();
    }
}

impl App {
    /// Put videos into the library; the first one also becomes the video shown.
    pub fn add_videos(&mut self, v: Vec<String>) {
        let v: Vec<String> = v.into_iter().filter(|p| live::is_video(p)).collect();
        if v.is_empty() {
            self.say(tr("Not a video"), tr("The live wallpaper takes MP4, MOV, MKV, WebM, WMV and AVI files."));
            return;
        }
        let add = v.clone();
        self.set(move |c| {
            for p in &add {
                if !c.live.videos.iter().any(|x| x.eq_ignore_ascii_case(p)) {
                    c.live.videos.push(p.clone());
                }
            }
            if c.live.video.is_empty() {
                c.live.video = add[0].clone();
            }
        });
        self.live_check(v);
    }
}
