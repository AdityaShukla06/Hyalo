//! What the shell does with live tiles and agents (prompt 12): the pipe follows the settings, lines change the
//! board, the board tells what the island says, and one timer waits for the next thing that time changes.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::state::*;
use crate::tiles::{ms, Ev};
use crate::views::topic;
use smooth_core::config::{Agents, CardTab};
use smooth_core::features::effective;
use smooth_core::i18n::tr;
use smooth_core::tiles::{self, News, State as S, Status, Tool};
use smooth_platform::wins;

impl App {
    /// The pipe is open while live tiles are on, or while agents are shown and something is connected to tell
    /// about them. Otherwise it does not exist.
    pub fn tiles_services(&mut self) {
        let c = &self.st.cfg;
        let agents = c.alerts.agents != Agents::Off && (!c.tiles.own.is_empty() || crate::tiles::any_connected());
        let want = effective(c, "agents.tiles") || agents;
        if want == self.tiles_pipe.is_some() {
            return;
        }
        if want {
            match crate::tiles::start(&self.link) {
                Ok(s) => {
                    self.tiles_pipe = Some(s);
                    self.st.tiles.problem = None;
                }
                Err(e) => self.st.tiles.problem = Some(e),
            }
        } else {
            self.tiles_pipe = None;
            // What came through the pipe goes with it; T3 Code's threads are read, not told.
            self.st.tiles.board.tiles.retain(|t| t.agent.as_ref().is_some_and(|a| a.tool == tiles::T3));
            self.st.tiles.homes.clear();
        }
        self.tiles_changed();
    }

    pub fn tile_event(&mut self, e: Ev) {
        let now = ms();
        match e {
            Ev::Gone(from) => {
                if self.st.tiles.board.gone(from, now) {
                    self.tiles_changed();
                }
            }
            Ev::Line(from, chain, m) => {
                let c = &self.st.cfg;
                let heard = match &m {
                    tiles::Msg::Agent(s) if s.tool == tiles::T3 => false,
                    tiles::Msg::Agent(s) => {
                        c.alerts.agents != Agents::Off && (Tool::from_key(&s.tool).is_some() || c.tiles.own.iter().any(|o| tiles::agent_name(o).as_deref() == Some(s.tool.as_str())))
                    }
                    _ => c.tiles.on,
                };
                if !heard {
                    return;
                }
                let id = match &m {
                    tiles::Msg::Agent(s) => Some(format!("{}:{}", s.tool, s.session)),
                    _ => None,
                };
                let tile = match &m {
                    tiles::Msg::Push { id, .. } | tiles::Msg::Done { id, .. } | tiles::Msg::Clear { id } => Some(id.clone()),
                    _ => id.clone(),
                };
                let news = self.st.tiles.board.apply(from, m, now, c.tiles.say);
                if let (Some(id), Some(chain)) = (id, chain) {
                    if self.st.tiles.board.get(&id).is_some() {
                        let front = wins::foreground();
                        let home = self.st.tiles.homes.entry(id).or_insert((vec![], front));
                        if !chain.is_empty() {
                            home.0 = chain;
                        }
                    }
                }
                self.st.tiles.homes.retain(|k, _| self.st.tiles.board.get(k).is_some());
                // A question that was answered is not worth saying any more.
                if let Some(id) = &tile {
                    if self.st.tiles.board.get(id).is_none_or(|t| t.state != S::Asks) {
                        self.st.untoast(|t| t.to == To::Tile(id.clone()));
                        self.dirty |= topic::NOTES;
                    }
                }
                if let Some(n) = news {
                    self.tile_news(n);
                }
                self.tiles_changed();
            }
        }
    }

    /// T3 Code's threads, read again: through the same board as every agent.
    pub fn t3_threads(&mut self) {
        let threads = self.st.agents.clone().unwrap_or_default();
        let news = self.st.tiles.board.t3(&threads, ms());
        for n in news {
            self.tile_news(n);
        }
        self.tiles_changed();
    }

