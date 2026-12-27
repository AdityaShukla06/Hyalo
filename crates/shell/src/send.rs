//! The interface of sending to the phone (P8, P9): the server starts when its panel opens and stops when it
//! closes, or after five minutes without use. What arrives goes onto the shelf.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::phone::{Event, Offer, Server, Shared};
use crate::state::*;
use crate::views::topic;
use smooth_core::features::effective;
use smooth_core::i18n::tr;
use smooth_core::shelf::{From, Thing};
use smooth_platform::lan::{self, NoLan};
use std::rc::Rc;
use std::time::Duration;

/// Without a request for this long, the server stops by itself.
const IDLE: Duration = Duration::from_secs(5 * 60);
/// How many copied texts the phone page lists (P9), and how long each may be.
const TEXTS: usize = 8;
const TEXT_LEN: usize = 2000;

impl App {
    /// The panel opens: start, or say why not. The first time, the note about Windows Firewall comes first.
    pub fn phone_open(&mut self) {
        let p = &mut self.st.phone;
        p.problem = None;
        p.first = false;
        if !effective(&self.st.cfg, "panels.phone") {
            p.problem = Some(PhoneProblem::Off);
        } else if !self.st.cfg.phone.told {
            p.first = true;
        } else {
            self.phone_start();
        }
        self.dirty |= topic::VIEW;
    }
    /// Listen on the private network, with a new key.
    pub fn phone_start(&mut self) {
        self.phone_stop();
        if !self.st.cfg.phone.told {
            self.set(|c| c.phone.told = true);
        }
        let p = &mut self.st.phone;
        (p.first, p.problem) = (false, None);
        (p.knocks, p.asks, p.jobs, p.received, p.phones) = (vec![], vec![], vec![], vec![], 0);
        if !effective(&self.st.cfg, "panels.phone") {
            p.problem = Some(PhoneProblem::Off);
            return;
        }
        let ip = match lan::private_address() {
            Ok((ip, _)) => ip,
            Err(NoLan::Offline) => return self.phone_problem(PhoneProblem::Offline),
            Err(NoLan::Public(name)) => return self.phone_problem(PhoneProblem::Public(name)),
        };
        let inbox = smooth_platform::downloads::folder().unwrap_or_else(std::env::temp_dir).join(smooth_core::APP);
        let shared = Shared { files: self.offers(), texts: self.phone_texts(), max: self.st.cfg.phone.max_mb as u64 * 1_000_000, inbox, ..Default::default() };
        match Server::start(ip, shared, self.link.post(Msg::Phone)) {
            Ok(s) => {
                let url = s.url();
                self.st.phone.qr = smooth_core::qr::encode(&url).map(Rc::new);
                self.st.phone.url = url;
                self.phone = Some(s);
                self.at(Tick::PhoneIdle, std::time::Instant::now() + IDLE);
            }
            Err(e) => self.phone_problem(PhoneProblem::Failed(e.to_string())),
        }
        self.dirty |= topic::VIEW;
    }
    fn phone_problem(&mut self, p: PhoneProblem) {
        self.st.phone.problem = Some(p);
        self.dirty |= topic::VIEW;
    }
    /// Close the port. A transfer that is going may finish; nothing new is accepted.
    pub fn phone_stop(&mut self) {
        if let Some(mut s) = self.phone.take() {
            s.stop();
        }
        self.cancel(Tick::PhoneIdle);
        (self.st.phone.qr, self.st.phone.url) = (None, String::new());
    }
    /// Five minutes have passed since the last request.
    pub fn phone_idle(&mut self) {
        let Some(s) = &self.phone else { return };
        if s.running() > 0 {
            // A long transfer is use too.
            return self.after(Tick::PhoneIdle, 30_000);
        }
        self.phone_stop();
        self.phone_problem(PhoneProblem::Idle);
    }
    /// The files of the shelf, by their numbers. Nothing else can be fetched.
    fn offers(&self) -> Vec<Offer> {
        self.st.shelf.items.iter().filter(|i| !self.st.shelf_gone.contains(&i.id)).filter_map(|i| Some(Offer { id: i.id, path: i.path()?.into() })).collect()
    }
    /// The last copied texts, only when allowed and never codes from messages; private copies never got in.
    fn phone_texts(&self) -> Vec<String> {
        if !effective(&self.st.cfg, "panels.phone_texts") || !self.stash_loaded {
            return vec![];
        }
        self.st.stash.texts(TEXTS).into_iter().map(|t| t.chars().take(TEXT_LEN).collect()).collect()
    }
    /// The shelf or the copied texts changed while the server runs.
    pub fn phone_sync(&mut self) {
        let Some(s) = &self.phone else { return };
        let (files, texts) = (self.offers(), self.phone_texts());
        s.with(|sh| {
            sh.files = files;
            sh.texts = texts;
        });
    }

    pub fn phone_event(&mut self, e: Event) {
        match e {
            Event::Seen => {
                if self.phone.is_some() {
                    self.at(Tick::PhoneIdle, std::time::Instant::now() + IDLE);
                }
                return;
            }
            Event::Knock(t) => {
                if !self.st.phone.knocks.contains(&t) {
                    self.st.phone.knocks.push(t);
                }
            }
            Event::Ask(t) => {
                if !self.st.phone.asks.contains(&t) {
                    self.st.phone.asks.push(t);
                }
            }
            Event::Progress { job, name, done, total, up } => {
                let jobs = &mut self.st.phone.jobs;
                match jobs.iter_mut().find(|j| j.0 == job) {
                    Some(j) => (j.2, j.3) = (done, total),
                    None => jobs.push((job, name, done, total, up)),
                }
            }
            Event::Finished(job) | Event::Failed(job, _) => {
                if let Event::Failed(_, why) = e {
                    let name = self.st.phone.jobs.iter().find(|j| j.0 == job).map(|j| j.1.clone()).unwrap_or_default();
                    self.say(tr(why), &name);
                }
                self.st.phone.jobs.retain(|j| j.0 != job);
            }
            Event::Received(path) => {
                let p = path.to_string_lossy().into_owned();
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.st.phone.received.insert(0, name.clone());
                self.shelve_from_phone(Thing::File(p));
                self.say(tr("From the phone"), &name);
            }
            Event::Text(t) => {
                self.shelve_from_phone(Thing::Text(t));
                self.say(tr("From the phone"), tr("A text is on the shelf"));
            }
        }
        self.dirty |= topic::VIEW;
    }
    fn shelve_from_phone(&mut self, thing: Thing) {
        if self.shelf_on() {
            self.st.shelf.add(thing, smooth_platform::util::now(), From::Phone);
            self.shelf_changed();
        }
    }

    pub fn phone_act(&mut self, a: Act) {
        match a {
            Act::PhoneStart => self.phone_start(),
            Act::PhoneLetIn(t, yes) => {
                self.st.phone.knocks.retain(|x| *x != t);
                if yes {
                    if let Some(s) = &self.phone {
                        s.with(|sh| {
                            sh.knocking.retain(|x| *x != t);
                            sh.phones.push(t.clone());
                        });
                    }
                }
            }
            Act::PhoneSend(t, yes) => {
                self.st.phone.asks.retain(|x| *x != t);
                if let Some(s) = &self.phone {
                    s.with(|sh| if yes { sh.senders.push(t.clone()) } else { sh.refused.push(t.clone()) });
                }
            }
            _ => {}
        }
        self.dirty |= topic::VIEW;
    }
}
