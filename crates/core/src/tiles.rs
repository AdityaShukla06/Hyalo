//! Live tiles (D1 to D6): scripts, builds and coding agents say how they are doing, and the island shows it.
//!
//! Everything that comes in is data. It is shown as plain text, without control or invisible characters, cut to
//! its length, and nothing is ever run or opened because a message says so. A tile may carry an `https://` link,
//! which only a click of the user opens. The pipe, the threads and the drawing are elsewhere; every rule is here.
//!
//! One message is one line of JSON:
//!
//! ```text
//! {"v":1,"op":"push","id":"deploy","title":"Deploying","detail":"Uploading files","progress":0.4}
//! {"v":1,"op":"done","id":"deploy","status":"ok"}
//! {"v":1,"op":"ask","id":"agent","title":"Claude needs an answer"}
//! {"v":1,"op":"clear","id":"deploy"}
//! {"v":1,"op":"run","id":"run-4711","title":"cargo test"}
//! {"v":1,"op":"agent","tool":"claude","session":"3f2a…","state":"working","project":"Hyalo","doing":"Bash"}
//! ```
use serde_json::{json, Map, Value};

pub const VERSION: u64 = 1;
/// Longest line, in bytes, with its end.
pub const MAX_LINE: usize = 8 * 1024;
/// In characters.
pub const MAX_TITLE: usize = 80;
pub const MAX_DETAIL: usize = 160;
pub const MAX_ID: usize = 64;
pub const MAX_LINK: usize = 2048;
pub const MAX_TILES: usize = 20;
/// Messages a second from one connection; the rest are dropped.
pub const PER_SECOND: f32 = 20.0;
/// Connections at the same time.
pub const MAX_CLIENTS: usize = 32;
/// A command whose connection broke stays this long as "stopped".
pub const STOPPED_MS: u64 = 30_000;

/// How a piece of work ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Failed,
    Stopped,
}
impl Status {
    pub fn key(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Failed => "failed",
            Status::Stopped => "stopped",
        }
    }
    fn from_key(s: &str) -> Option<Status> {
        Some(match s {
            "ok" | "passed" | "success" | "done" => Status::Ok,
            "failed" | "fail" | "error" => Status::Failed,
            "stopped" | "cancelled" | "canceled" => Status::Stopped,
            _ => return None,
        })
    }
}

/// What an agent waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Answer,
    Permission,
}

/// What happened to an agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The session began; nothing to do yet.
    Start,
    Working,
    Asks(Need),
    /// Its turn is over.
    Done,
    Failed,
    Stopped,
    /// The session is over: the tile goes.
    End,
}
impl Event {
    pub fn key(self) -> &'static str {
        match self {
            Event::Start => "start",
            Event::Working => "working",
            Event::Asks(Need::Answer) => "answer",
            Event::Asks(Need::Permission) => "permission",
            Event::Done => "done",
            Event::Failed => "failed",
            Event::Stopped => "stopped",
            Event::End => "end",
        }
    }
    fn from_key(s: &str) -> Option<Event> {
        Some(match s {
            "start" => Event::Start,
            "working" => Event::Working,
            "answer" => Event::Asks(Need::Answer),
            "permission" => Event::Asks(Need::Permission),
            "done" => Event::Done,
            "failed" => Event::Failed,
            "stopped" => Event::Stopped,
            "end" => Event::End,
            _ => return None,
        })
    }
}

/// What an agent says through a hook or a line of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// `claude`, `codex`, `antigravity`, `hermes`, or the name of an own agent (D4).
    pub tool: String,
    pub session: String,
    pub event: Event,
    /// The name of the project folder, never its path.
    pub project: String,
    /// The tool it uses now, such as `Bash`.
    pub doing: String,
    /// The prompt, command or file, kept only while "Show what it says" is on.
    pub said: String,
    /// The process that ran the hook: where its terminal is found.
    pub ppid: u32,
}

/// The place of a progress bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    /// It goes on, but nobody knows how far it is.
    Unknown,
    At(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    /// Show a tile, or change what is given; what is left out stays as it was.
    Push {
        id: String,
        title: Option<String>,
        detail: Option<String>,
        progress: Option<Progress>,
        link: Option<String>,
    },
    /// The tile waits for the user.
    Ask {
        id: String,
        title: Option<String>,
        detail: Option<String>,
    },
    Done {
        id: String,
        status: Status,
        detail: Option<String>,
    },
    Clear {
        id: String,
    },
    /// A command `hyaloctl run` started; it lives as long as the connection.
    Run {
        id: String,
        title: String,
    },
    Agent(Said),
}

/// Why a line was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    TooLong,
    NotJson,
    Version,
    Op,
    Field,
}

// --- Text from outside -------------------------------------------------------------------------------------

