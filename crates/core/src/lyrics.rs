//! Synced lyrics, without Windows and without the network: reading LRC, cleaning titles, choosing a match,
//! which line is sung at a moment, when to ask the lyrics service, and what to keep on disk.
//!
//! Wrong lyrics are worse than none, so a match is accepted only when title and artist agree after cleaning
//! and the lengths differ by at most two seconds.
use std::collections::HashMap;

/// One line of lyrics; `at` in seconds from the start of the song.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: f64,
    pub text: String,
}

/// Lyrics as they are shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    /// With times, or each at 0 when only plain text is known.
    pub lines: Vec<Line>,
    pub synced: bool,
    pub instrumental: bool,
}

/// Read LRC: `[mm:ss.xx]text`, several stamps before one text, `[offset:±ms]`, tags such as `[ar:…]` and
/// lines that are broken. Empty texts stay: they are the pauses between verses. Never panics.
pub fn parse_lrc(s: &str) -> Vec<Line> {
    let mut offset = 0.0;
    let mut out: Vec<Line> = vec![];
    for raw in s.lines() {
        let mut rest = raw.trim_start_matches('\u{feff}').trim();
        let mut stamps = vec![];
        while let Some(inner) = rest.strip_prefix('[') {
            let Some(end) = inner.find(']') else { break };
            let tag = &inner[..end];
            rest = &inner[end + 1..];
            if let Some(t) = stamp(tag) {
                stamps.push(t);
            } else if let Some(v) = tag.strip_prefix("offset:") {
                // Positive means the lyrics come sooner.
                offset = v.trim().parse::<f64>().ok().filter(|v| v.is_finite() && v.abs() < 3.6e6).map_or(offset, |v| v / 1000.0);
            }
        }
        let text = rest.trim();
        for t in stamps {
            out.push(Line { at: t, text: text.to_string() });
        }
    }
    for l in &mut out {
        l.at = (l.at - offset).max(0.0);
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// `mm:ss`, `mm:ss.x`, `mm:ss.xxx` or `mm:ss:xx`, in seconds.
fn stamp(tag: &str) -> Option<f64> {
    let (m, s) = tag.split_once(':')?;
    let m: u32 = m.trim().parse().ok().filter(|_| m.trim().bytes().all(|b| b.is_ascii_digit()))?;
    let s = s.trim().replacen(':', ".", 1);
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit() || b == b'.') || !s.as_bytes()[0].is_ascii_digit() {
        return None;
    }
    let s: f64 = s.parse().ok()?;
    (s < 60.0 && m < 6000).then_some(m as f64 * 60.0 + s)
}

/// Plain lyrics: one line each, without times.
pub fn plain(s: &str) -> Vec<Line> {
    s.lines().map(|l| Line { at: 0.0, text: l.trim().to_string() }).collect()
}

/// The line being sung at `t`: the last one that has begun.
pub fn current(lines: &[Line], t: f64) -> Option<usize> {
    let n = lines.partition_point(|l| l.at <= t);
    n.checked_sub(1)
}
/// When the next line begins, after `t`.
pub fn next_at(lines: &[Line], t: f64) -> Option<f64> {
    lines.get(lines.partition_point(|l| l.at <= t)).map(|l| l.at)
}
/// How long until the line changes, in real seconds, for a player at `rate` (1 is normal speed). `None` when
/// nothing more changes or the song does not move.
pub fn wait(lines: &[Line], t: f64, rate: f64) -> Option<f64> {
    if rate.is_nan() || rate <= 0.0 {
        return None;
    }
    next_at(lines, t).map(|n| ((n - t) / rate).max(0.0))
}

// --- Titles ---

/// Words in brackets that say how a song was published, not what it is.
const NOISE: &[&str] = &[
    "official",
    "video",
    "audio",
    "lyric",
    "lyrics",
    "remaster",
    "remastered",
    "visualizer",
    "visualiser",
    "hd",
    "hq",
    "4k",
    "mv",
    "m/v",
    "explicit",
    "clean",
    "radio edit",
    "album version",
    "single version",
    "music video",
    "full song",
    "color coded",
    "colour coded",
    "live",
    "mono",
    "stereo",
    "bonus track",
];

/// The title without "(Official Video)", "[Remastered 2011]", "feat. …", " - Remastered" and the like, and
/// without the artist in front when a video names it there.
pub fn clean_title(title: &str, artist: &str) -> String {
    let mut t = strip_brackets(title, true);
    // "Song - Remastered 2009", "Song - Live at …"
    if let Some((head, tail)) = t.rsplit_once(" - ") {
        if noisy(tail) {
            t = head.to_string();
        }
    }
    t = cut_feat(&t);
    // "Artist - Song" from video sites.
    let a = clean_artist(artist);
    if !a.is_empty() {
        if let Some((head, tail)) = t.split_once(" - ") {
            if norm(head) == norm(&a) || norm(head) == norm(artist) {
                t = tail.to_string();
            }
        }
    }
    squeeze(t.trim_matches(|c: char| c.is_whitespace() || c == '-' || c == '|'))
}

/// The artist without "VEVO", " - Topic" and featured guests.
pub fn clean_artist(artist: &str) -> String {
    let mut a = strip_brackets(artist, false);
    for tail in [" - Topic", "VEVO", "Vevo", " Official"] {
        if let Some(h) = a.strip_suffix(tail) {
            a = h.to_string();
        }
    }
    squeeze(cut_feat(&a).trim())
}

/// The first of several artists.
fn main_artist(a: &str) -> String {
    let first = a.split([',', ';', '/', '&', '+']).next().unwrap_or(a);
    let n = format!(" {} ", norm(first));
    let mut cut = n.len();
    for sep in [" and ", " x ", " with ", " vs "] {
        if let Some(i) = n.find(sep) {
            cut = cut.min(i);
        }
    }
    n[..cut].trim().to_string()
}

fn noisy(s: &str) -> bool {
    let l = s.to_lowercase();
    NOISE.iter().any(|w| l.split(|c: char| !c.is_alphanumeric() && c != '/').any(|x| x == *w) || (w.contains(' ') && l.contains(w)))
        || l.starts_with("feat")
        || l.starts_with("ft.")
        || l.starts_with("with ")
        || l.contains("version")
}

/// Brackets go when what is in them is noise (or a guest). `all` also takes brackets with guests in titles.
fn strip_brackets(s: &str, all: bool) -> String {
    let mut out = String::new();
    let mut rest = s;
    loop {
        let Some(i) = rest.find(['(', '[', '{', '【']) else {
            out.push_str(rest);
            break;
        };
        let open = rest[i..].chars().next().unwrap_or('(');
        let close = match open {
            '(' => ')',
            '[' => ']',
            '{' => '}',
            _ => '】',
        };
        let after = &rest[i + open.len_utf8()..];
        match after.find(close) {
            Some(j) => {
                let inside = &after[..j];
                if noisy(inside) || (all && inside.to_lowercase().starts_with("prod")) {
                    out.push_str(&rest[..i]);
                } else {
                    out.push_str(&rest[..i + open.len_utf8() + j + close.len_utf8()]);
                }
                rest = &after[j + close.len_utf8()..];
            }
            None => {
                out.push_str(rest);
                break;
            }
        }
    }
    out
}

/// "Song feat. Guest" → "Song".
fn cut_feat(s: &str) -> String {
    let l = s.to_lowercase();
    for w in [" feat. ", " feat ", " ft. ", " ft ", " featuring "] {
        if let Some(i) = l.find(w) {
            // Lower-casing keeps byte places for the ASCII words searched, but not always for what comes before.
            if s.is_char_boundary(i) {
                return s[..i].trim().to_string();
            }
        }
    }
    s.to_string()
}

fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// For comparing: lower case, letters and digits only, "&" as "and", common accents dropped.
pub fn norm(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let c = fold(c);
        if c == '&' || c == '+' {
            out.push_str(" and ");
        } else if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if c == '\'' || c == '’' || c == '.' {
            // "Don't" and "Dont", "Mr." and "Mr" are the same.
        } else {
            out.push(' ');
        }
    }
    squeeze(&out)
}

