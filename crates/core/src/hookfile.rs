//! Our entries in the hook settings of coding tools (D3), added and taken out again by editing the text itself.
//!
//! Nothing else in a file is touched: order, spacing, line ends and comments stay as they were. An entry is
//! added where it belongs, in the file's own indentation; taking it out removes exactly what was added, so a file
//! that was not edited in between is the same, byte for byte, as before. A file that cannot be read as it should
//! is never changed. The formats are those of each tool's documentation, read in December 2026:
//!
//! - Claude Code `~/.claude/settings.json` and Codex `~/.codex/hooks.json`: `hooks` → event → groups → handlers.
//! - Antigravity `~/.gemini/config/hooks.json`: hook name → event → handlers (groups for tool events).
//! - Hermes `~/.hermes/config.yaml`: `hooks:` → event → list of entries with `command`.
use crate::tiles::Tool;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The name of our hook in Antigravity's file.
pub const ANTIGRAVITY_KEY: &str = "hyalo-tiles";
/// Seconds a tool waits for our hook. It ends within 100 ms; this is only the tool's upper bound.
pub const TIMEOUT: u64 = 5;

/// Why a file was left alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refuse {
    /// Not JSON or YAML as it should be, or not in the shape the tool documents.
    Unreadable(String),
}

/// What connecting created, so that disconnecting removes no more and no less.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Made {
    /// There was no file, or an empty one.
    pub file: bool,
    pub hooks: bool,
    pub events: Vec<String>,
    /// A line end added to a last line that had none.
    pub newline: bool,
    /// A digest of the text as connecting left it: unchanged since, the copy is put back as it was.
    pub wrote: u64,
}