/// Plain text to show: no control or invisible characters, one line, spaces in one, at most `max` characters
/// with an ellipsis where it was cut.
pub fn clean(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in s.chars() {
        if crate::names::invisible(c) {
            continue;
        }
        if c.is_control() || c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    if out.chars().count() > max {
        let mut cut: String = out.chars().take(max.saturating_sub(1)).collect();
        cut.truncate(cut.trim_end().len());
        cut.push('…');
        return cut;
    }
    out
}

/// A name for a tile: letters, digits and `._:@/-`, 1–64 of them.
fn id_of(s: &str) -> Option<String> {
    let ok = !s.is_empty() && s.len() <= MAX_ID && s.chars().all(|c| c.is_ascii_alphanumeric() || "._:@/-".contains(c));
    ok.then(|| s.to_string())
}

/// A link a click may open: `https://`, printable ASCII without spaces, and no name before an `@` that could
/// make `https://bank.com@other.site` look like the bank.
pub fn link_ok(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    s.len() <= MAX_LINK && !host.is_empty() && !host.contains('@') && s.bytes().all(|b| (0x21..0x7f).contains(&b) && b != b'\\')
}

/// The last part of a folder's path: what a tile shows as the project.
pub fn folder_name(path: &str) -> String {
    clean(path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(""), 40)
}

// --- Lines -------------------------------------------------------------------------------------------------

/// Cuts what arrives on a connection into lines. A line longer than [`MAX_LINE`] is dropped whole, up to its end.
#[derive(Default)]
pub struct Lines {
    buf: Vec<u8>,
    skip: bool,
}
impl Lines {
    pub fn feed(&mut self, mut bytes: &[u8]) -> Vec<Result<String, Bad>> {
        let mut out = vec![];
        while !bytes.is_empty() {
            let end = bytes.iter().position(|b| *b == b'\n');
            let (part, rest) = match end {
                Some(i) => (&bytes[..i], &bytes[i + 1..]),
                None => (bytes, &[][..]),
            };
            bytes = rest;
            if !self.skip {
                if self.buf.len() + part.len() >= MAX_LINE {
                    self.buf.clear();
                    self.skip = true;
                    out.push(Err(Bad::TooLong));
                } else {
                    self.buf.extend_from_slice(part);
                }
            }
            if end.is_some() {
                if !self.skip {
                    let line = std::mem::take(&mut self.buf);
                    let line = line.strip_suffix(b"\r").unwrap_or(&line);
                    if !line.iter().all(u8::is_ascii_whitespace) {
                        out.push(String::from_utf8(line.to_vec()).map_err(|_| Bad::NotJson));
                    }
                }
                self.skip = false;
            }
        }
        out
    }
}

/// At most [`PER_SECOND`] messages a second from one connection, with as many at once.
pub struct Gate {
    tokens: f32,
    at: u64,
}
impl Gate {
    pub fn new(now: u64) -> Gate {
        Gate { tokens: PER_SECOND, at: now }
    }
    pub fn allow(&mut self, now: u64) -> bool {
        let dt = now.saturating_sub(self.at) as f32 / 1000.0;
        self.at = self.at.max(now);
        self.tokens = (self.tokens + dt * PER_SECOND).min(PER_SECOND);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

// --- Messages ----------------------------------------------------------------------------------------------

fn text(o: &Map<String, Value>, k: &str, max: usize) -> Result<Option<String>, Bad> {
    match o.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(clean(s, max))),
        Some(_) => Err(Bad::Field),
    }
}

/// One line as it came. Anything that does not fit the rules is refused as a whole.
pub fn parse(line: &str) -> Result<Msg, Bad> {
    if line.len() >= MAX_LINE {
        return Err(Bad::TooLong);
    }
    let v: Value = serde_json::from_str(line).map_err(|_| Bad::NotJson)?;
    let o = v.as_object().ok_or(Bad::NotJson)?;
    if o.get("v").and_then(Value::as_u64) != Some(VERSION) {
        return Err(Bad::Version);
    }
    let op = o.get("op").and_then(Value::as_str).ok_or(Bad::Op)?;
    let id = || o.get("id").and_then(Value::as_str).and_then(id_of).ok_or(Bad::Field);
    Ok(match op {
        "push" => {
            let progress = match o.get("progress") {
                None => None,
                Some(Value::Null) => Some(Progress::Unknown),
                Some(Value::Number(n)) => match n.as_f64() {
                    Some(p) if p.is_finite() && (0.0..=1.0).contains(&p) => Some(Progress::At(p as f32)),
                    Some(p) if p < 0.0 => Some(Progress::Unknown),
                    _ => return Err(Bad::Field),
                },
                Some(_) => return Err(Bad::Field),
            };
            let link = match o.get("link") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) if s.is_empty() => Some(String::new()),
                Some(Value::String(s)) if link_ok(s) => Some(s.clone()),
                Some(_) => return Err(Bad::Field),
            };
            Msg::Push { id: id()?, title: text(o, "title", MAX_TITLE)?, detail: text(o, "detail", MAX_DETAIL)?, progress, link }
        }
        "ask" => Msg::Ask { id: id()?, title: text(o, "title", MAX_TITLE)?, detail: text(o, "detail", MAX_DETAIL)? },
        "done" => {
            let status = match o.get("status") {
                None => Status::Ok,
                Some(Value::String(s)) => Status::from_key(s).ok_or(Bad::Field)?,
                Some(_) => return Err(Bad::Field),
            };
            Msg::Done { id: id()?, status, detail: text(o, "detail", MAX_DETAIL)? }
        }
        "clear" => Msg::Clear { id: id()? },
        "run" => Msg::Run { id: id()?, title: text(o, "title", MAX_TITLE)?.unwrap_or_default() },
        "agent" => {
            let tool = o.get("tool").and_then(Value::as_str).and_then(agent_name).ok_or(Bad::Field)?;
            let session = o.get("session").and_then(Value::as_str).map(session_of).ok_or(Bad::Field)?;
            let event = o.get("state").and_then(Value::as_str).and_then(Event::from_key).ok_or(Bad::Field)?;
            let ppid = o.get("ppid").and_then(Value::as_u64).unwrap_or(0).min(u32::MAX as u64) as u32;
            Msg::Agent(Said {
                tool,
                session,
                event,
                project: text(o, "project", 40)?.unwrap_or_default(),
                doing: text(o, "doing", 40)?.unwrap_or_default(),
                said: text(o, "said", MAX_DETAIL)?.unwrap_or_default(),
                ppid,
            })
        }
        _ => return Err(Bad::Op),
    })
}

/// The name of an agent: lower case letters, digits and `-_`, 1–24, so it can be matched against the list.
pub fn agent_name(s: &str) -> Option<String> {
    let s = s.trim().to_ascii_lowercase();
    let ok = (1..=24).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    ok.then_some(s)
}
/// A session's name is kept short and plain; a long or odd one is replaced by a digest of itself.
fn session_of(s: &str) -> String {
    match id_of(s).filter(|s| s.len() <= 48) {
        Some(s) => s,
        None => {
            // FNV-1a: only to tell sessions apart, not to keep anything secret.
            let h = s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
            format!("h{h:016x}")
        }
    }
}

impl Msg {
    /// The line that says this, as `hyaloctl` sends it.
    pub fn line(&self) -> String {
        let mut o = Map::new();
        o.insert("v".into(), VERSION.into());
        let mut put = |k: &str, v: Value| {
            o.insert(k.into(), v);
        };
        match self {
            Msg::Push { id, title, detail, progress, link } => {
                put("op", "push".into());
                put("id", id.as_str().into());
                if let Some(t) = title {
                    put("title", t.as_str().into());
                }
                if let Some(d) = detail {
                    put("detail", d.as_str().into());
                }
                match progress {
                    Some(Progress::At(p)) => put("progress", json!(p)),
                    Some(Progress::Unknown) => put("progress", Value::Null),
                    None => {}
                }
                if let Some(l) = link {
                    put("link", l.as_str().into());
                }
            }
            Msg::Ask { id, title, detail } => {
                put("op", "ask".into());
                put("id", id.as_str().into());
                if let Some(t) = title {
                    put("title", t.as_str().into());
                }
                if let Some(d) = detail {
                    put("detail", d.as_str().into());
                }
            }
            Msg::Done { id, status, detail } => {
                put("op", "done".into());
                put("id", id.as_str().into());
                put("status", status.key().into());
                if let Some(d) = detail {
                    put("detail", d.as_str().into());
                }
            }
            Msg::Clear { id } => {
                put("op", "clear".into());
                put("id", id.as_str().into());
            }
            Msg::Run { id, title } => {
                put("op", "run".into());
                put("id", id.as_str().into());
                put("title", title.as_str().into());
            }
            Msg::Agent(s) => {
                put("op", "agent".into());
                put("tool", s.tool.as_str().into());
                put("session", s.session.as_str().into());
                put("state", s.event.key().into());
                for (k, v) in [("project", &s.project), ("doing", &s.doing), ("said", &s.said)] {
                    if !v.is_empty() {
                        put(k, v.as_str().into());
                    }
                }
                if s.ppid != 0 {
                    put("ppid", s.ppid.into());
                }
            }
        }
        Value::Object(o).to_string()
    }
}

// --- Tools with hooks (D3) ---------------------------------------------------------------------------------

/// The coding tools that can be connected with a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Claude,
    Codex,
    Antigravity,
    Hermes,
}
impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Claude, Tool::Codex, Tool::Antigravity, Tool::Hermes];
    pub fn key(self) -> &'static str {
        match self {
            Tool::Claude => "claude",
            Tool::Codex => "codex",
            Tool::Antigravity => "antigravity",
            Tool::Hermes => "hermes",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Tool::Claude => "Claude Code",
            Tool::Codex => "Codex",
            Tool::Antigravity => "Antigravity",
            Tool::Hermes => "Hermes",
        }
    }
    pub fn from_key(s: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.key() == s)
    }
}

