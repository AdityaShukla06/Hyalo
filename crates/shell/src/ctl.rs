//! `hyaloctl.exe`, the console program for live tiles. A release carries it inside `hyalo.exe`, so that one file is
//! enough. It is written to the disk only when somebody needs it.
use smooth_platform::util;
use std::path::{Path, PathBuf};

static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/hyaloctl.bin"));

pub const NAME: &str = "hyaloctl.exe";

fn beside() -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name(NAME)
}
/// The folder for a Hyalo that is not installed.
pub fn kept() -> PathBuf {
    util::data_dir().join("bin")
}

/// Where it is, or would be once it is needed. Writes nothing.
pub fn place() -> Option<PathBuf> {
    let (near, kept) = (beside(), kept().join(NAME));
    if near.is_file() {
        return Some(near);
    }
    (kept.is_file() || !PACKED.is_empty()).then_some(kept)
}
/// Where it is, after making sure that it is there.
pub fn ready() -> Option<PathBuf> {
    let p = place()?;
    if !p.is_file() {
        put(PACKED, &p).ok()?;
    }
    Some(p)
}
/// The copy that goes with an installed Hyalo.
pub fn install(folder: &Path) -> std::io::Result<()> {
    let to = folder.join(NAME);
    match std::fs::read(beside()) {
        _ if !PACKED.is_empty() => put(PACKED, &to),
        Ok(b) => put(&b, &to),
        Err(_) => Ok(()),
    }
}
/// After an update: the copies on the disk follow the program.
pub fn refresh() {
    if PACKED.is_empty() {
        return;
    }
    for p in [beside(), kept().join(NAME)] {
        if p.is_file() {
            let _ = put(PACKED, &p);
        }
    }
}
/// Every copy in a folder, and the folder too if nothing else is in it.
pub fn remove(folder: &Path) {
    let p = folder.join(NAME);
    let _ = std::fs::remove_file(old(&p));
    let _ = std::fs::remove_file(p);
    let _ = std::fs::remove_dir(folder);
}

fn old(p: &Path) -> PathBuf {
    p.with_extension("old.exe")
}
fn put(bytes: &[u8], to: &Path) -> std::io::Result<()> {
    let old = old(to);
    let _ = std::fs::remove_file(&old);
    if std::fs::read(to).is_ok_and(|b| b == bytes) {
        return Ok(());
    }
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d)?;
    }
    let new = to.with_extension("new.exe");
    std::fs::write(&new, bytes)?;
    // A `hyaloctl run` may still be waiting for its command. Windows lets its file be renamed, but not overwritten.
    let moved = to.exists() && std::fs::rename(to, &old).is_ok();
    let done = std::fs::rename(&new, to);
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
        if moved {
            let _ = std::fs::rename(&old, to);
        }
    }
    let _ = std::fs::remove_file(&old);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_is_replaced_also_while_it_is_open() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("hyalo-ctl-{}", std::process::id()));
        let to = dir.join(NAME);
        put(b"one", &to).unwrap();
        // Shared the way Windows shares the file of a running program: read and delete, not write.
        let held = std::fs::OpenOptions::new().read(true).share_mode(1 | 4).open(&to).unwrap();
        put(b"two", &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"two");
        drop(held);
        put(b"two", &to).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "something stayed behind");
        remove(&dir);
        assert!(!dir.exists());
    }
}
