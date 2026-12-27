//! Every shortcut, in one table. Each can be recorded, cleared and reset; what it is now lives in
//! `Config::keys`, and only when it differs from the default.
use crate::config::Config;
use std::fmt;

pub struct Shortcut {
    pub id: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    /// Empty when it has no key until one is recorded.
    pub default: &'static str,
    /// A whole family of keys, such as Win+1 to 9: it can be cleared and reset, not recorded.
    pub family: bool,
    /// Only works inside our own panels.
    pub local: bool,
    /// The setting that switches the group of keys it belongs to on.
    pub needs: &'static str,
}

const fn k(id: &'static str, title: &'static str, desc: &'static str, default: &'static str) -> Shortcut {
    Shortcut { id, title, desc, default, family: false, local: false, needs: "" }
}
impl Shortcut {
    const fn family(mut self) -> Self {
        self.family = true;
        self
    }
    const fn local(mut self) -> Self {
        self.local = true;
        self
    }
    const fn needs(mut self, n: &'static str) -> Self {
        self.needs = n;
        self
    }
}

pub static ALL: &[Shortcut] = &[
    k("start", "Start and search", "Opens our Start, where typing searches apps, files and the web.", "Win").family().needs("general.win_key"),
    k("apps", "Open an app on the bar", "Opens or switches to the app at that place on the bar. Win+0 is the tenth.", "Win+1…0").family().needs("general.win_key"),
    k("new_window", "New window of an app", "Opens a new window of the app at that place on the bar.", "Win+Shift+1…0").family().needs("general.win_key"),
    k("quick", "Quick settings", "Opens Wi-Fi, Bluetooth, sound and brightness.", "Win+A").needs("general.win_key"),
    k("background", "Apps in the background", "Opens the icons of programs that run in the background.", "Win+B").needs("general.win_key"),
    k("search", "Search", "Opens Start with the search field ready.", "Win+S").needs("general.win_key"),
    k("clips", "What you copied", "Opens the clipboard history with pictures and a search.", "Win+V").needs("general.clips_key"),
    k("switcher", "Switch windows", "Our window switcher with live pictures of every window.", "Alt+Tab").family().needs("general.alt_tab"),
    k("admin", "Open as administrator", "In Start, opens the chosen result as administrator.", "Ctrl+Enter").family().local(),
    k("close", "Close", "Closes the open panel and gives the keyboard back.", "Esc").family().local(),
    k("island.open", "Open the island", "Opens the island, or closes it when it is open.", ""),
    k("island.play", "Play or pause", "Plays or pauses what the music card shows.", ""),
    k("island.next", "Next song", "Skips to the next song.", ""),
    k("island.previous", "Previous song", "Goes back to the song before.", ""),
    k("island.timer", "Start a timer", "Starts a timer of the focus length.", ""),
    k("island.focus", "Start focus", "Starts a focus session; notifications wait until it ends.", ""),
    k("island.todo", "To-do", "Opens the island on the to-do list.", ""),
    k("island.calendar", "Calendar", "Opens the island on the calendar.", ""),
    k("island.notifications", "Notifications", "Opens the island on the notifications.", "Win+N").needs("general.win_key"),
    k("island.dnd", "Do not disturb", "Switches do not disturb on or off.", ""),
    k("settings.open", "Settings", "Opens the settings window.", ""),
    k("mic.mute", "Mute the microphone", "Mutes or unmutes the default microphone for every app.", "Ctrl+Alt+M").needs("mic.mute"),
    k("lyrics.open", "Lyrics window", "Opens or closes the lyrics window.", "").needs("island.lyrics"),
];

pub fn find(id: &str) -> Option<&'static Shortcut> {
    ALL.iter().find(|s| s.id == id)
}

/// A key with its modifiers, written the same way every time.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Upper case for letters, else the key's name, such as `F5`, `Space` or `Enter`. Empty for Win alone.
    pub key: String,
}