/// The name shown for the tool or own agent behind a tile.
pub fn tool_name(key: &str) -> String {
    match Tool::from_key(key) {
        Some(t) => t.name().into(),
        None if key == T3 => "T3 Code".into(),
        None => key.into(),
    }
}

fn s<'a>(v: &'a Value, path: &[&str]) -> &'a str {
    let mut v = v;
    for k in path {
        v = &v[*k];
    }
    v.as_str().unwrap_or("")
}

/// What a tool is busy with, by its own words: the command, file or address of a tool call.
fn what_of(input: &Value) -> String {
    for k in ["command", "CommandLine", "file_path", "path", "pattern", "url", "query", "AbsolutePath", "TargetFile"] {
        if let Some(t) = input.get(k).and_then(Value::as_str) {
            return clean(t, MAX_DETAIL);
        }
    }
    String::new()
}

/// What a hook of `tool` was told, as a line for the island; `None` for events that change nothing.
/// The payloads are those of each tool's documentation (read in December 2026).
pub fn hook(tool: Tool, payload: &str, ppid: u32) -> Option<Said> {
    let v: Value = serde_json::from_str(payload).ok()?;
    let mut doing = String::new();
    let mut said = String::new();
    let (event, session, folder) = match tool {
        // Claude Code and Codex share the names of their events and fields.
        Tool::Claude | Tool::Codex => {
            let e = match s(&v, &["hook_event_name"]) {
                "SessionStart" => Event::Start,
                "UserPromptSubmit" => {
                    said = clean(s(&v, &["prompt"]), MAX_DETAIL);
                    Event::Working
                }
                "PreToolUse" | "PostToolUse" => {
                    doing = clean(s(&v, &["tool_name"]), 40);
                    said = what_of(&v["tool_input"]);
                    Event::Working
                }
                "PermissionRequest" => Event::Asks(Need::Permission),
                "Notification" => match s(&v, &["notification_type"]) {
                    "permission_prompt" => Event::Asks(Need::Permission),
                    "elicitation_dialog" | "agent_needs_input" => Event::Asks(Need::Answer),
                    _ => return None,
                },
                "Stop" => Event::Done,
                "StopFailure" => Event::Failed,
                "Interrupt" => Event::Stopped,
                "SessionEnd" => Event::End,
                _ => return None,
            };
            (e, s(&v, &["session_id"]).to_string(), s(&v, &["cwd"]).to_string())
        }
        Tool::Antigravity => {
            let e = match s(&v, &["hookEventName"]) {
                "SessionStart" => Event::Start,
                "PreInvocation" => {
                    said = clean(s(&v, &["lastUserInput"]), MAX_DETAIL);
                    Event::Working
                }
                "PreToolUse" | "PostToolUse" => {
                    doing = clean(s(&v, &["toolCall", "name"]), 40);
                    said = what_of(&v["toolCall"]["args"]);
                    Event::Working
                }
                "Stop" => match s(&v, &["terminationReason"]) {
                    "ERROR" => Event::Failed,
                    "USER_CANCELED" => Event::Stopped,
                    _ if v["fullyIdle"] == Value::Bool(false) => return None,
                    _ => Event::Done,
                },
                _ => return None,
            };
            let session = [s(&v, &["rootConversationId"]), s(&v, &["conversationId"])].into_iter().find(|x| !x.is_empty()).unwrap_or("").to_string();
            let folder = v["workspacePaths"].as_array().and_then(|a| a.first()).and_then(Value::as_str).unwrap_or(s(&v, &["cwd"])).to_string();
            (e, session, folder)
        }
        Tool::Hermes => {
            let x = &v["extra"];
            let e = match s(&v, &["hook_event_name"]) {
                "on_session_start" => Event::Start,
                "pre_llm_call" => {
                    said = clean(s(x, &["user_message"]), MAX_DETAIL);
                    Event::Working
                }
                "pre_tool_call" | "post_tool_call" => {
                    doing = clean(s(&v, &["tool_name"]), 40);
                    said = what_of(&v["tool_input"]);
                    Event::Working
                }
                "pre_approval_request" => Event::Asks(Need::Permission),
                "on_human_input_request" => Event::Asks(Need::Answer),
                "on_session_end" if x["interrupted"] == Value::Bool(true) => Event::Stopped,
                "on_session_end" if x["completed"] == Value::Bool(true) => Event::Done,
                "on_session_end" => Event::Failed,
                "on_session_finalize" => Event::End,
                _ => return None,
            };
            (e, s(&v, &["session_id"]).to_string(), s(&v, &["cwd"]).to_string())
        }
    };
    if session.is_empty() {
        return None;
    }
    Some(Said { tool: tool.key().into(), session: session_of(&session), event, project: folder_name(&folder), doing, said, ppid })
}

// --- The board ---------------------------------------------------------------------------------------------

/// The tool key of the threads of T3 Code, which are read from its database rather than told.
pub const T3: &str = "t3";

/// Where a tile is, from what matters most to what matters least.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Asks,
    Failed,
    Running,
    Done,
    Stopped,
    /// An agent between turns: listed, not shown in the island.
    Idle,
}

/// What makes an agent's tile more than a tile.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Agent {
    pub tool: String,
    pub project: String,
    pub doing: String,
    pub said: String,
    pub need: Option<Need>,
    /// The process that ran its last hook, to find its terminal from.
    pub ppid: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub id: String,
    pub title: String,
    pub detail: String,
    /// `None` while it is not known how far it is.
    pub progress: Option<f32>,
    pub link: Option<String>,
    pub state: State,
    /// When the work, or an agent's turn, began (ms).
    pub started: u64,
    /// The last news of it.
    pub changed: u64,
    /// When it ended.
    pub ended: Option<u64>,
    /// When the user saw that it failed.
    pub seen: Option<u64>,
    /// The connection of `hyaloctl run` it lives with.
    pub client: Option<u64>,
    pub agent: Option<Agent>,
    /// Order of arrival.
    pub n: u64,
}
impl Tile {
    /// No news for a while: shown grey, and not in the island.
    pub fn stale(&self, now: u64, t: &Times) -> bool {
        matches!(self.state, State::Running | State::Asks) && self.client.is_none() && self.agent.as_ref().is_none_or(|a| a.tool != T3) && now.saturating_sub(self.changed) >= t.grey
    }
    /// Shown in the resting island.
    pub fn in_island(&self, now: u64, t: &Times) -> bool {
        self.state != State::Idle && !self.stale(now, t)
    }
    pub fn finished(&self) -> bool {
        matches!(self.state, State::Done | State::Failed | State::Stopped | State::Idle)
    }
    /// How long it ran, or has been running.
    pub fn time(&self, now: u64) -> u64 {
        self.ended.unwrap_or(now).saturating_sub(self.started)
    }
}

/// How long tiles stay, in ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Times {
    /// A finished one, or a failed one after it was seen.
    pub done: u64,
    /// Without news, grey after…
    pub grey: u64,
    /// …and gone after.
    pub leave: u64,
}
impl Default for Times {
    fn default() -> Self {
        Times { done: 8_000, grey: 10 * 60_000, leave: 60 * 60_000 }
    }
}

/// What the island tells about, besides showing it.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// It waits for the user (D1).
    Asks(String),
    /// An agent's turn is over (D2), well or not.
    Finished(String, Status),
}

