//! The live wallpaper's helper process: what the shell and the host say to each other, when a crashed host is
//! started again, and the record of the user's own wallpaper. No Windows here.
//!
//! The host reads one JSON message per line on its standard input and answers the same way on its standard output.
//! When its input closes it ends, so it can never outlive the shell.
use crate::video::{Colours, Fit};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One screen as the host is told about it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    /// The device name, such as `\\.\DISPLAY1`.
    pub id: String,
    /// Screen pixels: x, y, width, height.
    pub rect: [i32; 4],
    pub video: String,
}

/// From the shell to the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Cmd {
    /// What should be shown where. Sent whole each time; the host works out what changed.
    Show {
        screens: Vec<Screen>,
        fit: Fit,
        colours: Colours,
        /// Never more frames a second than this, nor more than the video has.
        fps: u32,
        /// Where to start, in seconds, by video: so that it goes on where the still picture left it.
        #[serde(default)]
        at: BTreeMap<String, f64>,
    },
    /// Play or pause, by screen id. A screen not named keeps what it does.
    Run { play: BTreeMap<String, bool> },
    /// Save what one screen shows, at its size and with the colours, as a PNG.
    Still { screen: String, to: String },
    /// Whether a file can be played here, and a small picture of it.
    Check { video: String, thumb: String, width: u32 },
    /// Memory in use, for the gate and the resource page.
    Stats,
}

/// From the host to the shell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "lowercase")]
pub enum Answer {
    /// It started. `hardware` is false when only the software device is there.
    Ready {
        hardware: bool,
        layout: String,
    },
    /// A video has started on these screens.
    Playing {
        video: String,
        size: [u32; 2],
        screens: Vec<String>,
    },
    /// A video cannot be played; `why` is in plain words, in English.
    Failed {
        video: String,
        why: String,
    },
    /// The still picture is written, with the place in the video it was taken at.
    Still {
        screen: String,
        to: String,
        at: f64,
        video: String,
    },
    Checked {
        video: String,
        ok: bool,
        size: [u32; 2],
        hardware: bool,
        why: String,
    },
    Stats {
        memory: u64,
        video_memory: u64,
    },
    /// The desktop layer could not be found; the host tries again when Explorer comes back.
    Lost,
}

impl Cmd {
    pub fn line(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
    pub fn parse(s: &str) -> Option<Cmd> {
        serde_json::from_str(s.trim()).ok()
    }
}
impl Answer {
    pub fn line(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
    pub fn parse(s: &str) -> Option<Answer> {
        serde_json::from_str(s.trim()).ok()
    }
}

/// After a crash the host is started again, at most three times in ten minutes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Restarts {
    /// When it crashed, in seconds.
    times: Vec<u64>,
}

impl Restarts {
    pub const MAX: usize = 3;
    pub const WINDOW: u64 = 600;
    /// Note a crash at `now`; `true` if it may be started again.
    pub fn crashed(&mut self, now: u64) -> bool {
        self.times.retain(|t| now.saturating_sub(*t) < Self::WINDOW);
        self.times.push(now);
        self.times.len() <= Self::MAX
    }
    pub fn clear(&mut self) {
        self.times.clear();
    }
}

/// The user's own wallpaper, kept in `wallpaper-before.json` before a still picture replaces it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    /// Picture by monitor device path, as Windows names them; an empty path means none (a plain colour).
    pub pictures: BTreeMap<String, String>,
    /// How the picture is placed: Windows' own number for it.
    pub position: i32,
    /// `0x00bbggrr`.
    pub colour: u32,
    /// Windows' background type: 0 picture, 1 colour, 2 slideshow, 3 Spotlight.
    pub kind: u32,
    /// The folders of a slideshow.
    pub slideshow: Vec<String>,
}