impl Combo {
    pub fn parse(s: &str) -> Option<Combo> {
        let mut c = Combo { ctrl: false, alt: false, shift: false, win: false, key: String::new() };
        for part in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => c.ctrl = true,
                "alt" => c.alt = true,
                "shift" => c.shift = true,
                "win" | "windows" | "super" => c.win = true,
                _ if !c.key.is_empty() => return None,
                k if k.chars().count() == 1 => c.key = k.to_uppercase(),
                k => {
                    let mut ch = k.chars();
                    c.key = ch.next()?.to_uppercase().chain(ch).collect();
                }
            }
        }
        // A key alone would take it away from every program, unless it is a function key.
        let fkey = c.key.starts_with('F') && c.key.len() > 1 && c.key[1..].chars().all(|d| d.is_ascii_digit());
        let bare = !(c.ctrl || c.alt || c.win);
        if c.key.is_empty() && !(c.win && !c.ctrl && !c.alt && !c.shift) || bare && !fkey && !c.key.contains('…') {
            return None;
        }
        Some(c)
    }
}

impl fmt::Display for Combo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut parts = vec![];
        for (on, name) in [(self.win, "Win"), (self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")] {
            if on {
                parts.push(name);
            }
        }
        if !self.key.is_empty() {
            parts.push(&self.key);
        }
        write!(f, "{}", parts.join("+"))
    }
}

/// The keys a shortcut has now: `None` when cleared or without a default.
pub fn current(c: &Config, id: &str) -> Option<String> {
    let s = find(id)?;
    let v = c.keys.get(id).map_or(s.default, |v| v.as_str());
    (!v.is_empty()).then(|| v.to_string())
}

/// Record keys for a shortcut. Fails for a family, or keys no program may have alone.
pub fn record(c: &mut Config, id: &str, keys: &str) -> bool {
    let Some(s) = find(id).filter(|s| !s.family) else { return false };
    let Some(combo) = Combo::parse(keys) else { return false };
    let v = combo.to_string();
    if v == s.default {
        c.keys.remove(id);
    } else {
        c.keys.insert(id.into(), v);
    }
    true
}
pub fn clear(c: &mut Config, id: &str) {
    if find(id).is_some_and(|s| !s.default.is_empty()) {
        c.keys.insert(id.into(), String::new());
    } else {
        c.keys.remove(id);
    }
}
pub fn reset(c: &mut Config, id: &str) {
    c.keys.remove(id);
}
/// Whether a shortcut has keys other than its default.
pub fn changed(c: &Config, id: &str) -> bool {
    c.keys.contains_key(id)
}

/// Keys Windows keeps for itself. Windows says so only when asked to register them, so the obvious
/// ones are listed here and the rest is found out when they are registered.
pub const WINDOWS: &[&str] = &[
    "Win+D",
    "Win+E",
    "Win+I",
    "Win+L",
    "Win+R",
    "Win+X",
    "Win+P",
    "Win+K",
    "Win+H",
    "Win+G",
    "Win+M",
    "Win+Tab",
    "Win+.",
    "Win+Shift+S",
    "Win+Ctrl+D",
    "Win+Ctrl+F4",
    "Ctrl+Alt+Delete",
    "Alt+F4",
    "Ctrl+Shift+Esc",
    "Win+Up",
    "Win+Down",
    "Win+Left",
    "Win+Right",
    "Win+Space",
    "Win+Prtsc",
];

/// Two shortcuts with the same keys, by id.
pub fn clashes(c: &Config) -> Vec<(&'static str, &'static str)> {
    let now: Vec<(&str, String)> = ALL.iter().filter_map(|s| Some((s.id, current(c, s.id)?))).collect();
    let mut out = vec![];
    for (i, (a, ka)) in now.iter().enumerate() {
        for (b, kb) in &now[i + 1..] {
            if ka == kb {
                out.push((*a, *b));
            }
        }
    }
    out
}
/// Whether Windows itself uses these keys, as far as is known without asking.
pub fn windows_owns(keys: &str) -> bool {
    let Some(c) = Combo::parse(keys) else { return false };
    WINDOWS.iter().filter_map(|w| Combo::parse(w)).any(|w| w == c)
}

