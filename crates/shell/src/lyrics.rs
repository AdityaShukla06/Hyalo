//! Asking LRCLIB for lyrics, on a thread of its own, and keeping what it said on disk. When to ask is
//! decided in `smooth_core::lyrics::Asker`; this only does the asking, the files and the waiting.
//!
//! The thread exists only while lyrics are allowed (switched on, and agreed to). Nothing here is logged:
//! lyrics belong to their authors.
use crate::jobs::{Link, Msg};
use smooth_core::lyrics::{self, Asker, Found, Outcome, Song};
use smooth_platform::util::thread;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const SERVICE: &str = "https://lrclib.net";
/// LRCLIB asks every client to say who it is: name, version and where the project lives.
pub const AGENT: &str = concat!("Hyalo/", env!("CARGO_PKG_VERSION"), " (https://github.com/AdityaShukla06/Hyalo)");

/// Requests sent since the program started, for the resource page and the tests.
pub static REQUESTS: AtomicU32 = AtomicU32::new(0);

pub enum Ask {
    /// This song plays now, or none.
    Song(Option<(String, Song)>),
    /// Forget everything kept on disk.
    Clear,
}

/// A server's answer: its status, how long it wants us to wait, and what it said.
pub struct Reply {
    pub code: u16,
    pub retry_after: Option<u64>,
    pub body: String,
}
pub type Fetch = Box<dyn Fn(&str) -> Result<Reply, ()> + Send>;

pub fn folder() -> PathBuf {
    smooth_platform::util::data_dir().join("lyrics")
}

/// Start asking for the songs it is told about. Ends when the sender is dropped.
pub fn start(link: &Link) -> Sender<Ask> {
    let link = link.clone();
    let fetch: Fetch =
        Box::new(|url| smooth_platform::web::ask(url, AGENT).map(|r| Reply { code: r.code, retry_after: r.retry_after, body: String::from_utf8_lossy(&r.body).into_owned() }).map_err(|_| ()));
    spawn(folder(), fetch, move |k, f| link.send(Msg::Lyrics(k, f)))
}