fn fold(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ą' => 'a',
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ą' => 'a',
        'ç' | 'ć' | 'č' | 'Ç' | 'Ć' | 'Č' => 'c',
        'è' | 'é' | 'ê' | 'ë' | 'ę' | 'ě' | 'È' | 'É' | 'Ê' | 'Ë' | 'Ę' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'i',
        'ł' | 'Ł' => 'l',
        'ñ' | 'ń' | 'ň' | 'Ñ' | 'Ń' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => 'o',
        'ś' | 'š' | 'ß' | 'Ś' | 'Š' => 's',
        'ù' | 'ú' | 'û' | 'ü' | 'ů' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'u',
        'ý' | 'ÿ' | 'Ý' => 'y',
        'ź' | 'ż' | 'ž' | 'Ź' | 'Ż' | 'Ž' => 'z',
        c => c,
    }
}

// --- What is asked and what is accepted ---

/// What the player says about a song.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds; 0 when unknown.
    pub duration: f64,
    /// The player calls it a video.
    pub video: bool,
    pub genres: Vec<String>,
}

/// The longest song worth asking about: longer is a mix, a podcast or a film.
pub const LONGEST: f64 = 15.0 * 60.0;

/// Whether to ask at all: not for podcasts, videos without an artist, songs of unknown length or over 15 minutes.
pub fn worth_asking(s: &Song) -> bool {
    let podcast = s.genres.iter().any(|g| g.to_lowercase().contains("podcast")) || {
        let t = s.title.to_lowercase();
        t.contains("podcast") || t.contains("episode") || t.starts_with("ep.")
    };
    !podcast && !clean_artist(&s.artist).is_empty() && !clean_title(&s.title, &s.artist).is_empty() && s.duration >= 1.0 && s.duration <= LONGEST && !(s.video && s.artist.trim().is_empty())
}