/// The shortcuts the keyboard hook catches with their default keys, in the order of its switches.
pub const HOOKED: [&str; 9] = ["start", "apps", "new_window", "quick", "background", "search", "clips", "switcher", "island.notifications"];

/// Which of those the hook leaves alone now, because they were cleared or moved: bit `i` for `HOOKED[i]`.
pub fn hook_off(c: &Config) -> u32 {
    HOOKED.iter().enumerate().filter(|(_, id)| find(id).is_some_and(|s| current(c, id).as_deref() != Some(s.default))).fold(0, |bits, (i, _)| bits | 1 << i)
}

/// The shortcuts that need keys registered with Windows, by their place in `ALL`: those recorded on
/// other keys than the hook catches, and those that only exist once keys are recorded.
pub fn hotkeys(c: &Config) -> Vec<(usize, Combo)> {
    ALL.iter()
        .enumerate()
        .filter(|(_, s)| !s.family && !s.local)
        .filter(|(_, s)| s.needs.is_empty() || crate::features::effective(c, s.needs))
        .filter_map(|(i, s)| {
            let k = current(c, s.id)?;
            if HOOKED.contains(&s.id) && k == s.default {
                return None;
            }
            Some((i, Combo::parse(&k)?))
        })
        .collect()
}

/// The modifiers and the virtual key Windows wants for a combination.
pub fn hotkey(c: &Combo) -> Option<(u32, u32)> {
    const ALT: u32 = 1;
    const CTRL: u32 = 2;
    const SHIFT: u32 = 4;
    const WIN: u32 = 8;
    /// Holding the keys does not repeat.
    const NO_REPEAT: u32 = 0x4000;
    let lower = c.key.to_ascii_lowercase();
    let k = c.key.as_str();
    let vk = match lower.as_str() {
        _ if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => k.as_bytes()[0].to_ascii_uppercase() as u32,
        _ if k.starts_with('F') && k.len() > 1 && k[1..].bytes().all(|b| b.is_ascii_digit()) => match k[1..].parse::<u32>() {
            Ok(n @ 1..=24) => 0x6F + n,
            _ => return None,
        },
        "space" => 0x20,
        "enter" => 0x0D,
        "home" => 0x24,
        "end" => 0x23,
        "insert" => 0x2D,
        "delete" => 0x2E,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        _ => return None,
    };
    let mods = [(c.alt, ALT), (c.ctrl, CTRL), (c.shift, SHIFT), (c.win, WIN)].iter().filter(|m| m.0).fold(NO_REPEAT, |a, m| a | m.1);
    Some((mods, vk))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hook_lets_go_of_what_was_moved_or_cleared() {
        let mut c = Config::default();
        assert_eq!(hook_off(&c), 0);
        let only_mic: Vec<_> = hotkeys(&c).iter().map(|(i, _)| ALL[*i].id).collect();
        assert_eq!(only_mic, ["mic.mute"], "by default only the microphone key is registered");
        c.mic.key = false;
        assert!(hotkeys(&c).is_empty(), "with the microphone key off nothing is registered");
        clear(&mut c, "start");
        assert!(record(&mut c, "quick", "Ctrl+Alt+Q"));
        assert_eq!(hook_off(&c), 1 | 1 << 3);
        let keys = hotkeys(&c);
        assert_eq!(keys.len(), 1);
        assert_eq!(ALL[keys[0].0].id, "quick");
        assert_eq!(hotkey(&keys[0].1), Some((0x4000 | 1 | 2, 0x51)));
        // Island actions need keys of their own.
        assert!(record(&mut c, "island.play", "Ctrl+Alt+F9"));
        assert!(hotkeys(&c).iter().any(|(i, k)| ALL[*i].id == "island.play" && hotkey(k) == Some((0x4003, 0x78))));
        // With the Windows key switched off, what depends on it is not registered either.
        c.general.win_key = false;
        assert!(!hotkeys(&c).iter().any(|(i, _)| ALL[*i].id == "quick"));
    }
    #[test]
    fn the_microphone_key_to_keys_and_back() {
        let c = Config::default();
        let k = current(&c, "mic.mute").unwrap();
        assert_eq!(k, "Ctrl+Alt+M");
        let combo = Combo::parse(&k).unwrap();
        assert_eq!(hotkey(&combo), Some((0x4000 | 1 | 2, 0x4D)));
        assert_eq!(combo.to_string(), k, "and back to the same text");
        for text in ["Ctrl+Shift+F12", "Win+Alt+Space", "Alt+Insert", "Ctrl+Alt+0"] {
            let c = Combo::parse(text).unwrap();
            assert!(hotkey(&c).is_some(), "{text}");
            assert_eq!(Combo::parse(&c.to_string()), Some(c));
        }
    }
    #[test]
    fn recorded_names_become_keys() {
        for (k, vk) in [("Win+Shift+7", 0x37), ("Ctrl+Space", 0x20), ("F5", 0x74), ("Alt+PageDown", 0x22), ("Ctrl+Alt+Right", 0x27)] {
            assert_eq!(hotkey(&Combo::parse(k).unwrap()).map(|h| h.1), Some(vk), "{k}");
        }
    }
    #[test]
    fn keys_are_written_one_way() {
        assert_eq!(Combo::parse("shift+win+s").unwrap().to_string(), "Win+Shift+S");
        assert_eq!(Combo::parse("Ctrl + Alt + f5").unwrap().to_string(), "Ctrl+Alt+F5");
        assert_eq!(Combo::parse("F8").unwrap().to_string(), "F8");
        assert_eq!(Combo::parse("Win").unwrap().to_string(), "Win");
        for bad in ["", "A", "Shift+A", "Ctrl+A+B", "Ctrl"] {
            assert!(Combo::parse(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn ids_are_unique_and_defaults_parse() {
        let mut seen = std::collections::HashSet::new();
        for s in ALL {
            assert!(seen.insert(s.id), "{}", s.id);
            assert!(s.default.is_empty() || s.local || Combo::parse(s.default).is_some(), "{}", s.id);
            assert!(s.needs.is_empty() || crate::features::find(s.needs).is_some(), "{}", s.id);
            assert!(s.desc.len() >= 20, "{}", s.id);
        }
    }
    #[test]
    fn record_clear_reset() {
        let mut c = Config::default();
        assert_eq!(current(&c, "clips").as_deref(), Some("Win+V"));
        assert!(record(&mut c, "clips", "ctrl+shift+v"));
        assert_eq!(current(&c, "clips").as_deref(), Some("Ctrl+Shift+V"));
        clear(&mut c, "clips");
        assert_eq!(current(&c, "clips"), None);
        reset(&mut c, "clips");
        assert!(!changed(&c, "clips"));
        assert!(!record(&mut c, "apps", "Win+Q"), "a family cannot be recorded");
        assert!(record(&mut c, "island.play", "Ctrl+Alt+P"));
        clear(&mut c, "island.play");
        assert!(!c.keys.contains_key("island.play"), "no default, nothing to remember");
        // It survives the file.
        assert!(record(&mut c, "island.next", "Ctrl+Alt+N"));
        let back = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!(current(&back, "island.next").as_deref(), Some("Ctrl+Alt+N"));
    }
    #[test]
    fn clashes_are_found() {
        let mut c = Config::default();
        assert!(clashes(&c).is_empty());
        record(&mut c, "island.open", "Win+A");
        assert_eq!(clashes(&c), [("quick", "island.open")]);
        assert!(windows_owns("win+l") && !windows_owns("Ctrl+Alt+P"));
    }
}