/// The events each tool is told about, and whether they take a matcher.
pub fn events(t: Tool) -> &'static [&'static str] {
    match t {
        Tool::Claude => &["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "Notification", "Stop", "SessionEnd"],
        Tool::Codex => &["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Stop", "SessionEnd"],
        Tool::Antigravity => &["SessionStart", "PreInvocation", "PreToolUse", "PostToolUse", "Stop"],
        Tool::Hermes => &["on_session_start", "pre_llm_call", "pre_tool_call", "pre_approval_request", "on_human_input_request", "on_session_end", "on_session_finalize"],
    }
}

/// Is this a command of ours?
pub fn ours(cmd: &str) -> bool {
    let c = cmd.to_ascii_lowercase();
    c.contains("hyaloctl") && c.contains(" hook ")
}

/// The command a tool runs: our small program and the tool's name. Forward slashes work in every shell the tools
/// use on Windows (Git Bash, PowerShell, cmd.exe, and Hermes's own splitting).
pub fn command(ctl: &str, t: Tool) -> String {
    let p = ctl.replace('\\', "/");
    let p = if p.contains(' ') { format!("\"{p}\"") } else { p };
    format!("{p} hook {}", t.key())
}

pub fn digest(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Codex can keep hooks in `config.toml` too; then a `hooks.json` beside it would make Codex warn at start.
pub fn toml_has_hooks(text: &str) -> bool {
    text.parse::<toml::Table>().is_ok_and(|t| t.contains_key("hooks"))
}

// --- JSON with places --------------------------------------------------------------------------------------

#[derive(Debug)]
enum Node {
    Obj { open: usize, close: usize, members: Vec<(String, usize, Node)> },
    Arr { open: usize, close: usize, items: Vec<Node> },
    Str { start: usize, end: usize, value: String },
    Other { start: usize, end: usize },
}
impl Node {
    fn start(&self) -> usize {
        match self {
            Node::Obj { open, .. } | Node::Arr { open, .. } => *open,
            Node::Str { start, .. } | Node::Other { start, .. } => *start,
        }
    }
    fn end(&self) -> usize {
        match self {
            Node::Obj { close, .. } | Node::Arr { close, .. } => close + 1,
            Node::Str { end, .. } | Node::Other { end, .. } => *end,
        }
    }
    fn get(&self, k: &str) -> Option<&Node> {
        match self {
            Node::Obj { members, .. } => members.iter().find(|m| m.0 == k).map(|m| &m.2),
            _ => None,
        }
    }
    fn text(&self) -> Option<&str> {
        match self {
            Node::Str { value, .. } => Some(value),
            _ => None,
        }
    }
    /// Somewhere in it, a command of ours.
    fn has_ours(&self) -> bool {
        match self {
            Node::Obj { members, .. } => members.iter().any(|(k, _, v)| (k == "command" && v.text().is_some_and(ours)) || v.has_ours()),
            Node::Arr { items, .. } => items.iter().any(Node::has_ours),
            _ => false,
        }
    }
}

struct P<'a> {
    s: &'a [u8],
    i: usize,
    depth: usize,
}
impl P<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }
    fn value(&mut self) -> Option<Node> {
        self.ws();
        self.depth += 1;
        if self.depth > 200 {
            return None;
        }
        let start = self.i;
        let n = match *self.s.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut members = vec![];
                self.ws();
                if self.s.get(self.i) == Some(&b'}') {
                    self.i += 1;
                } else {
                    loop {
                        self.ws();
                        let kat = self.i;
                        let Node::Str { value: key, .. } = self.string()? else { return None };
                        self.ws();
                        if self.s.get(self.i) != Some(&b':') {
                            return None;
                        }
                        self.i += 1;
                        let v = self.value()?;
                        members.push((key, kat, v));
                        self.ws();
                        match self.s.get(self.i)? {
                            b',' => self.i += 1,
                            b'}' => {
                                self.i += 1;
                                break;
                            }
                            _ => return None,
                        }
                    }
                }
                Node::Obj { open: start, close: self.i - 1, members }
            }
            b'[' => {
                self.i += 1;
                let mut items = vec![];
                self.ws();
                if self.s.get(self.i) == Some(&b']') {
                    self.i += 1;
                } else {
                    loop {
                        items.push(self.value()?);
                        self.ws();
                        match self.s.get(self.i)? {
                            b',' => self.i += 1,
                            b']' => {
                                self.i += 1;
                                break;
                            }
                            _ => return None,
                        }
                    }
                }
                Node::Arr { open: start, close: self.i - 1, items }
            }
            b'"' => self.string()?,
            _ => {
                while self.i < self.s.len() && !matches!(self.s[self.i], b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n') {
                    self.i += 1;
                }
                let raw = std::str::from_utf8(&self.s[start..self.i]).ok()?;
                serde_json::from_str::<Value>(raw).ok().filter(|v| !v.is_object() && !v.is_array() && !v.is_string())?;
                Node::Other { start, end: self.i }
            }
        };
        self.depth -= 1;
        Some(n)
    }
    fn string(&mut self) -> Option<Node> {
        let start = self.i;
        if self.s.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        while self.i < self.s.len() {
            match self.s[self.i] {
                b'\\' => self.i += 2,
                b'"' => {
                    self.i += 1;
                    let value: String = serde_json::from_slice(&self.s[start..self.i]).ok()?;
                    return Some(Node::Str { start, end: self.i, value });
                }
                c if c < 0x20 => return None,
                _ => self.i += 1,
            }
        }
        None
    }
}

/// The whole text as one JSON value with the places of its parts, or `None` when it is not strict JSON.
fn tree(text: &str) -> Option<Node> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let off = text.len() - body.len();
    let mut p = P { s: text.as_bytes(), i: off, depth: 0 };
    let n = p.value()?;
    p.ws();
    (p.i == text.len()).then_some(n)
}

/// How the file writes itself: its line end and one step of indentation.
struct Style {
    nl: &'static str,
    unit: String,
}
fn style(text: &str) -> Style {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let unit =
        text.lines().map(|l| &l[..l.len() - l.trim_start().len()]).find(|w| !w.is_empty()).map(|w| if w.starts_with('\t') { "\t".to_string() } else { w.to_string() }).unwrap_or_else(|| "  ".into());
    Style { nl, unit }
}
/// The indentation of the line `at` is on.
fn indent_at(text: &str, at: usize) -> String {
    let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
    text[line..].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}
/// A value written as the file would, its first line without indentation, the others one step in from `base`.
fn pretty(v: &Value, st: &Style, base: &str) -> String {
    let s = serde_json::to_string_pretty(v).unwrap_or_default();
    let mut out = String::new();
    for (n, line) in s.lines().enumerate() {
        if n > 0 {
            out += st.nl;
            let spaces = line.len() - line.trim_start().len();
            out += base;
            out += &st.unit.repeat(spaces / 2);
        }
        out += line.trim_start();
    }
    out
}

