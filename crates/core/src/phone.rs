//! The small web server that lets a phone on the same Wi-Fi fetch files from the shelf and send files
//! back (P8, P9), without Windows: reading requests within strict limits, the key in the address, which
//! requests are allowed at all, byte ranges, and a ZIP file that is made while it is sent.
//!
//! Every request that is not exactly right gets the same short "not found", so that nothing can be
//! learned from the answers.

/// The whole head of a request may not be longer than this.
pub const MAX_HEAD: usize = 8 * 1024;
pub const MAX_HEADERS: usize = 40;
const MAX_TARGET: usize = 2048;
/// The longest text the phone may send.
pub const MAX_TEXT: u64 = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub method: String,
    pub target: String,
    /// Names in small letters.
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|h| h.0 == name).map(|h| h.1.as_str())
    }
    /// The length of the body; `None` for anything doubtful.
    pub fn length(&self) -> Option<u64> {
        let all: Vec<&str> = self.headers.iter().filter(|h| h.0 == "content-length").map(|h| h.1.as_str()).collect();
        match all[..] {
            [] => Some(0),
            [v] if !v.is_empty() && v.len() <= 15 && v.bytes().all(|b| b.is_ascii_digit()) => v.parse().ok(),
            _ => None,
        }
    }
    /// A cookie sent with it.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.header("cookie")?.split(';').filter_map(|c| c.trim().split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v)
    }
}

#[derive(Debug, PartialEq)]
pub enum Parse {
    /// The head is not complete yet.
    More,
    /// The head, and how many bytes it took.
    Done(Head, usize),
    Bad,
}

/// Read the head of a request from what has arrived so far.
pub fn parse_head(buf: &[u8]) -> Parse {
    let Some(end) = buf.windows(4).take(MAX_HEAD).position(|w| w == b"\r\n\r\n") else {
        return if buf.len() >= MAX_HEAD { Parse::Bad } else { Parse::More };
    };
    let Ok(text) = std::str::from_utf8(&buf[..end]) else { return Parse::Bad };
    let mut lines = text.split("\r\n");
    let Some(first) = lines.next() else { return Parse::Bad };
    let mut parts = first.split(' ');
    let (Some(method), Some(target), Some(version), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return Parse::Bad };
    let method_ok = (1..=8).contains(&method.len()) && method.bytes().all(|b| b.is_ascii_uppercase());
    let target_ok = target.starts_with('/') && target.len() <= MAX_TARGET && target.bytes().all(|b| (0x21..0x7f).contains(&b));
    if !method_ok || !target_ok || !matches!(version, "HTTP/1.1" | "HTTP/1.0") {
        return Parse::Bad;
    }
    let mut headers = vec![];
    for line in lines {
        // Folded lines are an old trick to hide a header.
        if line.starts_with([' ', '\t']) || headers.len() >= MAX_HEADERS {
            return Parse::Bad;
        }
        let Some((name, value)) = line.split_once(':') else { return Parse::Bad };
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)) {
            return Parse::Bad;
        }
        if value.bytes().any(|b| b < 0x20 && b != b'\t' || b == 0x7f) {
            return Parse::Bad;
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }
    let head = Head { method: method.into(), target: target.into(), headers };
    // Bodies in pieces are not needed here, and two lengths are how requests get smuggled.
    if head.header("transfer-encoding").is_some() || head.length().is_none() {
        return Parse::Bad;
    }
    Parse::Done(head, end + 4)
}

