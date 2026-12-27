//! `hyaloctl`: any script, build or coding agent shows how it is doing in the Hyalo island.
//!
//! ```text
//! hyaloctl run -- cargo test
//! hyaloctl push --id deploy --title "Deploying" --progress 0.4
//! hyaloctl done --id deploy --status ok
//! ```
//!
//! When Hyalo is not running, or its live tiles are off, every command still does exactly what it would do
//! otherwise and prints nothing of its own: `run` runs the command, the others end at once.
use smooth_core::tiles::{self, Msg, Progress, Status, Tool};
use smooth_platform::{console, pipe};
use std::io::{Read, Write};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

const HELP: &str = "hyaloctl: show live progress in the Hyalo island

  hyaloctl run [--id ID] [--title TEXT] [--after SECONDS] -- COMMAND [ARGS...]
      Runs the command as it would run without hyaloctl: input, output, colours and Ctrl+C
      go through unchanged, and hyaloctl ends with the command's exit code. With --after, the
      tile shows only if the command is still running after that many seconds.
  hyaloctl push --id ID [--title TEXT] [--detail TEXT] [--progress 0..1|unknown] [--link https://...]
  hyaloctl ask  --id ID [--title TEXT] [--detail TEXT]
  hyaloctl done --id ID [--status ok|failed|stopped] [--detail TEXT]
  hyaloctl clear --id ID
  hyaloctl agent --name NAME --session ID --state working|answer|permission|done|failed|stopped|end
                 [--project NAME] [--doing TEXT]
      For agents of your own; only names on the list in Hyalo's settings are shown.
  hyaloctl hook claude|codex|antigravity|hermes
      Used by the hooks Hyalo adds to those tools. Reads the hook's JSON, always ends at once with success.

When Hyalo is not running or its live tiles are off, nothing is shown and nothing is printed.";

/// How long a busy pipe may keep us waiting.
const BUSY_MS: u32 = 50;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        eprintln!("{HELP}");
        return ExitCode::from(2);
    };
    match cmd.as_str() {
        "run" => run(&args[1..]),
        "hook" => {
            hook(args.get(1).map(String::as_str).unwrap_or(""));
            ExitCode::SUCCESS
        }
        "push" | "ask" | "done" | "clear" | "agent" => match message(cmd, &args[1..]) {
            Ok(m) => {
                send(&m);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("hyaloctl: {e}\n\n{HELP}");
                ExitCode::from(2)
            }
        },
        "--version" | "-V" => {
            println!("hyaloctl {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "--help" | "-h" | "help" => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("hyaloctl: unknown command {other:?}\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}

/// `--key value` pairs.
fn options(args: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut out = vec![];
    let mut it = args.iter();
    while let Some(k) = it.next() {
        let Some(name) = k.strip_prefix("--") else { return Err(format!("unexpected {k:?}")) };
        let v = it.next().ok_or_else(|| format!("{k} needs a value"))?;
        out.push((name.to_string(), v.clone()));
    }
    Ok(out)
}

fn message(op: &str, args: &[String]) -> Result<Msg, String> {
    let o = options(args)?;
    let get = |k: &str| o.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let known: &[&str] = match op {
        "push" => &["id", "title", "detail", "progress", "link"],
        "ask" => &["id", "title", "detail"],
        "done" => &["id", "status", "detail"],
        "clear" => &["id"],
        _ => &["name", "session", "state", "project", "doing"],
    };
    if let Some((k, _)) = o.iter().find(|(k, _)| !known.contains(&k.as_str())) {
        return Err(format!("{op} does not take --{k}"));
    }
    let m = if op == "agent" {
        let name = get("name").and_then(|n| tiles::agent_name(&n)).ok_or("--name: letters, digits, - and _, at most 24")?;
        if Tool::from_key(&name).is_some() || name == tiles::T3 {
            return Err(format!("{name:?} is the name of a tool Hyalo connects by itself"));
        }
        let line = serde_json::json!({
            "v": tiles::VERSION, "op": "agent", "tool": name, "session": get("session").ok_or("--session is needed")?,
            "state": get("state").ok_or("--state is needed")?, "project": get("project").unwrap_or_default(), "doing": get("doing").unwrap_or_default(),
        });
        tiles::parse(&line.to_string()).map_err(|e| format!("not a valid message: {e:?}"))?
    } else {
        let id = get("id").ok_or("--id is needed")?;
        let progress = match get("progress").as_deref() {
            None => None,
            Some("unknown") => Some(Progress::Unknown),
            Some(p) => Some(Progress::At(p.parse::<f32>().ok().filter(|p| (0.0..=1.0).contains(p)).ok_or("--progress is a number from 0 to 1, or unknown")?)),
        };
        let status = match get("status").as_deref() {
            None | Some("ok") => Status::Ok,
            Some("failed") => Status::Failed,
            Some("stopped") => Status::Stopped,
            Some(s) => return Err(format!("--status {s:?}: ok, failed or stopped")),
        };
        let m = match op {
            "push" => Msg::Push { id, title: get("title"), detail: get("detail"), progress, link: get("link") },
            "ask" => Msg::Ask { id, title: get("title"), detail: get("detail") },
            "done" => Msg::Done { id, status, detail: get("detail") },
            _ => Msg::Clear { id },
        };
        // What Hyalo would refuse is refused here already, with a reason.
        tiles::parse(&m.line()).map_err(|e| match e {
            tiles::Bad::Field => "a value is not allowed: --id takes letters, digits and ._:@/- (at most 64); --link must start with https://".to_string(),
            e => format!("not a valid message: {e:?}"),
        })?
    };
    Ok(m)
}

/// One message, if Hyalo listens.
fn send(m: &Msg) {
    if let Some(mut c) = pipe::name().and_then(|n| pipe::connect(&n, BUSY_MS)) {
        c.line(&m.line());
    }
}

/// What a hook of a tool said, passed on. Never slower than 100 ms, never anything but success, never a word on
/// the output: some tools read it.
fn hook(tool: &str) {
    let Some(tool) = Tool::from_key(tool) else { return };
    let started = Instant::now();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::stdin().take(1 << 20).read_to_string(&mut s);
        let _ = tx.send(s);
    });
    let Ok(payload) = rx.recv_timeout(Duration::from_millis(60)) else { return };
    let ppid = smooth_platform::wins::ancestry(std::process::id()).get(1).copied().unwrap_or(0);
    let Some(said) = tiles::hook(tool, &payload, ppid) else { return };
    if started.elapsed() < Duration::from_millis(80) {
        send(&Msg::Agent(said));
    }
}