#[derive(Default, Debug)]
pub struct Board {
    pub tiles: Vec<Tile>,
    next: u64,
}

impl Board {
    pub fn get(&self, id: &str) -> Option<&Tile> {
        self.tiles.iter().find(|t| t.id == id)
    }
    /// The tile `id`, made if it is new and there is room. A full board makes room by forgetting the oldest
    /// that is over; when nothing is over, the new one is refused.
    fn tile(&mut self, id: &str, now: u64) -> Option<&mut Tile> {
        if let Some(i) = self.tiles.iter().position(|t| t.id == id) {
            return self.tiles.get_mut(i);
        }
        if self.tiles.len() >= MAX_TILES {
            let old = self.tiles.iter().enumerate().filter(|(_, t)| t.finished()).min_by_key(|(_, t)| t.changed)?.0;
            self.tiles.remove(old);
        }
        self.next += 1;
        self.tiles.push(Tile {
            id: id.into(),
            title: String::new(),
            detail: String::new(),
            progress: None,
            link: None,
            state: State::Running,
            started: now,
            changed: now,
            ended: None,
            seen: None,
            client: None,
            agent: None,
            n: self.next,
        });
        self.tiles.last_mut()
    }

    /// A message from connection `from`. `keep_said`: what an agent says is kept only while that is wanted.
    pub fn apply(&mut self, from: u64, m: Msg, now: u64, keep_said: bool) -> Option<News> {
        match m {
            Msg::Push { id, title, detail, progress, link } => {
                let t = self.tile(&id, now)?;
                if t.agent.is_some() {
                    return None;
                }
                if t.finished() {
                    // Pushed again after it ended: it runs again.
                    (t.started, t.ended, t.seen) = (now, None, None);
                }
                t.state = State::Running;
                t.changed = now;
                if let Some(x) = title {
                    t.title = x;
                }
                if let Some(x) = detail {
                    t.detail = x;
                }
                match progress {
                    Some(Progress::At(p)) => t.progress = Some(p),
                    Some(Progress::Unknown) => t.progress = None,
                    None => {}
                }
                if let Some(l) = link {
                    t.link = (!l.is_empty()).then_some(l);
                }
                None
            }
            Msg::Ask { id, title, detail } => {
                let t = self.tile(&id, now)?;
                if t.agent.is_some() {
                    return None;
                }
                let was = t.state;
                (t.state, t.changed, t.ended, t.seen) = (State::Asks, now, None, None);
                if let Some(x) = title {
                    t.title = x;
                }
                if let Some(x) = detail {
                    t.detail = x;
                }
                (was != State::Asks).then_some(News::Asks(id))
            }
            Msg::Done { id, status, detail } => {
                let t = self.tiles.iter_mut().find(|t| t.id == id && t.agent.is_none())?;
                t.state = match status {
                    Status::Ok => State::Done,
                    Status::Failed => State::Failed,
                    Status::Stopped => State::Stopped,
                };
                if status == Status::Ok && t.progress.is_some() {
                    t.progress = Some(1.0);
                }
                if let Some(x) = detail {
                    t.detail = x;
                }
                (t.changed, t.ended, t.client) = (now, Some(now), None);
                None
            }
            Msg::Clear { id } => {
                self.tiles.retain(|t| t.id != id || t.agent.is_some());
                None
            }
            Msg::Run { id, title } => {
                let t = self.tile(&id, now)?;
                if t.agent.is_some() {
                    return None;
                }
                *t = Tile { title, state: State::Running, started: now, changed: now, client: Some(from), ..t.clone() };
                (t.ended, t.seen, t.progress, t.detail) = (None, None, None, String::new());
                None
            }
            Msg::Agent(s) => self.agent(s, now, keep_said),
        }
    }

    fn agent(&mut self, s: Said, now: u64, keep_said: bool) -> Option<News> {
        let id = format!("{}:{}", s.tool, s.session);
        if s.event == Event::End {
            self.tiles.retain(|t| t.id != id);
            return None;
        }
        let t = self.tile(&id, now)?;
        let fresh = t.agent.is_none();
        let a = t.agent.get_or_insert_with(Agent::default);
        a.tool = s.tool;
        if !s.project.is_empty() {
            a.project = s.project;
        }
        if s.ppid != 0 {
            a.ppid = s.ppid;
        }
        if fresh {
            t.title = tool_name(&a.tool);
            t.state = State::Idle;
        }
        let was = t.state;
        t.changed = now;
        match s.event {
            Event::Start => {
                if fresh {
                    t.started = now;
                }
                None
            }
            Event::Working => {
                if was != State::Running && was != State::Asks {
                    (t.started, t.ended, t.seen) = (now, None, None);
                }
                t.state = State::Running;
                a.need = None;
                if !s.doing.is_empty() {
                    a.doing = s.doing;
                }
                if !s.said.is_empty() || !keep_said {
                    a.said = if keep_said { s.said } else { String::new() };
                }
                None
            }
            Event::Asks(n) => {
                if was == State::Idle || t.ended.is_some() {
                    (t.started, t.ended, t.seen) = (now, None, None);
                }
                t.state = State::Asks;
                let again = a.need == Some(n) && was == State::Asks;
                a.need = Some(n);
                (!again).then_some(News::Asks(id))
            }
            Event::Done | Event::Failed | Event::Stopped => {
                let (state, status) = match s.event {
                    Event::Done => (State::Done, Status::Ok),
                    Event::Failed => (State::Failed, Status::Failed),
                    _ => (State::Stopped, Status::Stopped),
                };
                a.need = None;
                a.doing.clear();
                let turn = matches!(was, State::Running | State::Asks);
                if turn || t.ended.is_none() {
                    t.ended = Some(now);
                }
                t.state = state;
                (turn && status != Status::Stopped).then_some(News::Finished(id, status))
            }
            Event::End => None,
        }
    }

    /// The connection of a running command broke: it stopped, and goes after 30 seconds.
    pub fn gone(&mut self, from: u64, now: u64) -> bool {
        let mut any = false;
        for t in self.tiles.iter_mut().filter(|t| t.client == Some(from)) {
            if t.state == State::Running {
                (t.state, t.ended, t.changed) = (State::Stopped, Some(now), now);
                any = true;
            }
            t.client = None;
        }
        any
    }

