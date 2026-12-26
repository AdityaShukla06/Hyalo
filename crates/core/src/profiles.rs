//! Named sets of settings, and a copy of all settings in one readable file.
//!
//! A profile holds settings only: to-dos, notes, pins, the clipboard and accounts stay as they are when one is
//! used. Neither a profile nor a copy ever holds a password, a token or a saved key.
use crate::config::Config;
use crate::features;
use serde::{Deserialize, Serialize};

/// The version of the copy's format. A copy from a newer one is refused.
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiles {
    pub list: Vec<Profile>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub settings: Config,
}

/// What can hold a secret: private calendar addresses carry a key in them, and so may addresses of limits.
fn strip_secrets(c: &mut Config) {
    c.feeds.calendars.clear();
    c.ai.sources.retain(|s| !s.starts_with("http"));
}
fn keep_secrets(from: &Config, into: &mut Config) {
    into.feeds.calendars = from.feeds.calendars.clone();
    let own: Vec<String> = from.ai.sources.iter().filter(|s| s.starts_with("http")).cloned().collect();
    into.ai.sources.extend(own);
    into.ai.sources.dedup();
}
/// What is the user's, not a setting: it stays as it is when a profile is used.
fn keep_data(from: &Config, into: &mut Config) {
    into.bar.pins = from.bar.pins.clone();
    into.bar.start_pins = from.bar.start_pins.clone();
    into.bar.tray_pins = from.bar.tray_pins.clone();
    into.bar.icons = from.bar.icons.clone();
    into.ai.accounts = from.ai.accounts.clone();
    into.ai.sources = from.ai.sources.clone();
    into.feeds.github = from.feeds.github.clone();
    into.general.name = from.general.name.clone();
    into.general.welcomed = from.general.welcomed;
    into.general.last_page = from.general.last_page.clone();
    into.general.autostart = from.general.autostart;
    keep_secrets(from, into);
}

impl Profiles {
    pub fn to_text(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
    /// Profiles that cannot be read are none.
    pub fn from_text(t: &str) -> Profiles {
        toml::from_str(t).unwrap_or_default()
    }
    pub fn find(&self, name: &str) -> Option<&Profile> {
        self.list.iter().find(|p| p.name == name)
    }
    /// Keep the current settings under a name, replacing one of the same name.
    pub fn save(&mut self, name: &str, c: &Config) {
        let mut settings = c.clone();
        strip_secrets(&mut settings);
        keep_data(&Config::default(), &mut settings);
        let p = Profile { name: name.trim().to_string(), settings };
        match self.list.iter_mut().find(|x| x.name == p.name) {
            Some(x) => *x = p,
            None => self.list.push(p),
        }
    }
    pub fn rename(&mut self, from: &str, to: &str) -> bool {
        let to = to.trim();
        if to.is_empty() || self.find(to).is_some() {
            return false;
        }
        match self.list.iter_mut().find(|p| p.name == from) {
            Some(p) => {
                p.name = to.to_string();
                true
            }
            None => false,
        }
    }
    pub fn delete(&mut self, name: &str) {
        self.list.retain(|p| p.name != name);
    }
    /// A copy under a free name: "Work 2", "Work 3"…
    pub fn copy(&mut self, name: &str) -> Option<String> {
        let p = self.find(name)?.clone();
        let new = (2..).map(|n| format!("{name} {n}")).find(|n| self.find(n).is_none())?;
        self.list.push(Profile { name: new.clone(), ..p });
        Some(new)
    }
    /// The settings after using a profile; what is the user's stays.
    pub fn using(&self, name: &str, now: &Config) -> Option<Config> {
        let mut c = self.find(name)?.settings.clone();
        keep_data(now, &mut c);
        c.repair();
        Some(c)
    }
}

/// How many settings would change.
pub fn count(now: &Config, then: &Config) -> usize {
    features::changes(now, then).len()
}

#[derive(Serialize, Deserialize)]
struct Header {
    format: u32,
    version: String,
}
#[derive(Serialize)]
struct Copy<'a> {
    hyalo: Header,
    settings: &'a Config,
}

/// All settings, rules and lists as one readable file.
pub fn backup(c: &Config, version: &str) -> String {
    let mut settings = c.clone();
    strip_secrets(&mut settings);
    let body = toml::to_string_pretty(&Copy { hyalo: Header { format: FORMAT, version: version.into() }, settings: &settings }).unwrap_or_default();
    format!("# {} settings. Passwords, tokens and saved keys are never in this file.\n{body}", crate::APP)
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    /// Not a copy of ours.
    NotOurs,
    /// From a newer version, which may mean things this one does not know.
    Newer(String),
}

