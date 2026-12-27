//! The file shelf on the island (P6, P7): what was dropped there, what Windows saved as a screenshot or a
//! recording, and what came from the phone. Only paths are kept, sealed like the clipboard history.
use crate::app::{file, App};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::home::{SHELF, SHELF_ALL};
use crate::views::topic;
use smooth_core::config::CardTab;
use smooth_core::i18n::tr;
use smooth_core::shelf::{Shelf, Thing};
use smooth_core::vault;
use smooth_platform::{clipboard, secret::Dpapi, util};

const FILE: &str = "shelf.sealed";

/// The shelf as it was left, if it is to be kept.
pub fn load_shelf() -> Shelf {
    vault::read(&file(FILE), &Dpapi).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
/// Write it, or remove the file when it is not to be kept.
pub fn save_shelf(s: &Shelf, keep: bool) -> bool {
    let f = file(FILE);
    if keep {
        serde_json::to_vec(s).is_ok_and(|b| vault::write(&f, &Dpapi, &b).is_ok())
    } else {
        std::fs::remove_file(&f).is_ok() || !f.exists()
    }
}

impl App {
    pub fn shelf_on(&self) -> bool {
        smooth_core::features::effective(&self.st.cfg, "panels.files")
    }
    /// Something was put on or taken off the shelf.
    pub fn shelf_changed(&mut self) {
        self.unsaved.shelf = true;
        self.after(crate::app::Tick::Save, 500);
        self.look_shelf();
        self.phone_sync();
        self.dirty |= topic::LISTS | topic::VIEW;
    }
    /// Which files are gone, asked on another thread: a path on a network drive can keep Windows busy.
    pub fn look_shelf(&mut self) {
        let paths: Vec<(u32, String)> = self.st.shelf.items.iter().filter_map(|i| Some((i.id, i.path()?.to_string()))).collect();
        if paths.is_empty() {
            self.st.shelf_gone.clear();
            return;
        }
        let link = self.link.clone();
        util::thread("shelf", move || {
            let gone = paths.into_iter().filter(|(_, p)| !std::path::Path::new(p).exists()).map(|(id, _)| id).collect();
            link.send(Msg::ShelfGone(gone));
        });
    }
    pub fn shelf_gone(&mut self, gone: Vec<u32>) {
        let gone = gone.into_iter().collect();
        if gone != self.st.shelf_gone {
            self.st.shelf_gone = gone;
            self.dirty |= topic::LISTS | topic::VIEW;
        }
    }
    /// Put things on the shelf and show them there.
    pub fn shelve(&mut self, files: Vec<String>, text: Option<String>) {
        if self.st.shelf.drop_in(&files, text.as_deref(), util::now()).is_empty() {
            return;
        }
        self.show_shelf();
        self.shelf_changed();
    }
    /// The open island turns to the Files tab, when it is open.
    pub fn show_shelf(&mut self) {
        if self.st.alone() {
            if self.panel() == Some(&What::Home) {
                self.card_to(CardTab::Files);
            }
        } else {
            self.st.tab = Tab::Files;
        }
        self.dirty |= topic::VIEW;
    }
    /// Windows saved a screenshot or a recording (P7).
    pub fn captured(&mut self, paths: Vec<String>) {
        if !self.shelf_on() || !self.st.cfg.shelf.shots {
            return;
        }
        let now = util::now();
        for p in paths {
            let from = smooth_core::shelf::capture(&p);
            self.st.shelf.add(Thing::File(p), now, from);
        }
        self.shelf_changed();
    }
    pub fn shelf_act(&mut self, a: Act) {
        match a {
            Act::ShelfOpen(id) => {
                let Some(i) = self.st.shelf.get(id) else { return };
                let target = match &i.thing {
                    Thing::File(p) | Thing::Link(p) => p.clone(),
                    // A text has nowhere to open; it is copied instead.
                    Thing::Text(_) => return self.shelf_act(Act::ShelfCopy(id)),
                };
                self.act(Act::Url(target), self.keyboard());
            }
            Act::ShelfReveal(id) => {
                if let Some(p) = self.st.shelf.get(id).and_then(|i| i.path()).map(str::to_string) {
                    self.act(Act::Reveal(p), self.keyboard());
                }
            }
            Act::ShelfCopy(id) => {
                let Some(i) = self.st.shelf.get(id) else { return };
                let c = match &i.thing {
                    Thing::File(p) => clipboard::Clip::Files(vec![p.clone()]),
                    Thing::Link(t) | Thing::Text(t) => clipboard::Clip::Text(t.clone()),
                };
                if self.run.hands_off || clipboard::write(self.link_host(), &c) {
                    self.say(tr("Copied"), "");
                }
            }
            Act::ShelfRemove(id) => {
                if self.st.shelf.remove(id) {
                    self.shelf_changed();
                }
            }
            Act::ShelfClear => {
                self.st.shelf.clear();
                self.shelf_changed();
            }
            _ => {}
        }
    }

    /// What a press on the shelf takes out: one thing, or every file there.
    pub fn shelf_load(&self, id: u64) -> Option<(crate::take::Load, smooth_core::stash::StashItem)> {
        use crate::take::Load;
        use smooth_core::stash::{StashItem, StashKind};
        let gone = &self.st.shelf_gone;
        let (load, kind) = if id == SHELF_ALL {
            let files: Vec<String> = self.st.shelf.items.iter().filter(|i| !gone.contains(&i.id)).filter_map(|i| i.path().map(str::to_string)).collect();
            if files.is_empty() {
                return None;
            }
            (Load::Files(files.clone()), StashKind::Files(files))
        } else {
            let i = self.st.shelf.get((id & !SHELF) as u32)?;
            match &i.thing {
                Thing::File(p) => (Load::Files(vec![p.clone()]), StashKind::Files(vec![p.clone()])),
                Thing::Link(t) | Thing::Text(t) => (Load::Text(t.clone()), StashKind::Text(t.clone())),
            }
        };
        // Drawn on the pointer like a thing of the clipboard history.
        Some((load, StashItem { id, at: 0, pinned: false, kind, picture: None }))
    }

    /// The shelf is switched on or off, kept or not; and the folders of captures are watched while wanted.
    pub fn shelf_services(&mut self) {
        let on = self.shelf_on();
        if on && !self.shelf_loaded {
            self.shelf_loaded = true;
            if self.st.cfg.shelf.keep {
                self.st.shelf = load_shelf();
                self.look_shelf();
            }
        }
        let watch = on && self.st.cfg.shelf.shots;
        if watch != self.to.captures.is_some() {
            self.to.captures = if watch { smooth_platform::downloads::watch_captures(self.link.post(Msg::Captured)) } else { None };
        }
    }
    /// The end: an unkept shelf is emptied, and its file goes.
    pub fn leave_shelf(&mut self) {
        if self.shelf_loaded && !self.st.cfg.shelf.keep {
            self.st.shelf.clear();
            self.unsaved.shelf = true;
        }
    }
    /// Thumbnails of the shelf are let go while it is not seen.
    pub fn shelf_seen(&self) -> bool {
        self.panel() == Some(&What::Home) && if self.st.alone() { crate::views::home::card_tab(&self.st) == Some(CardTab::Files) } else { self.st.tab == Tab::Files }
    }
}
