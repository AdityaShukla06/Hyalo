//! Live tiles and agents (prompt 12): the pipe while it is wanted, what comes through it, and the buttons that
//! connect coding tools. The rules are in `smooth_core::tiles` and `smooth_core::hookfile`; here are the
//! threads, the files and the PATH.
use crate::jobs::{Link, Msg};
use smooth_core::hookfile::{self, Made};
use smooth_core::i18n::tr;
use smooth_core::store::write_atomic;
use smooth_core::tiles::{self, Gate, Lines, Tool};
use smooth_platform::{pipe, util, wins};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

/// Milliseconds on a clock that only goes forward: the board's time. It starts at a day, so that "an hour ago"
/// is never before zero.
pub fn ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 86_400_000
}

/// What arrives from the pipe's thread.
pub enum Ev {
    /// A line from connection `from`, with the processes it came from for an agent's first line.
    Line(u64, Option<Vec<u32>>, tiles::Msg),
    /// A connection that started a command broke or ended.
    Gone(u64),
}

/// The pipe, open while this lives.
pub struct Server {
    _serve: pipe::Serve,
}

/// Open the pipe. Lines are cut, counted and read on the pipe's thread: garbage never wakes the interface.
pub fn start(link: &Link) -> Result<Server, String> {
    let name = pipe::name().ok_or_else(|| tr("Windows did not say who you are, so no pipe was made.").to_string())?;
    struct Conn {
        lines: Lines,
        gate: Gate,
        pid: u32,
        chain: Option<Vec<u32>>,
        runs: bool,
    }
    let mut conns: HashMap<u64, Conn> = HashMap::new();
    let link = link.clone();
    let serve = pipe::serve(&name, move |e| match e {
        pipe::Event::Open(id, pid) => {
            // The processes behind it, while the first of them is surely still there.
            let chain = (pid != 0).then(|| below_shell(wins::ancestry(pid)));
            conns.insert(id, Conn { lines: Lines::default(), gate: Gate::new(ms()), pid, chain, runs: false });
        }
        pipe::Event::Data(id, bytes) => {
            let Some(c) = conns.get_mut(&id) else { return };
            for line in c.lines.feed(&bytes) {
                let Ok(line) = line else { continue };
                if !c.gate.allow(ms()) {
                    continue;
                }
                let Ok(m) = tiles::parse(&line) else { continue };
                let chain = match &m {
                    tiles::Msg::Agent(s) => {
                        // The client was gone before we could look: its parent, as it said, is the place to start.
                        let mut ch = c.chain.clone().unwrap_or_default();
                        if ch.len() <= 1 && s.ppid != 0 && s.ppid != c.pid {
                            ch = below_shell(wins::ancestry(s.ppid));
                        }
                        Some(ch)
                    }
                    tiles::Msg::Run { .. } => {
                        c.runs = true;
                        None
                    }
                    _ => None,
                };
                link.send(Msg::Tile(Ev::Line(id, chain, m)));
            }
        }
        pipe::Event::Closed(id) => {
            if conns.remove(&id).is_some_and(|c| c.runs) {
                link.send(Msg::Tile(Ev::Gone(id)));
            }
        }
    })
    .map_err(|e| if e.code() == windows::Win32::Foundation::ERROR_ACCESS_DENIED.to_hresult() { tr("Another copy of Hyalo has the pipe already.").to_string() } else { e.message() })?;
    Ok(Server { _serve: serve })
}

/// The processes up to, not including, Explorer: it starts nearly everything, so its windows say nothing about
/// where an agent runs.
fn below_shell(chain: Vec<u32>) -> Vec<u32> {
    let shell = |p: &u32| {
        let exe = wins::exe_of(*p).to_ascii_lowercase();
        exe.ends_with("\\explorer.exe") || exe.ends_with("\\services.exe") || exe.ends_with("\\svchost.exe") || exe.ends_with("\\sihost.exe")
    };
    chain.into_iter().take_while(|p| !shell(p)).collect()
}

/// Where `hyaloctl.exe` is: beside this program.
pub fn ctl() -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?.with_file_name("hyaloctl.exe");
    p.is_file().then_some(p)
}

