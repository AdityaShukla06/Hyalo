//! The small web server for sending files to the phone and back (P8, P9). It runs only while its panel is
//! open or a transfer is still going, listens only on the address of a private network, and answers only
//! requests that carry the key of this session and come from the page itself. The rules are in
//! `smooth_core::phone`; here are the sockets, the files and the threads.
//!
//! Inside the Wi-Fi the connection is plain HTTP: anyone on the same network could read what is sent.
//! That is said where the code is shown, and nothing here claims more.
use smooth_core::names;
use smooth_core::phone::{self, Crc, Entry, Gate, Parse, Range, Route, Zip, NOT_FOUND, SAFE_HEADERS};
use smooth_platform::lan;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The page the phone opens: one file, nothing from anywhere else.
pub const PAGE: &str = include_str!("phone.html");
/// What a second phone sees until the PC allows it.
const KNOCK: &str = "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>Hyalo</title><style>body{font:18px system-ui,sans-serif;margin:0;display:grid;place-items:center;min-height:100vh;background:#f4f4f6;color:#1b1b1f;text-align:center;padding:24px;box-sizing:border-box}@media(prefers-color-scheme:dark){body{background:#151518;color:#eee}}button{font:inherit;padding:14px 22px;border-radius:14px;border:0;background:#3b6ef5;color:#fff;margin-top:18px}</style><div><h2>Another phone is using this code</h2><p>Allow this phone on the PC, then try again.</p><button onclick=\"location.reload()\">Try again</button></div>";

/// Connections at the same time; more are closed at once.
const MAX_CONN: usize = 8;
/// The whole head of a request must arrive within this.
const HEAD_TIME: Duration = Duration::from_secs(10);
/// Silence in the middle of a transfer.
const BODY_TIME: Duration = Duration::from_secs(30);
/// How long a phone waits for the answer to "may I send files?".
const ASK_TIME: Duration = Duration::from_secs(120);
const CHUNK: usize = 64 * 1024;
/// The cookie that tells phones apart.
const COOKIE: &str = "hy";
/// Free space that is always left on the drive.
const SPARE: u64 = 200 * 1024 * 1024;

/// A file or folder of the shelf the phone may fetch, by its number.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub id: u32,
    pub path: PathBuf,
}

/// What the server tells the interface.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A request came in: the five minutes start again.
    Seen,
    /// Another phone wants to use the code.
    Knock(String),
    /// A phone wants to send files or text.
    Ask(String),
    Progress {
        job: u32,
        name: String,
        done: u64,
        total: u64,
        up: bool,
    },
    Finished(u32),
    /// A transfer stopped halfway; nothing of it was kept.
    Failed(u32, &'static str),
    Received(PathBuf),
    Text(String),
}

/// What the interface and the server both see.
#[derive(Default)]
pub struct Shared {
    pub files: Vec<Offer>,
    /// The last copied texts, when the phone may see them (P9).
    pub texts: Vec<String>,
    /// Phones that may use the code; the first is the one that used it first.
    pub phones: Vec<String>,
    pub knocking: Vec<String>,
    /// Phones that may send, and those that were told no.
    pub senders: Vec<String>,
    pub refused: Vec<String>,
    /// The largest file a phone may send.
    pub max: u64,
    /// Where files from the phone are saved.
    pub inbox: PathBuf,
    pub stopping: bool,
}

pub type Tell = Arc<dyn Fn(Event) + Send + Sync>;

struct Ctx {
    key: String,
    host: String,
    shared: Arc<(Mutex<Shared>, Condvar)>,
    tell: Tell,
    jobs: AtomicU32,
    /// Transfers going on.
    running: AtomicUsize,
}

/// One of the `MAX_CONN` places.
struct Place(Arc<AtomicUsize>);
impl Place {
    fn take(live: &Arc<AtomicUsize>) -> Place {
        live.fetch_add(1, SeqCst);
        Place(live.clone())
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, SeqCst);
    }
}

pub struct Server {
    pub addr: SocketAddr,
    pub key: String,
    pub shared: Arc<(Mutex<Shared>, Condvar)>,
    ctx: Arc<Ctx>,
    stop: Arc<AtomicBool>,
    accept: Option<std::thread::JoinHandle<()>>,
}