    /// The island says what needs the user, and when an agent is done if that is wanted (D1, D2). Not while the
    /// user looks at that agent's window anyway, nor while it should be quiet.
    fn tile_news(&mut self, n: News) {
        let id = match &n {
            News::Asks(id) | News::Finished(id, _) => id.clone(),
        };
        let Some(t) = self.st.tiles.board.get(&id).cloned() else { return };
        if self.quiet() {
            return;
        }
        let agent = t.agent.as_ref();
        if agent.is_some() && self.st.cfg.alerts.agents == Agents::Off {
            return;
        }
        if let News::Finished(..) = n {
            if !self.st.cfg.tiles.finished {
                return;
            }
        }
        // Looking at it already: only when its window is known from its own processes, not guessed.
        let front = wins::foreground();
        let surely = self.st.tiles.homes.get(&id).and_then(|h| wins::window_of(&h.0));
        if agent.is_some() && surely.is_some_and(|w| wins::root_owner(w) == wins::root_owner(front)) {
            return;
        }
        if agent.is_some_and(|a| a.tool == tiles::T3) && self.st.t3().is_some_and(|a| self.st.owner.get(&self.st.active) == Some(&a.id)) {
            return;
        }
        let name = crate::views::tiles::title(&t);
        let about = agent.map_or(t.detail.clone(), |a| a.project.clone());
        let title = match &n {
            News::Asks(_) => format!("{name}: {}", crate::views::tiles::state_word(&t).to_lowercase()),
            News::Finished(_, Status::Ok) => format!("{name}: {}", tr("finished")),
            News::Finished(..) => format!("{name}: {}", tr("stopped by an error")),
        };
        self.say_tile(&title, &about, id);
    }

    /// Something time changes, or the list changed: paint, and wait for the next such moment.
    pub fn tiles_changed(&mut self) {
        self.dirty |= topic::TILES | topic::PILL;
        self.tiles_demand();
    }

    /// One timer for the board, and the second hand only while a running tile's time is on screen.
    pub fn tiles_demand(&mut self) {
        let now = ms();
        let times = self.st.cfg.tiles.times();
        // The user sees the list: failed tiles may go now.
        let listing = self.panel() == Some(&What::Home) && (if self.st.alone() { crate::views::home::card_tab(&self.st) == Some(CardTab::Agents) } else { self.st.tab == Tab::Agents });
        if listing {
            let failed: Vec<String> = self.st.tiles.board.tiles.iter().filter(|t| t.state == S::Failed && t.seen.is_none()).map(|t| t.id.clone()).collect();
            if !failed.is_empty() {
                self.st.tiles.board.seen(&failed, now);
            }
        }
        self.cancel(Tick::Tiles);
        if let Some(at) = self.st.tiles.board.next(now, &times) {
            self.after(Tick::Tiles, at.saturating_sub(now) + 5);
        }
        let pill = self.visible && !self.game && self.st.pill() == Pill::Tiles && self.st.island_tiles().first().is_some_and(|t| t.state != S::Idle);
        let listed = listing && self.st.tiles.board.tiles.iter().any(|t| matches!(t.state, S::Running | S::Asks));
        if pill || listed {
            self.after(Tick::Second, 1000 - now % 1000 + 2);
        }
    }

    pub fn tiles_tick(&mut self) {
        let times = self.st.cfg.tiles.times();
        if self.st.tiles.board.tick(ms(), &times) {
            self.st.tiles.homes.retain(|k, _| self.st.tiles.board.get(k).is_some());
        }
        self.tiles_changed();
    }

    /// The window of an agent's tile: the first of the processes behind its hooks with a window, else the
    /// window that was in front when it was first heard, if it is still there.
    pub fn tile_window(&self, id: &str) -> Option<isize> {
        let (chain, front) = self.st.tiles.homes.get(id)?;
        wins::window_of(chain).or_else(|| (*front != 0 && wins::exists(*front)).then_some(*front))
    }

