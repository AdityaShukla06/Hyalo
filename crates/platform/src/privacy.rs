//! Which programs are using the microphone, the camera or are capturing the screen right now, and since when.
use crate::Post;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct InUse {
    /// Program paths or app ids.
    pub microphone: Vec<String>,
    pub camera: Vec<String>,
    /// Programs capturing the screen, as Windows records it for its own border and for programs that ask.
    pub screen: Vec<String>,
    /// When each started, in seconds since 1970, UTC.
    pub since: Vec<(String, i64)>,
}
const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

fn children(path: &str) -> Vec<String> {
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut k).is_err() {
            return vec![];
        }
        let mut out = vec![];
        for i in 0.. {
            let (mut b, mut n) = ([0u16; 256], 256u32);
            if RegEnumKeyExW(k, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        let _ = RegCloseKey(k);
        out
    }
}
/// The programs using it now, with the time they started (seconds since 1970, UTC).
fn using(what: &str) -> Vec<(String, i64)> {
    let base = format!("{STORE}\\{what}");
    let active = |p: &str| {
        let q = |n: &str| crate::util::reg_bytes(HKEY_CURRENT_USER, p, n).filter(|b| b.len() == 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
        let start = q("LastUsedTimeStart").filter(|v| *v > 0)?;
        (q("LastUsedTimeStop") == Some(0)).then_some(start as i64 / 10_000_000 - 11_644_473_600)
    };
    let mut out: Vec<(String, i64)> = children(&base).into_iter().filter(|c| c != "NonPackaged").filter_map(|c| Some((c.clone(), active(&format!("{base}\\{c}"))?))).collect();
    let desktop = format!("{base}\\NonPackaged");
    out.extend(children(&desktop).into_iter().filter_map(|c| Some((c.replace('#', "\\"), active(&format!("{desktop}\\{c}"))?))));
    // Windows' own parts are not worth an alert.
    out.retain(|p| !p.0.to_lowercase().contains("\\windows\\system32\\"));
    out
}

/// Reports now and on every change; sleeps in between.
pub fn watch(post: Post<InUse>) {
    crate::util::thread("privacy", move || unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(STORE), None, KEY_NOTIFY | KEY_READ, &mut k).is_err() {
            return;
        }
        let Ok(e) = CreateEventW(None, false, false, None) else { return };
        let mut last = InUse::default();
        loop {
            if RegNotifyChangeKeyValue(k, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).is_err() {
                return;
            }
            let (mic, cam) = (using("microphone"), using("webcam"));
            let mut screen = using("graphicsCaptureWithoutBorder");
            screen.extend(using("graphicsCaptureProgrammatic"));
            let names = |v: &[(String, i64)]| {
                let mut n: Vec<String> = v.iter().map(|x| x.0.clone()).collect();
                n.dedup();
                n
            };
            let since = mic.iter().chain(&cam).chain(&screen).cloned().collect();
            let now = InUse { microphone: names(&mic), camera: names(&cam), screen: names(&screen), since };
            if now != last {
                last = now.clone();
                post(now);
            }
            if WaitForSingleObject(e, INFINITE) != WAIT_OBJECT_0 {
                return;
            }
        }
    });
}