    /// Bring the threads of T3 Code in, as they are now. The news is as for any agent.
    pub fn t3(&mut self, threads: &[crate::agents::Agent], now: u64) -> Vec<News> {
        use crate::agents::Phase;
        let mut news = vec![];
        self.tiles.retain(|t| t.agent.as_ref().is_none_or(|a| a.tool != T3) || threads.iter().any(|x| t.id == format!("{T3}:{}", x.id)));
        for x in threads {
            let event = match x.phase {
                Phase::Idle => Event::Start,
                Phase::Working => Event::Working,
                Phase::Question => Event::Asks(Need::Answer),
                Phase::Approval => Event::Asks(Need::Permission),
                Phase::Done => Event::Done,
                Phase::Failed => Event::Failed,
            };
            let id = format!("{T3}:{}", x.id);
            let before = self.get(&id).map(|t| t.state);
            // A thread seen for the first time is no news; nor is one that stays as it was.
            let same = match (before, event) {
                (Some(State::Done), Event::Done) | (Some(State::Failed), Event::Failed) | (Some(State::Running), Event::Working) => true,
                (Some(State::Idle), Event::Done | Event::Failed | Event::Start) => true,
                (Some(State::Asks), Event::Asks(_)) => {
                    self.get(&id).and_then(|t| t.agent.as_ref()?.need)
                        == Some(match event {
                            Event::Asks(n) => n,
                            _ => Need::Answer,
                        })
                }
                _ => false,
            };
            if same {
                continue;
            }
            let said = Said { tool: T3.into(), session: x.id.clone(), event, project: clean(&x.project, 40), doing: String::new(), said: String::new(), ppid: 0 };
            let n = self.agent_t3(said, &x.title, now, before.is_none());
            news.extend(n);
        }
        news
    }
    fn agent_t3(&mut self, s: Said, title: &str, now: u64, first: bool) -> Option<News> {
        let id = format!("{T3}:{}", s.session);
        let mut s = s;
        if first && matches!(s.event, Event::Done | Event::Failed) {
            s.event = Event::Start;
        }
        let n = self.agent(Said { session: s.session.clone(), ..s }, now, false);
        if let Some(t) = self.tiles.iter_mut().find(|t| t.id == id) {
            t.title = clean(title, MAX_TITLE);
            if t.title.is_empty() {
                t.title = "T3 Code".into();
            }
        }
        n.filter(|_| !first)
    }

    /// Changes that come with time: a finished tile leaves, an agent rests, one without news turns grey and
    /// then leaves. True when anything changed.
    pub fn tick(&mut self, now: u64, t: &Times) -> bool {
        let before = self.tiles.clone();
        let done = |x: &Tile| x.ended.is_some_and(|e| now >= e + t.done);
        self.tiles.retain(|x| {
            let agent = x.agent.is_some();
            match x.state {
                State::Done if !agent => !done(x),
                State::Failed if !agent => x.seen.is_none_or(|s| now < s.max(x.ended.unwrap_or(s)) + t.done),
                State::Stopped if !agent => x.ended.is_none_or(|e| now < e + STOPPED_MS),
                State::Running | State::Asks if !agent && x.client.is_none() => now < x.changed + t.leave,
                // An agent without news for the longest time has gone without saying so.
                _ if agent && x.agent.as_ref().is_some_and(|a| a.tool != T3) => now < x.changed + t.leave,
                _ => true,
            }
        });
        for x in self.tiles.iter_mut().filter(|x| x.agent.is_some()) {
            let rest = match x.state {
                State::Done | State::Stopped => done(x),
                State::Failed => x.seen.is_some_and(|s| now >= s.max(x.ended.unwrap_or(s)) + t.done),
                _ => false,
            };
            if rest {
                x.state = State::Idle;
            }
        }
        self.tiles != before || self.tiles.iter().any(|x| x.stale(now, t) != x.stale(now.saturating_sub(1), t))
    }

    /// The next moment `tick` has something to do, so that a single timer can wait for it.
    pub fn next(&self, now: u64, t: &Times) -> Option<u64> {
        let mut at: Option<u64> = None;
        let mut want = |m: u64| at = Some(at.map_or(m, |a| a.min(m)));
        for x in &self.tiles {
            let agent = x.agent.is_some();
            let ended = x.ended.unwrap_or(now);
            match x.state {
                State::Done => want(ended + t.done),
                State::Stopped if agent => want(ended + t.done),
                State::Stopped => want(ended + STOPPED_MS),
                State::Failed => {
                    if let Some(s) = x.seen {
                        want(s.max(ended) + t.done);
                    }
                }
                State::Running | State::Asks if x.client.is_none() && x.agent.as_ref().is_none_or(|a| a.tool != T3) => {
                    if now < x.changed + t.grey {
                        want(x.changed + t.grey);
                    }
                    want(x.changed + t.leave);
                }
                State::Idle if agent && x.agent.as_ref().is_some_and(|a| a.tool != T3) => want(x.changed + t.leave),
                _ => {}
            }
        }
        at.map(|a| a.max(now))
    }

    /// The user has seen these: a failed one may now go.
    pub fn seen(&mut self, ids: &[String], now: u64) {
        for x in self.tiles.iter_mut().filter(|x| x.state == State::Failed && x.seen.is_none() && ids.contains(&x.id)) {
            x.seen = Some(now);
        }
    }
    pub fn dismiss(&mut self, id: &str) {
        match self.tiles.iter().position(|t| t.id == id) {
            Some(i) if self.tiles[i].agent.is_some() => self.tiles[i].state = State::Idle,
            Some(i) => drop(self.tiles.remove(i)),
            None => {}
        }
    }
    /// Every tile that is over, and agents back to rest.
    pub fn dismiss_finished(&mut self) {
        self.tiles.retain(|t| t.agent.is_some() || !t.finished());
        for t in self.tiles.iter_mut().filter(|t| t.agent.is_some() && t.finished()) {
            t.state = State::Idle;
        }
    }
    /// Most important first: needs an answer, failed, running, done, stopped, resting; the newest first within each.
    pub fn ordered(&self, now: u64, t: &Times) -> Vec<&Tile> {
        let mut v: Vec<&Tile> = self.tiles.iter().collect();
        v.sort_by_key(|x| (x.stale(now, t), x.state, std::cmp::Reverse(x.changed), std::cmp::Reverse(x.n)));
        v
    }
    /// What the resting island shows, in that order.
    pub fn island(&self, now: u64, t: &Times) -> Vec<&Tile> {
        self.ordered(now, t).into_iter().filter(|x| x.in_island(now, t)).collect()
    }
}

/// `12 s`, `4:05`, `1:02:03`.
pub fn elapsed(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..=59 => format!("{s} s"),
        60..=3599 => format!("{}:{:02}", s / 60, s % 60),
        _ => format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
    }
}

/// `hyaloctl run`'s words at the end, e.g. `passed in 1:04` or `failed (exit code 3) in 12 s`.
pub fn verdict(code: i64, ms: u64) -> String {
    match code {
        0 => format!("passed in {}", elapsed(ms)),
        c if c as u32 == 0xC000013A => format!("stopped with Ctrl+C after {}", elapsed(ms)),
        c => format!("failed (exit code {c}) in {}", elapsed(ms)),
    }
}

// --- PATH --------------------------------------------------------------------------------------------------