/// Put `item` (a member `"k": v` or an array item, as text) last into the container `c`.
fn insert(text: &str, c: &Node, item: impl Fn(&str, bool) -> String, st: &Style) -> String {
    let (open, close, last) = match c {
        Node::Obj { open, close, members } => (*open, *close, members.last().map(|m| m.2.end())),
        Node::Arr { open, close, items } => (*open, *close, items.last().map(Node::end)),
        _ => unreachable!(),
    };
    let base = indent_at(text, open);
    let inner = format!("{base}{}", st.unit);
    let one_line = !text[open..close].contains('\n');
    match last {
        Some(end) if one_line => format!("{}, {}{}", &text[..end], item(&inner, true), &text[end..]),
        Some(end) => format!("{},{}{inner}{}{}", &text[..end], st.nl, item(&inner, false), &text[end..]),
        None => format!("{}{}{inner}{}{}{base}{}", &text[..open + 1], st.nl, item(&inner, false), st.nl, &text[close..]),
    }
}
/// Take the `n`th part out of container `c`, with the comma and spacing that came with it.
fn remove(text: &str, c: &Node, n: usize) -> String {
    let (open, close, parts): (usize, usize, Vec<(usize, usize)>) = match c {
        Node::Obj { open, close, members } => (*open, *close, members.iter().map(|m| (m.1, m.2.end())).collect()),
        Node::Arr { open, close, items } => (*open, *close, items.iter().map(|i| (i.start(), i.end())).collect()),
        _ => unreachable!(),
    };
    let (from, to) = match (n.checked_sub(1).map(|p| parts[p]), parts.get(n + 1)) {
        (Some(prev), _) => (prev.1, parts[n].1),
        (None, Some(next)) => (parts[n].0, next.0),
        (None, None) => (open + 1, close),
    };
    format!("{}{}", &text[..from], &text[to..])
}

fn member<'a>(c: &'a Node, k: &str) -> Option<(usize, &'a Node)> {
    match c {
        Node::Obj { members, .. } => members.iter().enumerate().find(|(_, m)| m.0 == k).map(|(i, m)| (i, &m.2)),
        _ => None,
    }
}
fn unreadable(why: &str) -> Refuse {
    Refuse::Unreadable(why.into())
}

/// Our handler, as each tool writes one.
fn handler(cmd: &str) -> Value {
    json!({ "type": "command", "command": cmd, "timeout": TIMEOUT })
}
fn group(t: Tool, event: &str, cmd: &str) -> Value {
    match t {
        Tool::Antigravity if !matches!(event, "PreToolUse" | "PostToolUse") => handler(cmd),
        Tool::Antigravity => json!({ "matcher": ".*", "hooks": [handler(cmd)] }),
        _ => json!({ "hooks": [handler(cmd)] }),
    }
}

/// Connected: the file holds at least one command of ours.
pub fn connected(t: Tool, text: &str) -> bool {
    match t {
        Tool::Hermes => text.lines().any(|l| yaml_command(l).is_some_and(ours)),
        _ => tree(text).is_some_and(|n| n.has_ours()),
    }
}

/// The text with our entries added, what was added (to show before asking), and what was made.
pub fn connect(t: Tool, text: &str, cmd: &str) -> Result<(String, Vec<String>, Made), Refuse> {
    let (out, added, mut made) = match t {
        Tool::Hermes => connect_yaml(text, events(t), cmd)?,
        _ => connect_json(t, text, cmd)?,
    };
    made.wrote = digest(&out);
    Ok((out, added, made))
}

