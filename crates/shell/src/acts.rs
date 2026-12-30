//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{grows_from, panel_owner, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{quickadd, Rect};
use smooth_platform::{apps, audio, clipboard, media, net, notify, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

/// Whether an entry of a menu is done at once, without a window or a panel that would want the keyboard.
fn brings_nothing(a: &Act) -> bool {
    matches!(
        a,
        Act::None
            | Act::Pin(_)
            | Act::Unpin(_)
            | Act::StartPin(..)
            | Act::ResetIcon(_)
            | Act::HideApp(_)
            | Act::CloseApp(_)
            | Act::EndTask(_)
            | Act::EndProcess(_)
            | Act::Set(_)
            | Act::RestartExplorer
    )
}

impl App {
    /// Show another tab of the open card; its content comes in from the side the tab is on.
    pub fn card_to(&mut self, t: smooth_core::config::CardTab) {
        let tabs = crate::views::home::card_tabs(&self.st);
        let (from, to) = (crate::views::home::card_tab(&self.st).and_then(|f| tabs.iter().position(|x| *x == f)), tabs.iter().position(|x| *x == t));
        let (Some(from), Some(to)) = (from, to) else { return };
        if from == to {
            return;
        }
        self.set_field(None);
        self.st.slide = if to > from { 1 } else { -1 };
        if let Some(l) = crate::views::home::list_of(t) {
            self.st.tab = l;
        }
        // Remembered, also after a restart.
        self.set(|c| c.island.last_tab = t);
        self.dirty |= topic::VIEW;
    }
    /// The bell on the bar and Win+N: the island on its notifications, or closed when it shows them already.
    pub fn bell(&mut self, at: At) {
        use smooth_core::config::CardTab;
        let alone = self.st.alone();
        let on_notes = if alone { crate::views::home::card_tab(&self.st) == Some(CardTab::Notes) } else { self.st.tab == Tab::Notes };
        if self.panel() == Some(&What::Home) && on_notes {
            self.close(true);
            return;
        }
        if self.panel() != Some(&What::Home) {
            self.open(What::Home, Some(at.monitor), None);
        }
        if alone {
            self.card_to(CardTab::Notes);
        }
        self.st.tab = Tab::Notes;
        self.dirty |= topic::VIEW;
    }
    /// The keyboard language `step` places on, for the window in front.
    pub fn next_lang(&mut self, step: i32) {
        let hkls: Vec<isize> = self.st.langs.iter().map(|l| l.hkl).collect();
        let now = self.st.langs.iter().find(|l| l.on).map_or(0, |l| l.hkl);
        if let Some(h) = smooth_core::taskbar::next_lang(&hkls, now, step) {
            self.lang_to(h);
        }
    }
    pub fn lang_to(&mut self, hkl: isize) {
        smooth_platform::lang::switch(hkl);
        // The window answers when it gets to it; show the choice now, and look again shortly.
        for l in &mut self.st.langs {
            l.on = l.hkl == hkl;
        }
        self.dirty |= topic::LANG;
        self.after(Tick::Lang, 250);
    }
    /// The tab beside the one shown, `by` places on, without wrapping round.
    pub fn card_step(&mut self, by: i32) {
        let tabs = crate::views::home::card_tabs(&self.st);
        let Some(now) = crate::views::home::card_tab(&self.st).and_then(|f| tabs.iter().position(|x| *x == f)) else { return };
        let to = (now as i32 + by).clamp(0, tabs.len() as i32 - 1) as usize;
        self.card_to(tabs[to]);
    }
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        let chosen = at.slot == Slot::Menu;
        if chosen {
            self.close_menu();
        }
        let done = chosen && brings_nothing(&a);
        match a {
            Act::None | Act::Slide(_) => {}
            a @ (Act::Feature(..)
            | Act::Mark(..)
            | Act::AllOff
            | Act::Level(_)
            | Act::LiteOnBattery(_)
            | Act::UsageReport
            | Act::Defaults
            | Act::Profile(_)
            | Act::Undo
            | Act::Backup
            | Act::Restore
            | Act::AddVideo
            | Act::RuleFromFile
            | Act::DotIgnoreFromFile
            | Act::ClipIgnoreFromFile
            | Act::StashWipe
            | Act::Restoring(_)
            | Act::Record(_)
            | Act::ClearKey(_)
            | Act::ResetKey(_)) => self.prefs(a),
            Act::Preview(p) => self.preview(p),
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i))) {
                    // The keyboard goes back to the same window, only later.
                    let before = self.before;
                    self.close(false);
                    self.before = before;
                }
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from = (self.st.cfg.bar.floating_panels && panel_owner(&self.st, &w).is_some() || matches!(w, What::Widget(smooth_core::config::Island::Apps))).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),

            Act::App(id) => self.app(&id, at.monitor, at.from),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false, at.monitor),
            Act::Admin(id) => self.launch(id, true, at.monitor),
            Act::NewWindow(id) => self.launch(id, false, at.monitor),
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id);
                }
                self.set(|c| c.bar.start_pins = Some(v));
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::CloseWindow(h) => {
                wins::close(h);
                if matches!(self.panel(), Some(What::Windows(_))) {
                    // It may ask whether to save first, so its picture stays until it is really gone.
                    self.after(Tick::Windows, 200);
                    return;
                }
                self.st.wins.retain(|x| x.hwnd != h);
                self.st.switch.retain(|x| *x != h);
                self.switch_all.retain(|x| *x != h);
                self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                self.dirty |= topic::ALL;
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                if let Some(m) = &self.to.media {
                    let _ = m.send(c);
                }
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerAdd(s) => {
                if let Some(t) = &mut self.st.timer {
                    let left = t.left().as_secs() as i64 + s;
                    if left <= 0 {
                        self.st.timer = None;
                    } else {
                        let d = Duration::from_secs(left as u64);
                        match &mut t.paused {
                            Some(p) => *p = d,
                            None => t.ends = Instant::now() + d,
                        }
                        t.total = t.total.max(left);
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerFor(m, focus) => self.timer(m.clamp(1, 600) * 60, focus),
            Act::DeskAdd(k) => self.desk_add(k, at.monitor),
            Act::Arrange(on) => self.arrange(on),
            Act::ArrangeUndo => self.desk_undo(),
            Act::PhotoPick(id, folder) => {
                let link = self.link.clone();
                smooth_platform::util::thread("pick", move || {
                    if let Some(p) = crate::pick::photo(folder) {
                        link.send(crate::jobs::Msg::Gadget(crate::gadgets::Got::Picked(id, p)));
                    }
                });
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Card(t) => self.card_to(t),
            Act::Pet => {
                let k = self.screens.iter().position(|s| s.m.id == at.monitor);
                if let Some(k) = k {
                    let _ = self.screens[k].with(&self.st, self.motion, Slot::Bar(smooth_core::config::Island::Pill), |cx, s| s.page.poke_pet(cx));
                }
            }
            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            a @ (Act::PhoneStart | Act::PhoneLetIn(..) | Act::PhoneSend(..)) => self.phone_act(a),
            a @ (Act::ShelfOpen(_) | Act::ShelfReveal(_) | Act::ShelfCopy(_) | Act::ShelfRemove(_) | Act::ShelfClear) => self.shelf_act(a),
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                self.st.untoast(|t| t.to == To::Thread(id.clone()));
                self.dirty |= topic::NOTES;
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::TileOpen(id) => self.tile_open(id, at),
            Act::TileLink(id) => self.tile_link(&id, at),
            Act::TileDismiss(id) => {
                self.st.tiles.board.dismiss(&id);
                self.tiles_changed();
            }
            Act::TilesClear => {
                self.st.tiles.board.dismiss_finished();
                self.tiles_changed();
            }
            Act::TileTest if self.tiles_pipe.is_some() && self.st.cfg.tiles.on => crate::tiles::test_tile(),
            Act::TileTest => self.say(tr("Live tiles are off"), tr("Switch them on first.")),
            Act::ToolConnect(t) => self.tool_connect(t),
            Act::ToolConnecting(yes) => self.tool_answer(yes),
            Act::ToolDisconnect(t) => self.tool_disconnect(t),
            Act::PathAsk => {
                self.st.tiles.path_asking = true;
                self.dirty |= topic::VIEW;
            }
            Act::PathAnswer(yes) => self.path_answer(yes),
            Act::PathRemove => self.path_remove(),
            Act::OwnAgentRemove(n) => {
                self.set(|c| c.tiles.own.retain(|x| *x != n));
                self.tiles_services();
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast().map(|t| &t.note)).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::HeardOpen(i) => {
                let Some(h) = self.st.history.dismiss(i) else { return };
                self.history_changed();
                match (h.link, h.id) {
                    (Some(l), _) => self.act(Act::Url(l), at),
                    (None, id) if id != 0 => self.act(Act::NoteOpen(id), at),
                    _ if !h.app.is_empty() => self.show(&h.app),
                    _ => {}
                }
            }
            Act::HeardDismiss(i) => {
                if let Some(h) = self.st.history.dismiss(i) {
                    if h.id != 0 {
                        self.dismiss(h.id);
                    }
                    self.history_changed();
                }
            }
            Act::HeardMute(i) => {
                let Some(app) = self.st.history.items.get(i).map(|h| h.app.clone()).filter(|a| !a.is_empty()) else { return };
                let a = app.clone();
                self.set(move |c| {
                    if !c.alerts.muted.contains(&a) {
                        c.alerts.muted.push(a);
                    }
                });
                self.st.history.forget_app(&app);
                self.st.untoast(|t| t.note.aumid == app);
                self.history_changed();
            }
            Act::NotesClear => {
                if let Some(n) = &self.to.notes {
                    let _ = n.send(notify::Cmd::Clear);
                }
                self.st.notes.clear();
                self.st.history.items.clear();
                self.history_changed();
                self.st.untoast(|_| true);
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + self.st.notice(Duration::from_millis(1800)), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(Field::Widget(n)) => self.widget_field(n),
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                self.dirty |= topic::NET;
            }
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                let _ = self.to.audio.send(audio::Cmd::Watch(self.st.mixer));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                self.st.mode = Some(m);
                jobs::schemes(&self.link, jobs::Scheme::Mode(m));
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                self.st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                jobs::schemes(&self.link, jobs::Scheme::Plan(id));
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) => {
                // A picture of the history opens from a plain copy that goes again after a while.
                let Some(u) = self.plain(&u, crate::clips::EDITING) else { return };
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    util::open(&u);
                });
            }
            // A picture of the history is sealed: it is saved in Pictures as a plain copy, and shown there.
            Act::Reveal(p) if smooth_core::vault::is_sealed(&p) => self.save_picture(&p),
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                util::thread("open", move || util::reveal(&p));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                // A town chosen by hand stays, wherever the PC goes.
                self.set(|c| {
                    c.weather.town = Some(t);
                    c.weather.auto = false;
                });
            }
            Act::Locate => {
                self.set(|c| c.weather.auto = true);
                self.locate();
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::Autostart(on) => self.act_autostart(on),
            Act::ClaudeSetup => {
                match crate::install::claude_setup() {
                    Ok(()) => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Err(e) => self.say(tr("That did not work"), &e),
                }
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::Install => {
                if let Err(e) = crate::install::begin() {
                    self.say(tr("That did not work"), &e.to_string());
                }
            }
            Act::Bell => self.bell(at),
            Act::GifPause => {
                self.st.barw.gif_paused ^= true;
                self.dirty |= topic::WIDGETS;
            }
            Act::EmptyBin => {
                // Windows may take a while over a full bin; the watch says when it is done.
                util::thread("bin", || {
                    smooth_platform::bin::empty();
                });
                self.after(crate::app::Tick::Bin, 1500);
            }
            Act::NextLang(step) => self.next_lang(step),
            Act::Lang(hkl) => self.lang_to(hkl),
            Act::MicToggle => {
                if let Some(m) = &self.mic {
                    let _ = m.send(smooth_platform::mic::Cmd::Toggle { all: self.st.cfg.mic.all });
                }
            }
            Act::LyricsWindow => self.toggle_lyrics(),
            Act::LyricsClear => {
                if let Some(j) = &self.lyrics_job {
                    let _ = j.send(crate::lyrics::Ask::Clear);
                } else {
                    let _ = std::fs::remove_dir_all(crate::lyrics::folder());
                }
                (self.st.sung, self.st.unsung, self.lyrics_told) = (None, None, None);
                self.st.said = Some(tr("Saved lyrics cleared").into());
                self.tell_lyrics();
                self.dirty |= topic::MEDIA | topic::VIEW;
            }
            Act::LyricsAllow(yes) => {
                self.st.lyrics_asking = false;
                if yes {
                    self.set(|c| (c.music.lyrics, c.music.lyrics_agreed) = (true, true));
                } else if !self.st.cfg.music.lyrics_agreed {
                    self.set(|c| c.music.lyrics = false);
                }
                self.dirty |= topic::VIEW;
            }
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
        if done {
            self.leave_menu();
        }
    }

    fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize, button: Rect) {
        use smooth_core::taskbar::Click;
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| wins::minimized(w[i]));
        let choosing = self.panel() == Some(&What::Windows(id.to_string())) && !self.soft;
        match smooth_core::taskbar::click(w.len(), front, away, self.st.cfg.bar.previews, choosing) {
            Click::Launch => self.launch(id.to_string(), false, monitor),
            Click::Minimize => {
                self.close(false);
                self.poke(id, Poke::Dip);
                let h = w[front.unwrap_or(0)];
                self.pour(h, monitor, button);
                wins::minimize(h);
            }
            Click::Activate(i) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(w[i]);
            }
            Click::Choose => {
                // The pictures stay until one is chosen, and the keyboard can go through them.
                let from = self.shown.panel.as_ref().filter(|p| p.what == What::Windows(id.to_string())).map(|p| p.from);
                self.open(What::Windows(id.to_string()), Some(monitor), from);
            }
        }
    }
    /// A window put away from the bar pours into its button, when that is on and Windows does not animate it
    /// itself. The pour starts before the window goes, so nothing is seen in between.
    pub fn pour(&mut self, h: isize, monitor: isize, button: Rect) -> usize {
        if !smooth_core::features::effective(&self.st.cfg, "bar.pour") || self.motion.reduced || wins::minimise_animated() {
            return 0;
        }
        let Some(s) = self.screens.iter_mut().find(|s| s.m.id == monitor) else { return 0 };
        let n = s.pour(&self.st, h, button);
        if n > 0 {
            self.after(Tick::Pour, 700);
        }
        n
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false, 0);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    /// Start an app on the screen it was asked from, as far as the app lets Windows place it.
    fn launch(&mut self, id: String, admin: bool, monitor: isize) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin, monitor);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            if let Some(n) = &self.to.notes {
                let _ = n.send(notify::Cmd::Remove(id));
            }
            self.st.notes.retain(|n| n.id != id);
        }
        self.st.untoast(|t| t.note.id == id);
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let x = screen.m.x + (at.x * screen.scale).round() as i32;
            let y = screen.m.y + (at.y * screen.scale).round() as i32;
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y);
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips => {}
            Field::Settings => {
                if let Some(f) = smooth_core::features::search(&text, tr).first() {
                    self.act(Act::Mark(f.page, f.id), self.keyboard());
                }
            }
            Field::Profile => self.prefs(Act::Profile(Prof::Save)),
            Field::OwnAgent => match smooth_core::tiles::agent_name(&text) {
                Some(n) if smooth_core::tiles::Tool::from_key(&n).is_some() || n == smooth_core::tiles::T3 => {
                    self.say(tr("That name is taken"), tr("Claude Code, Codex, Antigravity, Hermes and T3 Code are connected with their own buttons."))
                }
                Some(n) => {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.tiles.own.contains(&n) {
                            c.tiles.own.push(n)
                        }
                    });
                    self.tiles_services();
                }
                None => self.say(tr("Not a name that can be used"), tr("Letters, digits, - and _, at most 24.")),
            },
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                let Some(e) = quickadd::parse(&text, today) else { return };
                // On another day's page a day has to be named only to mean a different one.
                let day = if f == Field::Agenda && e.day == today { self.st.day } else { e.day };
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Name | Field::Font | Field::Accent | Field::Github => self.set_field(None),
            Field::Widget(n) => self.widget_submit(n),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => self.set(|c| c.look.font = t),
            // Left empty or not a colour: nothing changes.
            Field::Accent => {
                if let Some(c) = smooth_core::color::Color::parse(&t).or_else(|| smooth_core::color::Color::parse(&format!("#{t}"))) {
                    self.set(|s| s.look.accent = c.hex());
                }
                self.st.drafts.insert(f, TextBox::default());
            }
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            Field::Widget(n) => self.save_widget_field(n),
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}