impl Server {
    /// Listen on `ip`, on a port Windows picks, with a new key.
    pub fn start(ip: Ipv4Addr, shared: Shared, tell: Tell) -> std::io::Result<Server> {
        let listener = TcpListener::bind((ip, 0))?;
        let addr = listener.local_addr()?;
        let key = phone::key(&lan::random::<16>());
        let shared = Arc::new((Mutex::new(shared), Condvar::new()));
        let ctx = Arc::new(Ctx { key: key.clone(), host: addr.to_string(), shared: shared.clone(), tell, jobs: AtomicU32::new(0), running: AtomicUsize::new(0) });
        let stop = Arc::new(AtomicBool::new(false));
        let live = Arc::new(AtomicUsize::new(0));
        let (c, s) = (ctx.clone(), stop.clone());
        let accept = std::thread::Builder::new().name("phone".into()).spawn(move || {
            for conn in listener.incoming() {
                if s.load(SeqCst) {
                    break;
                }
                let Ok(conn) = conn else { continue };
                if live.load(SeqCst) >= MAX_CONN {
                    let _ = conn.shutdown(Shutdown::Both);
                    continue;
                }
                // Given back however the thread ends, also when it never starts.
                let (c, place) = (c.clone(), Place::take(&live));
                let _ = std::thread::Builder::new().name("phone-conn".into()).spawn(move || {
                    let _place = place;
                    handle(conn, &c);
                });
            }
            // The listener goes here: from now on the port is closed.
        })?;
        Ok(Server { addr, key, shared, ctx, stop, accept: Some(accept) })
    }
    /// The address for the QR code: capital letters only, which makes the code smaller.
    pub fn url(&self) -> String {
        format!("HTTP://{}/{}/", self.addr, self.key)
    }
    /// Transfers that are still going.
    pub fn running(&self) -> usize {
        self.ctx.running.load(SeqCst)
    }
    /// Change what is shared, and wake whoever waits for an answer.
    pub fn with(&self, f: impl FnOnce(&mut Shared)) {
        let (m, cv) = &*self.shared;
        if let Ok(mut s) = m.lock() {
            f(&mut s);
        }
        cv.notify_all();
    }
    /// Close the port at once. Transfers already going may finish; nothing new is accepted.
    pub fn stop(&mut self) {
        if self.stop.swap(true, SeqCst) {
            return;
        }
        self.with(|s| s.stopping = true);
        // `accept` waits in Windows; a connection of our own wakes it, and then it sees the flag.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_secs(1));
        if let Some(t) = self.accept.take() {
            let _ = t.join();
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle(mut s: TcpStream, c: &Ctx) {
    let _ = s.set_nodelay(true);
    let _ = s.set_write_timeout(Some(BODY_TIME));
    let _ = s.set_read_timeout(Some(HEAD_TIME));
    let start = Instant::now();
    let mut buf = vec![0u8; phone::MAX_HEAD];
    let mut n = 0;
    let (head, used) = loop {
        match phone::parse_head(&buf[..n]) {
            Parse::Done(h, used) => break (h, used),
            Parse::Bad => return not_found(&mut s),
            Parse::More => {
                // Cut off in the middle, too slow, or too long: the same short answer, or none.
                if n == buf.len() || start.elapsed() > HEAD_TIME {
                    return not_found(&mut s);
                }
                match s.read(&mut buf[n..]) {
                    Ok(0) | Err(_) => return,
                    Ok(k) => n += k,
                }
            }
        }
    };
    let early = buf[used..n].to_vec();
    drop(buf);
    let route = phone::route(&head, &Gate { key: &c.key, host: &c.host });
    if route == Route::NotFound {
        return not_found(&mut s);
    }
    (c.tell)(Event::Seen);
    let Some((token, cookie)) = who(&head, c) else {
        let (token, cookie) = knocking(&head, c);
        let _ = token;
        let body = if route == Route::Page { KNOCK.as_bytes() } else { br#"{"error":"another phone"}"# };
        let kind = if route == Route::Page { "text/html; charset=utf-8" } else { "application/json" };
        let _ = answer(&mut s, "403 Forbidden", kind, body, &cookie);
        return;
    };
    let _ = s.set_read_timeout(Some(BODY_TIME));
    let head_only = head.method == "HEAD";
    let r = match route {
        Route::Page => answer(&mut s, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes(), &cookie),
        Route::List => answer(&mut s, "200 OK", "application/json", list(c, &token).as_bytes(), &cookie),
        Route::File(id) => send_file(&mut s, c, id, &head, head_only, &cookie),
        Route::Zip(id) => send_zip(&mut s, c, id, head_only, &cookie),
        Route::Ask => ask(&mut s, c, &token, &cookie),
        Route::Upload(name) => receive(&mut s, c, &token, &head, &name, early, &cookie),
        Route::Text => text(&mut s, c, &token, &head, early, &cookie),
        Route::NotFound => Ok(()),
    };
    let _ = r;
    let _ = s.flush();
    let _ = s.shutdown(Shutdown::Both);
}

fn not_found(s: &mut TcpStream) {
    let _ = s.write_all(NOT_FOUND);
    let _ = s.shutdown(Shutdown::Both);
}

/// The phone that sent this, if it may use the code. The first phone to come keeps it; it gets a cookie
/// that it sends from then on.
fn who(head: &phone::Head, c: &Ctx) -> Option<(String, String)> {
    let (m, _) = &*c.shared;
    let mut s = m.lock().ok()?;
    if let Some(t) = head.cookie(COOKIE).filter(|t| s.phones.iter().any(|p| phone::same(p, t))) {
        return Some((t.to_string(), String::new()));
    }
    if s.phones.is_empty() {
        let t = token();
        s.phones.push(t.clone());
        let cookie = set_cookie(&c.key, &t);
        return Some((t, cookie));
    }
    None
}
/// Someone else with the key: remembered, so that the PC can allow them.
fn knocking(head: &phone::Head, c: &Ctx) -> (String, String) {
    let given = head.cookie(COOKIE).filter(|t| t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_string);
    let (t, cookie) = match given {
        Some(t) => (t, String::new()),
        None => {
            let t = token();
            let cookie = set_cookie(&c.key, &t);
            (t, cookie)
        }
    };
    let (m, _) = &*c.shared;
    let news = m.lock().is_ok_and(|mut s| {
        let new = !s.knocking.contains(&t);
        if new && s.knocking.len() < 8 {
            s.knocking.push(t.clone());
            return true;
        }
        false
    });
    if news {
        (c.tell)(Event::Knock(t.clone()));
    }
    (t, cookie)
}
fn token() -> String {
    lan::random::<16>().iter().map(|b| format!("{b:02x}")).collect()
}
fn set_cookie(key: &str, t: &str) -> String {
    format!("Set-Cookie: {COOKIE}={t}; Path=/{key}/; HttpOnly; SameSite=Strict; Max-Age=7200\r\n")
}

fn answer(s: &mut TcpStream, status: &str, kind: &str, body: &[u8], extra: &str) -> std::io::Result<()> {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n{SAFE_HEADERS}{extra}\r\n", body.len());
    s.write_all(head.as_bytes())?;
    s.write_all(body)
}

/// The files of the shelf, the texts if allowed, and whether this phone may send.
fn list(c: &Ctx, token: &str) -> String {
    let (m, _) = &*c.shared;
    let Ok(s) = m.lock() else { return "{}".into() };
    let files: Vec<String> = s
        .files
        .iter()
        .filter_map(|o| {
            let meta = std::fs::metadata(&o.path).ok()?;
            let name = o.path.file_name()?.to_string_lossy().into_owned();
            Some(format!(r#"{{"id":{},"name":{},"size":{},"folder":{}}}"#, o.id, phone::json(&name), if meta.is_dir() { 0 } else { meta.len() }, meta.is_dir()))
        })
        .collect();
    let texts: Vec<String> = s.texts.iter().map(|t| phone::json(t)).collect();
    let send = s.senders.iter().any(|x| x == token);
    format!(r#"{{"files":[{}],"texts":[{}],"send":{send},"max":{}}}"#, files.join(","), texts.join(","), s.max)
}

fn offer(c: &Ctx, id: u32) -> Option<PathBuf> {
    let (m, _) = &*c.shared;
    // Only what is on the shelf, by its number. No path from outside is ever used.
    m.lock().ok()?.files.iter().find(|o| o.id == id).map(|o| o.path.clone())
}

/// What a file is, for the phone; anything that could run in the page is only ever a download.
fn kind(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
/// A file of the shelf is shown in a sandbox: even a picture cannot reach the page.
const FILE_POLICY: &str = "Content-Security-Policy: sandbox; default-src 'none'; img-src 'self'; media-src 'self'\r\n";

fn send_file(s: &mut TcpStream, c: &Ctx, id: u32, head: &phone::Head, head_only: bool, cookie: &str) -> std::io::Result<()> {
    let Some(path) = offer(c, id).filter(|p| p.is_file()) else {
        not_found(s);
        return Ok(());
    };
    let mut f = std::fs::File::open(&path)?;
    let len = f.metadata()?.len();
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (status, from, to) = match phone::range(head.header("range"), len) {
        Range::Full => ("200 OK", 0, len),
        Range::Part(a, b) => ("206 Partial Content", a, b + 1),
        Range::Unsatisfiable => {
            let h = format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\nConnection: close\r\n{SAFE_HEADERS}\r\n");
            return s.write_all(h.as_bytes());
        }
    };
    let range = if status.starts_with("206") { format!("Content-Range: bytes {from}-{}/{len}\r\n", to - 1) } else { String::new() };
    let disposition = phone::disposition(&name).replacen("attachment", "inline", 1);
    let h = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n{range}Content-Disposition: {disposition}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{FILE_POLICY}{cookie}\r\n",
        kind(&name),
        to - from
    );
    s.write_all(h.as_bytes())?;
    if head_only {
        return Ok(());
    }
    use std::io::Seek;
    f.seek(std::io::SeekFrom::Start(from))?;
    let job = c.jobs.fetch_add(1, SeqCst) + 1;
    // A video asks for small pieces again and again; only whole files count as transfers.
    let whole = from == 0 && to == len;
    let r = pour(
        &mut f,
        s,
        to - from,
        |done| {
            if whole {
                (c.tell)(Event::Progress { job, name: name.clone(), done, total: len, up: false })
            }
        },
        &c.running,
        whole,
    );
    if whole {
        (c.tell)(if r.is_ok() { Event::Finished(job) } else { Event::Failed(job, "The phone stopped the download") });
    }
    r.map(|_| ())
}

/// Copy `n` bytes in pieces, saying how far it got now and then. Never holds more than one piece.
fn pour(from: &mut impl Read, to: &mut impl Write, n: u64, mut said: impl FnMut(u64), running: &AtomicUsize, count: bool) -> std::io::Result<u32> {
    if count {
        running.fetch_add(1, SeqCst);
    }
    let mut buf = vec![0u8; CHUNK];
    let (mut done, mut last) = (0u64, Instant::now());
    let mut crc = Crc::default();
    let r = (|| {
        while done < n {
            let want = ((n - done) as usize).min(CHUNK);
            let k = from.read(&mut buf[..want])?;
            if k == 0 {
                return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
            }
            crc.update(&buf[..k]);
            to.write_all(&buf[..k])?;
            done += k as u64;
            if last.elapsed() > Duration::from_millis(250) {
                last = Instant::now();
                said(done);
            }
        }
        said(done);
        Ok(crc.finish())
    })();
    if count {
        running.fetch_sub(1, SeqCst);
    }
    r
}

/// The files of a folder, deep down, without following links; at most `most`.
fn walk(dir: &Path, base: &[String], out: &mut Vec<(Vec<String>, PathBuf, u64)>, most: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<_> = rd.flatten().collect();
    items.sort_by_key(|e| e.file_name());
    for e in items {
        if out.len() >= most {
            return;
        }
        let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
        let mut parts = base.to_vec();
        parts.push(e.file_name().to_string_lossy().into_owned());
        if m.file_type().is_symlink() {
            continue;
        }
        if m.is_dir() {
            walk(&e.path(), &parts, out, most);
        } else if m.is_file() {
            out.push((parts, e.path(), m.len()));
        }
    }
}

fn send_zip(s: &mut TcpStream, c: &Ctx, id: Option<u32>, head_only: bool, cookie: &str) -> std::io::Result<()> {
    const MOST: usize = 10_000;
    let picked: Vec<PathBuf> = {
        let (m, _) = &*c.shared;
        let Ok(sh) = m.lock() else { return Ok(()) };
        sh.files.iter().filter(|o| id.is_none_or(|i| o.id == i)).map(|o| o.path.clone()).collect()
    };
    let mut found = vec![];
    for p in &picked {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match std::fs::metadata(p) {
            Ok(m) if m.is_dir() => walk(p, &[name], &mut found, MOST),
            Ok(m) => found.push((vec![name], p.clone(), m.len())),
            Err(_) => {}
        }
    }
    if found.is_empty() {
        not_found(s);
        return Ok(());
    }
    let names = phone::zip_names(&found.iter().map(|f| f.0.clone()).collect::<Vec<_>>());
    let zip = Zip::new(names.iter().zip(&found).map(|(n, f)| Entry { name: n.clone(), size: f.2 }).collect(), phone::dos_stamp(smooth_platform::util::local_now()));
    let title = match (id, picked.first()) {
        (Some(_), Some(p)) => format!("{}.zip", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
        _ => format!("{} files.zip", smooth_core::APP),
    };
    let total = zip.len();
    let h = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {total}\r\nContent-Disposition: {}\r\nConnection: close\r\n{SAFE_HEADERS}{cookie}\r\n",
        phone::disposition(&title)
    );
    s.write_all(h.as_bytes())?;
    if head_only {
        return Ok(());
    }
    let job = c.jobs.fetch_add(1, SeqCst) + 1;
    c.running.fetch_add(1, SeqCst);
    let r = (|| -> std::io::Result<()> {
        let mut crcs = vec![];
        let mut sent = 0u64;
        for (i, offset) in zip.offsets().into_iter().enumerate() {
            let local = zip.local(i, offset);
            s.write_all(&local)?;
            let size = zip.entries[i].size;
            // A file that shrank since it was listed is filled up with zeros, so the ZIP keeps its promised length.
            let mut f = std::fs::File::open(&found[i].1)?.take(size).chain(std::io::repeat(0).take(size));
            let crc = pour(&mut f, s, size, |d| (c.tell)(Event::Progress { job, name: title.clone(), done: sent + d, total, up: false }), &c.running, false)?;
            sent += local.len() as u64 + size;
            let d = zip.descriptor(i, offset, crc);
            s.write_all(&d)?;
            sent += d.len() as u64;
            crcs.push(crc);
        }
        s.write_all(&zip.end(&crcs))
    })();
    c.running.fetch_sub(1, SeqCst);
    (c.tell)(if r.is_ok() { Event::Finished(job) } else { Event::Failed(job, "The phone stopped the download") });
    r
}

/// May this phone send? Asked on the PC the first time, and waited for.
fn ask(s: &mut TcpStream, c: &Ctx, token: &str, cookie: &str) -> std::io::Result<()> {
    let (m, cv) = &*c.shared;
    let decided = |sh: &Shared| sh.senders.iter().any(|x| x == token) || sh.refused.iter().any(|x| x == token) || sh.stopping;
    let first = m.lock().is_ok_and(|sh| !decided(&sh));
    if first {
        (c.tell)(Event::Ask(token.to_string()));
    }
    let until = Instant::now() + ASK_TIME;
    let Ok(mut sh) = m.lock() else { return Ok(()) };
    while !decided(&sh) {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        sh = match cv.wait_timeout(sh, left) {
            Ok((g, _)) => g,
            Err(_) => return Ok(()),
        };
    }
    let yes = sh.senders.iter().any(|x| x == token);
    drop(sh);
    let body = if yes { r#"{"ok":true}"# } else { r#"{"ok":false}"# };
    answer(s, if yes { "200 OK" } else { "403 Forbidden" }, "application/json", body.as_bytes(), cookie)
}

fn may_send(c: &Ctx, token: &str) -> bool {
    let (m, _) = &*c.shared;
    m.lock().is_ok_and(|s| s.senders.iter().any(|x| x == token) && !s.stopping)
}

/// A file from the phone: checked, written under a passing name, and only renamed into place once all of
/// it has arrived. A transfer cut off halfway leaves nothing behind.
fn receive(s: &mut TcpStream, c: &Ctx, token: &str, head: &phone::Head, name: &str, early: Vec<u8>, cookie: &str) -> std::io::Result<()> {
    let refuse = |s: &mut TcpStream, status: &str, why: &str| answer(s, status, "application/json", format!(r#"{{"error":{}}}"#, phone::json(why)).as_bytes(), cookie);
    if !may_send(c, token) {
        return refuse(s, "403 Forbidden", "Allow this phone on the PC first.");
    }
    let len = head.length().unwrap_or(0);
    let (max, inbox) = {
        let (m, _) = &*c.shared;
        let Ok(sh) = m.lock() else { return Ok(()) };
        (sh.max, sh.inbox.clone())
    };
    if len == 0 {
        return refuse(s, "400 Bad Request", "The file is empty.");
    }
    if len > max {
        return refuse(s, "413 Content Too Large", &format!("Files up to {} MB can be sent. This can be changed on the PC.", max / 1_000_000));
    }
    if std::fs::create_dir_all(&inbox).is_err() {
        return refuse(s, "507 Insufficient Storage", "The PC cannot save files right now.");
    }
    if lan::free_space(&inbox).is_none_or(|free| free < len + SPARE) {
        return refuse(s, "507 Insufficient Storage", "There is not enough free space on the PC.");
    }
    let target = names::free(&inbox, name, |p| p.exists() || part(p).exists());
    let part_file = part(&target);
    let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).open(&part_file) else {
        return refuse(s, "507 Insufficient Storage", "The PC cannot save files right now.");
    };
    let job = c.jobs.fetch_add(1, SeqCst) + 1;
    let shown = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut body = std::io::Cursor::new(early).chain(&mut *s);
    let r = pour(&mut body, &mut f, len, |done| (c.tell)(Event::Progress { job, name: shown.clone(), done, total: len, up: true }), &c.running, true).and_then(|_| f.flush());
    drop(body);
    drop(f);
    if r.is_err() {
        let _ = std::fs::remove_file(&part_file);
        (c.tell)(Event::Failed(job, "The phone stopped sending"));
        return Ok(());
    }
    // Something may have taken the name in the meantime.
    let target = if target.exists() { names::free(&inbox, name, |p| p.exists() || part(p).exists()) } else { target };
    if std::fs::rename(&part_file, &target).is_err() {
        let _ = std::fs::remove_file(&part_file);
        (c.tell)(Event::Failed(job, "The file could not be saved"));
        return refuse(s, "500 Internal Server Error", "The file could not be saved.");
    }
    lan::mark_from_outside(&target, &format!("http://{}/", c.host));
    (c.tell)(Event::Finished(job));
    (c.tell)(Event::Received(target.clone()));
    let final_name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    answer(s, "200 OK", "application/json", format!(r#"{{"ok":true,"name":{}}}"#, phone::json(&final_name)).as_bytes(), cookie)
}
/// The passing name of a file while it arrives.
fn part(target: &Path) -> PathBuf {
    let mut p = target.as_os_str().to_owned();
    p.push(".hyalo-part");
    PathBuf::from(p)
}

fn text(s: &mut TcpStream, c: &Ctx, token: &str, head: &phone::Head, early: Vec<u8>, cookie: &str) -> std::io::Result<()> {
    if !may_send(c, token) {
        return answer(s, "403 Forbidden", "application/json", br#"{"error":"Allow this phone on the PC first."}"#, cookie);
    }
    let len = head.length().unwrap_or(0);
    if len == 0 || len > phone::MAX_TEXT {
        return answer(s, "413 Content Too Large", "application/json", br#"{"error":"The text is too long."}"#, cookie);
    }
    let mut b = Vec::with_capacity(len as usize);
    std::io::Cursor::new(early).chain(&mut *s).take(len).read_to_end(&mut b)?;
    if b.len() as u64 != len {
        return Ok(());
    }
    match String::from_utf8(b) {
        Ok(t) if !t.trim().is_empty() => {
            (c.tell)(Event::Text(t));
            answer(s, "200 OK", "application/json", br#"{"ok":true}"#, cookie)
        }
        _ => answer(s, "400 Bad Request", "application/json", br#"{"error":"That is not text."}"#, cookie),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn server(files: Vec<Offer>, inbox: &Path) -> (Server, mpsc::Receiver<Event>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let tell: Tell = Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        let s = Server::start(Ipv4Addr::LOCALHOST, Shared { files, max: 5_000_000_000, inbox: inbox.to_path_buf(), ..Default::default() }, tell).unwrap();
        (s, rx)
    }
    /// A request as a browser sends it; the answer as bytes.
    fn call(s: &Server, raw: &str, body: &[u8]) -> Vec<u8> {
        let mut t = TcpStream::connect(s.addr).unwrap();
        t.write_all(raw.replace("{host}", &s.addr.to_string()).replace("{key}", &s.key).as_bytes()).unwrap();
        t.write_all(body).unwrap();
        let mut out = vec![];
        let _ = t.read_to_end(&mut out);
        out
    }
    fn status(b: &[u8]) -> String {
        String::from_utf8_lossy(&b[..b.len().min(12)]).into_owned()
    }
    fn cookie_of(b: &[u8]) -> String {
        let t = String::from_utf8_lossy(b);
        t.split("Set-Cookie: hy=").nth(1).and_then(|r| r.split(';').next()).unwrap_or("").to_string()
    }
    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hyalo-phone-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_first_phone_keeps_the_key() {
        let d = folder("first");
        let f = d.join("a.txt");
        std::fs::write(&f, b"hello").unwrap();
        let (s, rx) = server(vec![Offer { id: 4, path: f }], &d.join("in"));
        // Without the key, with a wrong host, or cut off: always the same short answer.
        for raw in ["GET / HTTP/1.1\r\nHost: {host}\r\n\r\n", "GET /{key}/ HTTP/1.1\r\nHost: evil.example\r\n\r\n", "GET /{key}/../list HTTP/1.1\r\nHost: {host}\r\n\r\n"] {
            assert_eq!(call(&s, raw, b""), NOT_FOUND, "{raw}");
        }
        // Cut off in the middle: the phone hangs up, and nothing is answered or kept.
        let mut t = TcpStream::connect(s.addr).unwrap();
        t.write_all(format!("GET /{}/ HTTP/1.1\r\nHost: {}\r\n", s.key, s.addr).as_bytes()).unwrap();
        t.shutdown(Shutdown::Write).unwrap();
        let mut out = vec![];
        let _ = t.read_to_end(&mut out);
        assert!(out.is_empty());
        let first = call(&s, "GET /{key}/ HTTP/1.1\r\nHost: {host}\r\n\r\n", b"");
        assert!(status(&first).contains("200"));
        let mine = cookie_of(&first);
        assert_eq!(mine.len(), 32);
        let list = call(&s, &format!("GET /{{key}}/list HTTP/1.1\r\nHost: {{host}}\r\nCookie: hy={mine}\r\n\r\n"), b"");
        assert!(String::from_utf8_lossy(&list).contains(r#""name":"a.txt","size":5"#));
        // A second phone with the same key is refused, and the PC hears of it.
        let other = call(&s, "GET /{key}/ HTTP/1.1\r\nHost: {host}\r\n\r\n", b"");
        assert!(status(&other).contains("403"));
        let theirs = cookie_of(&other);
        assert!(rx.try_iter().any(|e| e == Event::Knock(theirs.clone())));
        let file = call(&s, &format!("GET /{{key}}/file/4 HTTP/1.1\r\nHost: {{host}}\r\nCookie: hy={theirs}\r\n\r\n"), b"");
        assert!(status(&file).contains("403"));
        // Allowed on the PC, it gets in.
        s.with(|sh| sh.phones.push(theirs.clone()));
        let file = call(&s, &format!("GET /{{key}}/file/4 HTTP/1.1\r\nHost: {{host}}\r\nCookie: hy={theirs}\r\nRange: bytes=1-3\r\n\r\n"), b"");
        assert!(status(&file).contains("206") && file.ends_with(b"ell"));
        // Only files of the shelf, by number.
        assert_eq!(call(&s, &format!("GET /{{key}}/file/5 HTTP/1.1\r\nHost: {{host}}\r\nCookie: hy={mine}\r\n\r\n"), b""), NOT_FOUND);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sending_needs_a_yes_and_cut_transfers_leave_nothing() {
        let d = folder("send");
        let inbox = d.join("in");
        let (s, rx) = server(vec![], &inbox);
        let mine = cookie_of(&call(&s, "GET /{key}/ HTTP/1.1\r\nHost: {host}\r\n\r\n", b""));
        let up = |name: &str, len: usize, body: &[u8]| call(&s, &format!("POST /{{key}}/up?name={name} HTTP/1.1\r\nHost: {{host}}\r\nCookie: hy={mine}\r\nContent-Length: {len}\r\n\r\n"), body);
        assert!(status(&up("a.txt", 3, b"abc")).contains("403"), "not before the PC said yes");
        // Asked, and answered on the PC while the phone waits.
        let asker = {
            let (addr, key, mine) = (s.addr, s.key.clone(), mine.clone());
            std::thread::spawn(move || {
                let mut t = TcpStream::connect(addr).unwrap();
                t.write_all(format!("POST /{key}/ask HTTP/1.1\r\nHost: {addr}\r\nCookie: hy={mine}\r\nContent-Length: 0\r\n\r\n").as_bytes()).unwrap();
                let mut out = vec![];
                let _ = t.read_to_end(&mut out);
                out
            })
        };
        let asked = (0..20).any(|_| rx.recv_timeout(Duration::from_millis(500)).is_ok_and(|e| e == Event::Ask(mine.clone())));
        assert!(asked);
        s.with(|sh| sh.senders.push(mine.clone()));
        assert!(status(&asker.join().unwrap()).contains("200"));
        // A nasty name lands cleaned, in the inbox, never elsewhere.
        assert!(status(&up("..%5C..%5Cevil.txt", 3, b"abc")).contains("200"));
        assert_eq!(std::fs::read(inbox.join("evil.txt")).unwrap(), b"abc");
        assert!(status(&up("evil.txt", 2, b"de")).contains("200"));
        assert!(inbox.join("evil (2).txt").exists(), "nothing is overwritten");
        let mut zone = inbox.join("evil.txt").into_os_string();
        zone.push(":Zone.Identifier");
        assert!(std::fs::read_to_string(zone).unwrap().contains("ZoneId=3"), "marked as coming from outside");
        // Cut off halfway: no file, no part file.
        {
            let mut t = TcpStream::connect(s.addr).unwrap();
            t.write_all(format!("POST /{}/up?name=half.bin HTTP/1.1\r\nHost: {}\r\nCookie: hy={mine}\r\nContent-Length: 1000000\r\n\r\n", s.key, s.addr).as_bytes()).unwrap();
            t.write_all(&[1u8; 5000]).unwrap();
        }
        let failed = (0..50).any(|_| rx.recv_timeout(Duration::from_millis(200)).is_ok_and(|e| matches!(e, Event::Failed(..))));
        assert!(failed);
        let names: Vec<String> = std::fs::read_dir(&inbox).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(!names.iter().any(|n| n.contains("half")), "{names:?}");
        // Too big for the limit.
        s.with(|sh| sh.max = 10);
        assert!(status(&up("big.bin", 11, &[0; 11])).contains("413"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// What someone on the same Wi-Fi could try (prompt 14): guesses at the key, broken and endless requests, names
    /// that want out of the folder, and more connections than there are places.
    #[test]
    fn it_cannot_be_broken_from_outside() {
        let d = folder("abuse");
        let inbox = d.join("in");
        std::fs::write(d.join("secret.txt"), b"not on the shelf").unwrap();
        let (s, rx) = server(vec![], &inbox);
        let mut nearly = s.key.clone();
        nearly.replace_range(25.., if s.key.ends_with('A') { "B" } else { "A" });
        let (long, small) = ("K".repeat(1500), s.key.to_lowercase());
        for k in ["", "x", &nearly, &s.key[..25], &small, &long, "%00", "..", &format!("{}%00", s.key)] {
            for rest in ["", "/", "/list", "/file/1", "/zip", "/file/../../secret.txt"] {
                assert_eq!(call(&s, &format!("GET /{k}{rest} HTTP/1.1\r\nHost: {{host}}\r\n\r\n"), b""), NOT_FOUND, "{k} {rest}");
            }
        }
        let many: String = (0..60).map(|i| format!("X-{i}: y\r\n")).collect();
        for raw in [
            "\r\n\r\n".to_string(),
            "\0\0\0\0\r\n\r\n".into(),
            "GET /{key}/ HTTP/9.9\r\nHost: {host}\r\n\r\n".into(),
            "GET http://{host}/{key}/ HTTP/1.1\r\nHost: {host}\r\n\r\n".into(),
            "DELETE /{key}/list HTTP/1.1\r\nHost: {host}\r\n\r\n".into(),
            "POST /{key}/text HTTP/1.1\r\nHost: {host}\r\nTransfer-Encoding: chunked\r\n\r\n".into(),
            "POST /{key}/text HTTP/1.1\r\nHost: {host}\r\nContent-Length: 5\r\nContent-Length: 6\r\n\r\n".into(),
            "POST /{key}/text HTTP/1.1\r\nHost: {host}\r\nContent-Length: -1\r\n\r\n".into(),
            "POST /{key}/text HTTP/1.1\r\nHost: {host}\r\nContent-Length: 99999999999999999999\r\n\r\n".into(),
            "GET /{key}/ HTTP/1.1\r\nHost: {host}\r\nOrigin: https://evil.example\r\n\r\n".into(),
            "GET /{key}/ HTTP/1.1\r\nHost: {host}\r\nSec-Fetch-Site: cross-site\r\n\r\n".into(),
            "GET /{key}/file/99999999999999 HTTP/1.1\r\nHost: {host}\r\n\r\n".into(),
            "GET /{key}/file/-1 HTTP/1.1\r\nHost: {host}\r\n\r\n".into(),
            format!("GET /{{key}}/ HTTP/1.1\r\nHost: {{host}}\r\n{many}\r\n"),
        ] {
            assert_eq!(call(&s, &raw, b""), NOT_FOUND, "{raw:?}");
        }
        // A head without an end is cut off at 8 KB, not collected.
        let mut t = TcpStream::connect(s.addr).unwrap();
        let _ = t.set_read_timeout(Some(Duration::from_secs(5)));
        let sent = (0..2000).take_while(|_| t.write_all(&[b'A'; 8192]).is_ok()).count();
        assert!(sent < 2000, "it hung up");
        // Nobody with a wrong request was taken for the first phone, or heard of.
        assert_eq!(rx.try_iter().count(), 0);

        let mine = cookie_of(&call(&s, "GET /{key}/ HTTP/1.1\r\nHost: {host}\r\n\r\n", b""));
        s.with(|sh| sh.senders.push(mine.clone()));
        let head = |what: &str, len: u64| format!("POST /{{key}}/{what} HTTP/1.1\r\nHost: {{host}}\r\nCookie: hy={mine}\r\nContent-Length: {len}\r\n\r\n");
        assert!(status(&call(&s, &head("text", 900_000_000), b"")).contains("413"));
        assert!(status(&call(&s, &head("up?name=x.bin", 900_000_000_000), b"")).contains("413"));
        assert!(status(&call(&s, &head("text", 3), b"\xff\xfe\x00")).contains("400"));
        let odd = [
            "..%2F..%2Fsecret.txt",
            "C:%5CWindows%5Cx.txt",
            "%5C%5Cserver%5Cshare%5Cx",
            "CON",
            "nul.txt",
            "a.txt:stream",
            "%2E%2E",
            "%20",
            "x.",
            "%E2%80%AEgnp.exe",
            "a%00b.txt",
            "%0D%0ASet-Cookie:%20a=b",
        ];
        for n in odd {
            assert!(status(&call(&s, &head(&format!("up?name={n}"), 3), b"abc")).contains("200"), "{n}");
        }
        let long = "n".repeat(1900);
        assert!(status(&call(&s, &head(&format!("up?name={long}"), 3), b"abc")).contains("200"));
        assert_eq!(std::fs::read_dir(&inbox).unwrap().flatten().filter(|e| e.metadata().is_ok_and(|m| m.is_file() && m.len() == 3)).count(), odd.len() + 1, "each one a plain file in the folder");
        assert_eq!(std::fs::read(d.join("secret.txt")).unwrap(), b"not on the shelf");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "nothing beside it");

        // A hundred connections that say nothing take the eight places and no more; once they go, it answers again.
        let idle: Vec<_> = (0..100).filter_map(|_| TcpStream::connect(s.addr).ok()).collect();
        std::thread::sleep(Duration::from_millis(300));
        let mut open = 0;
        for t in &idle {
            let _ = t.set_read_timeout(Some(Duration::from_millis(20)));
            let mut b = [0u8; 1];
            let mut t = t;
            open += matches!(t.read(&mut b), Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock)) as usize;
        }
        assert!(open <= MAX_CONN, "{open} places");
        drop(idle);
        std::thread::sleep(Duration::from_millis(500));
        let list = call(&s, &format!("GET /{{key}}/list HTTP/1.1\r\nHost: {{host}}\r\nCookie: hy={mine}\r\n\r\n"), b"");
        assert!(status(&list).contains("200"));
        drop(s);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn closed_means_no_port() {
        let d = folder("port");
        let (mut s, _rx) = server(vec![], &d);
        let port = s.addr.port();
        assert!(lan::listening_ports().contains(&port));
        s.stop();
        assert!(!lan::listening_ports().contains(&port), "the port is closed once stopped");
        assert!(TcpStream::connect_timeout(&s.addr, Duration::from_millis(500)).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The gate: 2 GB to the phone and 2 GB back, with under 10 MB more memory, and a transfer cut at
    /// half a gigabyte leaving nothing behind. Slow, so run on its own:
    /// `cargo test -p smooth-shell --profile fast -- --ignored big_transfers --nocapture`
    #[test]
    #[ignore]
    fn big_transfers() {
        use smooth_platform::check::memory;
        const GB2: u64 = 2 * 1024 * 1024 * 1024;
        let d = folder("big");
        let big = d.join("big.bin");
        std::fs::File::create(&big).unwrap().set_len(GB2).unwrap();
        let (s, _rx) = server(vec![Offer { id: 1, path: big.clone() }], &d.join("in"));
        let mine = cookie_of(&call(&s, "GET /{key}/ HTTP/1.1\r\nHost: {host}\r\n\r\n", b""));
        s.with(|sh| sh.senders.push(mine.clone()));
        let before = memory().0;
        let peak = Arc::new(std::sync::atomic::AtomicU64::new(before));
        let watching = Arc::new(AtomicBool::new(true));
        let watcher = {
            let (peak, watching) = (peak.clone(), watching.clone());
            std::thread::spawn(move || {
                while watching.load(SeqCst) {
                    peak.fetch_max(memory().0, SeqCst);
                    std::thread::sleep(Duration::from_millis(50));
                }
            })
        };
        let t0 = Instant::now();
        // Down: read and throw away.
        let mut t = TcpStream::connect(s.addr).unwrap();
        t.write_all(format!("GET /{}/file/1 HTTP/1.1\r\nHost: {}\r\nCookie: hy={mine}\r\n\r\n", s.key, s.addr).as_bytes()).unwrap();
        let mut buf = vec![0u8; CHUNK];
        let mut got = 0u64;
        loop {
            match t.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(k) => got += k as u64,
            }
        }
        let down = t0.elapsed();
        assert!(got > GB2, "the whole file and its head arrived: {got}");
        // Up: 2 GB of zeros.
        let t1 = Instant::now();
        let mut t = TcpStream::connect(s.addr).unwrap();
        t.write_all(format!("POST /{}/up?name=back.bin HTTP/1.1\r\nHost: {}\r\nCookie: hy={mine}\r\nContent-Length: {GB2}\r\n\r\n", s.key, s.addr).as_bytes()).unwrap();
        let zeros = vec![0u8; CHUNK];
        let mut sent = 0u64;
        while sent < GB2 {
            let k = ((GB2 - sent) as usize).min(CHUNK);
            t.write_all(&zeros[..k]).unwrap();
            sent += k as u64;
        }
        let mut answer = vec![];
        let _ = t.read_to_end(&mut answer);
        let up = t1.elapsed();
        assert!(status(&answer).contains("200"), "{}", String::from_utf8_lossy(&answer));
        assert_eq!(std::fs::metadata(d.join("in").join("back.bin")).unwrap().len(), GB2);
        // Cut at half a gigabyte.
        {
            let mut t = TcpStream::connect(s.addr).unwrap();
            t.write_all(format!("POST /{}/up?name=cut.bin HTTP/1.1\r\nHost: {}\r\nCookie: hy={mine}\r\nContent-Length: {GB2}\r\n\r\n", s.key, s.addr).as_bytes()).unwrap();
            for _ in 0..(512 * 1024 * 1024 / CHUNK) {
                t.write_all(&zeros).unwrap();
            }
        }
        std::thread::sleep(Duration::from_secs(2));
        watching.store(false, SeqCst);
        watcher.join().unwrap();
        let more = peak.load(SeqCst).saturating_sub(before);
        let left: Vec<String> = std::fs::read_dir(d.join("in")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        println!("down {:.1} s, up {:.1} s, memory {:.1} MB more at most, inbox {left:?}", down.as_secs_f32(), up.as_secs_f32(), more as f64 / 1048576.0);
        assert!(more < 10 * 1024 * 1024, "{more} bytes more");
        assert_eq!(left, ["back.bin"], "nothing of the cut transfer");
        drop(s);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Pictures of the phone page at phone size, dark and light, from the real server and Edge:
    /// `PAGE_SHOTS=folder cargo test -p smooth-shell --profile fast -- --ignored page_pictures`
    #[test]
    #[ignore]
    fn page_pictures() {
        let Some(out) = std::env::var_os("PAGE_SHOTS").map(PathBuf::from) else { return };
        let d = folder("page");
        std::fs::create_dir_all(d.join("Trip")).unwrap();
        for (n, len) in [("Holiday video.mp4", 734_003), ("Boarding pass.pdf", 81_920), ("Trip/a.jpg", 10)] {
            std::fs::write(d.join(n), vec![0u8; len]).unwrap();
        }
        let files = vec![Offer { id: 1, path: d.join("Holiday video.mp4") }, Offer { id: 2, path: d.join("Boarding pass.pdf") }, Offer { id: 3, path: d.join("Trip") }];
        let (s, _rx) = server(files, &d.join("in"));
        s.with(|sh| sh.texts = vec!["Meet at the north entrance, 13:00".into(), "https://example.com/booking/4411".into()]);
        // Phone emulation over the DevTools protocol, by a small script: `PAGE_SCRIPT=shot.mjs`.
        let script = std::env::var("PAGE_SCRIPT").unwrap();
        let profile = d.join("edge");
        // Dark; then a second browser, refused; then the light page itself.
        for (n, (name, dark)) in [("phone-page.png", true), ("phone-page-refused-light.png", false), ("phone-page-light.png", false)].into_iter().enumerate() {
            if n == 2 {
                // The browser keeps no cookie between runs, so it comes as a new phone: let it be the first again.
                s.with(|sh| {
                    sh.knocking.clear();
                    sh.phones.clear();
                });
            }
            let shot = out.join(name);
            let url = format!("http://{}/{}/", s.addr, s.key);
            let ok = std::process::Command::new("node").arg(&script).arg(url).arg(&shot).arg(if dark { "dark" } else { "light" }).arg(&profile).status().is_ok_and(|st| st.success());
            assert!(ok && shot.exists(), "{}", shot.display());
        }
        drop(s);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_zip_is_made_while_it_is_sent() {
        let d = folder("zip");
        std::fs::create_dir_all(d.join("trip/day 1")).unwrap();
        std::fs::write(d.join("trip/day 1/beach.jpg"), vec![9u8; 70_000]).unwrap();
        std::fs::write(d.join("trip/notes.txt"), b"sun").unwrap();
        std::fs::write(d.join("a.pdf"), b"%PDF").unwrap();
        let (s, _rx) = server(vec![Offer { id: 1, path: d.join("trip") }, Offer { id: 2, path: d.join("a.pdf") }], &d.join("in"));
        let mine = cookie_of(&call(&s, "GET /{key}/ HTTP/1.1\r\nHost: {host}\r\n\r\n", b""));
        let z = call(&s, &format!("GET /{{key}}/zip HTTP/1.1\r\nHost: {{host}}\r\nCookie: hy={mine}\r\n\r\n"), b"");
        let text = String::from_utf8_lossy(&z[..400.min(z.len())]).into_owned();
        let len: usize = text.split("Content-Length: ").nth(1).unwrap().split("\r\n").next().unwrap().parse().unwrap();
        let body = &z[z.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4..];
        assert_eq!(body.len(), len, "as long as promised");
        assert!(body.starts_with(&[0x50, 0x4b, 3, 4]));
        std::fs::write(d.join("out.zip"), body).unwrap();
        let _ = std::fs::remove_dir_all(d.join("trip"));
    }
}