/// The key in the address: 128 random bits as 26 characters of base32, capital letters and digits only,
/// so that the whole address fits the QR code's compact alphanumeric mode.
pub fn key(random: &[u8; 16]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::with_capacity(26);
    let (mut acc, mut bits) = (0u32, 0);
    for b in random {
        acc = (acc << 8) | *b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ABC[((acc >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ABC[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

/// Compare without telling, by the time it takes, how much was right.
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// What a request may ask for.
#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Page,
    /// The files on the shelf and, if allowed, the last copied texts.
    List,
    /// A file of the shelf by its number.
    File(u32),
    /// Every file of the shelf as one ZIP, or one folder of it.
    Zip(Option<u32>),
    /// May this phone send files? Waits for the answer on the PC.
    Ask,
    /// A file from the phone, under this (already cleaned) name.
    Upload(String),
    Text,
    NotFound,
}

/// What a request must match: the key, and the address it was sent to (`192.168.1.5:51234`).
pub struct Gate<'a> {
    pub key: &'a str,
    pub host: &'a str,
}

/// Decide what a request is. Anything that is not exactly right is `NotFound`.
pub fn route(h: &Head, gate: &Gate) -> Route {
    // Only requests sent to this very address, from the page itself.
    if !h.header("host").is_some_and(|v| v.eq_ignore_ascii_case(gate.host)) {
        return Route::NotFound;
    }
    if let Some(o) = h.header("origin") {
        if !o.eq_ignore_ascii_case(&format!("http://{}", gate.host)) {
            return Route::NotFound;
        }
    }
    if h.header("sec-fetch-site").is_some_and(|s| s == "cross-site") {
        return Route::NotFound;
    }
    let (path, query) = h.target.split_once('?').unwrap_or((&h.target, ""));
    let Some(rest) = path.strip_prefix('/') else { return Route::NotFound };
    let (k, rest) = rest.split_once('/').unwrap_or((rest, ""));
    if !same(k, gate.key) {
        return Route::NotFound;
    }
    let number = |s: &str| (!s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten();
    let get = matches!(h.method.as_str(), "GET" | "HEAD");
    let post = h.method == "POST";
    match rest.split_once('/').unwrap_or((rest, "")) {
        ("", "") if get => Route::Page,
        ("list", "") if get => Route::List,
        ("file", n) if get => number(n).map_or(Route::NotFound, Route::File),
        ("zip", "") if get => Route::Zip(None),
        ("zip", n) if get => number(n).map_or(Route::NotFound, |n| Route::Zip(Some(n))),
        ("ask", "") if post => Route::Ask,
        ("text", "") if post => Route::Text,
        ("up", "") if post => match query.split('&').find_map(|p| p.strip_prefix("name=")).and_then(unescape) {
            Some(name) => Route::Upload(crate::names::clean(&name)),
            None => Route::NotFound,
        },
        _ => Route::NotFound,
    }
}

/// `%`-encoded UTF-8 back to text; `+` stays as it is.
pub fn unescape(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Part of a file asked for with `Range`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Full,
    /// From the first byte to the last, both included.
    Part(u64, u64),
    Unsatisfiable,
}

/// Read a `Range` header for a file of `len` bytes. Only one range is served; anything else is the whole file.
pub fn range(header: Option<&str>, len: u64) -> Range {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else { return Range::Full };
    if spec.contains(',') {
        return Range::Full;
    }
    let Some((a, b)) = spec.split_once('-') else { return Range::Full };
    let num = |s: &str| (!s.is_empty() && s.len() <= 19 && s.bytes().all(|c| c.is_ascii_digit())).then(|| s.parse::<u64>().ok()).flatten();
    match (a.trim(), b.trim()) {
        ("", n) => match num(n) {
            Some(0) => Range::Unsatisfiable,
            Some(n) if len > 0 => Range::Part(len.saturating_sub(n), len - 1),
            Some(_) => Range::Unsatisfiable,
            None => Range::Full,
        },
        (s, "") => match num(s) {
            Some(s) if s < len => Range::Part(s, len - 1),
            Some(_) => Range::Unsatisfiable,
            None => Range::Full,
        },
        (s, e) => match (num(s), num(e)) {
            (Some(s), Some(e)) if s <= e && s < len => Range::Part(s, e.min(len - 1)),
            (Some(s), Some(e)) if s <= e => Range::Unsatisfiable,
            _ => Range::Full,
        },
    }
}

/// `Content-Disposition` for a download under `name`, readable by every browser.
pub fn disposition(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' { c } else { '_' }).collect();
    let encoded: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{encoded}")
}

/// Text for a JSON string, quotes included.
pub fn json(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '<' => o.push_str("\\u003c"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The answer to everything that is not exactly right: always the same.
pub const NOT_FOUND: &[u8] = b"HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnot found";

/// What every answer carries: no caching, nothing embedded elsewhere, no scripts from anywhere else.
pub const SAFE_HEADERS: &str = "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src 'self'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'\r\n";

// A ZIP made while it is sent: stored, not compressed (photos and videos do not get smaller), each
// checksum written after its file, so nothing has to be read twice; the length is known beforehand.

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
}

const BIG: u64 = 0xFFFF_FFFF;

/// The pieces of a ZIP, in the order they are sent.
pub struct Zip {
    pub entries: Vec<Entry>,
    /// DOS date and time for every entry.
    pub stamp: (u16, u16),
    /// From this size on, an entry or an offset needs ZIP64. Only tests make it smaller.
    pub limit: u64,
}

impl Zip {
    pub fn new(entries: Vec<Entry>, stamp: (u16, u16)) -> Zip {
        Zip { entries, stamp, limit: BIG }
    }
    fn wide(&self, size: u64, offset: u64) -> bool {
        size >= self.limit || offset >= self.limit
    }
    /// Where each entry's header begins.
    pub fn offsets(&self) -> Vec<u64> {
        let mut at = 0;
        self.entries
            .iter()
            .map(|e| {
                let here = at;
                let wide = self.wide(e.size, here);
                at += 30 + e.name.len() as u64 + if wide { 20 } else { 0 } + e.size + if wide { 24 } else { 16 };
                here
            })
            .collect()
    }
    pub fn local(&self, i: usize, offset: u64) -> Vec<u8> {
        let e = &self.entries[i];
        let wide = self.wide(e.size, offset);
        let mut b = vec![];
        put32(&mut b, 0x0403_4b50);
        put16(&mut b, if wide { 45 } else { 20 });
        // A descriptor follows the data; names are UTF-8.
        put16(&mut b, 0x0808);
        put16(&mut b, 0);
        put16(&mut b, self.stamp.1);
        put16(&mut b, self.stamp.0);
        put32(&mut b, 0);
        let small = if wide { BIG as u32 } else { e.size as u32 };
        put32(&mut b, small);
        put32(&mut b, small);
        put16(&mut b, e.name.len() as u16);
        put16(&mut b, if wide { 20 } else { 0 });
        b.extend_from_slice(e.name.as_bytes());
        if wide {
            put16(&mut b, 1);
            put16(&mut b, 16);
            put64(&mut b, e.size);
            put64(&mut b, e.size);
        }
        b
    }
    pub fn descriptor(&self, i: usize, offset: u64, crc: u32) -> Vec<u8> {
        let e = &self.entries[i];
        let mut b = vec![];
        put32(&mut b, 0x0807_4b50);
        put32(&mut b, crc);
        if self.wide(e.size, offset) {
            put64(&mut b, e.size);
            put64(&mut b, e.size);
        } else {
            put32(&mut b, e.size as u32);
            put32(&mut b, e.size as u32);
        }
        b
    }
    /// The directory at the end, once every checksum is known.
    pub fn end(&self, crcs: &[u32]) -> Vec<u8> {
        let offsets = self.offsets();
        let start = offsets.last().zip(self.entries.last()).map_or(0, |(o, e)| o + 30 + e.name.len() as u64 + if self.wide(e.size, *o) { 44 } else { 16 } + e.size);
        let mut b = vec![];
        let mut any_wide = false;
        for (i, e) in self.entries.iter().enumerate() {
            let o = offsets[i];
            let wide = self.wide(e.size, o);
            any_wide |= wide;
            put32(&mut b, 0x0201_4b50);
            // Made by: version 4.5 on DOS; needed: the same as in the header.
            put16(&mut b, 45);
            put16(&mut b, if wide { 45 } else { 20 });
            put16(&mut b, 0x0808);
            put16(&mut b, 0);
            put16(&mut b, self.stamp.1);
            put16(&mut b, self.stamp.0);
            put32(&mut b, crcs.get(i).copied().unwrap_or(0));
            let small = if wide { BIG as u32 } else { e.size as u32 };
            put32(&mut b, small);
            put32(&mut b, small);
            put16(&mut b, e.name.len() as u16);
            put16(&mut b, if wide { 28 } else { 0 });
            put16(&mut b, 0);
            put16(&mut b, 0);
            put16(&mut b, 0);
            put32(&mut b, 0);
            put32(&mut b, if wide { BIG as u32 } else { o as u32 });
            b.extend_from_slice(e.name.as_bytes());
            if wide {
                put16(&mut b, 1);
                put16(&mut b, 24);
                put64(&mut b, e.size);
                put64(&mut b, e.size);
                put64(&mut b, o);
            }
        }
        let size = b.len() as u64;
        let n = self.entries.len() as u64;
        if any_wide || start >= self.limit || n >= 0xFFFF {
            let at = start + size;
            put32(&mut b, 0x0606_4b50);
            put64(&mut b, 44);
            put16(&mut b, 45);
            put16(&mut b, 45);
            put32(&mut b, 0);
            put32(&mut b, 0);
            put64(&mut b, n);
            put64(&mut b, n);
            put64(&mut b, size);
            put64(&mut b, start);
            put32(&mut b, 0x0706_4b50);
            put32(&mut b, 0);
            put64(&mut b, at);
            put32(&mut b, 1);
            put32(&mut b, 0x0605_4b50);
            put32(&mut b, 0);
            put16(&mut b, 0xFFFF);
            put16(&mut b, 0xFFFF);
            put32(&mut b, BIG as u32);
            put32(&mut b, BIG as u32);
        } else {
            put32(&mut b, 0x0605_4b50);
            put32(&mut b, 0);
            put16(&mut b, n as u16);
            put16(&mut b, n as u16);
            put32(&mut b, size as u32);
            put32(&mut b, start as u32);
        }
        put16(&mut b, 0);
        b
    }
    /// The length of the whole file.
    pub fn len(&self) -> u64 {
        let offsets = self.offsets();
        let data: u64 = self.entries.iter().zip(&offsets).map(|(e, o)| 30 + e.name.len() as u64 + if self.wide(e.size, *o) { 44 } else { 16 } + e.size).sum();
        data + self.end(&vec![0; self.entries.len()]).len() as u64
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Names inside a ZIP: cleaned, with `/` between folders, never twice.
pub fn zip_names(paths: &[Vec<String>]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    paths
        .iter()
        .map(|parts| {
            let name = parts.iter().map(|p| crate::names::clean(p)).collect::<Vec<_>>().join("/");
            let mut n = name.clone();
            let mut k = 2;
            while !seen.insert(n.to_lowercase()) {
                n = match name.rsplit_once('.') {
                    Some((a, b)) if !a.ends_with('/') && !a.is_empty() => format!("{a} ({k}).{b}"),
                    _ => format!("{name} ({k})"),
                };
                k += 1;
            }
            n
        })
        .collect()
}

fn put16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn put32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn put64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}

/// CRC-32 as ZIP uses it.
#[derive(Clone, Copy)]
pub struct Crc(u32);
impl Default for Crc {
    fn default() -> Self {
        Crc(0xFFFF_FFFF)
    }
}
impl Crc {
    pub fn update(&mut self, data: &[u8]) {
        static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
        let t = TABLE.get_or_init(|| {
            let mut t = [0u32; 256];
            for (i, v) in t.iter_mut().enumerate() {
                let mut c = i as u32;
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
                *v = c;
            }
            t
        });
        for b in data {
            self.0 = t[((self.0 ^ *b as u32) & 0xFF) as usize] ^ (self.0 >> 8);
        }
    }
    pub fn finish(self) -> u32 {
        !self.0
    }
}

/// DOS date and time of local time given as seconds since 1970.
pub fn dos_stamp(local: i64) -> (u16, u16) {
    let d = crate::date::Date::of(local);
    let s = local.rem_euclid(86_400);
    let date = (((d.y.clamp(1980, 2107) - 1980) as u16) << 9) | ((d.m as u16) << 5) | d.d as u16;
    let time = (((s / 3600) as u16) << 11) | ((((s / 60) % 60) as u16) << 5) | ((s % 60) / 2) as u16;
    (date, time)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(raw: &str) -> Head {
        match parse_head(raw.as_bytes()) {
            Parse::Done(h, _) => h,
            p => panic!("{p:?} for {raw:?}"),
        }
    }
    const KEY: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    const GATE: Gate = Gate { key: KEY, host: "192.168.1.5:50000" };
    fn req(method: &str, target: &str, extra: &str) -> Head {
        head(&format!("{method} {target} HTTP/1.1\r\nHost: 192.168.1.5:50000\r\n{extra}\r\n"))
    }

    #[test]
    fn heads_are_read_within_limits() {
        assert_eq!(parse_head(b"GET / HTTP/1.1\r\nHost: a"), Parse::More, "cut off in the middle");
        assert_eq!(parse_head(b""), Parse::More);
        let h = head("GET /x?y=1 HTTP/1.1\r\nHost: A:1\r\nCookie: a=1; s=two\r\nContent-Length: 12\r\n\r\nbody");
        assert_eq!((h.method.as_str(), h.target.as_str(), h.header("host"), h.cookie("s"), h.length()), ("GET", "/x?y=1", Some("A:1"), Some("two"), Some(12)));
        let Parse::Done(_, used) = parse_head(b"GET / HTTP/1.1\r\n\r\nrest") else { panic!() };
        assert_eq!(used, 18);
        for bad in [
            "GET / HTTP/2\r\n\r\n",
            "get / HTTP/1.1\r\n\r\n",
            "GET  / HTTP/1.1\r\n\r\n",
            "GET x HTTP/1.1\r\n\r\n",
            "GET /a b HTTP/1.1\r\n\r\n",
            "GET / HTTP/1.1\r\nNo colon\r\n\r\n",
            "GET / HTTP/1.1\r\nA: 1\r\n folded\r\n\r\n",
            "GET / HTTP/1.1\r\nBad Name: 1\r\n\r\n",
            "GET / HTTP/1.1\r\nA: \u{1}\r\n\r\n",
            "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
            "POST / HTTP/1.1\r\nContent-Length: 5\r\nContent-Length: 6\r\n\r\n",
            "POST / HTTP/1.1\r\nContent-Length: -5\r\n\r\n",
            "POST / HTTP/1.1\r\nContent-Length: 99999999999999999999\r\n\r\n",
            "POST / HTTP/1.1\r\nContent-Length: 1e3\r\n\r\n",
        ] {
            assert_eq!(parse_head(bad.as_bytes()), Parse::Bad, "{bad:?}");
        }
        let long = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(MAX_TARGET));
        assert_eq!(parse_head(long.as_bytes()), Parse::Bad);
        let many: String = (0..=MAX_HEADERS).map(|i| format!("H{i}: x\r\n")).collect();
        assert_eq!(parse_head(format!("GET / HTTP/1.1\r\n{many}\r\n").as_bytes()), Parse::Bad);
        assert_eq!(parse_head(&vec![b'a'; MAX_HEAD]), Parse::Bad, "no end within the limit");
        assert_eq!(parse_head(&[0xff, 0xfe, b'\r', b'\n', b'\r', b'\n']), Parse::Bad);
    }
    #[test]
    fn keys() {
        let k = key(&[0xff; 16]);
        assert_eq!(k.len(), 26);
        assert!(k.bytes().all(|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b)));
        assert_ne!(key(&[0; 16]), key(&[1; 16]));
        assert_eq!(key(&[0; 16]), "A".repeat(26));
        assert!(same(KEY, KEY) && !same(KEY, &KEY[1..]) && !same(KEY, "ABCDEFGHIJKLMNOPQRSTUVWXYA") && !same("", KEY));
    }
    #[test]
    fn only_exact_requests_get_through() {
        let k = |p: &str| format!("/{KEY}{p}");
        assert_eq!(route(&req("GET", &k("/"), ""), &GATE), Route::Page);
        assert_eq!(route(&req("HEAD", &k("/file/7"), ""), &GATE), Route::File(7));
        assert_eq!(route(&req("GET", &k("/list"), "Origin: http://192.168.1.5:50000\r\n"), &GATE), Route::List);
        assert_eq!(route(&req("GET", &k("/zip"), ""), &GATE), Route::Zip(None));
        assert_eq!(route(&req("GET", &k("/zip/3"), ""), &GATE), Route::Zip(Some(3)));
        assert_eq!(route(&req("POST", &k("/ask"), ""), &GATE), Route::Ask);
        assert_eq!(route(&req("POST", &k("/text"), ""), &GATE), Route::Text);
        assert_eq!(route(&req("POST", &k("/up?name=Zdj%C4%99cie%201.jpg"), ""), &GATE), Route::Upload("Zdjęcie 1.jpg".into()));
        assert_eq!(route(&req("POST", &k("/up?name=..%5C..%5CWindows%5Cevil.dll"), ""), &GATE), Route::Upload("evil.dll".into()));
        assert_eq!(route(&req("POST", &k("/up?name=CON"), ""), &GATE), Route::Upload("_CON".into()));
        for (m, t, extra) in [
            ("GET", "/".to_string(), ""),
            ("GET", "/ABCDEFGHIJKLMNOPQRSTUVWXYA/".into(), ""),
            ("GET", format!("/{}/", KEY.to_lowercase()), ""),
            ("GET", k("/../list"), ""),
            ("GET", k("/file/../../x"), ""),
            ("GET", k("/file/-1"), ""),
            ("GET", k("/file/99999999999"), ""),
            ("GET", k("/file/"), ""),
            ("GET", k("/file/1/2"), ""),
            ("POST", k("/"), ""),
            ("GET", k("/ask"), ""),
            ("DELETE", k("/file/1"), ""),
            ("POST", k("/up"), ""),
            ("POST", k("/up?name=%zz"), ""),
            ("POST", k("/up?name=%ff%fe"), ""),
            ("GET", k("/list"), "Origin: http://evil.example\r\n"),
            ("GET", k("/list"), "Origin: null\r\n"),
            ("GET", k("/list"), "Sec-Fetch-Site: cross-site\r\n"),
            ("GET", format!("/C:/{KEY}/"), ""),
        ] {
            assert_eq!(route(&req(m, &t, extra), &GATE), Route::NotFound, "{m} {t} {extra}");
        }
        // Another name for this PC is another host: a page elsewhere cannot point a name of its own here.
        for host in ["evil.example", "192.168.1.5", "192.168.1.5:50001", "localhost:50000", ""] {
            let h = head(&format!("GET /{KEY}/ HTTP/1.1\r\nHost: {host}\r\n\r\n"));
            assert_eq!(route(&h, &GATE), Route::NotFound, "{host}");
        }
        assert_eq!(route(&head(&format!("GET /{KEY}/ HTTP/1.1\r\n\r\n")), &GATE), Route::NotFound, "no host at all");
    }
    #[test]
    fn ranges() {
        assert_eq!(range(None, 100), Range::Full);
        assert_eq!(range(Some("bytes=0-"), 100), Range::Part(0, 99));
        assert_eq!(range(Some("bytes=10-19"), 100), Range::Part(10, 19));
        assert_eq!(range(Some("bytes=90-200"), 100), Range::Part(90, 99));
        assert_eq!(range(Some("bytes=-10"), 100), Range::Part(90, 99));
        assert_eq!(range(Some("bytes=-500"), 100), Range::Part(0, 99));
        assert_eq!(range(Some("bytes=100-"), 100), Range::Unsatisfiable);
        assert_eq!(range(Some("bytes=-0"), 100), Range::Unsatisfiable);
        assert_eq!(range(Some("bytes=5-1"), 100), Range::Full);
        assert_eq!(range(Some("bytes=0-1,5-6"), 100), Range::Full);
        assert_eq!(range(Some("items=0-1"), 100), Range::Full);
        assert_eq!(range(Some("bytes=a-b"), 100), Range::Full);
        assert_eq!(range(Some("bytes=0-"), 0), Range::Unsatisfiable);
        assert_eq!(range(Some("bytes=99999999999999999999-"), 100), Range::Full);
    }
    #[test]
    fn small_helpers() {
        assert_eq!(unescape("a%20b+c%C4%99").as_deref(), Some("a b+cę"));
        assert_eq!(unescape("%4"), None);
        assert_eq!(json("a\"b\\c\n<x>\u{2028}"), r#""a\"b\\c\u000a\u003cx>\u2028""#);
        assert_eq!(disposition("Zdjęcie \"1\".jpg"), "attachment; filename=\"Zdj_cie _1_.jpg\"; filename*=UTF-8''Zdj%C4%99cie%20%221%22.jpg");
        let mut c = Crc::default();
        c.update(b"123456789");
        assert_eq!(c.finish(), 0xCBF4_3926);
        assert_eq!(dos_stamp(0), (33, 0));
        assert_eq!(zip_names(&[vec!["a.txt".into()], vec!["A.txt".into()], vec!["f".into(), "..".into()], vec!["d".into(), "x".into()]]), ["a.txt", "A (2).txt", "f/file", "d/x"]);
    }

    /// Build a whole ZIP in memory, the way the server streams it.
    fn build(z: &Zip, data: &[&[u8]]) -> Vec<u8> {
        let mut out = vec![];
        let mut crcs = vec![];
        for (i, (o, d)) in z.offsets().into_iter().zip(data).enumerate() {
            assert_eq!(out.len() as u64, o, "offset of entry {i}");
            out.extend(z.local(i, o));
            out.extend_from_slice(d);
            let mut c = Crc::default();
            c.update(d);
            crcs.push(c.finish());
            out.extend(z.descriptor(i, o, crcs[i]));
        }
        out.extend(z.end(&crcs));
        out
    }
    #[test]
    fn zip_length_is_known_beforehand() {
        for limit in [BIG, 10] {
            let mut z = Zip::new(vec![Entry { name: "a.txt".into(), size: 5 }, Entry { name: "folder/ż.bin".into(), size: 20 }, Entry { name: "empty".into(), size: 0 }], (0x5A21, 0x6000));
            z.limit = limit;
            let bytes = build(&z, &[b"hello", &[7u8; 20], b""]);
            assert_eq!(bytes.len() as u64, z.len(), "limit {limit}");
            let eocd = bytes.len() - 22;
            assert_eq!(&bytes[eocd..eocd + 4], &[0x50, 0x4b, 5, 6]);
            if limit == 10 {
                assert!(bytes.windows(4).any(|w| w == [0x50, 0x4b, 6, 6]), "ZIP64 end record");
            }
        }
        assert_eq!(Zip::new(vec![], (0, 0)).len(), 22);
    }

    /// Writes ZIPs for an independent reader: `ZIP_DUMP=folder cargo test -p smooth-core -- --ignored zip_dump`.
    #[test]
    #[ignore]
    fn zip_dump() {
        let Some(dir) = std::env::var_os("ZIP_DUMP") else { return };
        for (n, limit) in [(0, BIG), (1, 10)] {
            let mut z = Zip::new(vec![Entry { name: "hello.txt".into(), size: 5 }, Entry { name: "photos/Zdjęcie 1.jpg".into(), size: 3000 }], dos_stamp(1_798_000_000));
            z.limit = limit;
            let pic: Vec<u8> = (0..3000u32).map(|i| (i * 7 % 251) as u8).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("z{n}.zip")), build(&z, &[b"hello", &pic])).unwrap();
        }
    }
}
