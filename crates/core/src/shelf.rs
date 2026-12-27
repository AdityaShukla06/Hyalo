//! Files, folders, links and texts kept on the island (P6, P7). Only paths are kept, never copies: a
//! file that was moved or deleted shows as missing.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Thing {
    /// A file or a folder.
    File(String),
    Link(String),
    Text(String),
}

/// How it came onto the shelf.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum From {
    #[default]
    Dropped,
    Screenshot,
    Recording,
    /// Sent from the phone (P8).
    Phone,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Stable for as long as it is on the shelf; the phone page asks for files by it.
    pub id: u32,
    pub at: i64,
    pub thing: Thing,
    #[serde(default)]
    pub from: From,
}

impl Item {
    pub fn path(&self) -> Option<&str> {
        match &self.thing {
            Thing::File(p) => Some(p),
            _ => None,
        }
    }
    /// The folder a file is in, by its own name: `Desktop` for `C:\Users\me\Desktop\a.txt`.
    pub fn folder(&self) -> String {
        let Thing::File(p) = &self.thing else { return String::new() };
        let p = p.trim_end_matches(['\\', '/']);
        p.rsplit_once(['\\', '/']).map_or("", |x| x.0).rsplit(['\\', '/']).next().unwrap_or("").to_string()
    }
    /// The name to show: a file's own name, the address of a link, the first line of a text.
    pub fn name(&self) -> String {
        match &self.thing {
            Thing::File(p) => p.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(p).to_string(),
            Thing::Link(l) => l.split_once("://").map_or(l.as_str(), |x| x.1).trim_end_matches('/').to_string(),
            Thing::Text(t) => t.split_whitespace().take(40).collect::<Vec<_>>().join(" "),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    pub items: Vec<Item>,
    next: u32,
}

/// A dropped text that is one address and nothing else is a link.
pub fn classify(text: &str) -> Thing {
    let t = text.trim();
    let one = !t.contains(char::is_whitespace);
    if one && (t.starts_with("https://") || t.starts_with("http://")) && t.len() > 10 {
        Thing::Link(t.to_string())
    } else {
        Thing::Text(text.to_string())
    }
}

impl Shelf {
    /// More than this and the oldest go.
    pub const MOST: usize = 200;
    /// The longest text kept.
    pub const LONGEST: usize = 100_000;

    /// Put something on top; the same thing again moves up. Returns its id.
    pub fn add(&mut self, thing: Thing, at: i64, from: From) -> u32 {
        let thing = match thing {
            Thing::Text(t) if t.len() > Self::LONGEST => Thing::Text(t.chars().take(Self::LONGEST / 4).collect()),
            t => t,
        };
        let same = |a: &Thing| match (a, &thing) {
            // Windows does not tell `A.txt` from `a.txt`.
            (Thing::File(x), Thing::File(y)) => x.eq_ignore_ascii_case(y),
            (x, y) => x == y,
        };
        let item = match self.items.iter().position(|i| same(&i.thing)) {
            Some(i) => {
                let mut old = self.items.remove(i);
                old.at = at;
                old
            }
            None => {
                self.next = self.next.wrapping_add(1).max(1);
                Item { id: self.next, at, thing, from }
            }
        };
        let id = item.id;
        self.items.insert(0, item);
        self.items.truncate(Self::MOST);
        id
    }
    /// What a drop brought: every path, or else the text.
    pub fn drop_in(&mut self, files: &[String], text: Option<&str>, at: i64) -> Vec<u32> {
        if !files.is_empty() {
            // The first one ends on top, as it was in the drag.
            return files.iter().rev().map(|f| self.add(Thing::File(f.clone()), at, From::Dropped)).collect();
        }
        text.filter(|t| !t.trim().is_empty()).map(|t| vec![self.add(classify(t), at, From::Dropped)]).unwrap_or_default()
    }
    pub fn get(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }
    pub fn remove(&mut self, id: u32) -> bool {
        let n = self.items.len();
        self.items.retain(|i| i.id != id);
        self.items.len() != n
    }
    /// Take away what pointed at these paths (moved away by a drag).
    pub fn forget_paths(&mut self, gone: &[String]) {
        self.items.retain(|i| !i.path().is_some_and(|p| gone.iter().any(|g| g.eq_ignore_ascii_case(p))));
    }
    pub fn clear(&mut self) {
        self.items.clear();
    }
    /// Every path, newest first.
    pub fn paths(&self) -> Vec<&str> {
        self.items.iter().filter_map(Item::path).collect()
    }
}

/// Is a name in a folder of screenshots or recordings a finished file worth putting on the shelf?
/// Programs write under a passing name first.
pub fn worth(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let ends = |e: &[&str]| e.iter().any(|x| n.ends_with(x));
    !n.starts_with('~') && !n.starts_with('.') && !n.contains('\\') && !ends(&[".tmp", ".part", ".crdownload", ".partial", ".download", "~", ".ini", ".db"])
}
/// What kind of capture a file is, by its ending.
pub fn capture(name: &str) -> From {
    let n = name.to_ascii_lowercase();
    if [".mp4", ".mkv", ".webm", ".mov", ".gif", ".avi", ".wmv"].iter().any(|e| n.ends_with(e)) {
        From::Recording
    } else {
        From::Screenshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drops_and_order() {
        let mut s = Shelf::default();
        let ids = s.drop_in(&[r"C:\a.pdf".into(), r"C:\b".into()], Some("ignored"), 5);
        assert_eq!(ids.len(), 2);
        assert_eq!(s.paths(), [r"C:\a.pdf", r"C:\b"], "the first one on top");
        assert_eq!(s.items[1].name(), "b");
        let again = s.drop_in(&[r"c:\B".into()], None, 6);
        assert_eq!(again, [ids[0]], "the same folder moves up and keeps its number");
        assert_eq!(s.items.len(), 2);
        s.drop_in(&[], Some(" https://example.com/x "), 7);
        assert_eq!(s.items[0].thing, Thing::Link("https://example.com/x".into()));
        assert_eq!(s.items[0].name(), "example.com/x");
        s.drop_in(&[], Some("see https://example.com"), 8);
        assert!(matches!(s.items[0].thing, Thing::Text(_)));
        assert!(s.drop_in(&[], Some("   "), 9).is_empty());
        let id = s.items[0].id;
        assert!(s.remove(id) && !s.remove(id) && s.get(id).is_none());
        s.forget_paths(&[r"C:\A.PDF".into()]);
        assert_eq!(s.paths(), [r"C:\b"], "kept under the name it came with first");
    }
    #[test]
    fn numbers_stay_and_the_oldest_go() {
        let mut s = Shelf::default();
        for i in 0..Shelf::MOST + 10 {
            s.add(Thing::File(format!(r"C:\{i}")), i as i64, From::Dropped);
        }
        assert_eq!(s.items.len(), Shelf::MOST);
        assert_eq!(s.items[0].id as usize, Shelf::MOST + 10);
        let big = "x".repeat(Shelf::LONGEST + 1);
        let id = s.add(Thing::Text(big), 0, From::Phone);
        assert!(matches!(&s.get(id).unwrap().thing, Thing::Text(t) if t.len() <= Shelf::LONGEST));
    }
    #[test]
    fn captures() {
        assert!(worth("Screenshot 2026-12-27 101010.png") && worth("Screen Recording 2026-12-27.mp4"));
        assert!(!worth("~tmp1234.png") && !worth("x.png.tmp") && !worth("desktop.ini") && !worth("Thumbs.db") && !worth(".hidden"));
        assert_eq!(capture("a.MP4"), From::Recording);
        assert_eq!(capture("a.png"), From::Screenshot);
    }
}