/// The same song for the cache and the request rules, whatever the player adds to its name.
pub fn key(s: &Song) -> String {
    format!("{}\u{1f}{}", norm(&clean_artist(&s.artist)), norm(&clean_title(&s.title, &s.artist)))
}

/// A record from the lyrics service.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub instrumental: bool,
    pub plain: Option<String>,
    pub synced: Option<String>,
}

/// Lengths may differ this much, in seconds.
pub const SLACK: f64 = 2.0;

/// Whether a record is the song: title and artist after cleaning, and the length within two seconds.
pub fn matches(s: &Song, f: &Found) -> bool {
    let title = norm(&clean_title(&s.title, &s.artist)) == norm(&clean_title(&f.title, &f.artist));
    let (a, b) = (clean_artist(&s.artist), clean_artist(&f.artist));
    let artist = norm(&a) == norm(&b) || (!main_artist(&a).is_empty() && main_artist(&a) == main_artist(&b));
    title && artist && (s.duration - f.duration).abs() <= SLACK
}

/// The best of several records, or none: synced before plain, then the closest length.
pub fn choose<'a>(s: &Song, found: &'a [Found]) -> Option<&'a Found> {
    let has = |f: &Found| f.instrumental || f.synced.as_deref().is_some_and(|t| !t.trim().is_empty()) || f.plain.as_deref().is_some_and(|t| !t.trim().is_empty());
    found.iter().filter(|f| matches(s, f) && has(f)).min_by(|a, b| {
        let rank = |f: &Found| (f.synced.is_none() as u8, ((s.duration - f.duration).abs() * 1000.0) as i64);
        rank(a).cmp(&rank(b))
    })
}

/// What to show for a record and a song of length `duration`: synced lines only when the lengths agree,
/// because music videos often have an intro the record does not.
pub fn shown(f: &Found, duration: f64) -> Lyrics {
    if f.instrumental {
        return Lyrics { lines: vec![], synced: false, instrumental: true };
    }
    let agree = (f.duration - duration).abs() <= SLACK;
    if let Some(s) = f.synced.as_deref().filter(|_| agree) {
        let lines = parse_lrc(s);
        if !lines.is_empty() {
            return Lyrics { lines, synced: true, instrumental: false };
        }
    }
    let text = f.plain.clone().or_else(|| f.synced.as_deref().map(|s| parse_lrc(s).into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n"))).unwrap_or_default();
    Lyrics { lines: plain(&text), synced: false, instrumental: false }
}

/// The address of the exact lookup, and of the search after it.
pub fn get_url(base: &str, s: &Song) -> String {
    let mut u = format!("{base}/api/get?track_name={}&artist_name={}", encode(&clean_title(&s.title, &s.artist)), encode(&clean_artist(&s.artist)));
    if !s.album.trim().is_empty() {
        u += &format!("&album_name={}", encode(s.album.trim()));
    }
    u + &format!("&duration={}", s.duration.round() as u64)
}
pub fn search_url(base: &str, s: &Song) -> String {
    format!("{base}/api/search?track_name={}&artist_name={}", encode(&clean_title(&s.title, &s.artist)), encode(&clean_artist(&s.artist)))
}
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Records in the service's JSON: one object or a list of them.
pub fn read_json(text: &str) -> Vec<Found> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return vec![] };
    let one = |o: &serde_json::Value| -> Option<Found> {
        let s = |k: &str| o.get(k).and_then(|v| v.as_str()).map(String::from);
        Some(Found {
            title: s("trackName").or_else(|| s("name"))?,
            artist: s("artistName")?,
            album: s("albumName").unwrap_or_default(),
            duration: o.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0),
            instrumental: o.get("instrumental").and_then(|v| v.as_bool()).unwrap_or(false),
            plain: s("plainLyrics"),
            synced: s("syncedLyrics"),
        })
    };
    match &v {
        serde_json::Value::Array(a) => a.iter().filter_map(one).collect(),
        o => one(o).into_iter().collect(),
    }
}

