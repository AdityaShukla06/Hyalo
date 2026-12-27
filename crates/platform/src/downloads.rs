//! The Downloads folder, wherever the user moved it, watched with change notifications from Windows. Only names
//! and sizes are read, never what is in the files.
use crate::Post;
use smooth_core::notices::Change;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::UI::Shell::{FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Videos, SHGetKnownFolderPath, KNOWN_FOLDER_FLAG};

/// The Downloads folder as Windows knows it, also after it was moved.
pub fn folder() -> Option<PathBuf> {
    known(&FOLDERID_Downloads)
}
/// The Pictures folder, also after it was moved.
pub fn pictures() -> Option<PathBuf> {
    known(&FOLDERID_Pictures)
}
/// The Videos folder, also after it was moved.
pub fn videos() -> Option<PathBuf> {
    known(&FOLDERID_Videos)
}
fn known(id: &GUID) -> Option<PathBuf> {
    // SAFETY: Windows hands over a string that is ours to free.
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

/// While it lives, the folder is watched. Dropping it ends the thread.
pub struct Watch(isize);
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the event stays open until the thread has seen it; the thread closes it.
        let _ = unsafe { SetEvent(HANDLE(self.0 as _)) };
    }
}

/// Size changes come many times a second while a file is written; they are passed on at most this often.
const EVERY: Duration = Duration::from_millis(500);

/// Watch the Downloads folder: names that come, grow, are renamed or go.
pub fn watch(post: Post<Vec<Change>>) -> Option<Watch> {
    watch_dirs("downloads", vec![folder()?], Box::new(move |_, v| post(v)), true)
}

/// Watch the folders where Windows saves screenshots and screen recordings (P7): the full paths of
/// finished files that come or are renamed into place.
pub fn watch_captures(post: Post<Vec<String>>) -> Option<Watch> {
    let mut dirs = vec![];
    // The Snipping Tool and Win+PrtScn save here, wherever the user moved it.
    if let Some(p) = known(&windows::Win32::UI::Shell::FOLDERID_Screenshots) {
        dirs.push(p);
    }
    if let Some(v) = videos() {
        // The Snipping Tool's recordings, and the Game Bar's captures.
        dirs.extend(["Screen Recordings", "Captures"].map(|n| v.join(n)));
    }
    dirs.retain(|d| d.is_dir());
    let at = dirs.clone();
    let tell = move |i: usize, v: Vec<Change>| {
        let names: Vec<String> = v
            .into_iter()
            .filter_map(|c| match c {
                Change::Added(n) | Change::Renamed(_, n) => Some(n),
                _ => None,
            })
            .filter(|n| smooth_core::shelf::worth(n))
            .map(|n| at[i].join(n).to_string_lossy().into_owned())
            .collect();
        if !names.is_empty() {
            post(names);
        }
    };
    watch_dirs("captures", dirs, Box::new(tell), false)
}

type Tell = Box<dyn Fn(usize, Vec<Change>) + Send>;

fn watch_dirs(name: &str, dirs: Vec<PathBuf>, tell: Tell, sizes: bool) -> Option<Watch> {
    if dirs.is_empty() {
        return None;
    }
    // SAFETY: a plain event of our own.
    let stop = unsafe { CreateEventW(None, true, false, None).ok()? };
    let stop_raw = stop.0 as isize;
    crate::util::thread(name, move || {
        let stop = HANDLE(stop_raw as _);
        // SAFETY: the handles are ours and closed here.
        unsafe {
            run(&dirs, stop, &tell, sizes);
            let _ = CloseHandle(stop);
        }
    });
    Some(Watch(stop_raw))
}

/// One folder being watched: its handle, its event, what Windows writes into, and the request in flight.
struct One {
    h: HANDLE,
    ev: HANDLE,
    buf: Vec<u32>,
    ov: OVERLAPPED,
    asked: bool,
    grew: HashSet<String>,
}