/// The program a name stands for: Windows runs `.exe` files by name, but `npm` is `npm.cmd`.
fn find(program: &str) -> Option<std::path::PathBuf> {
    let p = std::path::Path::new(program);
    if p.components().count() > 1 || p.extension().is_some() {
        return None;
    }
    let exts = std::env::var("PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD".into());
    let path = std::env::var_os("PATH")?;
    let dirs = std::iter::once(std::env::current_dir().ok()?).chain(std::env::split_paths(&path));
    for d in dirs {
        for e in exts.split(';').filter(|e| !e.is_empty()) {
            let f = d.join(format!("{program}{}", e.to_ascii_lowercase()));
            if f.is_file() {
                return Some(f);
            }
        }
    }
    None
}

fn run(args: &[String]) -> ExitCode {
    let split = args.iter().position(|a| a == "--");
    let (opts, command) = match split {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (&args[..0], args),
    };
    let o = match options(opts) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("hyaloctl: {e}\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    let Some(program) = command.first() else {
        eprintln!("hyaloctl: run needs a command after --\n\n{HELP}");
        return ExitCode::from(2);
    };
    let get = |k: &str| o.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    // The command gets Ctrl+C as it always would; we stay to tell how it ended.
    console::outlive_ctrl_c();
    let started = Instant::now();
    let id = get("id").unwrap_or_else(|| format!("run-{}", std::process::id()));
    let title = get("title").unwrap_or_else(|| command.join(" "));
    let after = match get("after").map(|a| a.parse::<f32>()) {
        None => 0.0,
        Some(Ok(a)) if (0.0..=86_400.0).contains(&a) => a,
        Some(_) => {
            eprintln!("hyaloctl: --after takes seconds, such as 20\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    // The connection stays open while the command runs: if hyaloctl is killed, the tile says "stopped".
    let link = std::sync::Arc::new(std::sync::Mutex::new(pipe::name().and_then(|n| pipe::connect(&n, BUSY_MS))));
    let shown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let announce = {
        let (link, shown, run) = (link.clone(), shown.clone(), Msg::Run { id: id.clone(), title: tiles::clean(&title, tiles::MAX_TITLE) }.line());
        move || {
            let mut l = link.lock().unwrap();
            if l.as_mut().is_some_and(|c| c.line(&run)) {
                shown.store(true, std::sync::atomic::Ordering::SeqCst);
            } else {
                *l = None;
            }
        }
    };
    let (stop, quiet) = std::sync::mpsc::channel::<()>();
    if link.lock().unwrap().is_some() {
        if after <= 0.0 {
            announce();
        } else {
            // Only a command that takes its time gets a tile.
            std::thread::spawn(move || {
                if quiet.recv_timeout(Duration::from_secs_f32(after)) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                    announce();
                }
            });
        }
    }
    let spawn = |p: &std::ffi::OsStr| Command::new(p).args(&command[1..]).spawn();
    let child = match spawn(program.as_ref()) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match find(program) {
            Some(f) => spawn(f.as_os_str()),
            None => Err(e),
        },
        r => r,
    };
    let code: i64 = match child.and_then(|mut c| c.wait()) {
        Ok(s) => s.code().map_or(1, |c| c as i64),
        Err(e) => {
            // As a shell would say it.
            eprintln!("hyaloctl: {program}: {e}");
            let _ = stop.send(());
            if let Some(c) = link.lock().unwrap().as_mut().filter(|_| shown.load(std::sync::atomic::Ordering::SeqCst)) {
                c.line(&Msg::Done { id, status: Status::Failed, detail: Some(format!("Could not start: {e}")) }.line());
            }
            return ExitCode::from(127);
        }
    };
    let ms = started.elapsed().as_millis() as u64;
    let _ = stop.send(());
    let mut guard = link.lock().unwrap();
    if let Some(c) = guard.as_mut().filter(|_| shown.load(std::sync::atomic::Ordering::SeqCst)) {
        let ctrl_c = code as u32 == 0xC000013A;
        let (status, detail) = match code {
            0 => (Status::Ok, None),
            _ if ctrl_c => (Status::Stopped, Some("Stopped with Ctrl+C".to_string())),
            c => (Status::Failed, Some(format!("Exit code {c}"))),
        };
        if c.line(&Msg::Done { id, status, detail }.line()) {
            let mark = if code == 0 { "✓" } else { "✗" };
            let mut e = std::io::stderr();
            let _ = writeln!(e, "hyaloctl: {mark} {}", tiles::verdict(code, ms));
        }
    }
    drop(guard);
    // The exact code, also one that does not fit into a byte.
    std::process::exit(code as i32)
}