/// Read a copy. The secrets of `now` are kept, since a copy has none.
pub fn restore(text: &str, now: &Config) -> Result<Config, Refused> {
    let t: toml::Table = text.parse().map_err(|_| Refused::NotOurs)?;
    let h: Header = t.get("hyalo").cloned().and_then(|h| h.try_into().ok()).ok_or(Refused::NotOurs)?;
    if h.format > FORMAT {
        return Err(Refused::Newer(h.version));
    }
    let settings = t.get("settings").and_then(|s| s.as_table()).ok_or(Refused::NotOurs)?;
    // Read the way the config file is read: one bad value costs one value.
    let mut c = Config::parse(&toml::to_string(settings).map_err(|_| Refused::NotOurs)?);
    keep_secrets(now, &mut c);
    c.repair();
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Theme;

    fn mine() -> Config {
        let mut c = Config::default();
        c.feeds.calendars = vec!["https://calendar.example/private/secret-key/basic.ics".into()];
        c.ai.sources = vec!["C:\\limits.json".into(), "https://limits.example/?token=abc".into()];
        c.bar.pins = Some(vec!["app".into()]);
        c.general.name = "Ola".into();
        c
    }

    #[test]
    fn a_profile_holds_settings_not_data() {
        let mut ps = Profiles::default();
        let mut c = mine();
        c.look.theme = Theme::Light;
        ps.save("Evening", &c);
        let saved = &ps.find("Evening").unwrap().settings;
        assert!(saved.feeds.calendars.is_empty() && saved.bar.pins.is_none() && saved.general.name.is_empty());
        assert!(!toml::to_string(&ps).unwrap().contains("secret-key"));
        // Use it from somewhere else: the data there stays.
        let mut other = mine();
        other.bar.pins = Some(vec!["other".into()]);
        other.look.surface = "steel".into();
        assert_eq!(count(&other, &ps.using("Evening", &other).unwrap()), 2);
        let after = ps.using("Evening", &other).unwrap();
        assert_eq!((after.look.theme, after.look.surface.as_str()), (Theme::Light, "frosted"));
        assert_eq!(after.bar.pins, other.bar.pins);
        assert_eq!(after.feeds.calendars, other.feeds.calendars);
    }

    #[test]
    fn rename_copy_delete() {
        let mut ps = Profiles::default();
        ps.save("Work", &Config::default());
        ps.save("Home", &Config::default());
        assert!(!ps.rename("Work", "Home"), "the name is taken");
        assert!(ps.rename("Work", "Office"));
        assert_eq!(ps.copy("Office").as_deref(), Some("Office 2"));
        assert_eq!(ps.copy("Office").as_deref(), Some("Office 3"));
        ps.delete("Office 2");
        assert_eq!(ps.list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Office", "Home", "Office 3"]);
        ps.save("Home", &mine());
        assert_eq!(ps.list.len(), 3, "the same name replaces");
    }

    #[test]
    fn a_copy_goes_and_comes_back_without_secrets() {
        let mut c = mine();
        c.look.tint = 0.4;
        c.keys.insert("island.play".into(), "Ctrl+Alt+P".into());
        let text = backup(&c, "0.5.0");
        assert!(text.starts_with('#') && !text.contains("secret-key") && !text.contains("token=abc"));
        assert!(text.contains("limits.json"), "files are not secrets");
        let mut fresh = Config::default();
        fresh.feeds.calendars = vec!["https://mine.example/x.ics".into()];
        let back = restore(&text, &fresh).unwrap();
        assert_eq!((back.look.tint, back.keys.get("island.play").map(|s| s.as_str())), (0.4, Some("Ctrl+Alt+P")));
        assert_eq!(back.feeds.calendars, fresh.feeds.calendars, "the secrets here stay");
        assert_eq!(back.bar.pins, c.bar.pins, "a copy holds lists too");
    }

    #[test]
    fn strange_files_are_refused_politely() {
        assert_eq!(restore("not toml [", &Config::default()), Err(Refused::NotOurs));
        assert_eq!(restore("[look]\ntint = 0.5\n", &Config::default()), Err(Refused::NotOurs));
        let newer = "[hyalo]\nformat = 9\nversion = \"3.0.0\"\n[settings]\n";
        assert_eq!(restore(newer, &Config::default()), Err(Refused::Newer("3.0.0".into())));
        let odd = "[hyalo]\nformat = 1\nversion = \"0.5.0\"\n[settings.look]\ntint = \"lots\"\ntheme = \"light\"\n";
        let c = restore(odd, &Config::default()).unwrap();
        assert_eq!((c.look.theme, c.look.tint), (Theme::Light, 0.62));
    }
}