fn same_dir(a: &str, b: &str) -> bool {
    let n = |s: &str| s.trim().trim_matches('"').trim_end_matches(['\\', '/']).to_lowercase();
    !a.trim().is_empty() && n(a) == n(b)
}
/// The user's PATH with `dir` added at the end; `None` when it is there already. Nothing else is touched.
pub fn path_with(path: &str, dir: &str) -> Option<String> {
    if path.split(';').any(|p| same_dir(p, dir)) {
        return None;
    }
    let base = path.trim_end_matches(';');
    Some(if base.is_empty() { dir.to_string() } else { format!("{base};{dir}") })
}
/// The PATH without `dir`; `None` when it was not in it.
pub fn path_without(path: &str, dir: &str) -> Option<String> {
    let parts: Vec<&str> = path.split(';').collect();
    if !parts.iter().any(|p| same_dir(p, dir)) {
        return None;
    }
    Some(parts.into_iter().filter(|p| !same_dir(p, dir)).collect::<Vec<_>>().join(";"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_gets_one_entry_and_loses_only_that() {
        let dir = r"C:\Users\me\AppData\Local\Programs\Hyalo";
        let p = r"%USERPROFILE%\bin;C:\Tools;";
        let with = path_with(p, dir).unwrap();
        assert_eq!(with, format!(r"%USERPROFILE%\bin;C:\Tools;{dir}"));
        assert_eq!(path_with(&with, &format!("{}\\", dir.to_uppercase())), None, "already there, in any spelling");
        assert_eq!(path_without(&with, dir).unwrap(), r"%USERPROFILE%\bin;C:\Tools");
        assert_eq!(path_with("", dir).unwrap(), dir);
        assert_eq!(path_without(dir, dir).unwrap(), "");
        assert_eq!(path_without(p, dir), None);
    }

    fn push(id: &str, p: Option<f32>) -> Msg {
        Msg::Push { id: id.into(), title: Some(id.into()), detail: None, progress: p.map(Progress::At), link: None }
    }
    fn agent(tool: &str, session: &str, e: Event) -> Msg {
        Msg::Agent(Said { tool: tool.into(), session: session.into(), event: e, project: "Hyalo".into(), doing: String::new(), said: "rm -rf".into(), ppid: 7 })
    }

    #[test]
    fn lines_are_read_as_they_are_written() {
        for m in [
            push("deploy", Some(0.4)),
            Msg::Push { id: "a".into(), title: None, detail: Some("x".into()), progress: Some(Progress::Unknown), link: Some("https://example.com/a?b=1".into()) },
            Msg::Ask { id: "agent".into(), title: Some("Claude needs an answer".into()), detail: None },
            Msg::Done { id: "deploy".into(), status: Status::Failed, detail: Some("exit code 3".into()) },
            Msg::Clear { id: "deploy".into() },
            Msg::Run { id: "run-1".into(), title: "cargo test".into() },
            agent("claude", "abc-1", Event::Asks(Need::Permission)),
        ] {
            assert_eq!(parse(&m.line()), Ok(m.clone()), "{}", m.line());
        }
    }

    #[test]
    fn text_from_outside_is_plain_and_short() {
        assert_eq!(clean("  a\tb\n\nc\u{1b}[31m  ", 80), "a b c [31m");
        assert_eq!(clean("exe.\u{202E}txt", 80), "exe.txt");
        let long = "x".repeat(200);
        let c = clean(&long, MAX_TITLE);
        assert_eq!((c.chars().count(), c.ends_with('…')), (MAX_TITLE, true));
        let m = parse(&format!(r#"{{"v":1,"op":"push","id":"a","title":"{}","detail":"{}"}}"#, "é".repeat(500), "d".repeat(900))).unwrap();
        let Msg::Push { title: Some(t), detail: Some(d), .. } = m else { panic!() };
        assert_eq!((t.chars().count(), d.chars().count()), (MAX_TITLE, MAX_DETAIL));
    }

    #[test]
    fn only_plain_https_links_are_kept() {
        for ok in ["https://github.com/a/b/actions/runs/1", "https://x.dev/?q=a%20b#c"] {
            assert!(link_ok(ok), "{ok}");
        }
        for bad in [
            "http://x.com",
            "file:///C:/Windows",
            "https://",
            "https://bank.com@evil.site/",
            "javascript:alert(1)",
            "https://a b.com",
            "https://ex\u{0430}mple.com",
            "https://x.com/\\..\\",
            "ms-settings:privacy",
        ] {
            assert!(!link_ok(bad), "{bad}");
        }
        assert_eq!(parse(r#"{"v":1,"op":"push","id":"a","link":"file:///C:/x"}"#), Err(Bad::Field));
    }

    #[test]
    fn what_does_not_fit_is_refused() {
        for (line, why) in [
            ("", Bad::NotJson),
            ("{", Bad::NotJson),
            ("[1,2]", Bad::NotJson),
            (r#"{"op":"push","id":"a"}"#, Bad::Version),
            (r#"{"v":2,"op":"push","id":"a"}"#, Bad::Version),
            (r#"{"v":1,"op":"explode","id":"a"}"#, Bad::Op),
            (r#"{"v":1,"op":"push"}"#, Bad::Field),
            (r#"{"v":1,"op":"push","id":"../../x y"}"#, Bad::Field),
            (r#"{"v":1,"op":"push","id":"a","progress":1.5}"#, Bad::Field),
            (r#"{"v":1,"op":"push","id":"a","progress":"half"}"#, Bad::Field),
            (r#"{"v":1,"op":"push","id":"a","title":5}"#, Bad::Field),
            (r#"{"v":1,"op":"done","id":"a","status":"maybe"}"#, Bad::Field),
            (r#"{"v":1,"op":"agent","tool":"Claude Code!","session":"s","state":"done"}"#, Bad::Field),
            (r#"{"v":1,"op":"agent","tool":"claude","session":"s","state":"thinking"}"#, Bad::Field),
        ] {
            assert_eq!(parse(line), Err(why), "{line}");
        }
        assert_eq!(parse(&format!(r#"{{"v":1,"op":"push","id":"a","title":"{}"}}"#, "x".repeat(MAX_LINE))), Err(Bad::TooLong));
        // Deep nesting is only refused, never a crash.
        assert_eq!(parse(&"[".repeat(5000)), Err(Bad::NotJson));
    }

    #[test]
    fn lines_are_cut_and_long_ones_dropped() {
        let mut l = Lines::default();
        assert_eq!(l.feed(b"{\"a\":1}\r\n{\"b\""), vec![Ok("{\"a\":1}".to_string())]);
        assert_eq!(l.feed(b":2}\n\n  \n"), vec![Ok("{\"b\":2}".to_string())]);
        let mut big = vec![b'x'; MAX_LINE + 10];
        big.extend_from_slice(b"\nok\n");
        assert_eq!(l.feed(&big), vec![Err(Bad::TooLong), Ok("ok".to_string())]);
        // Cut into many pieces, the long one is still dropped as one.
        let mut l = Lines::default();
        let mut out = vec![];
        for _ in 0..20 {
            out.extend(l.feed(&[b'y'; 1000]));
        }
        out.extend(l.feed(b"\nnext\n"));
        assert_eq!(out, vec![Err(Bad::TooLong), Ok("next".to_string())]);
        assert_eq!(Lines::default().feed(b"\xff\xfe\n"), vec![Err(Bad::NotJson)]);
    }

    #[test]
    fn twenty_a_second_and_no_more() {
        let mut g = Gate::new(1000);
        let first = (0..100).filter(|_| g.allow(1000)).count();
        assert_eq!(first, 20);
        assert!(!g.allow(1010));
        assert!(g.allow(1060), "one more after 50 ms");
        let steady = (0..1000).filter(|i| g.allow(2000 + i * 10)).count();
        assert!((195..=225).contains(&steady), "{steady} in ten seconds");
    }

    #[test]
    fn a_tile_runs_ends_and_goes() {
        let t = Times::default();
        let mut b = Board::default();
        b.apply(1, push("deploy", Some(0.4)), 0, false);
        b.apply(2, Msg::Push { id: "deploy".into(), title: None, detail: Some("Uploading files".into()), progress: Some(Progress::At(0.7)), link: None }, 1000, false);
        let x = b.get("deploy").unwrap();
        assert_eq!((x.title.as_str(), x.detail.as_str(), x.progress, x.state), ("deploy", "Uploading files", Some(0.7), State::Running));
        b.apply(3, Msg::Done { id: "deploy".into(), status: Status::Ok, detail: None }, 5000, false);
        assert_eq!((b.get("deploy").unwrap().progress, b.get("deploy").unwrap().time(99_000)), (Some(1.0), 5000));
        assert_eq!(b.next(5000, &t), Some(13_000));
        assert!(!b.tick(12_999, &t) && b.get("deploy").is_some());
        assert!(b.tick(13_000, &t) && b.get("deploy").is_none());
        b.apply(1, push("x", None), 0, false);
        b.apply(1, Msg::Clear { id: "x".into() }, 1, false);
        assert!(b.tiles.is_empty());
    }

    #[test]
    fn a_failed_tile_stays_until_seen() {
        let t = Times::default();
        let mut b = Board::default();
        b.apply(1, push("build", None), 0, false);
        b.apply(1, Msg::Done { id: "build".into(), status: Status::Failed, detail: None }, 10, false);
        assert_eq!(b.next(10, &t), None);
        b.tick(10_000_000, &t);
        assert!(b.get("build").is_some(), "nobody saw it");
        b.seen(&["build".into()], 10_000_000);
        b.tick(10_000_000 + t.done, &t);
        assert!(b.get("build").is_none());
    }

    #[test]
    fn a_broken_run_is_stopped_and_leaves_after_30_s() {
        let t = Times::default();
        let mut b = Board::default();
        b.apply(9, Msg::Run { id: "run-1".into(), title: "cargo test".into() }, 0, false);
        b.apply(8, Msg::Run { id: "run-2".into(), title: "npm test".into() }, 0, false);
        b.apply(8, Msg::Done { id: "run-2".into(), status: Status::Ok, detail: None }, 100, false);
        assert!(b.gone(9, 1000));
        assert!(!b.gone(8, 1000), "it had ended already");
        assert_eq!(b.get("run-1").unwrap().state, State::Stopped);
        // Never grey while its command is running, whatever the time.
        b.apply(7, Msg::Run { id: "run-3".into(), title: "long".into() }, 0, false);
        assert!(!b.get("run-3").unwrap().stale(t.leave * 5, &t));
        b.tick(1000 + STOPPED_MS - 1, &t);
        assert!(b.get("run-1").is_some());
        b.tick(1000 + STOPPED_MS, &t);
        assert!(b.get("run-1").is_none());
    }

    #[test]
    fn without_news_a_tile_turns_grey_and_leaves() {
        let t = Times { done: 8000, grey: 600_000, leave: 3_600_000 };
        let mut b = Board::default();
        b.apply(1, push("sync", Some(0.2)), 0, false);
        assert_eq!(b.next(0, &t), Some(600_000));
        assert!(b.get("sync").unwrap().in_island(599_999, &t));
        assert!(b.tick(600_000, &t), "turning grey is a change to show");
        assert!(b.get("sync").unwrap().stale(600_000, &t) && !b.get("sync").unwrap().in_island(600_000, &t));
        assert_eq!(b.next(600_000, &t), Some(3_600_000));
        b.tick(3_600_000, &t);
        assert!(b.tiles.is_empty());
    }

    #[test]
    fn the_most_important_comes_first() {
        let t = Times::default();
        let mut b = Board::default();
        b.apply(1, push("running", None), 0, false);
        b.apply(1, push("done", None), 1, false);
        b.apply(1, Msg::Done { id: "done".into(), status: Status::Ok, detail: None }, 2, false);
        b.apply(1, push("failed", None), 3, false);
        b.apply(1, Msg::Done { id: "failed".into(), status: Status::Failed, detail: None }, 4, false);
        assert_eq!(b.apply(1, Msg::Ask { id: "asks".into(), title: None, detail: None }, 5, false), Some(News::Asks("asks".into())));
        let ids: Vec<&str> = b.ordered(10, &t).iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["asks", "failed", "running", "done"]);
    }

    #[test]
    fn twenty_tiles_at_most() {
        let mut b = Board::default();
        for i in 0..MAX_TILES {
            b.apply(1, push(&format!("t{i}"), None), i as u64, false);
        }
        b.apply(1, push("one-more", None), 100, false);
        assert!(b.get("one-more").is_none(), "nothing is over: refused");
        b.apply(1, Msg::Done { id: "t5".into(), status: Status::Ok, detail: None }, 101, false);
        b.apply(1, push("one-more", None), 102, false);
        assert!(b.get("one-more").is_some() && b.get("t5").is_none() && b.tiles.len() == MAX_TILES);
    }

    #[test]
    fn an_agent_works_asks_and_finishes() {
        let t = Times::default();
        let mut b = Board::default();
        assert_eq!(b.apply(1, agent("claude", "s1", Event::Start), 0, false), None);
        let x = b.get("claude:s1").unwrap();
        assert_eq!((x.title.as_str(), x.state, x.agent.as_ref().unwrap().project.as_str()), ("Claude Code", State::Idle, "Hyalo"));
        assert!(b.island(0, &t).is_empty(), "between turns it is only listed");
        b.apply(2, agent("claude", "s1", Event::Working), 1000, false);
        assert_eq!(b.get("claude:s1").unwrap().agent.as_ref().unwrap().said, "", "what it says is not kept");
        b.apply(2, agent("claude", "s1", Event::Working), 1500, true);
        assert_eq!(b.get("claude:s1").unwrap().agent.as_ref().unwrap().said, "rm -rf");
        assert_eq!(b.apply(3, agent("claude", "s1", Event::Asks(Need::Permission)), 2000, false), Some(News::Asks("claude:s1".into())));
        assert_eq!(b.apply(3, agent("claude", "s1", Event::Asks(Need::Permission)), 2100, false), None, "asked once");
        b.apply(4, agent("claude", "s1", Event::Working), 3000, false);
        assert_eq!(b.get("claude:s1").unwrap().started, 1000, "the same turn");
        assert_eq!(b.apply(5, agent("claude", "s1", Event::Done), 9000, false), Some(News::Finished("claude:s1".into(), Status::Ok)));
        assert_eq!(b.get("claude:s1").unwrap().time(20_000), 8000);
        assert_eq!(b.apply(5, agent("claude", "s1", Event::Done), 9100, false), None, "no turn in between");
        b.tick(9000 + t.done, &t);
        assert_eq!(b.get("claude:s1").unwrap().state, State::Idle, "it rests and stays listed");
        // Another tool's line never touches it, and a plain push may not take an agent's tile.
        b.apply(6, push("claude:s1", Some(0.5)), 9500, false);
        assert_eq!(b.get("claude:s1").unwrap().progress, None);
        b.apply(7, agent("claude", "s1", Event::End), 10_000, false);
        assert!(b.tiles.is_empty());
    }

    #[test]
    fn t3_threads_come_through_the_same_board() {
        use crate::agents::{Agent as A, Phase};
        let a = |phase, run: &str| A { id: "th1".into(), title: "Dark theme".into(), project: "Notes".into(), run: run.into(), phase };
        let mut b = Board::default();
        assert!(b.t3(&[a(Phase::Done, "1")], 0).is_empty(), "seen for the first time: no news");
        assert_eq!(b.get("t3:th1").unwrap().state, State::Idle);
        assert!(b.t3(&[a(Phase::Working, "2")], 10).is_empty());
        assert_eq!(b.t3(&[a(Phase::Question, "2")], 20), [News::Asks("t3:th1".into())]);
        assert!(b.t3(&[a(Phase::Question, "2")], 30).is_empty());
        assert_eq!(b.t3(&[a(Phase::Done, "2")], 40), [News::Finished("t3:th1".into(), Status::Ok)]);
        let x = b.get("t3:th1").unwrap();
        assert_eq!((x.title.as_str(), x.agent.as_ref().unwrap().project.as_str()), ("Dark theme", "Notes"));
        assert!(!x.stale(10_000_000_000, &Times::default()), "read, not told: it cannot go quiet");
        b.t3(&[], 50);
        assert!(b.tiles.is_empty());
    }

    #[test]
    fn hooks_turn_into_lines() {
        let c = |p: &str| hook(Tool::Claude, p, 1).map(|s| (s.event, s.project, s.doing, s.said));
        assert_eq!(
            c(r#"{"session_id":"abc","cwd":"D:\\project\\HYALO","hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"cargo test"}}"#),
            Some((Event::Working, "HYALO".into(), "Bash".into(), "cargo test".into()))
        );
        assert_eq!(c(r#"{"session_id":"abc","cwd":"/w","hook_event_name":"Notification","notification_type":"permission_prompt"}"#).unwrap().0, Event::Asks(Need::Permission));
        assert_eq!(c(r#"{"session_id":"abc","cwd":"/w","hook_event_name":"Notification","notification_type":"idle_prompt"}"#), None);
        assert_eq!(c(r#"{"session_id":"abc","hook_event_name":"Stop"}"#).unwrap().0, Event::Done);
        assert_eq!(c(r#"{"session_id":"abc","hook_event_name":"SessionEnd","reason":"other"}"#).unwrap().0, Event::End);
        assert_eq!(c(r#"{"hook_event_name":"Stop"}"#), None, "no session");
        assert_eq!(c("not json"), None);
        let x = hook(Tool::Codex, r#"{"session_id":"thr_123","cwd":"/workspace","hook_event_name":"PermissionRequest","tool_name":"Bash"}"#, 0).unwrap();
        assert_eq!((x.event, x.project.as_str(), x.tool.as_str()), (Event::Asks(Need::Permission), "workspace", "codex"));
        let ag = |p: &str| hook(Tool::Antigravity, p, 0).map(|s| (s.event, s.session, s.project));
        assert_eq!(
            ag(r#"{"conversationId":"c2","rootConversationId":"c1","workspacePaths":["C:\\code\\site"],"hookEventName":"Stop","terminationReason":"NO_TOOL_CALL","fullyIdle":true}"#),
            Some((Event::Done, "c1".into(), "site".into()))
        );
        assert_eq!(ag(r#"{"conversationId":"c1","hookEventName":"Stop","fullyIdle":false}"#), None, "it goes on");
        assert_eq!(ag(r#"{"conversationId":"c1","hookEventName":"Stop","terminationReason":"ERROR"}"#).unwrap().0, Event::Failed);
        let h = |p: &str| hook(Tool::Hermes, p, 0).map(|s| s.event);
        assert_eq!(h(r#"{"hook_event_name":"on_session_end","session_id":"s","extra":{"completed":true,"interrupted":false}}"#), Some(Event::Done));
        assert_eq!(h(r#"{"hook_event_name":"on_session_end","session_id":"s","extra":{"completed":false,"interrupted":true}}"#), Some(Event::Stopped));
        assert_eq!(h(r#"{"hook_event_name":"pre_approval_request","session_id":"s"}"#), Some(Event::Asks(Need::Permission)));
        assert_eq!(h(r#"{"hook_event_name":"on_session_finalize","session_id":"s"}"#), Some(Event::End));
        // A session name that is long or odd is still one name, the same every time.
        let odd = hook(Tool::Claude, &format!(r#"{{"session_id":"{}","hook_event_name":"Stop"}}"#, "ü".repeat(80)), 0).unwrap();
        assert!(odd.session.len() <= 48 && parse(&Msg::Agent(odd.clone()).line()).is_ok());
    }

    /// Random bytes, random JSON and broken lines: never a panic, never a tile out of its limits.
    #[test]
    fn garbage_does_no_harm() {
        let mut seed = 0x9e3779b97f4a7c15u64;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let words = [
            "{",
            "}",
            "[",
            "]",
            ",",
            ":",
            "\"v\"",
            "1",
            "2",
            "\"op\"",
            "\"push\"",
            "\"agent\"",
            "\"run\"",
            "\"done\"",
            "\"ask\"",
            "\"clear\"",
            "\"id\"",
            "\"a\"",
            "\"title\"",
            "\"progress\"",
            "0.5",
            "-1",
            "null",
            "true",
            "\"link\"",
            "\"https://x.y\"",
            "\"tool\"",
            "\"claude\"",
            "\"session\"",
            "\"state\"",
            "\"working\"",
            "\"\\u0000\"",
            "\"\\ud800\"",
            "1e999",
            "\"\u{202E}\"",
        ];
        let mut b = Board::default();
        let mut lines = Lines::default();
        let t = Times::default();
        for i in 0..10_000u64 {
            let mut bytes: Vec<u8> = match rnd() % 3 {
                0 => (0..rnd() % 300).map(|_| rnd() as u8).collect(),
                1 => (0..rnd() % 40).flat_map(|_| words[(rnd() % words.len() as u64) as usize].bytes().collect::<Vec<_>>()).collect(),
                _ => {
                    let id = format!("t{}", rnd() % 40);
                    let p = (rnd() % 1200) as f64 / 1000.0;
                    format!(
                        r#"{{"v":1,"op":"{}","id":"{id}","title":"{}","progress":{p},"tool":"claude","session":"{id}","state":"working"}}"#,
                        ["push", "ask", "done", "run", "clear", "agent"][(rnd() % 6) as usize],
                        "z".repeat((rnd() % 200) as usize)
                    )
                    .into_bytes()
                }
            };
            bytes.push(b'\n');
            for l in lines.feed(&bytes).into_iter().flatten() {
                if let Ok(m) = parse(&l) {
                    b.apply(rnd() % 5, m, i, rnd() % 2 == 0);
                }
            }
            if i % 97 == 0 {
                b.gone(rnd() % 5, i);
                b.tick(i * 1000, &t);
            }
            assert!(b.tiles.len() <= MAX_TILES);
            for x in &b.tiles {
                assert!(x.title.chars().count() <= MAX_TITLE && x.detail.chars().count() <= MAX_DETAIL && x.title.chars().all(|c| !c.is_control()));
                assert!(x.progress.is_none_or(|p| (0.0..=1.0).contains(&p)));
            }
        }
    }

    #[test]
    fn times_and_verdicts_read_well() {
        assert_eq!((elapsed(12_400), elapsed(245_000), elapsed(3_723_000)), ("12 s".into(), "4:05".into(), "1:02:03".into()));
        assert_eq!(verdict(0, 64_000), "passed in 1:04");
        assert_eq!(verdict(3, 12_000), "failed (exit code 3) in 12 s");
        assert_eq!(verdict(0xC000013Au32 as i32 as i64, 2_000), "stopped with Ctrl+C after 2 s");
    }
}
