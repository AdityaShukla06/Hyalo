//! What the settings window asks for: values of the registry, profiles, copies and shortcuts.
use crate::app::{file, App};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use smooth_core::config::{Config, Tier};
use smooth_core::edit::TextBox;
use smooth_core::features::{self as reg, Kind, Value};
use smooth_core::i18n::tr;
use smooth_core::modes;
use smooth_core::profiles::{self, Refused};
use smooth_core::shortcuts;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

impl App {
    pub fn prefs(&mut self, a: Act) {
        self.st.said = None;
        match a {
            Act::Feature("general.tier", v) => {
                let t = match v {
                    Value::Pick(s) if s == "lite" => Tier::Lite,
                    Value::Pick(s) if s == "full" => Tier::Full,
                    _ => Tier::Balanced,
                };
                // First what will change, then the change.
                self.st.level = Some(t);
            }
            Act::Level(t) => {
                self.st.level = None;
                if let Some(t) = t {
                    self.wholesale(|c| modes::choose(c, t));
                }
            }
            Act::LiteOnBattery(yes) => {
                self.st.saving.declined = !yes;
                self.lite_on_battery(false);
            }
            Act::UsageReport => {
                if self.copy(&crate::views::resources::report(&self.st)) {
                    self.st.said = Some(tr("Copied. It has no names, paths or window titles in it.").into());
                }
            }
            Act::Feature("general.autostart", Value::Bool(on)) => self.act_autostart(on),
            // Lyrics go online: asked once, before the first request.
            Act::Feature("island.lyrics", Value::Bool(true)) if !self.st.cfg.music.lyrics_agreed => {
                self.st.lyrics_asking = true;
                self.dirty |= topic::VIEW;
            }
            Act::Feature(id, v) => self.set(|c| {
                reg::set(c, id, &v);
            }),
            Act::Mark(p, id) => {
                self.st.drafts.insert(Field::Settings, TextBox::default());
                self.st.mark = Some(id);
                self.open(What::Settings(p), None, None);
                self.reveal_window = true;
                self.dirty |= topic::VIEW;
            }
            Act::AllOff => self.wholesale(reg::all_off),
            Act::Defaults => self.wholesale(|c| reg::apply_tier(c, Tier::Balanced)),
            Act::Undo => {
                if let Some((old, _)) = self.st.undo.take() {
                    self.set(|c| *c = old);
                }
            }
            Act::Profile(p) => self.profile(p),
            Act::Backup => self.backup(),
            Act::AddVideo => {
                let link = self.link.clone();
                smooth_platform::util::thread("pick", move || {
                    let v = crate::pick::videos();
                    if !v.is_empty() {
                        link.send(Msg::AddVideos(v));
                    }
                });
            }
            Act::ClipIgnoreFromFile => {
                let link = self.link.clone();
                smooth_platform::util::thread("pick", move || {
                    if let Some(p) = crate::pick::program() {
                        link.send(Msg::ClipIgnore(p));
                    }
                });
            }
            Act::StashWipe => {
                self.stash_wipe();
                self.dirty |= topic::VIEW;
            }
            Act::DotIgnoreFromFile => {
                let link = self.link.clone();
                smooth_platform::util::thread("pick", move || {
                    if let Some(p) = crate::pick::program() {
                        link.send(Msg::DotIgnore(p));
                    }
                });
            }
            Act::RuleFromFile => {
                let link = self.link.clone();
                smooth_platform::util::thread("pick", move || {
                    if let Some(p) = crate::pick::program() {
                        link.send(Msg::RuleApp(p));
                    }
                });
            }
            Act::Restore => {
                let link = self.link.clone();
                smooth_platform::util::thread("pick", move || {
                    if let Some(p) = crate::pick::settings_file() {
                        link.send(Msg::RestoreFrom(p));
                    }
                });
            }
            Act::Restoring(yes) => {
                if let Some((new, _)) = self.st.restoring.take().filter(|_| yes) {
                    // Whatever happens, the settings of before are not lost.
                    let _ = self.st.mine().save(&file("config.before-restore.toml"));
                    self.wholesale(|c| *c = new);
                }
            }
            Act::Record(id) => self.st.recording = id,
            Act::ClearKey(id) => self.set(|c| shortcuts::clear(c, id)),
            Act::ResetKey(id) => self.set(|c| shortcuts::reset(c, id)),
            _ => {}
        }
        self.dirty |= topic::VIEW;
    }

    pub fn act_autostart(&mut self, on: bool) {
        if let Err(e) = crate::install::set_autostart(on) {
            self.say(tr("That did not work"), &e.message());
        }
        self.st.autostart = crate::install::autostart();
        let now = self.st.autostart;
        self.set(|c| c.general.autostart = now);
        self.dirty |= topic::VIEW;
    }

    /// Change many settings at once, and offer to take it back.
    fn wholesale(&mut self, f: impl FnOnce(&mut Config)) {
        let was = self.st.mine().clone();
        let mut new = was.clone();
        f(&mut new);
        let n = profiles::count(&was, &new);
        self.st.undo = (n > 0).then_some((was, n));
        if n == 0 {
            self.st.said = Some(tr("Nothing changed.").into());
        }
        self.set(|c| *c = new);
    }