pub fn spawn(dir: PathBuf, fetch: Fetch, post: impl Fn(String, Option<Found>) + Send + 'static) -> Sender<Ask> {
    let (tx, rx) = channel();
    thread("lyrics", move || run(rx, &dir, fetch, post));
    tx
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn run(rx: Receiver<Ask>, dir: &Path, fetch: Fetch, post: impl Fn(String, Option<Found>)) {
    let missing_file = dir.join("missing.json");
    let mut asker = Asker::default();
    asker.missing = std::fs::read_to_string(&missing_file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    asker.tidy(now());
    let cached = |k: &str| dir.join(lyrics::file_name(k)).exists();
    let mut current: Option<(String, Song)> = None;
    loop {
        let wait = asker.due(cached, now()).map(|t| Duration::from_millis(t.saturating_sub(now()).max(1)));
        let got = match wait {
            Some(w) => rx.recv_timeout(w),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match got {
            Ok(Ask::Song(s)) => {
                asker.song(s.as_ref().map(|s| s.0.clone()), now());
                if let Some((k, _)) = &s {
                    let file = dir.join(lyrics::file_name(k));
                    if let Some(f) = std::fs::read_to_string(&file).ok().and_then(|t| lyrics::read_json(&t).into_iter().next()) {
                        // Last used, for the oldest-out rule.
                        let _ = std::fs::File::options().append(true).open(&file).and_then(|h| h.set_modified(SystemTime::now()));
                        post(k.clone(), Some(f));
                    } else if asker.missing.contains_key(k) {
                        post(k.clone(), None);
                    }
                }
                current = s;
            }
            Ok(Ask::Clear) => {
                for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                    if e.path().extension().is_some_and(|x| x == "json") {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
                asker = Asker::default();
                if let Some((k, _)) = &current {
                    asker.song(Some(k.clone()), now());
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let Some(k) = asker.poll(cached, now()) else { continue };
        let Some((_, song)) = current.as_ref().filter(|c| c.0 == k) else {
            asker.done(&k, Outcome::Error(None), now());
            continue;
        };
        let (outcome, found) = look_up(&fetch, song);
        asker.done(&k, outcome.clone(), now());
        match outcome {
            Outcome::Found => {
                if let Some(f) = &found {
                    let _ = std::fs::create_dir_all(dir);
                    let _ = smooth_core::store::write_atomic(&dir.join(lyrics::file_name(&k)), lyrics::to_disk(f).as_bytes());
                    tidy(dir);
                }
                post(k, found);
            }
            Outcome::Missing => {
                let _ = std::fs::create_dir_all(dir);
                let _ = smooth_core::store::write_atomic(&missing_file, serde_json::to_string(&asker.missing).unwrap_or_default().as_bytes());
                post(k, None);
            }
            Outcome::Error(_) => {}
        }
    }
}

/// The exact song first; if the service does not know it, a search, of which only a true match is taken.
fn look_up(fetch: &Fetch, s: &Song) -> (Outcome, Option<Found>) {
    let ask = |url: String| {
        REQUESTS.fetch_add(1, Relaxed);
        fetch(&url)
    };
    let failed = |r: &Reply| Outcome::Error(r.retry_after);
    match ask(lyrics::get_url(SERVICE, s)) {
        Ok(r) if r.code == 200 => {
            if let Some(f) = lyrics::choose(s, &lyrics::read_json(&r.body)) {
                return (Outcome::Found, Some(f.clone()));
            }
        }
        Ok(r) if r.code == 404 => {}
        Ok(r) => return (failed(&r), None),
        Err(_) => return (Outcome::Error(None), None),
    }
    match ask(lyrics::search_url(SERVICE, s)) {
        Ok(r) if r.code == 200 => match lyrics::choose(s, &lyrics::read_json(&r.body)) {
            Some(f) => (Outcome::Found, Some(f.clone())),
            None => (Outcome::Missing, None),
        },
        Ok(r) if r.code == 404 => (Outcome::Missing, None),
        Ok(r) => (failed(&r), None),
        Err(_) => (Outcome::Error(None), None),
    }
}

/// At most 20 MB on disk; the least recently used go first.
fn tidy(dir: &Path) {
    let files: Vec<(String, u64, u64)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name() != "missing.json")
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let used = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
            Some((e.file_name().to_string_lossy().into_owned(), m.len(), used))
        })
        .collect();
    for name in lyrics::evict(&files, lyrics::DISK_LIMIT) {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

/// How much the kept lyrics take, in bytes.
pub fn kept_bytes() -> u64 {
    std::fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn song(i: usize) -> (String, Song) {
        let s = Song { title: format!("Made-up song {i}"), artist: "Nobody Real".into(), album: String::new(), duration: 180.0, video: false, genres: vec![] };
        (lyrics::key(&s), s)
    }

    #[test]
    fn ten_songs_in_five_seconds_send_one_request() {
        let dir = std::env::temp_dir().join(format!("hyalo-lyrics-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let calls = Arc::new(Mutex::new(vec![]));
        let seen = calls.clone();
        let fetch: Fetch = Box::new(move |url| {
            seen.lock().unwrap().push(url.to_string());
            let body = r#"{"trackName":"Made-up song 9","artistName":"Nobody Real","albumName":"","duration":180,"instrumental":false,"plainLyrics":"A line nobody sang","syncedLyrics":"[00:01.00]A line nobody sang"}"#;
            Ok(Reply { code: 200, retry_after: None, body: body.into() })
        });
        let got = Arc::new(Mutex::new(vec![]));
        let heard = got.clone();
        let tx = spawn(dir.clone(), fetch, move |k, f| heard.lock().unwrap().push((k, f.is_some())));
        for i in 0..10 {
            tx.send(Ask::Song(Some(song(i)))).unwrap();
            std::thread::sleep(Duration::from_millis(500));
        }
        std::thread::sleep(Duration::from_millis(2600));
        assert_eq!(calls.lock().unwrap().len(), 1, "{:?}", calls.lock().unwrap());
        assert!(calls.lock().unwrap()[0].contains("Made-up+song+9"));
        assert_eq!(*got.lock().unwrap(), [(song(9).0, true)]);
        // Kept on disk: the same song again asks nothing and is answered at once.
        tx.send(Ask::Song(None)).unwrap();
        tx.send(Ask::Song(Some(song(9)))).unwrap();
        std::thread::sleep(Duration::from_millis(2600));
        assert_eq!(calls.lock().unwrap().len(), 1);
        assert_eq!(got.lock().unwrap().len(), 2);
        tx.send(Ask::Clear).unwrap();
        drop(tx);
        std::thread::sleep(Duration::from_millis(200));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_wrong_search_result_is_no_lyrics() {
        let s = song(1).1;
        let fetch: Fetch = Box::new(|url| {
            Ok(if url.contains("/api/get") {
                Reply { code: 404, retry_after: None, body: r#"{"statusCode":404}"#.into() }
            } else {
                Reply { code: 200, retry_after: None, body: r#"[{"trackName":"Made-up song 1","artistName":"Somebody Else","duration":180,"plainLyrics":"x"}]"#.into() }
            })
        });
        assert_eq!(look_up(&fetch, &s).0, Outcome::Missing);
        let busy: Fetch = Box::new(|_| Ok(Reply { code: 429, retry_after: Some(30), body: String::new() }));
        assert_eq!(look_up(&busy, &s).0, Outcome::Error(Some(30)));
        let down: Fetch = Box::new(|_| Err(()));
        assert_eq!(look_up(&down, &s).0, Outcome::Error(None));
    }
}