fn connect_json(t: Tool, text: &str, cmd: &str) -> Result<(String, Vec<String>, Made), Refuse> {
    let mut made = Made::default();
    let mut text = text.to_string();
    if text.trim().is_empty() {
        made.file = true;
        text = "{}".into();
    }
    let st = style(&text);
    let mut added = vec![];
    let root = tree(&text).ok_or_else(|| unreadable("This file is not valid JSON."))?;
    if !matches!(root, Node::Obj { .. }) {
        return Err(unreadable("This file is not a JSON object."));
    }
    if t == Tool::Antigravity {
        if root.get(ANTIGRAVITY_KEY).is_some() {
            return Ok((text, added, made));
        }
        let mut body = serde_json::Map::new();
        for e in events(t) {
            body.insert((*e).into(), json!([group(t, e, cmd)]));
        }
        let v = Value::Object(body);
        added.push(format!("\"{ANTIGRAVITY_KEY}\": {}", pretty(&v, &st, "")));
        let text = insert(&text, &root, |b, one| format!("\"{ANTIGRAVITY_KEY}\": {}", if one { v.to_string() } else { pretty(&v, &st, b) }), &st);
        made.hooks = true;
        if made.file {
            return Ok((text + st.nl, added, made));
        }
        return Ok((text, added, made));
    }
    match root.get("hooks") {
        None => {
            let mut body = serde_json::Map::new();
            for e in events(t) {
                body.insert((*e).into(), json!([group(t, e, cmd)]));
            }
            let v = Value::Object(body);
            added.push(format!("\"hooks\": {}", pretty(&v, &st, "")));
            text = insert(&text, &root, |b, one| format!("\"hooks\": {}", if one { v.to_string() } else { pretty(&v, &st, b) }), &st);
            made.hooks = true;
            made.events = events(t).iter().map(|e| e.to_string()).collect();
        }
        Some(Node::Obj { .. }) => {
            for e in events(t) {
                let root = tree(&text).ok_or_else(|| unreadable("This file is not valid JSON."))?;
                let hooks = root.get("hooks").unwrap();
                let g = group(t, e, cmd);
                match hooks.get(e) {
                    Some(list @ Node::Arr { items, .. }) => {
                        if items.iter().any(Node::has_ours) {
                            continue;
                        }
                        added.push(format!("\"{e}\": … {}", pretty(&g, &st, "")));
                        text = insert(&text, list, |b, one| if one { g.to_string() } else { pretty(&g, &st, b) }, &st);
                    }
                    Some(_) => return Err(unreadable("An event in \"hooks\" is not a list.")),
                    None => {
                        let v = json!([g]);
                        added.push(format!("\"{e}\": {}", pretty(&v, &st, "")));
                        text = insert(&text, hooks, |b, one| format!("\"{e}\": {}", if one { v.to_string() } else { pretty(&v, &st, b) }), &st);
                        made.events.push(e.to_string());
                    }
                }
            }
        }
        Some(_) => return Err(unreadable("\"hooks\" in this file is not an object.")),
    }
    if made.file {
        text += st.nl;
    }
    Ok((text, added, made))
}

/// The text without any entry of ours, and without what connecting created and is now empty. `None`: nothing
/// of ours is in it.
pub fn disconnect(t: Tool, text: &str, made: &Made) -> Result<Option<String>, Refuse> {
    if t != Tool::Hermes && !text.trim().is_empty() && tree(text).is_none() {
        return Err(unreadable("This file is not valid JSON."));
    }
    if !connected(t, text) {
        return Ok(None);
    }
    match t {
        Tool::Hermes => disconnect_yaml(text, made).map(Some),
        _ => disconnect_json(t, text, made).map(Some),
    }
}

fn disconnect_json(t: Tool, text: &str, made: &Made) -> Result<String, Refuse> {
    let mut text = text.to_string();
    let bad = || unreadable("This file is not valid JSON.");
    if t == Tool::Antigravity {
        let root = tree(&text).ok_or_else(bad)?;
        if let Some((i, _)) = member(&root, ANTIGRAVITY_KEY) {
            text = remove(&text, &root, i);
        }
        // Handlers of ours that were put under another name by hand.
        loop {
            let root = tree(&text).ok_or_else(bad)?;
            let Some(next) = antigravity_handler(&root) else { break };
            text = next(&text);
        }
        return Ok(file_end(text, made));
    }
    // One at a time, reading the text again after each: places move.
    loop {
        let root = tree(&text).ok_or_else(bad)?;
        let Some(Node::Obj { members, .. }) = root.get("hooks") else { break };
        let mut cut = None;
        'find: for (_, _, list) in members {
            let Node::Arr { items, .. } = list else { continue };
            for (gi, g) in items.iter().enumerate() {
                if !g.has_ours() {
                    continue;
                }
                match g.get("hooks") {
                    Some(hs @ Node::Arr { items: handlers, .. }) if handlers.iter().any(|h| !h.has_ours()) => {
                        let hi = handlers.iter().position(Node::has_ours).unwrap();
                        cut = Some(remove(&text, hs, hi));
                    }
                    _ => cut = Some(remove(&text, list, gi)),
                }
                break 'find;
            }
        }
        match cut {
            Some(t) => text = t,
            None => break,
        }
    }
    // What connecting created, if it is empty now.
    for e in &made.events {
        let root = tree(&text).ok_or_else(bad)?;
        let Some(hooks) = root.get("hooks") else { break };
        if let Some((i, Node::Arr { items, .. })) = member(hooks, e) {
            if items.is_empty() {
                text = remove(&text, hooks, i);
            }
        }
    }
    if made.hooks {
        let root = tree(&text).ok_or_else(bad)?;
        if let Some((i, Node::Obj { members, .. })) = member(&root, "hooks") {
            if members.is_empty() {
                text = remove(&text, &root, i);
            }
        }
    }
    Ok(file_end(text, made))
}
/// A file that connecting made is empty again when nothing else came into it.
fn file_end(text: String, made: &Made) -> String {
    if made.file && tree(&text).is_some_and(|n| matches!(n, Node::Obj { ref members, .. } if members.is_empty())) {
        return String::new();
    }
    text
}
#[allow(clippy::type_complexity)]
fn antigravity_handler(root: &Node) -> Option<Box<dyn Fn(&str) -> String + '_>> {
    let Node::Obj { members, .. } = root else { return None };
    for (_, _, hook) in members {
        let Node::Obj { members: evs, .. } = hook else { continue };
        for (_, _, list) in evs {
            let Node::Arr { items, .. } = list else { continue };
            if let Some(i) = items.iter().position(Node::has_ours) {
                return Some(Box::new(move |t: &str| remove(t, list, i)));
            }
        }
    }
    None
}

