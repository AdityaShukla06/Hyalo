//! App icons kept on disk. Windows takes 10 to 250 ms to hand over one icon, a file of our own a fraction of that,
//! so the app list can show all of them at once instead of one after the other while it scrolls.
//!
//! A file holds one icon at one size: a short header, then the pixels as they are.

/// After this long an icon is fetched from Windows again, in case the app has changed it.
pub const MAX_AGE: u64 = 7 * 24 * 3600;
/// Above this the oldest files go.
pub const LIMIT: u64 = 16 * 1024 * 1024;

const MAGIC: &[u8; 4] = b"HYIC";
const VERSION: u8 = 1;
const HEADER: usize = 4 + 1 + 4 + 4 + 8;
/// Larger than any icon that is asked for.
const SIDE: u32 = 512;

/// The file name for an icon of `key` at `px` pixels.
pub fn name(key: &str, px: i32) -> String {
    let h = key.bytes().chain(px.to_le_bytes()).fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{h:016x}.icon")
}

/// The file for pixels made at `made` (seconds, UTC).
pub fn encode(w: u32, h: u32, bgra: &[u8], made: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + bgra.len());
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&made.to_le_bytes());
    out.extend_from_slice(bgra);
    out
}

/// Width, height and pixels, unless the file is damaged, of another version, or older than `MAX_AGE` at `now`.
pub fn decode(b: &[u8], now: u64) -> Option<(u32, u32, Vec<u8>)> {
    if b.len() < HEADER || &b[..4] != MAGIC || b[4] != VERSION {
        return None;
    }
    let num = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let (w, h) = (num(5), num(9));
    let made = u64::from_le_bytes(b[13..21].try_into().unwrap());
    let fresh = made <= now.saturating_add(60) && now.saturating_sub(made) < MAX_AGE;
    let sized = w > 0 && h > 0 && w <= SIDE && h <= SIDE && b.len() - HEADER == (w * h * 4) as usize;
    (fresh && sized).then(|| (w, h, b[HEADER..].to_vec()))
}

/// Which files to delete, given (name, bytes, last written) of each, so that the rest stays under `limit`: the oldest first.
pub fn to_remove(mut files: Vec<(String, u64, u64)>, limit: u64) -> Vec<String> {
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.2);
    let mut out = vec![];
    for (name, bytes, _) in files {
        if total <= limit {
            break;
        }
        total -= bytes;
        out.push(name);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_icon_comes_back_as_it_went_in() {
        let px: Vec<u8> = (0..2 * 3 * 4).map(|i| i as u8).collect();
        let file = encode(2, 3, &px, 1_000_000);
        assert_eq!(decode(&file, 1_000_000 + 3600), Some((2, 3, px)));
    }
    #[test]
    fn old_damaged_or_strange_files_are_not_used() {
        let px = vec![7u8; 4 * 4 * 4];
        let file = encode(4, 4, &px, 1_000_000);
        assert_eq!(decode(&file, 1_000_000 + MAX_AGE), None, "a week old");
        assert_eq!(decode(&file, 1_000_000 - 3600), None, "from the future: the clock was changed");
        assert_eq!(decode(&file[..file.len() - 1], 1_000_000), None, "cut short");
        let mut other = file.clone();
        other[4] = 2;
        assert_eq!(decode(&other, 1_000_000), None, "another version");
        assert_eq!(decode(&encode(0, 0, &[], 1_000_000), 1_000_000), None, "no pixels");
        assert_eq!(decode(b"HYI", 0), None);
    }
    #[test]
    fn each_size_has_a_file_of_its_own() {
        assert_ne!(name("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", 64), name("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", 96));
        assert_ne!(name("a", 64), name("b", 64));
        assert_eq!(name("a", 64), name("a", 64));
        assert!(name(r"C:\Program Files\x.exe", 64).ends_with(".icon"));
    }
    #[test]
    fn the_oldest_go_until_it_fits() {
        let files = vec![("new".into(), 10, 300), ("old".into(), 10, 100), ("mid".into(), 10, 200)];
        assert_eq!(to_remove(files.clone(), 30), Vec::<String>::new());
        assert_eq!(to_remove(files.clone(), 25), ["old"]);
        assert_eq!(to_remove(files, 5), ["old", "mid", "new"]);
    }
}