    /// A click on a tile (D6): an agent's terminal or window comes forward; anything else, or nothing, opens the list.
    pub fn tile_open(&mut self, id: String, at: At) {
        self.st.untoast(|t| t.to == To::Tile(id.clone()));
        let t = self.st.tiles.board.get(&id).cloned();
        match t.as_ref().and_then(|t| t.agent.as_ref()) {
            Some(a) if a.tool == tiles::T3 => {
                let thread = id.trim_start_matches("t3:").to_string();
                self.act(Act::Agent(thread), at);
            }
            Some(_) => match self.tile_window(&id) {
                Some(w) => {
                    self.close(false);
                    wins::activate(wins::root_owner(w));
                }
                None => self.say(tr("Its window could not be found"), tr("The terminal or editor it started in seems to be closed.")),
            },
            None => {
                if self.panel() != Some(&What::Home) {
                    self.open(What::Home, Some(at.monitor), None);
                }
                if self.st.alone() {
                    self.card_to(CardTab::Agents);
                } else {
                    self.st.tab = Tab::Agents;
                }
                let ids: Vec<String> = self.st.tiles.board.tiles.iter().map(|t| t.id.clone()).collect();
                self.st.tiles.board.seen(&ids, ms());
                self.tiles_changed();
            }
        }
    }

    /// Open a tile's link: only https, and only because the user clicked it.
    pub fn tile_link(&mut self, id: &str, at: At) {
        if let Some(l) = self.st.tiles.board.get(id).and_then(|t| t.link.clone()).filter(|l| tiles::link_ok(l)) {
            self.act(Act::Url(l), at);
        }
    }

    /// Connecting a coding tool: first the lines are shown, then written after a yes (D3).
    pub fn tool_connect(&mut self, t: Tool) {
        match crate::tiles::plan(t) {
            Ok(p) => self.st.tiles.asking = Some(p),
            Err(e) => self.st.tiles.said = Some((t, e)),
        }
        self.dirty |= topic::VIEW;
    }
    pub fn tool_answer(&mut self, yes: bool) {
        let Some(p) = self.st.tiles.asking.take() else { return };
        if yes {
            let said = match crate::tiles::apply(&p) {
                Ok(()) => match p.tool {
                    Tool::Codex => tr("Connected. Codex asks you once to trust the new hooks: open /hooks in Codex and trust them."),
                    Tool::Hermes => tr("Connected. Hermes asks once for each new hook the next time it starts."),
                    _ => tr("Connected. It takes effect with the next session."),
                }
                .to_string(),
                Err(e) => e,
            };
            self.st.tiles.said = Some((p.tool, said));
        }
        self.tools_changed();
    }
    pub fn tool_disconnect(&mut self, t: Tool) {
        let said = match crate::tiles::disconnect(t) {
            Ok(()) => tr("Disconnected. Only Hyalo's lines were removed.").to_string(),
            Err(e) => e,
        };
        self.st.tiles.said = Some((t, said));
        self.tools_changed();
    }
    /// Look at the tools again, and open or close the pipe as needed.
    pub fn tools_changed(&mut self) {
        crate::tiles::look_all(&self.link);
        self.tiles_services();
        self.dirty |= topic::VIEW;
    }

    pub fn path_answer(&mut self, yes: bool) {
        self.st.tiles.path_asking = false;
        if yes {
            if let Err(e) = crate::tiles::add_to_path() {
                self.say(tr("That did not work"), &e);
            }
        }
        self.st.tiles.in_path = crate::tiles::in_path();
        self.dirty |= topic::VIEW;
    }
    pub fn path_remove(&mut self) {
        if let Err(e) = crate::tiles::remove_from_path() {
            self.say(tr("That did not work"), &e);
        }
        self.st.tiles.in_path = crate::tiles::in_path();
        self.dirty |= topic::VIEW;
    }
}