// --- YAML, only as far as Hermes's `hooks:` block --------------------------------------------------------

fn indent(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}
fn blank(l: &str) -> bool {
    let t = l.trim();
    t.is_empty() || t.starts_with('#')
}
/// `key:` with nothing after it but a comment.
fn key_line(l: &str) -> Option<(usize, &str)> {
    let body = l.trim_end_matches(['\r', '\n']);
    let i = indent(body);
    let rest = &body[i..];
    let (k, after) = rest.split_once(':')?;
    let after = after.trim();
    (!k.is_empty() && !k.starts_with(['-', '#']) && !k.contains([' ', '"', '\'']) && (after.is_empty() || after.starts_with('#'))).then_some((i, k))
}
/// The command of a list entry, `- command: "…"` or `command: …` inside one.
fn yaml_command(l: &str) -> Option<&str> {
    let t = l.trim().trim_start_matches("- ").trim_start();
    let v = t.strip_prefix("command:")?.trim();
    Some(v.trim_matches(['"', '\'']))
}

fn connect_yaml(text: &str, evs: &[&str], cmd: &str) -> Result<(String, Vec<String>, Made), Refuse> {
    let mut made = Made::default();
    if text.lines().any(|l| l[..l.len() - l.trim_start().len()].contains('\t')) {
        return Err(unreadable("This file is indented with tabs, which YAML does not allow."));
    }
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
    if text.trim().is_empty() {
        made.file = true;
        lines.clear();
    }
    if lines.last().is_some_and(|l| !l.ends_with('\n')) {
        *lines.last_mut().unwrap() += nl;
        made.newline = true;
    }
    let tops: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.starts_with("hooks:") || l.starts_with("hooks :")).map(|(i, _)| i).collect();
    let item = |ii: usize, cmd: &str| format!("{0}- command: \"{cmd}\"{nl}{0}  timeout: {TIMEOUT}{nl}", " ".repeat(ii));
    let mut added = vec![];
    match tops[..] {
        [] => {
            let mut block = format!("hooks:{nl}");
            for e in evs {
                block += &format!("  {e}:{nl}{}", item(4, cmd));
            }
            added.push(block.trim_end().to_string());
            lines.push(block);
            made.hooks = true;
            made.events = evs.iter().map(|e| e.to_string()).collect();
        }
        [h] => {
            if key_line(&lines[h]).is_none() {
                return Err(unreadable("\"hooks:\" in this file is written on one line; it cannot be changed safely."));
            }
            for e in evs {
                // The block of `hooks:` as it is now.
                let end = (h + 1..lines.len()).find(|i| !blank(&lines[*i]) && indent(&lines[*i]) == 0).unwrap_or(lines.len());
                let kids: Vec<usize> = (h + 1..end).filter(|i| !blank(&lines[*i])).collect();
                let ci = kids.first().map_or(2, |i| indent(&lines[*i]));
                if kids.iter().any(|i| lines[*i].trim_start().starts_with(['[', '{', '&', '*'])) {
                    return Err(unreadable("The hooks in this file use a form of YAML that cannot be changed safely."));
                }
                let key = kids.iter().copied().find(|i| indent(&lines[*i]) == ci && lines[*i].trim_start().split(':').next() == Some(e));
                match key {
                    Some(k) => {
                        if key_line(&lines[k]).is_none() {
                            return Err(unreadable("An event under \"hooks:\" is written on one line; it cannot be changed safely."));
                        }
                        let sub: Vec<usize> =
                            kids.iter().copied().filter(|i| *i > k).take_while(|i| indent(&lines[*i]) > ci || (indent(&lines[*i]) == ci && lines[*i].trim_start().starts_with("- "))).collect();
                        if sub.iter().any(|i| yaml_command(&lines[*i]).is_some_and(ours)) {
                            continue;
                        }
                        let ii = sub.iter().map(|i| &lines[*i]).find(|l| l.trim_start().starts_with("- ")).map_or(ci + 2, |l| indent(l));
                        let at = sub.last().map_or(k + 1, |i| i + 1);
                        let it = item(ii, cmd);
                        added.push(format!("{e}: … {}", it.trim()));
                        lines.insert(at, it);
                    }
                    None => {
                        let at = kids.last().map_or(h + 1, |i| i + 1);
                        let block = format!("{}{e}:{nl}{}", " ".repeat(ci), item(ci + 2, cmd));
                        added.push(block.trim_end().to_string());
                        lines.insert(at, block);
                        made.events.push(e.to_string());
                    }
                }
            }
        }
        _ => return Err(unreadable("\"hooks:\" is in this file twice.")),
    }
    Ok((lines.concat(), added, made))
}