/// SAFETY: `stop` is an open event.
unsafe fn run(dirs: &[PathBuf], stop: HANDLE, tell: &Tell, sizes: bool) {
    unsafe {
        let what = if sizes { FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE } else { FILE_NOTIFY_CHANGE_FILE_NAME };
        let ask = |o: &mut One| ReadDirectoryChangesW(o.h, o.buf.as_mut_ptr() as _, (o.buf.len() * 4) as u32, false, what, None, Some(&mut o.ov), None).is_ok();
        let mut all: Vec<(usize, Box<One>)> = vec![];
        for (i, dir) in dirs.iter().enumerate() {
            let wide = HSTRING::from(dir.as_os_str());
            let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
            let Ok(h) = CreateFileW(&wide, FILE_LIST_DIRECTORY.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED, None) else { continue };
            let Ok(ev) = CreateEventW(None, false, false, None) else {
                let _ = CloseHandle(h);
                continue;
            };
            // Boxed: Windows writes into the buffer and the OVERLAPPED while they wait, so they must not move.
            let mut o = Box::new(One { h, ev, buf: vec![0u32; 16 * 1024], ov: OVERLAPPED { hEvent: ev, ..Default::default() }, asked: false, grew: HashSet::new() });
            o.asked = ask(&mut o);
            all.push((i, o));
        }
        let mut sent = Instant::now() - EVERY;
        while all.iter().any(|o| o.1.asked) {
            // Only while sizes wait to be told is there a time limit; otherwise it waits for Windows.
            let growing = all.iter().any(|o| !o.1.grew.is_empty());
            let wait = if growing { EVERY.saturating_sub(sent.elapsed()).as_millis() as u32 } else { INFINITE };
            let mut handles: Vec<HANDLE> = all.iter().map(|o| o.1.ev).collect();
            handles.push(stop);
            let r = WaitForMultipleObjects(&handles, false, wait);
            if r.0 == WAIT_OBJECT_0.0 + all.len() as u32 {
                break;
            }
            let fired = (r.0 < WAIT_OBJECT_0.0 + all.len() as u32).then(|| (r.0 - WAIT_OBJECT_0.0) as usize);
            for (k, (i, o)) in all.iter_mut().enumerate() {
                let mut out = vec![];
                if fired == Some(k) {
                    let mut n = 0u32;
                    if GetOverlappedResult(o.h, &o.ov, &mut n, false).is_ok() && n > 0 {
                        let bytes = std::slice::from_raw_parts(o.buf.as_ptr() as *const u8, n as usize);
                        read(bytes, &mut out, &mut o.grew);
                    }
                    o.asked = ask(o);
                }
                if sizes && !o.grew.is_empty() && sent.elapsed() >= EVERY {
                    // Sizes only: the length Windows keeps for the file, not its contents.
                    for name in o.grew.drain() {
                        if let Ok(m) = std::fs::metadata(dirs[*i].join(&name)) {
                            out.push(Change::Grew(name, m.len()));
                        }
                    }
                }
                if !sizes {
                    o.grew.clear();
                }
                if !out.is_empty() {
                    tell(*i, out);
                }
            }
            if growing && sent.elapsed() >= EVERY {
                sent = Instant::now();
            }
        }
        for (_, o) in all {
            if o.asked {
                let _ = CancelIoEx(o.h, Some(&o.ov));
                let mut n = 0;
                let _ = GetOverlappedResult(o.h, &o.ov, &mut n, true);
            }
            let _ = CloseHandle(o.ev);
            let _ = CloseHandle(o.h);
        }
    }
}

/// The records of one answer of Windows, in order. Renames come as two records, the old name first.
fn read(bytes: &[u8], out: &mut Vec<Change>, grew: &mut HashSet<String>) {
    let (mut at, mut old) = (0usize, None::<String>);
    while at + 12 <= bytes.len() {
        let word = |i: usize| u32::from_le_bytes([bytes[at + i], bytes[at + i + 1], bytes[at + i + 2], bytes[at + i + 3]]);
        let (next, action, len) = (word(0) as usize, word(4), word(8) as usize);
        let Some(name) = bytes.get(at + 12..at + 12 + len) else { break };
        let name = String::from_utf16_lossy(&name.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>());
        match FILE_ACTION(action) {
            FILE_ACTION_ADDED => out.push(Change::Added(name)),
            FILE_ACTION_REMOVED => {
                grew.remove(&name);
                out.push(Change::Removed(name));
            }
            FILE_ACTION_MODIFIED => {
                grew.insert(name);
            }
            FILE_ACTION_RENAMED_OLD_NAME => old = Some(name),
            FILE_ACTION_RENAMED_NEW_NAME => {
                if let Some(o) = old.take() {
                    grew.remove(&o);
                    out.push(Change::Renamed(o, name));
                }
            }
            _ => {}
        }
        if next == 0 {
            break;
        }
        at += next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(next: u32, action: u32, name: &str) -> Vec<u8> {
        let w: Vec<u8> = name.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        let mut v = [next.to_le_bytes(), action.to_le_bytes(), (w.len() as u32).to_le_bytes()].concat();
        v.extend(w);
        while v.len() % 4 != 0 {
            v.push(0);
        }
        v
    }
    #[test]
    fn records_are_read_in_order() {
        // Added, modified, then renamed.
        let r1 = record(0, 1, "x.part");
        let r2 = record(0, 3, "x.part");
        let r3 = record(0, 4, "x.part");
        let r4 = record(0, 5, "x");
        let mut bytes = vec![];
        for (i, r) in [&r1, &r2, &r3, &r4].iter().enumerate() {
            let mut r = r.to_vec();
            if i < 3 {
                let n = r.len() as u32;
                r[0..4].copy_from_slice(&n.to_le_bytes());
            }
            bytes.extend(r);
        }
        let (mut out, mut grew) = (vec![], HashSet::new());
        read(&bytes, &mut out, &mut grew);
        assert_eq!(out, [Change::Added("x.part".into()), Change::Renamed("x.part".into(), "x".into())]);
        assert!(grew.is_empty(), "a renamed file no longer grows under its old name");
    }
}