// --- The coding tools (D3) ---------------------------------------------------------------------------------

/// The home of a user's tool settings. `HYALO_TOOLS_HOME` points tests at copies, never at the real files.
fn user_home() -> PathBuf {
    std::env::var_os("HYALO_TOOLS_HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default()
}
fn tests() -> bool {
    std::env::var_os("HYALO_TOOLS_HOME").is_some()
}
/// The tool's own folder, as its documentation says it is found.
fn tool_dir(t: Tool) -> PathBuf {
    let var = |v: &str| (!tests()).then(|| std::env::var_os(v)).flatten().map(PathBuf::from);
    match t {
        Tool::Claude => var("CLAUDE_CONFIG_DIR").unwrap_or_else(|| user_home().join(".claude")),
        Tool::Codex => var("CODEX_HOME").unwrap_or_else(|| user_home().join(".codex")),
        Tool::Antigravity => user_home().join(".gemini"),
        Tool::Hermes => var("HERMES_HOME").unwrap_or_else(|| user_home().join(".hermes")),
    }
}
/// The file our entries go into.
pub fn file_of(t: Tool) -> PathBuf {
    let d = tool_dir(t);
    match t {
        Tool::Claude => d.join("settings.json"),
        Tool::Codex => d.join("hooks.json"),
        Tool::Antigravity => d.join(r"config\hooks.json"),
        Tool::Hermes => d.join("config.yaml"),
    }
}
/// Is the tool on this PC? Its folder is there.
fn found(t: Tool) -> bool {
    match t {
        Tool::Antigravity => tool_dir(t).join("antigravity").is_dir() || tool_dir(t).join("antigravity-ide").is_dir(),
        _ => tool_dir(t).is_dir(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Conn {
    Connected,
    NotConnected,
    NotFound,
    /// Found, but too old to have hooks: the version it has, and the one needed.
    Older(String, &'static str),
    /// The file is there but cannot be read safely: nothing is changed.
    Unreadable(String),
    /// Codex keeps its hooks in `config.toml` here; a second place would make it warn.
    InToml,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolState {
    pub tool: Tool,
    pub conn: Conn,
    pub file: PathBuf,
}

/// The lowest version known to have hooks, when the documentation or the tool's own notes say so.
fn needs(t: Tool) -> Option<&'static str> {
    match t {
        // Hooks came with Claude Code 1.0.38 (its changelog). The others do not say.
        Tool::Claude => Some("1.0.38"),
        _ => None,
    }
}
/// `claude --version` and the like, at most three seconds. Run only while the Agents page is open.
fn version(t: Tool) -> Option<String> {
    use std::os::windows::process::CommandExt;
    if t != Tool::Claude || tests() {
        return None;
    }
    let mut child = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "claude", "--version"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .stdin(std::process::Stdio::null())
        .creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0)
        .spawn()
        .ok()?;
    let t0 = Instant::now();
    while t0.elapsed().as_secs() < 3 {
        if child.try_wait().ok()?.is_some() {
            let mut s = String::new();
            std::io::Read::read_to_string(child.stdout.as_mut()?, &mut s).ok()?;
            return s.split_whitespace().next().filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit())).map(String::from);
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    let _ = child.kill();
    None
}
fn older(v: &str, min: &str) -> bool {
    let n = |s: &str| s.split(['.', '-', '+']).take(3).map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    n(v) < n(min)
}

/// How things stand for one tool, from its files. Slow parts (the version) run on the worker that calls this.
pub fn look(t: Tool) -> ToolState {
    let file = file_of(t);
    let conn = if !found(t) {
        Conn::NotFound
    } else if t == Tool::Codex && codex_toml_hooks() {
        Conn::InToml
    } else {
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => Ok(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(e.to_string()),
        };
        match text {
            Err(e) => Conn::Unreadable(e),
            Ok(text) if hookfile::connected(t, &text) => Conn::Connected,
            Ok(text) => match hookfile::connect(t, &text, "x/hyaloctl.exe hook x") {
                Err(hookfile::Refuse::Unreadable(why)) => Conn::Unreadable(why),
                Ok(_) => match (needs(t), version(t)) {
                    (Some(min), Some(v)) if older(&v, min) => Conn::Older(v, min),
                    _ => Conn::NotConnected,
                },
            },
        }
    };
    ToolState { tool: t, conn, file }
}
/// Every tool, on a worker thread.
pub fn look_all(link: &Link) {
    let link = link.clone();
    util::thread("agent tools", move || link.send(Msg::Tools(Tool::ALL.into_iter().map(look).collect())));
}
fn codex_toml_hooks() -> bool {
    std::fs::read_to_string(tool_dir(Tool::Codex).join("config.toml")).is_ok_and(|t| hookfile::toml_has_hooks(&t))
}

/// What connecting would do, shown before anything is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub tool: Tool,
    pub file: PathBuf,
    /// The text as it is; `None` when there is no file yet.
    pub before: Option<String>,
    pub after: String,
    pub added: Vec<String>,
    pub made: Made,
}

fn records_file() -> PathBuf {
    util::data_dir().join("hooks.json")
}
fn records() -> BTreeMap<String, Made> {
    std::fs::read(records_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn save_records(r: &BTreeMap<String, Made>) -> Result<(), String> {
    let _ = std::fs::create_dir_all(util::data_dir());
    write_atomic(&records_file(), serde_json::to_string_pretty(r).unwrap_or_default().as_bytes()).map_err(|e| e.to_string())
}
/// Is anything connected? Then the pipe is wanted even with the live tiles off.
pub fn any_connected() -> bool {
    !records().is_empty()
}
/// Where a file really is: a settings file kept elsewhere and linked here stays a link.
fn real(file: &Path) -> PathBuf {
    match std::fs::symlink_metadata(file) {
        Ok(m) if m.file_type().is_symlink() => std::fs::canonicalize(file).unwrap_or_else(|_| file.into()),
        _ => file.into(),
    }
}
fn backup_of(file: &Path) -> PathBuf {
    let mut n = file.file_name().unwrap_or_default().to_os_string();
    n.push(".hyalo-backup");
    file.with_file_name(n)
}

/// What connecting `t` would change.
pub fn plan(t: Tool) -> Result<Plan, String> {
    if !found(t) {
        return Err(format!("{} {}", tool_name(t), tr("is not on this PC.")));
    }
    if t == Tool::Codex && codex_toml_hooks() {
        return Err(tr("Codex keeps its hooks in config.toml on this PC. A second place would make Codex warn at every start, so nothing was changed.").into());
    }
    let ctl = ctl().ok_or_else(|| tr("hyaloctl.exe is missing next to Hyalo.").to_string())?;
    let cmd = hookfile::command(&util::short_path(&ctl), t);
    let file = file_of(t);
    let before = match std::fs::read_to_string(&file) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let (after, added, made) = hookfile::connect(t, before.as_deref().unwrap_or(""), &cmd).map_err(|hookfile::Refuse::Unreadable(why)| format!("{why} {}", tr("Nothing was changed.")))?;
    let made = Made { file: made.file || before.is_none(), ..made };
    Ok(Plan { tool: t, file, before, after, added, made })
}

/// Do what was shown, if the file is still as it was then.
pub fn apply(p: &Plan) -> Result<(), String> {
    let now = std::fs::read_to_string(&p.file).ok();
    if now != p.before {
        return Err(tr("The file changed in the meantime. Nothing was written; look again.").into());
    }
    if let Some(dir) = p.file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if let Some(b) = &p.before {
        write_atomic(&backup_of(&p.file), b.as_bytes()).map_err(|e| e.to_string())?;
    }
    write_atomic(&real(&p.file), p.after.as_bytes()).map_err(|e| e.to_string())?;
    let mut r = records();
    r.insert(p.tool.key().into(), p.made.clone());
    save_records(&r)
}

/// Take out exactly our entries, also from a file edited since. A file not touched since is put back from its copy.
pub fn disconnect(t: Tool) -> Result<(), String> {
    let file = file_of(t);
    let mut r = records();
    let made = r.get(t.key()).cloned().unwrap_or_default();
    let text = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            r.remove(t.key());
            return save_records(&r);
        }
        Err(e) => return Err(e.to_string()),
    };
    let backup = backup_of(&file);
    if made.wrote != 0 && hookfile::digest(&text) == made.wrote {
        // Not edited since: back as it was, byte for byte.
        if made.file {
            std::fs::remove_file(&file).map_err(|e| e.to_string())?;
        } else {
            let b = std::fs::read(&backup).map_err(|e| e.to_string())?;
            write_atomic(&real(&file), &b).map_err(|e| e.to_string())?;
            // The same bytes twice: the copy has done its work. After an edit it stays, below.
            let _ = std::fs::remove_file(&backup);
        }
    } else {
        match hookfile::disconnect(t, &text, &made) {
            Ok(Some(out)) if out.is_empty() && made.file => std::fs::remove_file(&file).map_err(|e| e.to_string())?,
            Ok(Some(out)) => write_atomic(&real(&file), out.as_bytes()).map_err(|e| e.to_string())?,
            Ok(None) => {}
            Err(hookfile::Refuse::Unreadable(why)) => return Err(format!("{why} {}", tr("Nothing was changed; remove the lines with hyaloctl by hand."))),
        }
    }
    r.remove(t.key());
    save_records(&r)
}

/// When Hyalo is uninstalled: every tool that was connected.
pub fn disconnect_all() {
    for (k, _) in records() {
        if let Some(t) = Tool::from_key(&k) {
            let _ = disconnect(t);
        }
    }
}

pub fn tool_name(t: Tool) -> &'static str {
    t.name()
}

// --- PATH ---------------------------------------------------------------------------------------------------

fn ctl_dir() -> Option<String> {
    Some(ctl()?.parent()?.to_string_lossy().into_owned())
}
/// Is hyaloctl's folder in the user's own PATH?
pub fn in_path() -> bool {
    ctl_dir().is_some_and(|d| tiles::path_with(&util::user_path().unwrap_or_default(), &d).is_none())
}
pub fn add_to_path() -> Result<(), String> {
    let d = ctl_dir().ok_or_else(|| tr("hyaloctl.exe is missing next to Hyalo.").to_string())?;
    match tiles::path_with(&util::user_path().unwrap_or_default(), &d) {
        Some(p) => util::set_user_path(&p).map_err(|e| e.message()),
        None => Ok(()),
    }
}
/// Also when Hyalo is uninstalled.
pub fn remove_from_path() -> Result<(), String> {
    let Some(d) = ctl_dir() else { return Ok(()) };
    match util::user_path().and_then(|p| tiles::path_without(&p, &d)) {
        Some(p) => util::set_user_path(&p).map_err(|e| e.message()),
        None => Ok(()),
    }
}

// --- Own agents (D4) ------------------------------------------------------------------------------------------

/// Lines to paste for an agent of one's own: PowerShell, Python and Node, each a small function that tells
/// Hyalo how it is doing, through hyaloctl.
pub fn snippets(name: &str) -> [(&'static str, String); 3] {
    let ctl = ctl().map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_else(|| "hyaloctl".into());
    [
        (
            "PowerShell",
            format!(
                "function Tell-Hyalo($State, $Doing = '') {{ & '{ctl}' agent --name {name} --session $PID --state $State --project (Split-Path -Leaf $PWD) --doing $Doing }}\n# Tell-Hyalo working 'Reading files'; Tell-Hyalo answer; Tell-Hyalo done; Tell-Hyalo end"
            ),
        ),
        (
            "Python",
            format!(
                "import os, subprocess\ndef tell_hyalo(state, doing=''):\n    subprocess.run(['{ctl}', 'agent', '--name', '{name}', '--session', str(os.getpid()), '--state', state, '--project', os.path.basename(os.getcwd()), '--doing', doing], check=False)\n# tell_hyalo('working', 'Reading files'); tell_hyalo('answer'); tell_hyalo('done'); tell_hyalo('end')"
            ),
        ),
        (
            "Node",
            format!(
                "const {{ spawnSync }} = require('child_process'); const path = require('path');\nconst tellHyalo = (state, doing = '') => spawnSync('{ctl}', ['agent', '--name', '{name}', '--session', String(process.pid), '--state', state, '--project', path.basename(process.cwd()), '--doing', doing]);\n// tellHyalo('working', 'Reading files'); tellHyalo('answer'); tellHyalo('done'); tellHyalo('end')"
            ),
        ),
    ]
}

/// A tile that counts to ten, then finishes: through the pipe, like any other.
pub fn test_tile() {
    util::thread("test tile", || {
        let Some(name) = pipe::name() else { return };
        for i in 0..=10 {
            let m = tiles::Msg::Push {
                id: "hyalo-test".into(),
                title: Some(tr("Test tile").into()),
                detail: Some(format!("{} {i} / 10", tr("Step"))),
                progress: Some(tiles::Progress::At(i as f32 / 10.0)),
                link: None,
            };
            if let Some(mut c) = pipe::connect(&name, 50) {
                c.line(&m.line());
            }
            std::thread::sleep(std::time::Duration::from_millis(600));
        }
        if let Some(mut c) = pipe::connect(&name, 50) {
            c.line(&tiles::Msg::Done { id: "hyalo-test".into(), status: tiles::Status::Ok, detail: Some(tr("Everything works").into()) }.line());
        }
    });
}

/// `hyalo --hooks plan|connect|disconnect|state <tool>`: the buttons of the settings, for checks on copies of real
/// files. Refuses to run unless `HYALO_TOOLS_HOME` is set, so the real settings are never touched this way.
pub fn check(what: &str, tool: &str) {
    if !tests() {
        eprintln!("HYALO_TOOLS_HOME must point at a folder of copies; the real files are only changed from the settings.");
        std::process::exit(2);
    }
    let Some(t) = Tool::from_key(tool) else {
        eprintln!("tool: claude, codex, antigravity or hermes");
        std::process::exit(2);
    };
    let r = match what {
        "state" => {
            println!("{:?}", look(t).conn);
            Ok(())
        }
        "plan" => plan(t).map(|p| {
            println!("{}", p.file.display());
            p.added.iter().for_each(|a| println!("{a}"));
        }),
        "connect" => plan(t).and_then(|p| apply(&p)),
        "disconnect" => disconnect(t),
        _ => Err("plan, connect, disconnect or state".into()),
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Connect and take back every tool on copies of real settings, byte for byte. Put the copies into a folder and run
    /// `HYALO_TOOLS_HOME=<folder> HYALO_HOME=<other> cargo test -p smooth-shell -- --ignored connecting_leaves`
    #[test]
    #[ignore]
    fn connecting_leaves_no_trace() {
        let home = PathBuf::from(std::env::var_os("HYALO_TOOLS_HOME").expect("copies, never the real files"));
        assert!(std::env::var_os("HYALO_HOME").is_some());
        fn all(d: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                if e.path().is_dir() {
                    all(&e.path(), out);
                } else {
                    out.insert(e.path(), std::fs::read(e.path()).unwrap());
                }
            }
        }
        let look = || {
            let mut m = BTreeMap::new();
            all(&home, &mut m);
            m
        };
        // `ctl()` wants the client beside this program.
        let ctl = std::env::current_exe().unwrap().with_file_name("hyaloctl.exe");
        let made = !ctl.exists() && std::fs::write(&ctl, b"").is_ok();
        let before = look();
        for round in 0..3 {
            for t in Tool::ALL {
                match plan(t).and_then(|p| apply(&p).map(|()| p)) {
                    Ok(p) => {
                        assert!(hookfile::connected(t, &std::fs::read_to_string(&p.file).unwrap()));
                        disconnect(t).unwrap();
                        println!("{round} {} connected and taken back", t.key());
                    }
                    Err(e) => println!("{round} {}: {e}", t.key()),
                }
                assert!(look() == before, "{} left something", t.key());
            }
        }
        assert!(records().is_empty());
        if made {
            let _ = std::fs::remove_file(ctl);
        }
    }
    #[test]
    fn versions_compare_by_number() {
        assert!(older("1.0.9", "1.0.38") && !older("2.1.358", "1.0.38") && !older("1.0.38", "1.0.38"));
    }
}
