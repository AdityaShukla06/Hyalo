#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod acts;
mod app;
mod clips;
mod cost;
mod ctl;
mod desk;
mod drill;
mod drop;
mod gadgets;
mod guard;
mod icons;
mod input;
mod install;
mod jobs;
mod layout;
mod live;
mod lyrics;
mod lyrics_win;
mod overlay;
mod phone;
mod pick;
mod prefs;
mod render;
mod search;
mod send;
mod shelf;
mod soak;
mod state;
mod surface;
mod take;
mod tiles;
mod tiles_app;
mod ui;
mod uia;
mod update;
mod views;
mod win;
mod window;

use smooth_platform::{taskbar, util};
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::*;

const HELP: &str = "hyalo [option]
  (nothing)     start, or open the settings of the running copy
  --settings    open the settings window (of the running copy, or of a new one)
  --try         start beside the Windows taskbar: nothing is hidden, and only keys you recorded are taken
  --probe-idle [off]  with --try: after a few seconds write what still runs to probe.txt and end;
                with off, every feature is switched off first
  --drill <name>  with --try: do something on a timetable, measure it, write drill.txt and end (drop, switcher, pour)
  --cost <feature> [seconds]  with --try: measure what one feature costs, unseen, add it to cost.txt and end
  --quit        end the running copy
  --restore     bring the Windows taskbar back
  --install     copy to your programs, with a shortcut
  --uninstall [--quiet [--purge]]  remove that copy; quiet asks nothing and keeps your settings, purge deletes them too
  --version";

/// How long to wait for Explorer where there is nothing else to do.
const PATIENCE: Duration = Duration::from_secs(2);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    if matches!(first, "--render" | "--help" | "-h" | "/?" | "--version" | "--hooks" | "--costs") || args.iter().any(|a| a == "--probe-idle") {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let end = |r: windows::core::Result<()>| {
        if let Err(e) = r {
            install::failed(&e);
            std::process::exit(1);
        }
    };
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    match first {
        "" | "--try" | "--settings" => {
            let drill = args.iter().position(|a| a == "--drill").and_then(|i| drill::Kind::parse(arg(i + 1)));
            let cost =
                args.iter().position(|a| a == "--cost").filter(|_| args.iter().any(|a| a == "--try")).map(|i| (&*Box::leak(arg(i + 1).to_string().into_boxed_str()), arg(i + 2).parse().unwrap_or(60)));
            run(
                args.iter().any(|a| a == "--try"),
                args.iter().any(|a| a == "--settings"),
                if args.iter().any(|a| a == "--probe-idle") { 1 + args.iter().any(|a| a == "off") as u8 } else { 0 },
                drill,
                cost,
            )
        }
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--guard" => guard::detach(arg(1).parse().unwrap_or(0)),
        // Plain windows for the switcher drill to switch between; they close by themselves.
        "--drill-windows" => drill::windows(arg(1).parse().unwrap_or(20), args.iter().any(|a| a == "still")),
        "--watch" => guard::watch(arg(1).parse().unwrap_or(0)),
        taskbar::PLACE => taskbar::place(&args[1..]),
        "--handover" => update::hand_over(arg(1).parse().unwrap_or(0), arg(2), &args[3.min(args.len())..]),
        "--restore" => {
            taskbar::restore();
            // Explorer moves the bar after it has answered; look again once it has.
            std::thread::sleep(Duration::from_secs(1));
            taskbar::settle();
            // And the user's own wallpaper, if a still picture of the live wallpaper replaced it.
            live::restore_wallpaper();
        }
        // Started by the shell for the live wallpaper; ends when the shell lets go of its input.
        "--wallpaper-host" => std::process::exit(smooth_platform::live::host()),
        "--quit" => {
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(win::Call::Quit) {
                guard::ended(pid, Duration::from_secs(10));
            }
        }
        "--install" => {
            install::sandbox();
            end(install::install())
        }
        "--uninstall" => {
            install::sandbox();
            let has = |f: &str| args.iter().any(|a| a == f);
            end(install::uninstall(has("--quiet"), has("--purge")))
        }
        "--claude-statusline" => install::claude_line(),
        // For checks on copies only: refuses unless HYALO_TOOLS_HOME points somewhere else than the real files.
        "--hooks" => tiles::check(arg(1), arg(2)),
        // What `scripts/cost.ps1` measures.
        "--costs" => cost::list(),
        "--version" => println!("{} {}", smooth_core::APP, env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}

fn run(trial: bool, settings: bool, probe: u8, drill: Option<drill::Kind>, cost: Option<(&'static str, u64)>) {
    let since = Instant::now();
    while !guard::alone() {
        // One that is about to end no longer answers. Then this one takes its place.
        if win::call(win::Call::Show).is_some() || since.elapsed() > Duration::from_secs(5) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let var = |k: &str| std::env::var(k).ok();
    let screens = var("HYALO_SCREEN").map_or(0, |s| s.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| *n < 32).fold(0, |bits, n| bits | 1 << n));
    // A drill only beside the real taskbar.
    let drill = drill.filter(|_| trial);
    let how = app::Run { trial, hands_off: var("HYALO_TEST").is_some() || probe > 0 || drill.is_some() || cost.is_some(), screens, probe, settings, drill, cost };
    win::CLOAKED.store(cost.is_some() || soak::unseen(drill), std::sync::atomic::Ordering::Relaxed);
    if !trial {
        // A copy that did not end properly may have left the taskbar hidden.
        taskbar::give_back(PATIENCE);
        guard::start();
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        // The message can carry a window title or a copied text, so of it only what we wrote ourselves is kept.
        let said = p.payload();
        let said = said.downcast_ref::<String>().map(String::as_str).or_else(|| said.downcast_ref::<&str>().copied()).unwrap_or_default();
        let at = p.location().map_or(String::new(), |l| format!("{}:{}", l.file(), l.line()));
        let thread = std::thread::current().name().unwrap_or("main").to_string();
        let trace = std::backtrace::Backtrace::force_capture();
        let text = format!("{} {}\n{at} in {thread}\n{}\n{trace}\n", smooth_core::APP, env!("CARGO_PKG_VERSION"), smooth_core::crash::clean(said));
        let _ = std::fs::write(util::data_dir().join("crash.txt"), text);
        before(p);
    }));
    match std::panic::catch_unwind(|| app::start(how)) {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            taskbar::give_back(PATIENCE);
            install::failed(&e);
            std::process::exit(1);
        }
        Err(_) => {
            taskbar::give_back(PATIENCE);
            std::process::exit(guard::PANIC as i32);
        }
    }
}