// --- When to ask ---

/// Wait this long after a song change before asking, so that skipping through songs asks nothing.
pub const SETTLE_MS: u64 = 2000;
/// "Not found" is believed this long.
pub const MISSING_FOR_MS: u64 = 7 * 24 * 3600 * 1000;
/// After an error, wait at least this long, doubling up to an hour.
pub const BACKOFF_MS: u64 = 30_000;
pub const BACKOFF_MAX_MS: u64 = 3600 * 1000;

/// What came of asking.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Found,
    Missing,
    /// The service failed; it may say how long to wait, in seconds.
    Error(Option<u64>),
}

/// Decides when the lyrics service is asked: once per song, two seconds after it settled, never while waiting
/// after errors, and never for a song known to be missing. Times in milliseconds.
#[derive(Clone, Debug, Default)]
pub struct Asker {
    /// The song that plays, and since when.
    song: Option<(String, u64)>,
    /// Asked this run, by key: each song once.
    asked: std::collections::HashSet<String>,
    busy: bool,
    errors: u32,
    quiet_until: u64,
    /// "Not found" since, by key.
    pub missing: HashMap<String, u64>,
}

impl Asker {
    /// Another song plays (or none).
    pub fn song(&mut self, key: Option<String>, now: u64) {
        if self.song.as_ref().map(|s| &s.0) != key.as_ref() {
            self.song = key.map(|k| (k, now));
        }
    }
    /// When to look again, if asking may be due.
    pub fn due(&self, cached: impl Fn(&str) -> bool, now: u64) -> Option<u64> {
        let (k, since) = self.song.as_ref()?;
        if self.busy || self.asked.contains(k) || cached(k) || self.missing_now(k, now) {
            return None;
        }
        Some((since + SETTLE_MS).max(self.quiet_until))
    }
    /// The song to ask about now, if any. It counts as asked from here on.
    pub fn poll(&mut self, cached: impl Fn(&str) -> bool, now: u64) -> Option<String> {
        let at = self.due(&cached, now)?;
        if now < at {
            return None;
        }
        let k = self.song.as_ref()?.0.clone();
        self.asked.insert(k.clone());
        self.busy = true;
        Some(k)
    }
    /// What came of asking about `key`.
    pub fn done(&mut self, key: &str, o: Outcome, now: u64) {
        self.busy = false;
        match o {
            Outcome::Found => self.errors = 0,
            Outcome::Missing => {
                self.errors = 0;
                self.missing.insert(key.to_string(), now);
            }
            Outcome::Error(after) => {
                self.errors += 1;
                let backoff = (BACKOFF_MS << (self.errors - 1).min(7)).min(BACKOFF_MAX_MS);
                // The service's own word, with a little more so that many clients do not come back at once.
                let theirs = after.map_or(0, |s| s.saturating_mul(1300));
                self.quiet_until = now + backoff.max(theirs);
                // The same song may be asked again once the wait is over.
                self.asked.remove(key);
            }
        }
    }
    fn missing_now(&self, k: &str, now: u64) -> bool {
        self.missing.get(k).is_some_and(|t| now.saturating_sub(*t) < MISSING_FOR_MS)
    }
    /// Forget "not found" that is older than a week, before it is saved.
    pub fn tidy(&mut self, now: u64) {
        self.missing.retain(|_, t| now.saturating_sub(*t) < MISSING_FOR_MS);
    }
}