fn disconnect_yaml(text: &str, made: &Made) -> Result<String, Refuse> {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
    // Each entry of ours with the lines that belong to it.
    while let Some(i) = lines.iter().position(|l| yaml_command(l).is_some_and(ours)) {
        let (start, dash) = if lines[i].trim_start().starts_with("- ") {
            (i, indent(&lines[i]))
        } else {
            // `command:` on a line of its own inside an entry: the entry starts at the dash above.
            let Some(s) = (0..i).rev().find(|j| lines[*j].trim_start().starts_with("- ")) else { return Err(unreadable("An entry of ours is not where it should be.")) };
            (s, indent(&lines[s]))
        };
        let end = (start + 1..lines.len()).find(|j| blank(&lines[*j]) || indent(&lines[*j]) <= dash).unwrap_or(lines.len());
        lines.drain(start..end);
    }
    let top = lines.iter().position(|l| l.starts_with("hooks:"));
    if let Some(h) = top {
        for e in &made.events {
            let end = (h + 1..lines.len()).find(|i| !blank(&lines[*i]) && indent(&lines[*i]) == 0).unwrap_or(lines.len());
            let Some(k) = (h + 1..end).find(|i| key_line(&lines[*i]).is_some_and(|(_, key)| key == e)) else { continue };
            let ci = indent(&lines[k]);
            let next = (k + 1..end).find(|i| !blank(&lines[*i]));
            if next.is_none_or(|n| indent(&lines[n]) < ci || (indent(&lines[n]) == ci && !lines[n].trim_start().starts_with("- "))) {
                lines.remove(k);
            }
        }
        if made.hooks {
            let end = (h + 1..lines.len()).find(|i| !blank(&lines[*i]) && indent(&lines[*i]) == 0).unwrap_or(lines.len());
            if (h + 1..end).all(|i| blank(&lines[i])) {
                lines.remove(h);
            }
        }
    }
    let mut out = lines.concat();
    if made.newline {
        if let Some(s) = out.strip_suffix("\r\n").or_else(|| out.strip_suffix('\n')) {
            out = s.to_string();
        }
    }
    if made.file && out.trim().is_empty() {
        out.clear();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CMD: &str = "C:/Users/me/AppData/Local/Programs/Hyalo/hyaloctl.exe hook claude";

    fn round_trip(t: Tool, before: &str) -> String {
        let (after, added, made) = connect(t, before, &command("C:\\Users\\me\\AppData\\Local\\Programs\\Hyalo\\hyaloctl.exe", t)).unwrap_or_else(|e| panic!("{e:?}\n{before}"));
        assert!(!added.is_empty());
        assert!(connected(t, &after), "{after}");
        assert!(!connected(t, before));
        if t != Tool::Hermes {
            let v: Value = serde_json::from_str(after.trim_start_matches('\u{feff}')).unwrap_or_else(|e| panic!("{e}\n{after}"));
            // What was there before is still there.
            if let Ok(Value::Object(old)) = serde_json::from_str::<Value>(before.trim_start_matches('\u{feff}')) {
                for (k, x) in &old {
                    if k != "hooks" {
                        assert_eq!(&v[k], x);
                    }
                }
            }
        }
        // Connecting twice adds nothing.
        assert_eq!(connect(t, &after, &command("C:\\Users\\me\\AppData\\Local\\Programs\\Hyalo\\hyaloctl.exe", t)).unwrap().0, after);
        let back = disconnect(t, &after, &made).unwrap().unwrap();
        assert_eq!(back, before, "\n--- after connect:\n{after}");
        after
    }

    #[test]
    fn claude_settings_come_back_byte_for_byte() {
        for before in [
            "",
            "{}",
            "{}\n",
            "{\n  \"model\": \"opus\"\n}\n",
            "{\r\n    \"env\": {\r\n        \"A\": \"1\"\r\n    },\r\n    \"permissions\": {\"allow\": [\"Bash(ls)\"]}\r\n}\r\n",
            "{\"model\":\"opus\",\"hooks\":{}}",
            "\u{feff}{\n\t\"hooks\": {\n\t\t\"Stop\": [\n\t\t\t{\"hooks\": [{\"type\": \"command\", \"command\": \"say done\"}]}\n\t\t]\n\t}\n}",
            // Other hooks, odd spacing.
            "{ \"hooks\" :   { \"PreToolUse\" : [ { \"matcher\" : \"Bash\" , \"hooks\" : [ { \"type\" : \"command\" , \"command\" : \"check.sh\" } ] } ] ,\n\n   \"Notification\": []\n }  ,\"x\":[1,2 ,3]}",
            "{\n  \"statusLine\": {\"type\": \"command\", \"command\": \"C:/x/hyalo.exe --claude-statusline\"},\n  \"hooks\": {\n    \"SessionStart\": [\n      {\n        \"matcher\": \"startup\",\n        \"hooks\": [\n          { \"type\": \"command\", \"command\": \"echo hi\" }\n        ]\n      }\n    ]\n  }\n}\n",
        ] {
            round_trip(Tool::Claude, before);
            round_trip(Tool::Codex, before);
        }
    }

    #[test]
    fn our_entries_sit_where_they_belong() {
        let after = round_trip(Tool::Claude, "{\n  \"model\": \"opus\"\n}\n");
        let v: Value = serde_json::from_str(&after).unwrap();
        for e in events(Tool::Claude) {
            assert_eq!(v["hooks"][e][0]["hooks"][0]["command"], CMD, "{e}");
            assert_eq!(v["hooks"][e][0]["hooks"][0]["timeout"], TIMEOUT);
        }
        assert!(after.starts_with("{\n  \"model\": \"opus\",\n  \"hooks\": {\n    \"SessionStart\": [\n      {\n        \"hooks\": ["), "{after}");
        // Into an existing list, after the user's own entry.
        let after = round_trip(Tool::Claude, "{\n  \"hooks\": {\n    \"Stop\": [\n      {\"hooks\": [{\"type\": \"command\", \"command\": \"say done\"}]}\n    ]\n  }\n}\n");
        let v: Value = serde_json::from_str(&after).unwrap();
        assert_eq!((v["hooks"]["Stop"][0]["hooks"][0]["command"].as_str(), v["hooks"]["Stop"][1]["hooks"][0]["command"].as_str()), (Some("say done"), Some(CMD)));
    }

    #[test]
    fn disconnect_works_on_a_file_edited_since() {
        let before = "{\n  \"hooks\": {\n    \"Stop\": [\n      {\"hooks\": [{\"type\": \"command\", \"command\": \"say done\"}]}\n    ]\n  }\n}\n";
        let (after, _, made) = connect(Tool::Claude, before, CMD).unwrap();
        // The user added a setting, a hook of their own, and put a handler of theirs into one of our groups.
        let mut v: Value = serde_json::from_str(&after).unwrap();
        v["theme"] = "dark".into();
        v["hooks"]["PreToolUse"][0]["hooks"].as_array_mut().unwrap().push(json!({"type": "command", "command": "mine.sh"}));
        v["hooks"]["PostToolUse"].as_array_mut().unwrap().insert(0, json!({"matcher": "Edit", "hooks": [{"type": "command", "command": "fmt.sh"}]}));
        let edited = serde_json::to_string_pretty(&v).unwrap();
        let back = disconnect(Tool::Claude, &edited, &made).unwrap().unwrap();
        assert!(!connected(Tool::Claude, &back));
        let b: Value = serde_json::from_str(&back).unwrap();
        assert_eq!(b["theme"], "dark");
        assert_eq!(b["hooks"]["PreToolUse"], json!([{"hooks": [{"type": "command", "command": "mine.sh"}]}]));
        assert_eq!(b["hooks"]["PostToolUse"], json!([{"matcher": "Edit", "hooks": [{"type": "command", "command": "fmt.sh"}]}]));
        assert_eq!(b["hooks"]["Stop"], json!([{"hooks": [{"type": "command", "command": "say done"}]}]));
        assert!(b["hooks"].get("SessionEnd").is_none(), "created by us and empty now");
        // Nothing of ours: nothing to do.
        assert_eq!(disconnect(Tool::Claude, &back, &made), Ok(None));
    }

    #[test]
    fn broken_files_are_left_alone() {
        for bad in ["{", "{\"a\": 1,}", "// comment\n{}", "[1]", "{\"hooks\": []}", "{\"hooks\": {\"Stop\": {}}}", "{\"a\": \"\u{1}\"}", "nul", "{} {}"] {
            assert!(connect(Tool::Claude, bad, CMD).is_err(), "{bad}");
        }
        let (after, _, made) = connect(Tool::Claude, "{}", CMD).unwrap();
        let broken = after.replacen('{', "{,", 1);
        assert!(disconnect(Tool::Claude, &broken, &made).is_err());
    }

    #[test]
    fn antigravity_has_one_named_hook() {
        for before in ["", "{}", "{\n  \"my-linter-hook\": {\n    \"PostToolUse\": [\n      { \"matcher\": \"run_command\", \"hooks\": [ { \"type\": \"command\", \"command\": \"./scripts/lint.sh\", \"timeout\": 10 } ] }\n    ]\n  }\n}\n"] {
            let after = round_trip(Tool::Antigravity, before);
            let v: Value = serde_json::from_str(&after).unwrap();
            assert!(v[ANTIGRAVITY_KEY]["SessionStart"][0]["command"].as_str().is_some_and(ours));
            assert_eq!(v[ANTIGRAVITY_KEY]["PreToolUse"][0]["matcher"], ".*");
        }
    }

    #[test]
    fn hermes_yaml_comes_back_byte_for_byte() {
        for before in [
            "",
            "model: anthropic/claude\n",
            "model: x\n# no newline at the end",
            "model: x\r\nhooks:\r\n  post_tool_call:\r\n    - matcher: \"write_file\"\r\n      command: \"~/.hermes/agent-hooks/auto-format.sh\"\r\n\r\nplugins:\r\n  enabled: []\r\n",
            "hooks:\n  # mine\n  pre_tool_call:\n  - matcher: \"terminal\"\n    command: \"~/.hermes/agent-hooks/block.sh\"\n    timeout: 10\nhooks_auto_accept: false\n",
            "hooks:\n",
        ] {
            let after = round_trip(Tool::Hermes, before);
            assert!(after.contains("hook hermes\"\n") || after.contains("hook hermes\"\r\n"), "{after}");
        }
        let after = round_trip(Tool::Hermes, "hooks:\n  pre_tool_call:\n  - command: \"a.sh\"\n");
        assert!(after.contains("  pre_tool_call:\n  - command: \"a.sh\"\n  - command: \""), "the file's own list style:\n{after}");
        for bad in ["hooks: {}\n", "hooks:\n\tpre_tool_call: []\n", "hooks:\n  on_session_end: []\n", "hooks:\n  - a\nhooks:\n  - b\n"] {
            assert!(connect(Tool::Hermes, bad, CMD).is_err(), "{bad}");
        }
    }

    #[test]
    fn commands_survive_every_shell() {
        assert_eq!(command("C:\\Users\\me\\hyaloctl.exe", Tool::Codex), "C:/Users/me/hyaloctl.exe hook codex");
        assert_eq!(command("C:\\Program Files\\Hyalo\\hyaloctl.exe", Tool::Claude), "\"C:/Program Files/Hyalo/hyaloctl.exe\" hook claude");
        assert!(ours(&command("x\\HYALOCTL.EXE", Tool::Hermes)) && !ours("hyalo.exe --claude-statusline"));
    }
}