    fn profile(&mut self, p: Prof) {
        let name = self.st.draft(Field::Profile).trim().to_string();
        match p {
            Prof::Save if !name.is_empty() => {
                let own = self.st.mine().clone();
                self.st.profiles.save(&name, &own);
                self.st.drafts.insert(Field::Profile, TextBox::default());
                self.st.said = Some(format!("{} “{name}”.", tr("Saved as")));
            }
            Prof::Save => {}
            Prof::Use(n) => {
                if let Some(c) = self.st.profiles.using(&n, self.st.mine()) {
                    self.wholesale(|x| *x = c);
                }
            }
            Prof::Copy(n) => drop(self.st.profiles.copy(&n)),
            Prof::Delete(n) => self.st.profiles.delete(&n),
            Prof::Rename(n) => {
                if self.st.profiles.rename(&n, &name) {
                    self.st.drafts.insert(Field::Profile, TextBox::default());
                } else {
                    self.st.said = Some(tr("A profile of that name is there already.").into());
                }
            }
        }
        let _ = smooth_core::store::write_atomic(&file("profiles.toml"), self.st.profiles.to_text().as_bytes());
        self.dirty |= topic::VIEW;
    }

    fn backup(&mut self) {
        let dir = std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Documents")).filter(|p| p.is_dir()).unwrap_or_else(smooth_platform::util::data_dir);
        let day = smooth_core::date::Date::of(self.st.now);
        let path = dir.join(format!("{} settings {:04}-{:02}-{:02}.toml", smooth_core::APP, day.y, day.m, day.d));
        let text = profiles::backup(self.st.mine(), env!("CARGO_PKG_VERSION"));
        match smooth_core::store::write_atomic(&path, text.as_bytes()) {
            Ok(()) => {
                self.st.said = Some(format!("{} {}", tr("Saved to"), path.display()));
                smooth_platform::util::reveal(&path.to_string_lossy());
            }
            Err(e) => self.st.said = Some(format!("{}: {e}", tr("That did not work"))),
        }
    }

    /// A copy was chosen: read it and ask.
    pub fn restore_from(&mut self, path: String) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        match profiles::restore(&text, self.st.mine()) {
            Ok(c) => {
                let n = profiles::count(self.st.mine(), &c);
                self.st.restoring = Some((c, n));
            }
            Err(Refused::NotOurs) => self.st.said = Some(tr("This file is not a copy of these settings.").into()),
            Err(Refused::Newer(v)) => self.st.said = Some(tr("This copy comes from version {}, which is newer. Update first, then restore it.").replace("{}", &v)),
        }
        self.dirty |= topic::VIEW;
    }

    pub fn load_profiles(&mut self) {
        self.st.profiles = smooth_core::store::read(&file("profiles.toml")).map(|t| profiles::Profiles::from_text(&t)).unwrap_or_default();
    }

    /// A slider of the registry moved to `v`, 0 to 1.
    pub fn slide_feature(&mut self, id: &'static str, v: f32) {
        let Some(f) = reg::find(id) else { return };
        let Kind::Slider { min, max, step, .. } = f.kind else { return };
        let x = (min + (max - min) * v.clamp(0.0, 1.0)) / step;
        let x = (x.round() * step).clamp(min, max);
        self.set(|c| {
            reg::set(c, id, &Value::Num(x));
        });
    }

    /// A key while a shortcut waits for its keys. Returns whether it was taken.
    pub fn record_key(&mut self, k: VIRTUAL_KEY) -> bool {
        let Some(id) = self.st.recording else { return false };
        let held = |v| crate::win::held(v);
        let name = match k {
            VK_ESCAPE => {
                self.st.recording = None;
                self.dirty |= topic::VIEW;
                return true;
            }
            VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN | VK_LSHIFT | VK_RSHIFT | VK_LCONTROL | VK_RCONTROL | VK_LMENU | VK_RMENU => return true,
            VIRTUAL_KEY(c @ 0x30..=0x39) | VIRTUAL_KEY(c @ 0x41..=0x5A) => (c as u8 as char).to_string(),
            VIRTUAL_KEY(c @ 0x70..=0x87) => format!("F{}", c - 0x6F),
            VK_SPACE => "Space".into(),
            VK_RETURN => "Enter".into(),
            VK_HOME => "Home".into(),
            VK_END => "End".into(),
            VK_INSERT => "Insert".into(),
            VK_DELETE => "Delete".into(),
            VK_PRIOR => "PageUp".into(),
            VK_NEXT => "PageDown".into(),
            VK_UP => "Up".into(),
            VK_DOWN => "Down".into(),
            VK_LEFT => "Left".into(),
            VK_RIGHT => "Right".into(),
            _ => return true,
        };
        let mut keys = vec![];
        for (on, m) in [(held(VK_LWIN) || held(VK_RWIN), "Win"), (held(VK_CONTROL), "Ctrl"), (held(VK_MENU), "Alt"), (held(VK_SHIFT), "Shift")] {
            if on {
                keys.push(m.to_string());
            }
        }
        keys.push(name);
        let keys = keys.join("+");
        let mut ok = false;
        self.set(|c| ok = shortcuts::record(c, id, &keys));
        if ok {
            self.st.recording = None;
        } else {
            self.st.said = Some(format!("{} {keys}. {}", tr("Cannot use"), tr("Use Ctrl, Alt or Win with a key, or a function key alone.")));
        }
        self.dirty |= topic::VIEW;
        true
    }
}