// --- On disk ---

/// The most the lyrics on disk may take.
pub const DISK_LIMIT: u64 = 20 << 20;

/// A file name for a key: 16 hex digits of FNV-1a.
pub fn file_name(key: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in key.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}.json")
}

/// Which files to delete, oldest first, so that the rest fits into `limit`. Each is (name, bytes, last used).
pub fn evict(files: &[(String, u64, u64)], limit: u64) -> Vec<String> {
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    let mut by_age: Vec<_> = files.iter().collect();
    by_age.sort_by_key(|f| f.2);
    let mut out = vec![];
    for f in by_age {
        if total <= limit {
            break;
        }
        total -= f.1;
        out.push(f.0.clone());
    }
    out
}

/// A record as it is kept on disk.
pub fn to_disk(f: &Found) -> String {
    serde_json::json!({
        "trackName": f.title, "artistName": f.artist, "albumName": f.album, "duration": f.duration,
        "instrumental": f.instrumental, "plainLyrics": f.plain, "syncedLyrics": f.synced,
    })
    .to_string()
}

/// The offset for an app, in seconds: the general one plus the app's own. Positive shows lines sooner.
pub fn offset(general: f32, by_app: &std::collections::BTreeMap<String, f32>, app: &str) -> f64 {
    let own = by_app.iter().find(|(k, _)| k.eq_ignore_ascii_case(app)).map_or(0.0, |(_, v)| *v);
    let o = (general + own) as f64;
    if o.is_finite() {
        o.clamp(-30.0, 30.0)
    } else {
        0.0
    }
}