impl Before {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    pub fn from_json(s: &str) -> Option<Before> {
        serde_json::from_str(s).ok()
    }
    /// A slideshow or Spotlight is replaced by a still picture: the user is asked first.
    pub fn changes_by_itself(&self) -> bool {
        matches!(self.kind, 2 | 3)
    }
    /// Whether a picture is one of ours: then it must never be kept as the user's own.
    pub fn is_ours(path: &str, ours: &str) -> bool {
        !ours.is_empty() && path.to_lowercase().starts_with(&ours.to_lowercase())
    }
}

/// Video files the library takes, by extension. Whether one really plays is up to Windows.
pub const EXTENSIONS: [&str; 6] = ["mp4", "mov", "mkv", "webm", "wmv", "avi"];

pub fn is_video(path: &str) -> bool {
    std::path::Path::new(path).extension().is_some_and(|e| EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_a_line() {
        let cmds = [
            Cmd::Show {
                screens: vec![Screen { id: r"\\.\DISPLAY1".into(), rect: [0, 0, 1920, 1080], video: r"C:\v\sea.mp4".into() }],
                fit: Fit::Fit,
                colours: Colours { hue: 20.0, ..Default::default() },
                fps: 30,
                at: [(r"C:\v\sea.mp4".to_string(), 3.5)].into(),
            },
            Cmd::Run { play: [("a".to_string(), true), ("b".to_string(), false)].into() },
            Cmd::Still { screen: "a".into(), to: "x.png".into() },
            Cmd::Check { video: "v.mkv".into(), thumb: "t.png".into(), width: 320 },
            Cmd::Stats,
        ];
        for c in cmds {
            let l = c.line();
            assert!(!l.contains('\n'));
            assert_eq!(Cmd::parse(&l), Some(c));
        }
        let a = Answer::Failed { video: "v.webm".into(), why: "No decoder".into() };
        assert_eq!(Answer::parse(&a.line()), Some(a));
        assert_eq!(Answer::parse(r#"{"is":"ready","hardware":true,"layout":"raised"}"#), Some(Answer::Ready { hardware: true, layout: "raised".into() }));
        // Garbage and unknown messages are ignored, not fatal.
        assert_eq!(Cmd::parse("hello"), None);
        assert_eq!(Cmd::parse(r#"{"do":"dance"}"#), None);
        assert_eq!(Cmd::parse(r#"{"do":"run","play":{}}"#), Some(Cmd::Run { play: BTreeMap::new() }));
    }

    #[test]
    fn three_restarts_in_ten_minutes() {
        let mut r = Restarts::default();
        assert!(r.crashed(0));
        assert!(r.crashed(100));
        assert!(r.crashed(200));
        assert!(!r.crashed(300), "the fourth within ten minutes");
        // Long after, crashes count again from the start.
        let mut r = Restarts::default();
        for t in [0, 100, 200] {
            r.crashed(t);
        }
        assert!(r.crashed(700), "the first one has dropped out of the window");
        assert!(r.crashed(750), "200, 700 and 750: three");
        assert!(!r.crashed(760));
    }

    #[test]
    fn before_is_kept_and_read() {
        let b = Before { pictures: [("m1".to_string(), r"C:\p\a.jpg".to_string())].into(), position: 4, colour: 0x00112233, kind: 0, slideshow: vec![] };
        assert_eq!(Before::from_json(&b.to_json()), Some(b.clone()));
        assert!(!b.changes_by_itself());
        assert!(Before { kind: 2, ..b.clone() }.changes_by_itself());
        assert!(Before { kind: 3, ..b }.changes_by_itself());
        assert!(Before::is_ours(r"C:\Users\x\AppData\Roaming\Hyalo\still-1.png", r"c:\users\x\appdata\roaming\hyalo"));
        assert!(!Before::is_ours(r"C:\p\a.jpg", r"C:\Users\x\AppData\Roaming\Hyalo"));
    }

    #[test]
    fn video_files_by_extension() {
        for p in ["a.mp4", "b.MOV", r"C:\x\c.mkv", "d.webm", "e.wmv", "f.avi"] {
            assert!(is_video(p), "{p}");
        }
        for p in ["a.jpg", "b", "c.mp3", "mp4"] {
            assert!(!is_video(p), "{p}");
        }
    }
}