/// Whether lyrics may be asked for at all: the setting is on and the user said yes when asked once.
pub fn allowed(c: &crate::config::Config) -> bool {
    crate::features::effective(c, "island.lyrics") && c.music.lyrics_agreed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str, d: f64) -> Song {
        Song { title: title.into(), artist: artist.into(), album: String::new(), duration: d, video: false, genres: vec![] }
    }
    fn rec(title: &str, artist: &str, d: f64, synced: bool) -> Found {
        Found {
            title: title.into(),
            artist: artist.into(),
            album: String::new(),
            duration: d,
            instrumental: false,
            plain: Some("Paper boats on a quiet lake".into()),
            synced: synced.then(|| "[00:01.00]Paper boats on a quiet lake".into()),
        }
    }

    #[test]
    fn lrc_with_several_stamps_offsets_and_empty_lines() {
        let s = "[ti:Made Up]\n[ar:Nobody]\n[offset:+500]\n[00:10.00][00:40.50]Lanterns over the harbour\n[00:20.25]\n[00:05.5]Counting the slow trains\n[01:02:30]Late";
        let l = parse_lrc(s);
        let at: Vec<f64> = l.iter().map(|l| (l.at * 100.0).round() / 100.0).collect();
        assert_eq!(at, [5.0, 9.5, 19.75, 40.0, 61.8]);
        assert_eq!(l[0].text, "Counting the slow trains");
        assert_eq!(l[1].text, "Lanterns over the harbour");
        assert_eq!(l[3].text, "Lanterns over the harbour");
        assert_eq!(l[2].text, "", "an empty line is a pause");
        assert_eq!(l[4].text, "Late");
    }
    #[test]
    fn lrc_negative_offset_and_three_digit_fractions() {
        let l = parse_lrc("[offset:-250]\n[00:01.125]One\n[00:00.100]Zero");
        assert_eq!(l.len(), 2);
        assert!((l[0].at - 0.35).abs() < 1e-9 && (l[1].at - 1.375).abs() < 1e-9);
    }
    #[test]
    fn broken_lrc_never_panics() {
        for s in [
            "",
            "[",
            "]",
            "[:]",
            "[00:]x",
            "[aa:bb]x",
            "[00:99.00]x",
            "[-1:00]x",
            "[00:01.00",
            "[offset:abc]\n[00:01]a",
            "[offset:99999999999999999999]\n[00:01]a",
            "[00:01.00]]]]",
            "[ä:ö]ü",
            "[00:0é]x",
            "\u{feff}[00:01.00]bom",
            "[00:01.0.0]x",
            "[９９:００]wide digits",
            "[00:.5]x",
        ] {
            let _ = parse_lrc(s);
        }
        assert_eq!(parse_lrc("\u{feff}[00:01.00]bom")[0].text, "bom");
        assert!(parse_lrc("[00:99.00]x").is_empty());
    }
    #[test]
    fn garbage_lrc() {
        // Random bytes, as text, many times over.
        let mut x: u64 = 0x9e3779b97f4a7c15;
        for _ in 0..2000 {
            let mut b = vec![];
            for _ in 0..(x % 200) {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                b.push(b"[]:.0123456789offset+-\n abc\xc3\xa4"[(x % 26) as usize]);
            }
            let s = String::from_utf8_lossy(&b);
            let l = parse_lrc(&s);
            assert!(l.windows(2).all(|w| w[0].at <= w[1].at));
            let _ = current(&l, 12.0);
            let _ = wait(&l, 12.0, 1.0);
        }
    }

    #[test]
    fn the_line_after_a_seek() {
        let l = parse_lrc("[00:05]a\n[00:10]b\n[00:20]c");
        assert_eq!(current(&l, 0.0), None);
        assert_eq!(current(&l, 5.0), Some(0));
        assert_eq!(current(&l, 12.0), Some(1));
        // Seeking back and forward lands on the right line, and the wait is to the next one only.
        assert_eq!(current(&l, 7.0), Some(0));
        assert_eq!(wait(&l, 7.0, 1.0), Some(3.0));
        assert_eq!(current(&l, 25.0), Some(2));
        assert_eq!(wait(&l, 25.0, 1.0), None, "nothing more to wait for");
        // Speed changes the real wait; a stopped player waits for nothing.
        assert_eq!(wait(&l, 10.0, 2.0), Some(5.0));
        assert_eq!(wait(&l, 10.0, 0.0), None);
        assert_eq!(wait(&l, 10.0, f64::NAN), None);
    }

    #[test]
    fn titles_are_cleaned() {
        let cases = [
            ("Paper Moon (Official Video)", "Glass Owls", "Paper Moon"),
            ("Paper Moon [Remastered 2011]", "Glass Owls", "Paper Moon"),
            ("Paper Moon - Remastered 2009", "Glass Owls", "Paper Moon"),
            ("Paper Moon (feat. Someone Else)", "Glass Owls", "Paper Moon"),
            ("Paper Moon feat. Someone Else", "Glass Owls", "Paper Moon"),
            ("Paper Moon ft. Someone", "Glass Owls", "Paper Moon"),
            ("Glass Owls - Paper Moon (Official Music Video)", "Glass Owls", "Paper Moon"),
            ("Glass Owls - Paper Moon [HD]", "Glass OwlsVEVO", "Paper Moon"),
            ("Paper Moon (Lyrics)", "Glass Owls", "Paper Moon"),
            ("Paper Moon (Live)", "Glass Owls", "Paper Moon"),
            ("Paper Moon (Radio Edit)", "Glass Owls", "Paper Moon"),
            ("Paper Moon (Acoustic)", "Glass Owls", "Paper Moon (Acoustic)"),
            ("Paper Moon (Part 2)", "Glass Owls", "Paper Moon (Part 2)"),
            ("Paper Moon - Single Version", "Glass Owls", "Paper Moon"),
            ("  Paper   Moon  ", "Glass Owls", "Paper Moon"),
            ("Paper Moon (prod. Somebody)", "Glass Owls", "Paper Moon"),
            ("Ünïcode (Official Audio)", "Ä", "Ünïcode"),
            ("(Official Video)", "Glass Owls", ""),
        ];
        for (t, a, want) in cases {
            assert_eq!(clean_title(t, a), want, "{t}");
        }
        assert_eq!(clean_artist("Glass Owls - Topic"), "Glass Owls");
        assert_eq!(clean_artist("Glass OwlsVEVO"), "Glass Owls");
        assert_eq!(clean_artist("Glass Owls feat. Moth"), "Glass Owls");
        assert_eq!(norm("Don't Stop & Go!"), "dont stop and go");
        assert_eq!(norm("Café Łódź"), "cafe lodz");
    }

    #[test]
    fn a_match_needs_title_artist_and_length() {
        let s = song("Paper Moon (Official Video)", "Glass Owls", 201.0);
        assert!(matches(&s, &rec("Paper Moon", "Glass Owls", 202.5, true)));
        assert!(matches(&s, &rec("Paper Moon", "glass owls", 199.0, true)), "case and two seconds");
        assert!(!matches(&s, &rec("Paper Moon", "Glass Owls", 203.5, true)), "too long");
        assert!(!matches(&s, &rec("Paper Moons", "Glass Owls", 201.0, true)), "another title");
        assert!(!matches(&s, &rec("Paper Moon", "Iron Owls", 201.0, true)), "another artist");
        let duo = song("Paper Moon", "Glass Owls & Moth", 201.0);
        assert!(matches(&duo, &rec("Paper Moon", "Glass Owls", 201.0, true)), "the first of two artists");
        assert!(matches(&song("Paper Moon", "Glass Owls, Moth", 201.0), &rec("Paper Moon", "Glass Owls & Moth", 201.0, true)));
    }
    #[test]
    fn choosing_prefers_synced_then_the_closest_length() {
        let s = song("Paper Moon", "Glass Owls", 200.0);
        let found = [
            rec("Paper Moon", "Glass Owls", 201.5, false),
            rec("Paper Moon", "Glass Owls", 201.9, true),
            rec("Paper Moon", "Glass Owls", 200.4, true),
            rec("Paper Moon", "Iron Owls", 200.0, true),
            rec("Paper Moon", "Glass Owls", 210.0, true),
        ];
        assert_eq!(choose(&s, &found).map(|f| f.duration), Some(200.4));
        assert!(choose(&s, &found[3..]).is_none(), "wrong lyrics are worse than none");
        assert!(choose(&s, &[]).is_none());
        let mut empty = rec("Paper Moon", "Glass Owls", 200.0, false);
        empty.plain = Some("  ".into());
        assert!(choose(&s, &[empty]).is_none(), "a record without words is no match");
    }
    #[test]
    fn synced_only_when_lengths_agree() {
        let f = rec("Paper Moon", "Glass Owls", 200.0, true);
        assert!(shown(&f, 201.0).synced);
        let video = shown(&f, 240.0);
        assert!(!video.synced, "a video with an intro gets plain lines");
        assert_eq!(video.lines[0].text, "Paper boats on a quiet lake");
        let mut i = f.clone();
        i.instrumental = true;
        assert!(shown(&i, 200.0).instrumental);
    }
    #[test]
    fn what_is_not_asked_about() {
        assert!(worth_asking(&song("Paper Moon", "Glass Owls", 200.0)));
        assert!(!worth_asking(&song("Paper Moon", "", 200.0)), "no artist");
        assert!(!worth_asking(&song("Paper Moon", "Glass Owls", 0.0)), "unknown length");
        assert!(!worth_asking(&song("Two hour mix", "Glass Owls", 16.0 * 60.0)), "over 15 minutes");
        assert!(!worth_asking(&song("Episode 12: Owls", "Night Talk", 1800.0)));
        let mut p = song("Owls", "Night Talk", 600.0);
        p.genres = vec!["Podcast".into()];
        assert!(!worth_asking(&p), "a podcast");
        let mut v = song("Glass Owls - Paper Moon", " ", 200.0);
        v.video = true;
        assert!(!worth_asking(&v), "a video without an artist");
    }
    #[test]
    fn addresses_and_json() {
        let mut s = song("Paper Moon (Official Video)", "Glass Owls & Moth", 200.4);
        s.album = "Night Ferry".into();
        assert_eq!(get_url("https://lrclib.net", &s), "https://lrclib.net/api/get?track_name=Paper+Moon&artist_name=Glass+Owls+%26+Moth&album_name=Night+Ferry&duration=200");
        assert!(search_url("https://lrclib.net", &s).ends_with("search?track_name=Paper+Moon&artist_name=Glass+Owls+%26+Moth"));
        let one = r#"{"id":1,"trackName":"Paper Moon","artistName":"Glass Owls","albumName":"Night Ferry","duration":200.0,"instrumental":false,"plainLyrics":"A made-up line","syncedLyrics":"[00:01.00]A made-up line"}"#;
        let f = read_json(one);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].synced.as_deref(), Some("[00:01.00]A made-up line"));
        assert_eq!(read_json(&format!("[{one},{one}]")).len(), 2);
        assert!(read_json(r#"{"message":"Failed to find specified track","name":"TrackNotFound","statusCode":404}"#).is_empty());
        assert!(read_json("not json").is_empty());
        // Kept on disk and read back the same.
        assert_eq!(read_json(&to_disk(&f[0]))[0], f[0]);
    }

    #[test]
    fn ten_songs_in_five_seconds_ask_once() {
        let mut a = Asker::default();
        let none = |_: &str| false;
        let mut asked = vec![];
        // A song every half second, the player told about each; looking whenever `due` says.
        let mut t = 0;
        for i in 0..10 {
            a.song(Some(format!("song {i}")), t);
            for step in 0..5 {
                if let Some(k) = a.poll(none, t + step * 100) {
                    asked.push(k);
                }
            }
            t += 500;
        }
        // The last one stays: after two seconds it is asked, once.
        for now in (t..t + 10_000).step_by(100) {
            if let Some(k) = a.poll(none, now) {
                a.done(&k, Outcome::Found, now);
                asked.push(k);
            }
        }
        assert_eq!(asked, ["song 9"]);
        // The same song again later is not asked again.
        a.song(None, t + 20_000);
        a.song(Some("song 9".into()), t + 21_000);
        assert_eq!(a.poll(none, t + 30_000), None);
    }
    #[test]
    fn missing_is_believed_for_a_week_and_errors_slow_down() {
        let mut a = Asker::default();
        let none = |_: &str| false;
        a.song(Some("x".into()), 0);
        assert_eq!(a.due(none, 0), Some(SETTLE_MS));
        let k = a.poll(none, 2000).unwrap();
        assert_eq!(a.poll(none, 2100), None, "one at a time");
        a.done(&k, Outcome::Error(None), 3000);
        assert_eq!(a.due(none, 3000), Some(3000 + BACKOFF_MS));
        let k = a.poll(none, 3000 + BACKOFF_MS).unwrap();
        a.done(&k, Outcome::Error(Some(120)), 40_000);
        assert_eq!(a.due(none, 40_000), Some(40_000 + 156_000), "Retry-After with a margin wins when longer");
        let k = a.poll(none, 200_000).unwrap();
        a.done(&k, Outcome::Missing, 200_000);
        assert_eq!(a.due(none, 200_000), None);
        // A week later, a new run asks again.
        let mut b = Asker { missing: a.missing.clone(), ..Default::default() };
        b.song(Some("x".into()), 200_000 + MISSING_FOR_MS);
        assert!(b.due(none, 200_000 + MISSING_FOR_MS).is_some());
        b.tidy(200_000 + MISSING_FOR_MS);
        assert!(b.missing.is_empty());
        // A song already on disk is not asked.
        let mut c = Asker::default();
        c.song(Some("y".into()), 0);
        assert_eq!(c.poll(|k: &str| k == "y", 5000), None);
    }
    #[test]
    fn the_oldest_go_first() {
        let files = [("a".to_string(), 8u64, 3u64), ("b".into(), 8, 1), ("c".into(), 8, 2)];
        assert_eq!(evict(&files, 24), Vec::<String>::new());
        assert_eq!(evict(&files, 16), ["b"]);
        assert_eq!(evict(&files, 5), ["b", "c", "a"]);
        assert_ne!(file_name("a"), file_name("b"));
        assert_eq!(file_name("a").len(), 21);
    }
    #[test]
    fn offsets_add_up() {
        let mut by = std::collections::BTreeMap::new();
        by.insert("Spotify.exe".to_string(), -0.3f32);
        assert!((offset(0.5, &by, "spotify.exe") - 0.2).abs() < 1e-6);
        assert!((offset(0.5, &by, "Chrome") - 0.5).abs() < 1e-6);
        assert_eq!(offset(f32::NAN, &by, "x"), 0.0);
    }
    #[test]
    fn off_means_no_request() {
        let mut c = crate::config::Config::default();
        assert!(!allowed(&c), "off by default");
        c.music.lyrics = true;
        assert!(!allowed(&c), "on, but not agreed to yet");
        c.music.lyrics_agreed = true;
        assert!(allowed(&c));
        c.music.lyrics = false;
        assert!(!allowed(&c), "agreed once, then switched off");
        c.music.lyrics = true;
        c.home.media = false;
        assert!(!allowed(&c), "without music nothing is asked");
    }
}
