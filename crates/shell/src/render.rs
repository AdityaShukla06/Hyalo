//! Draws any view into a file, without touching the screen: `hyalo --render home out.png`.
//! Used to look at the interface while working on it, and for the pictures in the docs.
use crate::state::*;
use crate::ui::*;
use crate::{layout, views};
use smooth_compose::{Bitmap, Gfx, Painter, Thumb};
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Agents, Config, Island};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Sky, Town, Weather};
use smooth_core::i18n::tr;
use smooth_core::ics::Event;
use smooth_core::release::{Note, Release, Version};
use smooth_core::removal::{Entry, Remove};
use smooth_core::stash::{Picture, Sort, StashKind};
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::{Plan, Window};
use smooth_core::{rect, Rect};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;

/// `what out.png [light] [scale=1.5] [down=400] [mode=lite] [wall=picture.jpg] [accent=#rrggbb]`; `down` scrolls a long page; with an accent the
/// picture is used as it is, so that several views can be put back into one scene.
pub fn run(args: &[String]) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let has = |f: &str| args.iter().any(|a| a == f);
        let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
        let gfx = Gfx::new()?;
        let scale: f32 = val("scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
        DOWN.store(val("down").and_then(|s| s.parse().ok()).unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
        let mut st = demo(!has("light"), val("wall"), val("accent").and_then(Color::parse));
        // The question before a mode, on the performance page.
        use smooth_core::config::Tier;
        st.level = match val("mode") {
            Some("lite") => Some(Tier::Lite),
            Some("balanced") => Some(Tier::Balanced),
            Some("full") => Some(Tier::Full),
            _ => None,
        };
        if let Some(t) = val("text").and_then(|t| t.parse().ok()) {
            st.cfg.access.text = t;
        }
        for (k, slot) in [("surface", 0), ("bar", 1), ("panels", 2)] {
            if let Some(v) = val(k) {
                let l = &mut st.cfg.look;
                *[&mut l.surface, &mut l.surface_bar, &mut l.surface_panels][slot] = v.into();
            }
        }
        // The bar's edge and style: `edge=left`, `style=attached`.
        if let Some(e) = val("edge").and_then(|e| smooth_core::config::Edge::ALL.iter().find(|x| format!("{x:?}").eq_ignore_ascii_case(e))) {
            st.cfg.bar.edge = *e;
        }
        if let Some(e) = val("style").and_then(|e| smooth_core::config::BarStyle::ALL.iter().find(|x| format!("{x:?}").eq_ignore_ascii_case(e))) {
            st.cfg.bar.style = *e;
        }
        // The switcher: `switch=ring`, with `windows=20` of them and the `chosen=3`rd picked.
        if let Some(s) = val("switch").and_then(|e| smooth_core::config::SwitchStyle::ALL.iter().find(|x| format!("{x:?}").eq_ignore_ascii_case(e))) {
            st.cfg.general.alt_tab_style = *s;
        }
        if let Some(n) = val("windows").and_then(|t| t.parse::<usize>().ok()) {
            let first = st.wins.clone();
            st.wins = (0..n)
                .map(|i| {
                    let w = &first[i % first.len()];
                    os::wins::Win { hwnd: 1000 + i as isize, title: if i < first.len() { w.title.clone() } else { format!("{} {}", w.title, i / first.len() + 1) }, minimized: false, ..w.clone() }
                })
                .collect();
            for (i, w) in st.wins.iter().enumerate() {
                if let Some(o) = first.get(i % first.len()).and_then(|f| st.owner.get(&f.hwnd)).cloned() {
                    st.owner.insert(w.hwnd, o);
                }
            }
            st.switch = st.wins.iter().map(|w| w.hwnd).collect();
            st.selected = st.selected.min(n.saturating_sub(1));
        }
        if let Some(k) = val("chosen").and_then(|t| t.parse::<usize>().ok()) {
            st.selected = k.min(st.switch.len().saturating_sub(1));
        }
        if let Some(c) = val("corners").and_then(|t| t.parse::<f32>().ok()) {
            st.cfg.look.corners = c / 100.0;
        }
        // Any setting at all, by its id: `set=look.font:Georgia`, `set=bar.icon_size:40`, `set=bar.minimal:on`.
        for s in args.iter().filter_map(|a| a.strip_prefix("set=")) {
            use smooth_core::features::{self as reg, Kind, Value};
            let ok = s.split_once(':').is_some_and(|(id, v)| {
                let v = match reg::find(id).map(|f| f.kind) {
                    Some(Kind::Switch) => Value::Bool(v == "on"),
                    Some(Kind::Choice(_)) => Value::Pick(v.into()),
                    Some(Kind::Slider { .. }) => Value::Num(v.parse().unwrap_or(f32::NAN)),
                    Some(Kind::Many(..) | Kind::List) => Value::List(v.split(',').map(String::from).collect()),
                    _ => Value::Text(v.into()),
                };
                reg::set(&mut st.cfg, id, &v)
            });
            if !ok {
                eprintln!("no such setting: {s}");
                std::process::exit(2);
            }
        }
        gfx.shared.set_family(&st.cfg.look.font);
        parts(&mut st, !has("light"));
        if has("contrast") {
            st.cfg.access.contrast = smooth_core::config::Follow::On;
            st.pal = crate::app::palette(&st, !has("light"), st.accent);
            parts(&mut st, !has("light"));
        }
        let name = args.first().map_or("bar", |s| s.as_str());
        if name == "layers" {
            let dir = std::path::PathBuf::from(args.get(1).map_or(".", |s| s.as_str()));
            let names: Vec<_> = args[2.min(args.len())..].iter().filter(|a| *a != "light" && !a.contains('=')).collect();
            // Sharp enough to be seen from up close.
            crate::icons::SIZE.store(256, std::sync::atomic::Ordering::Relaxed);
            let picture = |f: &str| val(f).and_then(|p| os::image::load(p, 512).ok()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            let mut icons = std::collections::HashMap::from([("Notes".to_string(), picture("icon"))]);
            icons.insert(format!("{}{}", crate::icons::FACE, val("face").unwrap_or("")), picture("face"));
            let staged = || {
                let mut st = demo(!has("light"), None, val("accent").and_then(Color::parse));
                st.notes[0].face = val("face").map(|f| smooth_core::toast::Face { path: f.into(), round: true });
                if let Some(p) = val("cover").and_then(|p| os::image::load(p, 640).ok()) {
                    let tint = smooth_core::color::accent(&p.rgba());
                    st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra), tint));
                }
                st
            };
            return layers(&gfx, staged, icons, &dir, &names, scale);
        }
        if name == "pets" {
            // Every picture of every animal, four times as large, on the island's glass.
            let (fw, fh) = views::pet::SIZE;
            let k = 4.0 * scale;
            let kinds = smooth_core::config::PetKind::ALL;
            let (w, h) = (fw * smooth_core::pet::FRAMES as f32 + 16.0, fh * kinds.len() as f32 + 16.0);
            let (pw, ph) = ((w * k) as u32, (h * k) as u32);
            let px = gfx.offscreen(pw, ph, k, |p| {
                p.fill(p.area(), 6.0, st.pal.solid);
                for (row, kind) in kinds.iter().enumerate() {
                    for n in 0..smooth_core::pet::FRAMES {
                        views::pet::draw(p, *kind, n, rect(8.0 + n as f32 * fw, 8.0 + row as f32 * fh, fw, fh), st.pal.dark);
                    }
                }
            })?;
            let out = args.get(1).cloned().unwrap_or("out.png".into());
            return os::image::save_png(std::path::Path::new(&out), &Pixels { w: pw, h: ph, bgra: px });
        }
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            std::process::exit(2);
        };
        let out = args.get(1).cloned().unwrap_or("out.png".into());
        // The first pass finds out which pictures are needed.
        for _ in 0..2 {
            let (w, h, px) = paint(&gfx, &st, &list, scale)?;
            let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
            for k in wanted {
                let i = crate::icons::load(&k).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                st.icons.borrow_mut().insert(k, i);
            }
            os::image::save_png(std::path::Path::new(&out), &Pixels { w, h, bgra: px })?;
        }
        Ok(())
    }
}

/// Which picture of the pet a still shows.
static PET_FRAME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// How far a long page is scrolled down, in pixels.
static DOWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// How the island on its own is pictured: 0 as one view, 1 the whole screen, 2 the whole screen with it open,
/// 3 upright on a side.
static SCENE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The layout decision, as a fresh install has it: the island on its own, no stat pills on the bar.
/// Live tiles and agents as they might be on a busy afternoon.
fn tile_scene(st: &mut State, which: &str) {
    use smooth_core::tiles::{Event, Msg as M, Need, Progress, Said, Status};
    let now = crate::tiles::ms();
    let b = &mut st.tiles.board;
    let push = |b: &mut smooth_core::tiles::Board, id: &str, title: &str, detail: &str, p: Option<f32>, ago: u64| {
        b.apply(1, M::Push { id: id.into(), title: Some(title.into()), detail: Some(detail.into()), progress: Some(p.map_or(Progress::Unknown, Progress::At)), link: None }, now - ago, false);
    };
    let agent = |b: &mut smooth_core::tiles::Board, tool: &str, session: &str, e: Event, project: &str, doing: &str, ago: u64| {
        let s = |e| M::Agent(Said { tool: tool.into(), session: session.into(), event: e, project: project.into(), doing: doing.into(), said: "cargo test --workspace".into(), ppid: 0 });
        b.apply(1, s(Event::Start), now - ago - 1000, false);
        b.apply(1, s(Event::Working), now - ago, false);
        if e != Event::Working {
            b.apply(1, s(e), now - 1000, false);
        }
    };
    let done = |b: &mut smooth_core::tiles::Board, id: &str, s: Status, detail: Option<&str>, ago: u64| {
        b.apply(1, M::Done { id: id.into(), status: s, detail: detail.map(String::from) }, now - ago, false);
    };
    match which {
        "one" => push(b, "deploy", "Deploying", "Uploading files", Some(0.4), 125_000),
        "unknown" => push(b, "train", "Training the model", "Epoch 3 of 10", None, 154_000),
        "done" => {
            push(b, "test", "cargo test", "", None, 49_000);
            done(b, "test", Status::Ok, None, 1000);
        }
        "agent" => agent(b, "claude", "s1", Event::Working, "HYALO", "Bash", 192_000),
        "three" => {
            push(b, "deploy", "Deploying", "Uploading files", Some(0.62), 125_000);
            push(b, "build", "cargo build --release", "", None, 73_000);
            done(b, "build", Status::Failed, Some("Exit code 101"), 1000);
            agent(b, "claude", "s1", Event::Asks(Need::Permission), "HYALO", "Bash", 240_000);
        }
        _ => {
            agent(b, "claude", "s1", Event::Asks(Need::Permission), "HYALO", "Bash", 240_000);
            push(b, "build", "cargo build --release", "", None, 73_000);
            done(b, "build", Status::Failed, Some("Exit code 101"), 1000);
            push(b, "deploy", "Deploying", "Uploading files", Some(0.62), 125_000);
            push(b, "train", "Training the model", "Epoch 3 of 10", None, 154_000);
            agent(b, "codex", "c1", Event::Working, "website", "apply_patch", 61_000);
            push(b, "test", "npm test", "", None, 31_000);
            done(b, "test", Status::Ok, None, 2000);
            agent(b, "hermes", "h1", Event::Done, "notes", "", 400_000);
            push(b, "sync", "Backing up photos", "1,204 of 3,000", Some(0.4), 1_500_000);
        }
    }
}

fn on_its_own(st: &mut State) {
    st.cfg.island.alone = true;
    st.cfg.bar.order.retain(|i| !smooth_core::island::pill_stat(*i) && *i != Island::Wallpaper && *i != Island::Github);
    (st.code, st.shot, st.notices) = (None, None, Default::default());
}

/// Six tray icons, three of them chosen for the bar.
fn demo_tray(st: &mut State) {
    for (id, label) in [
        ("Microsoft.Windows.Explorer", "Explorer"),
        (r"C:\Windows\System32\notepad.exe", "Notepad"),
        (r"C:\Windows\System32\Taskmgr.exe", "Task Manager"),
        ("MSEdge", "Microsoft Edge"),
        (r"C:\Windows\System32\SnippingTool.exe", "Snipping Tool"),
        (r"C:\Windows\System32\mstsc.exe", "Remote Desktop"),
    ] {
        let Some(p) = crate::icons::load(id) else { continue };
        let i = st.tray.len();
        st.icons.borrow_mut().insert(format!("tray:{i}"), Some(Bitmap::new(p.w, p.h, p.bgra.clone())));
        let mut icon = os::tray::Icon::default();
        icon.tip = label.into();
        icon.pin_key = id.into();
        icon.image = Some(Arc::new(p));
        st.tray.push(icon);
        if matches!(i, 0 | 2 | 3) {
            st.cfg.bar.toggle_tray_pin(id);
        }
    }
}

/// The first message, said by the island.
fn toast(st: &mut State) {
    if let Some(n) = st.notes.first().cloned() {
        let key = format!("{}/{}", n.aumid, n.title);
        st.tell(smooth_core::notices::Notice::with(smooth_core::notices::Kind::Message, &key, "", None, Said::Toast(Toast { note: n, to: To::Sender })));
    }
}

fn pick(st: &mut State, name: &str) -> Option<Vec<What>> {
    let page = |s: &str| Page::ALL.into_iter().find(|p| format!("{p:?}").to_lowercase() == s);
    let island = |s: &str| Island::ALL.iter().copied().find(|i| format!("{i:?}").to_lowercase() == s);
    Some(vec![match name {
        "bar" => {
            st.cfg.island.alone = false;
            return Some(vec![]);
        }
        "home" => {
            st.cfg.island.alone = false;
            What::Home
        }
        "taskbar" => {
            on_its_own(st);
            return Some(vec![]);
        }
        "taskbar-song" => {
            // The song and timer parts switched on: they take the island's old place on the taskbar.
            on_its_own(st);
            (st.cfg.bar.song, st.cfg.bar.timer) = (true, true);
            st.timer = Some(crate::state::Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1100), paused: None, focus: true });
            return Some(vec![]);
        }
        "screen" | "screen-open" | "screen-idle" | "screen-start" => {
            on_its_own(st);
            if name == "screen-idle" {
                (st.track, st.agents) = (None, None);
                st.events.clear();
            }
            let scene = match name {
                "screen-open" => 2,
                "screen-start" => 5,
                _ => 1,
            };
            SCENE.store(scene, std::sync::atomic::Ordering::Relaxed);
            return Some(vec![]);
        }
        "island-pet" | "island-pet-bird" | "island-pet-cat" | "island-pet-sleep" => {
            on_its_own(st);
            (st.track, st.agents) = (None, None);
            st.events.clear();
            st.cfg.island.resting = smooth_core::config::Resting::Pet;
            st.cfg.island.stats.clear();
            st.cfg.island.pet = match name {
                "island-pet-bird" => smooth_core::config::PetKind::Bird,
                "island-pet-cat" => smooth_core::config::PetKind::Cat,
                _ => smooth_core::config::PetKind::Hedgehog,
            };
            if name.ends_with("sleep") {
                PET_FRAME.store(smooth_core::pet::frame(smooth_core::pet::Pose::Sleep, false) as u8, std::sync::atomic::Ordering::Relaxed);
            }
            What::Island(Island::Pill)
        }
        "island" | "island-idle" | "island-side" | "island-side-idle" | "island-notch" | "island-notch-idle" | "island-notch-side" | "island-notch-alert" | "island-alert" => {
            on_its_own(st);
            if name.contains("notch") {
                st.cfg.island.shape = smooth_core::config::Shape::Notch;
            }
            if name.ends_with("alert") {
                toast(st);
            }
            let name = &*name.replace("-notch", "");
            if name.ends_with("idle") {
                (st.track, st.agents) = (None, None);
                st.events.clear();
            }
            if name.starts_with("island-side") {
                st.cfg.island.position = smooth_core::config::Spot::SideLeft;
                SCENE.store(3, std::sync::atomic::Ordering::Relaxed);
            }
            What::Island(Island::Pill)
        }
        // The code for the phone: shown, on a public network, the first time, and busy.
        "phone" | "phone-public" | "phone-first" | "phone-busy" => {
            on_its_own(st);
            let url = "HTTP://192.168.1.23:51234/K7QXR2MZ4WBTN6Y3HDJFLC5AVE/";
            st.phone.url = url.into();
            st.phone.qr = smooth_core::qr::encode(url).map(Rc::new);
            match name {
                "phone-public" => st.phone.problem = Some(PhoneProblem::Public("JioFiber".into())),
                "phone-first" => st.phone.first = true,
                "phone-busy" => {
                    st.phone.knocks = vec!["a".into()];
                    st.phone.asks = vec!["b".into()];
                    st.phone.jobs = vec![(1, "Holiday video.mp4".into(), 734_000_000, 2_100_000_000, false), (2, "IMG_2041.HEIC".into(), 1_900_000, 3_400_000, true)];
                    st.phone.received = vec!["IMG_2040.HEIC".into(), "Boarding pass.pdf".into()];
                }
                _ => {}
            }
            What::Phone
        }
        // The file shelf on the open island, and the clipboard tab beside it.
        "island-files" | "island-files-empty" | "island-clips" => {
            use smooth_core::shelf::{From, Thing};
            on_its_own(st);
            let utc = super::views::bar::utc(st);
            let win = std::path::PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".into()));
            let at = |p: &str| win.join(p).to_string_lossy().into_owned();
            for (t, thing, from) in [
                (9000, Thing::File(demo_picture(0, "Wallpaper\\Windows\\img0")), From::Screenshot),
                (7200, Thing::File(at("notepad.exe")), From::Dropped),
                (5000, Thing::File("D:/Gone/Quarterly report.pdf".into()), From::Dropped),
                (3600, Thing::Link("https://www.rust-lang.org/learn".into()), From::Dropped),
                (600, Thing::Text("Meet at the north entrance, 13:00. Bring the prints.".into()), From::Phone),
                (60, Thing::File(at("Fonts")), From::Dropped),
            ] {
                st.shelf.add(thing, utc - t, from);
            }
            let gone = st.shelf.items.iter().find(|i| i.name().starts_with("Quarterly")).map(|i| i.id);
            st.shelf_gone.extend(gone);
            if name.ends_with("empty") {
                st.shelf = Default::default();
            }
            (st.track, st.agents) = (None, None);
            let clips = name == "island-clips";
            // Room for every row in the picture.
            st.cfg.island.open_size = 140.0;
            st.tab = if clips { Tab::Stash } else { Tab::Files };
            st.cfg.island.last_tab = if clips { smooth_core::config::CardTab::Clips } else { smooth_core::config::CardTab::Files };
            What::Home
        }
        // Live tiles in the resting island: `island-tiles-<one|unknown|done|agent|three>`, and the open list.
        n if n.starts_with("island-tiles") => {
            on_its_own(st);
            (st.track, st.agents) = (None, None);
            st.events.clear();
            st.timer = None;
            st.cfg.alerts.agents = Agents::All;
            let which = n.strip_prefix("island-tiles-").unwrap_or("open");
            tile_scene(st, which);
            if which == "open" {
                st.cfg.island.open_size = 140.0;
                st.tab = Tab::Agents;
                st.cfg.island.last_tab = smooth_core::config::CardTab::Agents;
                What::Home
            } else {
                What::Island(Island::Pill)
            }
        }
        "island-open" | "island-open-idle" | "island-controls" | "island-today" | "island-notch-open" => {
            on_its_own(st);
            if name.contains("notch") {
                st.cfg.island.shape = smooth_core::config::Shape::Notch;
            }
            if name.ends_with("idle") {
                (st.track, st.agents) = (None, None);
                st.events.clear();
            }
            st.cfg.island.last_tab = match name {
                "island-controls" => smooth_core::config::CardTab::Controls,
                "island-today" => smooth_core::config::CardTab::Widgets,
                _ => smooth_core::config::CardTab::Music,
            };
            What::Home
        }
        // The music card: `music-<style>[-paused][-plain]`, each progress style and both backgrounds.
        n if n.starts_with("music-") => {
            use smooth_core::config::{MusicBack, Progress as P};
            on_its_own(st);
            st.cfg.island.last_tab = smooth_core::config::CardTab::Music;
            st.cfg.music.progress = match n.split('-').nth(1)? {
                "wave" => P::Wave,
                "pixels" => P::Pixels,
                "comet" => P::Comet,
                "shape" => P::Shape,
                "simple" => P::Simple,
                "hearts" => P::Hearts,
                _ => return None,
            };
            st.cfg.music.back = if n.contains("-plain") { MusicBack::Plain } else { MusicBack::Cover };
            if let Some(t) = &mut st.track {
                t.playing = !n.contains("-paused");
            }
            made_up_lyrics(st);
            soft(st);
            What::Home
        }
        "lyrics" | "lyrics-plain" => {
            st.cfg.music.lyrics_back = if name == "lyrics-plain" { smooth_core::config::MusicBack::Plain } else { smooth_core::config::MusicBack::Cover };
            made_up_lyrics(st);
            soft(st);
            What::Lyrics
        }
        "month" => {
            st.month = true;
            st.tab = Tab::Todo;
            What::Home
        }
        n if n.starts_with("notice-") || n.starts_with("island-dot") => {
            // One notice of each kind, as the queue shows it: in the top island, on a side, or in the bar.
            on_its_own(st);
            (st.track, st.agents) = (None, None);
            st.events.clear();
            use smooth_core::notices::{Kind, Notice};
            let kind = n.trim_start_matches("notice-").trim_end_matches("-side").trim_end_matches("-bar");
            let tell = |st: &mut State, k: Kind, key: &str, text: &str, v: Option<f32>, d: Said| {
                st.tell(Notice::with(k, key, text, v, d));
            };
            match kind {
                "volume" => tell(st, Kind::Volume, "", "", Some(0.42), Said::Plain),
                "brightness" => tell(st, Kind::Brightness, "panel", "", Some(0.6), Said::Plain),
                "caps" => tell(st, Kind::Lock, "", tr("Caps Lock on"), Some(1.0), Said::Plain),
                "charging" => tell(st, Kind::Power, "in", tr("Charging"), Some(0.54), Said::Plain),
                "unplugged" => tell(st, Kind::Power, "out", &format!("{} · 3 h 20 min {}", tr("On battery"), tr("left")), Some(0.8), Said::Plain),
                "low" => tell(st, Kind::BatteryLow, "low", &format!("{} · 35 min {}", tr("Battery low"), tr("left")), Some(0.18), Said::Plain),
                "bluetooth" => tell(st, Kind::Bluetooth, "Buds+", &format!("Buds {}", tr("connected")), Some(0.7), Said::Plain),
                "copied" => tell(st, Kind::Copied, "", tr("Copied"), None, Said::Plain),
                "download" => tell(st, Kind::Download, "live", "setup.exe · 45 MB", None, Said::Plain),
                "downloaded" => tell(st, Kind::Download, "done/setup.exe", "setup.exe", None, Said::File(r"C:\Users\Downloads\setup.exe".into())),
                "message" => {
                    toast(st);
                    toast(st);
                    toast(st);
                }
                // The microphone key, and the call pill with its mute button.
                "mic" => {
                    st.mic = smooth_platform::mic::Mic { present: true, muted: true, name: "Microphone".into() };
                    tell(st, Kind::Mic, "off", tr("Microphone muted"), None, Said::Plain);
                }
                "call" | "call-muted" => {
                    st.mic = smooth_platform::mic::Mic { present: true, muted: kind == "call-muted", name: "Microphone".into() };
                    st.cfg.mic.call_timer = true;
                    st.in_use.microphone = vec![r"C:\Program Files\Talk\talk.exe".into()];
                    st.in_use.since = vec![(st.in_use.microphone[0].clone(), super::views::bar::utc(st) - 1260)];
                }
                _ => {}
            }
            if n.starts_with("island-dot") {
                st.in_use.microphone = vec![r"C:\Program Files\Talk\talk.exe".into()];
                st.in_use.screen = vec![r"C:\Program Files\Rec\rec.exe".into()];
                st.in_use.since = vec![(st.in_use.microphone[0].clone(), super::views::bar::utc(st) - 600)];
                st.cfg.island.stats.clear();
                st.cfg.island.resting = smooth_core::config::Resting::Clock;
            }
            if n.ends_with("-side") {
                st.cfg.island.position = smooth_core::config::Spot::SideLeft;
                SCENE.store(3, std::sync::atomic::Ordering::Relaxed);
            }
            if n.ends_with("-bar") {
                st.cfg.island.alone = false;
            }
            What::Island(Island::Pill)
        }
        "notes" => {
            // What the island said: three apps, one chat counted.
            for (app, title, text, ago, count) in [
                ("Chat", "Ola", "See you at six", 120, 3),
                ("Mail", "Invoice 2026-114", "Your invoice is ready", 1500, 1),
                ("Chat", "Team", "Done for today", 3000, 1),
                (smooth_core::APP, "Battery low", "18%", 4000, 1),
            ] {
                let h = smooth_core::notices::Heard {
                    app: if app == smooth_core::APP { String::new() } else { app.into() },
                    name: app.into(),
                    title: title.into(),
                    text: text.into(),
                    at: super::views::bar::utc(st) - ago,
                    count,
                    ..Default::default()
                };
                st.history.add(h, 0);
            }
            st.tab = Tab::Notes;
            st.cfg.island.last_tab = smooth_core::config::CardTab::Notes;
            What::Home
        }
        "start" => What::Start,
        "search" => {
            st.drafts.insert(Field::Search, TextBox::new("no"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, "no");
            What::Start
        }
        "code" => What::Code,
        "update" | "updating" | "updated" | "stuck" => {
            st.update = new_version(name != "updated");
            match name {
                "updating" => st.update.stage = Stage::Fetching(0.46),
                "stuck" => st.update.stage = Stage::Failed(tr("What arrived is not what was published").into()),
                _ => {}
            }
            What::Update
        }
        "clips" | "clips-pictures" | "clips-search" | "clips-empty" | "shot" | "pill-shot" => {
            copy(st);
            if name.ends_with("pictures") {
                st.sort = Sort::Pictures;
            }
            if name.ends_with("search") {
                st.drafts.insert(Field::Clips, TextBox::new("the"));
            }
            if name.ends_with("empty") {
                st.stash = Default::default();
            }
            st.field = Some(Field::Clips);
            st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            st.selected = st.newest();
            match name {
                "shot" => What::Shot,
                "pill-shot" => {
                    (st.track, st.code) = (None, None);
                    What::Island(Island::Pill)
                }
                _ => What::Clips,
            }
        }
        "about" => {
            st.update = new_version(true);
            What::Settings(Page::About)
        }
        "newer" => {
            st.update = new_version(true);
            What::Home
        }
        "switcher" => What::Switcher,
        "windows" => What::Windows("Notes".into()),
        "media-preview" | "media-paused" => {
            let id = "MSEdge";
            st.players.push(os::media::Player { key: 1, app: id.into(), playing: name == "media-preview", can_play_pause: true, can_prev: true, can_next: true });
            st.owner.insert(401, id.into());
            st.wins.push(os::wins::Win { hwnd: 401, title: "Northern Lights - The Quiet Hours".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: true, monitor: 1 });
            What::Windows(id.into())
        }
        "carried" => What::Carried(61),
        "quick" => What::Quick(Quick::Main),
        "taskbar-full" | "taskbar-joined" | "taskbar-attached" | "taskbar-minimal" => {
            on_its_own(st);
            demo_tray(st);
            st.langs = vec![
                os::lang::Layout { hkl: 1, short: "EN".into(), name: "English (United States)".into(), on: true },
                os::lang::Layout { hkl: 2, short: "HI".into(), name: "Hindi (India)".into(), on: false },
            ];
            st.cfg.bar.battery_percent = true;
            st.cfg.bar.style = match name {
                "taskbar-joined" => smooth_core::config::BarStyle::Joined,
                "taskbar-attached" => smooth_core::config::BarStyle::Attached,
                _ => smooth_core::config::BarStyle::Islands,
            };
            st.cfg.bar.minimal = name == "taskbar-minimal";
            return Some(vec![]);
        }
        "taskbar-widgets" | "taskbar-widgets-2" | "taskbar-widgets-3" => {
            // Three widgets on the bar, with made-up sources.
            use smooth_core::config::BarWidget as W;
            on_its_own(st);
            demo_tray(st);
            st.cfg.bar.widgets = match name {
                "taskbar-widgets" => vec![W::Song, W::Gif, W::Bin],
                "taskbar-widgets-2" => vec![W::Github, W::Batteries, W::Storage],
                _ => vec![W::Ai, W::Followers, W::Mic],
            };
            st.barw.bin = Some((3_650_000_000, 214));
            st.barw.followers = Some(1284);
            st.barw.youtube = Some((Some(48_200), 2_310_000));
            st.mic = smooth_platform::mic::Mic { present: true, muted: false, name: "Microphone".into() };
            st.net.devices = vec![
                os::net::Bluetooth { name: "MX Master 3S mouse".into(), connected: true, battery: Some(82) },
                os::net::Bluetooth { name: "WH-1000XM5".into(), connected: true, battery: Some(14) },
                os::net::Bluetooth { name: "Keyboard K380".into(), connected: true, battery: None },
            ];
            // A small strip of a ball that rises and falls, the way a decoded GIF arrives.
            let (w, h, n) = (45u32, 45u32, 8u32);
            let mut strip = vec![0u8; (w * n * h * 4) as usize];
            for f in 0..n {
                let cy = 30.0 - 18.0 * ((f as f32 / n as f32) * std::f32::consts::PI).sin();
                for y in 0..h {
                    for x in 0..w {
                        let d = ((x as f32 - 22.0).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                        if d < 9.0 {
                            let i = ((y * w * n + f * w + x) * 4) as usize;
                            strip[i..i + 4].copy_from_slice(&[60, 160, 250, 255]);
                        }
                    }
                }
            }
            st.cfg.bar.gif = "demo.gif".into();
            st.barw.gif = Some(crate::state::Gif { path: "demo.gif".into(), sheet: Bitmap::new(w * n, h, strip), frames: n, w, h, ms: 80 });
            return Some(vec![]);
        }
        "tray-quick" | "tray-pins" | "tray-bar" => {
            demo_tray(st);
            match name {
                "tray-bar" => {
                    st.cfg.bar.order.retain(|i| !matches!(i, Island::Wallpaper | Island::Github | Island::Ai));
                    st.tasks.retain(|t| matches!(t.id.as_str(), "Microsoft.Windows.Explorer" | "MSEdge" | "Notes"));
                    st.code = None;
                    return Some(vec![]);
                }
                "tray-quick" => What::Quick(Quick::Main),
                _ => What::Quick(Quick::Tray),
            }
        }
        "wifi" => What::Quick(Quick::Wifi),
        "bluetooth" => What::Quick(Quick::Bluetooth),
        "mixer" | "mixer-empty" => {
            st.mixer = true;
            if name == "mixer-empty" {
                st.sound.sessions.clear();
            }
            What::Quick(Quick::Main)
        }
        "sound" => What::Quick(Quick::Sound),
        "power" => What::Quick(Quick::Power),
        "weather" => What::Weather,
        "menu" => What::Menu(Menu::App("Notes".into())),
        "menu-start" => What::Menu(Menu::StartApp("Notes".into())),
        "menu-uninstall" => What::Menu(Menu::Uninstall("Notes".into())),
        "tip" => What::Tip("Visual Studio Code".into()),
        "welcome0" => What::Welcome(0),
        "welcome1" => What::Welcome(1),
        "welcome2" => What::Welcome(2),
        "island-widgets" => {
            on_its_own(st);
            st.cfg.island.last_tab = smooth_core::config::CardTab::Widgets;
            st.cfg.widgets = Default::default();
            st.cfg.widgets.items.clear();
            st.cfg.widgets.island.clear();
            for k in [smooth_core::widgets::Kind::Clock, smooth_core::widgets::Kind::Weather, smooth_core::widgets::Kind::Stats, smooth_core::widgets::Kind::Todo] {
                let id = st.cfg.widgets.add_island(k).unwrap();
                if k == smooth_core::widgets::Kind::Clock {
                    let c = st.cfg.widgets.get_mut(id).unwrap();
                    c.set(smooth_core::widgets::opt::ZONE, "Tokyo Standard Time");
                    c.set(smooth_core::widgets::opt::CITY, "Tokyo");
                }
            }
            What::Home
        }
        // A desktop with several widgets on the wallpaper.
        "desk" | "desk-bare" => {
            use smooth_core::widgets::{opt, Corner, Kind as K, Look, Size, Spot, Widget};
            st.cfg.widgets.items.clear();
            st.cfg.widgets.island.clear();
            let bare = name == "desk-bare";
            let put = |st: &mut State, id: u32, kind: K, size: Size, corner: Corner, dx: f32, dy: f32, look: Look, opts: &[(&str, &str)]| {
                let mut c = Widget { id, kind, size, look, desk: Some(Spot { screen: "D1".into(), corner, dx, dy }), ..Default::default() };
                for (k, v) in opts {
                    c.set(k, v);
                }
                st.cfg.widgets.items.push(c);
            };
            let l = if bare { Look::Bare } else { Look::Card };
            put(st, 1, K::DayClock, Size::M, Corner::TopLeft, 80.0, 70.0, Look::Bare, &[(opt::STYLE, "spaced")]);
            put(st, 2, K::Clock, Size::M, Corner::TopRight, 48.0, 48.0, l, &[(opt::ZONE, "Tokyo Standard Time"), (opt::CITY, "Tokyo")]);
            put(st, 3, K::Weather, Size::S, Corner::TopRight, 48.0, 228.0, l, &[]);
            put(st, 4, K::Stats, Size::S, Corner::TopRight, 228.0, 228.0, l, &[]);
            put(st, 5, K::Today, Size::L, Corner::BottomRight, 48.0, 48.0, l, &[]);
            put(st, 6, K::Todo, Size::M, Corner::BottomLeft, 48.0, 48.0, l, &[]);
            put(st, 7, K::Focus, Size::S, Corner::BottomLeft, 48.0, 228.0, l, &[]);
            put(st, 8, K::Photo, Size::S, Corner::BottomRight, 410.0, 48.0, Look::Card, &[]);
            st.gadgets.photos.insert(8, st.gadgets.photos[&0].clone());
            SCENE.store(4, std::sync::atomic::Ordering::Relaxed);
            return Some(vec![]);
        }
        n if n.starts_with("w-") => {
            use smooth_core::widgets::{opt, Kind as K, Look, Size, Spot, Widget};
            let rest = &n[2..];
            let kind = K::ALL.iter().copied().filter(|k| rest == k.key() || rest.starts_with(&format!("{}-", k.key()))).max_by_key(|k| k.key().len())?;
            let mut c = Widget { id: 9, kind, desk: Some(Spot::default()), ..Default::default() };
            if kind == K::DayClock {
                c.look = Look::Bare;
            }
            for t in rest[kind.key().len()..].split('-').filter(|t| !t.is_empty()) {
                match t {
                    "s" => c.size = Size::S,
                    "m" => c.size = Size::M,
                    "l" => c.size = Size::L,
                    "bare" => c.look = Look::Bare,
                    "card" => c.look = Look::Card,
                    "plain" => c.set(opt::PLAIN, "1"),
                    "seconds" => c.set(opt::SECONDS, "1"),
                    "tokyo" => {
                        c.set(opt::ZONE, "Tokyo Standard Time");
                        c.set(opt::CITY, "Tokyo");
                    }
                    "warm" => c.set(opt::COLOUR, "#ffd9a8"),
                    "timer" => st.timer = Some(Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1112), paused: None, focus: true }),
                    "empty" => {
                        st.weather = None;
                        st.gadgets = Default::default();
                        st.cfg.weather.town = None;
                        st.todos.clear();
                        st.cpu.clear();
                    }
                    style => c.set(opt::STYLE, style),
                }
            }
            if kind == K::Photo && !rest.contains("empty") {
                st.gadgets.photos.insert(9, st.gadgets.photos[&0].clone());
            }
            st.cfg.widgets.items = vec![c];
            What::Desk(9)
        }
        _ => match name.split_once('-') {
            Some(("settings", p)) => What::Settings(page(p)?),
            Some(("widget", i)) => What::Widget(island(i)?),
            Some(("pill", mode)) => {
                if mode != "music" {
                    st.track = None;
                }
                match mode {
                    "toast" => toast(st),
                    "agent" => {
                        st.agents = Some(vec![agent("Dark theme for the settings", Phase::Question)]);
                        st.tiles.board.t3(&[agent("Dark theme for the settings", Phase::Working)], 0);
                        st.tiles.board.t3(st.agents.as_ref().unwrap(), crate::tiles::ms());
                    }
                    "agents" => {
                        st.agents = Some(vec![agent("Dark theme for the settings", Phase::Working), agent("Release notes", Phase::Working)]);
                        st.tiles.board.t3(st.agents.as_ref().unwrap(), crate::tiles::ms() - 95_000);
                    }
                    "code" => {}
                    "volume" => {
                        st.tell(smooth_core::notices::Notice::with(smooth_core::notices::Kind::Volume, "", "", Some(0.5), Said::Plain));
                    }
                    "timer" => st.timer = Some(Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1112), paused: None, focus: true }),
                    _ => {}
                }
                st.cfg.alerts.agents = Agents::All;
                if mode != "code" {
                    st.code = None;
                }
                if mode == "next" {
                    st.events[0].start = st.now + 720;
                }
                What::Island(Island::Pill)
            }
            _ => return None,
        },
    }])
}

/// A picture for made-up data: from the folder in `HYALO_PICTURES`, when it is set, else one Windows comes with.
fn demo_picture(i: usize, windows: &str) -> String {
    let own = std::env::var("HYALO_PICTURES").ok().and_then(|d| {
        let mut all: Vec<_> = std::fs::read_dir(d).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jpg")).collect();
        all.sort();
        (!all.is_empty()).then(|| all[i % all.len()].to_string_lossy().into_owned())
    });
    own.unwrap_or_else(|| format!("C:\\Windows\\Web\\{windows}.jpg"))
}

/// Somebody has been copying for a while.
fn copy(st: &mut State) {
    let utc = os::util::now();
    let mut put = |k, ago, p| {
        st.stash.push(k, utc - ago, p);
    };
    let mut at = 86400 * 3;
    for (i, name) in [
        "Screen\\img105",
        "Wallpaper\\ThemeB\\img25",
        "Wallpaper\\ThemeC\\img30",
        "Screen\\img104",
        "Wallpaper\\ThemeD\\img33",
        "Wallpaper\\ThemeA\\img21",
        "Wallpaper\\Windows\\img19",
        "Screen\\img101",
    ]
    .into_iter()
    .enumerate()
    {
        let path = demo_picture(i, name);
        if let Ok(Pixels { w, h, .. }) = os::image::load(&path, 4096) {
            let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
            put(StashKind::Image(path), at, Some(Picture { w, h, bytes, shot: i % 2 == 1 }));
            at /= 3;
        }
    }
    put(StashKind::Text("#2f7cf6".into()), 400, None);
    put(
        StashKind::Text("The harbour office opens at eight. Bring the blue folder and both sets of keys, and ask for the tide table at the desk.\n\nThe boat leaves from the second pier.".into()),
        200,
        None,
    );
    put(StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), r"C:\Windows\win.ini".into()]), 120, None);
    put(StashKind::Text("https://www.rust-lang.org/learn".into()), 50, None);
    if let Some(i) = st.stash.items.iter().find(|i| i.shot()) {
        st.shot = Some(Shot { id: i.id, until: Instant::now() + Duration::from_secs(60), away: false });
    }
}

/// The parts of views, each in a file of its own and without the glass, for putting them together elsewhere.
/// `layers.json` says where everything goes. A view can have a value: `pill-volume:0.4`, `search:timer 10`.
fn layers(gfx: &Rc<Gfx>, demo: impl Fn() -> State, mut icons: std::collections::HashMap<String, Option<Rc<Bitmap>>>, dir: &std::path::Path, names: &[&String], scale: f32) -> Result<()> {
    let _ = std::fs::create_dir_all(dir);
    let sh = &gfx.shared;
    let four = |r: Rect| serde_json::json!([r.x, r.y, r.w, r.h]);
    let hex = |c: Color| serde_json::json!([c.r, c.g, c.b, c.a]);
    let mut all = serde_json::Map::new();
    for (n, full) in names.iter().enumerate() {
        let (name, value) = full.split_once(':').unwrap_or((full, ""));
        let mut st = demo();
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            continue;
        };
        let number = value.parse::<f32>().ok();
        match (name, number) {
            ("pill-volume", Some(v)) => st.sound.volume = v,
            ("pill-timer", Some(v)) => st.timer = Some(Timer { total: 600, ends: Instant::now(), paused: None, focus: false }).map(|t| Timer { ends: t.ends + Duration::from_secs_f32(v), ..t }),
            ("switcher", Some(v)) => {
                st.selected = v as usize;
                st.switch.truncate(6);
            }
            ("search", _) if !value.is_empty() => {
                st.drafts.insert(Field::Search, TextBox::new(value));
                st.results = crate::search::results(&st, value);
                st.selected = 0;
            }
            _ => {}
        }
        let mut ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let whole = list.is_empty();
        let parts: Vec<(What, Rect)> = if whole {
            layout::islands(&st, sh, &mut ctx, None).into_iter().map(|(i, r)| (What::Island(i), r)).collect()
        } else {
            let s = views::size(&st, sh, ctx, &list[0]);
            vec![(list[0].clone(), rect(0.0, 0.0, s.0, s.1))]
        };
        for (what, r) in parts {
            let key = match &what {
                What::Island(i) if whole => format!("{full}/{}", format!("{i:?}").to_lowercase()),
                _ => full.to_string(),
            };
            let file = |k: &str| format!("{n}{}{k}.png", if whole { key.rsplit('/').next().unwrap_or("") } else { "" });
            let mut out = Out::default();
            // Twice: the first time finds out which pictures are needed.
            for _ in 0..2 {
                st.icons.borrow_mut().extend(icons.clone());
                let (w, h) = ((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale, |p| {
                    p.inner(rect(0.0, 0.0, r.w, r.h), |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        views::draw(&mut ui, &what);
                        out = ui.out;
                    });
                    if let Some((a, h)) = out.body {
                        p.clip(a);
                        p.inner(rect(a.x, a.y, a.w, h), |p| views::body(&mut Ui::new(p, &st, ctx), &what));
                        p.unclip();
                    }
                })?;
                os::image::save_png(&dir.join(file("")), &Pixels { w, h, bgra })?;
                for k in st.wanted.borrow_mut().drain() {
                    icons.entry(k.clone()).or_insert_with(|| crate::icons::load(&k).map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                }
            }
            let mut sprites = vec![];
            for (i, s) in out.sprites.iter().enumerate() {
                let (w, h) = ((s.r.w * scale * 1.5).ceil() as u32, (s.r.h * scale * 1.5).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale * 1.5, |p| draw_sprite(p, &st.pal, &s.draw, p.area()))?;
                let name = file(&format!("-{i}"));
                os::image::save_png(&dir.join(&name), &Pixels { w, h, bgra })?;
                sprites.push(serde_json::json!({ "key": s.key, "at": four(s.r), "file": name }));
            }
            let view = serde_json::json!({
                "file": file(""), "at": four(r), "radius": views::radius(&st, &what, r.h), "sprites": sprites,
                "ring": out.ring.map(|(r, q)| serde_json::json!([r.x, r.y, r.w, r.h, q])),
                "wave": out.wave.map(|(r, c)| serde_json::json!({ "at": four(r), "colour": hex(c) })),
                "caret": out.caret.map(four),
                "windows": out.thumbs.iter().map(|s| serde_json::json!({ "id": s.source, "at": four(s.at), "turn": s.tilt.turn, "lean": s.tilt.lean, "fade": s.tilt.fade })).collect::<Vec<_>>(),
                "spots": out.spots.iter().map(|s| serde_json::json!({ "name": s.label, "at": four(s.r) })).collect::<Vec<_>>(),
            });
            all.insert(key, view);
        }
        let p = &st.pal;
        all.insert("palette".into(), serde_json::json!({ "accent": hex(p.accent), "text": hex(p.text), "dim": hex(p.dim), "rim": hex(p.rim), "top": hex(p.tint.0), "bottom": hex(p.tint.1) }));
    }
    let _ = std::fs::write(dir.join("layers.json"), serde_json::Value::Object(all).to_string());
    Ok(())
}

fn new_version(newer: bool) -> Update {
    let own = Version::own();
    let item = |t: &str| Note::Item(t.into());
    let notes = vec![
        Note::Head("New".into()),
        item("Hyalo updates itself: the pill tells when there is a new version, one click brings it."),
        item("Windows can be moved to another screen by dragging their preview."),
        Note::Head("Better".into()),
        item("Alt+Tab lays windows out wider than tall."),
        item("Notifications show the picture of whoever wrote."),
    ];
    let version = if newer { Version(own.0, own.1 + 1, 0) } else { own };
    let release = Release { version, notes, url: String::new(), size: 1, sum: String::new(), page: String::new() };
    Update { release: Some(release), stage: Stage::Rest, looked: Some(Date::new(2026, 5, 14).at(16 * 60)) }
}

fn agent(title: &str, phase: Phase) -> Agent {
    Agent { id: title.into(), title: title.into(), project: "Notes".into(), run: String::new(), phase }
}

/// The colours of the island, the bar and the panels, from their surfaces.
fn parts(st: &mut State, dark: bool) {
    use smooth_core::surface::Part;
    st.pals = [Part::Island, Part::Bar, Part::Panels].map(|p| crate::app::surface_palette(st, p, dark, st.accent));
}

/// Glass as the compositor would draw it. The wallpaper behind is already blurred, as live glass sees it.
fn glass(p: &mut Painter, st: &State, w: &What, r: Rect, radius: f32) {
    use smooth_core::surface::{base, Backdrop, Now};
    let pal = st.pal_for(w);
    let s = st.cfg.look.surface_of(crate::state::part(w));
    for i in (1..=14).rev() {
        let g = i as f32 * 1.6;
        p.fill(rect(r.x - g, r.y - g + 5.0, r.w + 2.0 * g, r.h + 2.0 * g), radius + g, Color::BLACK.alpha(if pal.dark { 0.018 } else { 0.007 }));
    }
    match base(s, &Now { transparency: st.look.transparency, ..Now::default() }) {
        Backdrop::Plain => p.fill(r, radius, pal.solid),
        Backdrop::Metal => {
            let (a, b) = (pal.tint.0.alpha(1.0), pal.tint.1.alpha(1.0));
            p.fill_gradient(r, radius, &[(0.0, a.mix(b, 0.1)), (0.32, a.mix(Color::WHITE, 0.2)), (0.55, a.mix(b, 0.5)), (1.0, b)], false);
        }
        _ => p.fill_gradient(r, radius, &[(0.0, pal.tint.0), (1.0, pal.tint.1)], false),
    }
    p.stroke(r, radius, 1.0, pal.rim);
}

/// The glass of a notch: flat where it meets the edge (the top, or the left with `side`), with the two inward
/// curves there.
fn notch(p: &mut Painter, st: &State, w: &What, r: Rect, radius: f32, side: bool) {
    let pal = st.pal_for(w);
    let q = radius.min(r.w / 2.0).min(r.h / 2.0);
    let body = if side { rect(r.x - q, r.y, r.w + q, r.h) } else { rect(r.x, r.y - q, r.w, r.h + q) };
    p.fill_gradient(body, q, &[(0.0, pal.tint.0), (1.0, pal.tint.1)], false);
    p.stroke(body, q, 1.0, pal.rim);
    let c = (q.min(r.w.min(r.h) / 2.0) * 0.7).round();
    if side {
        p.fillet(r.x, r.y - c, c, (false, true), pal.tint.0);
        p.fillet(r.x, r.bottom(), c, (false, false), pal.tint.1);
    } else {
        p.fillet(r.x - c, r.y, c, (true, false), pal.tint.0);
        p.fillet(r.right(), r.y, c, (false, false), pal.tint.0);
    }
}

/// One view the way the compositor would show it.
pub fn view(p: &mut Painter, st: &State, ctx: Ctx, w: &What, r: Rect) -> Out {
    let mut out = Out::default();
    let pal = st.pal_for(w);
    p.inner(r, |p| {
        // The soft cover picture lies under everything: find out where, without showing that pass.
        if let Some(s) = &st.soft {
            p.clip(rect(0.0, 0.0, 0.0, 0.0));
            let mut ui = Ui::new(p, st, ctx);
            ui.c = pal;
            views::draw(&mut ui, w);
            let soft = ui.out.soft;
            p.unclip();
            if let Some((r, q)) = soft {
                let side = smooth_core::music::SOFT;
                p.image(&Bitmap::new(side, side, s.2.to_vec()), r, q, 1.0);
            }
        }
        let mut ui = Ui::new(p, st, ctx);
        ui.c = pal;
        views::draw(&mut ui, w);
        out = ui.out;
        if let Some(m) = &out.meter {
            smooth_compose::meter::still(p, m.r, &m.look, m.at, m.fill, m.track, m.playing);
        }
        for g in &out.gauges {
            views::tiles::still(p, g);
        }
        if let Some((r, q)) = out.ring {
            p.stroke(r, q, 2.0, pal.accent);
        }
        for s in &out.sprites {
            if let Drawn::Flip { frames, .. } = &s.draw {
                // A still picture shows the first frame of the strip.
                p.clip(s.r);
                draw_sprite(p, &pal, &s.draw, rect(s.r.x, s.r.y, s.r.w * *frames as f32, s.r.h));
                p.unclip();
            } else {
                draw_sprite(p, &pal, &s.draw, s.r);
            }
        }
        if let Some((r, c)) = out.wave {
            for i in 0..5 {
                let h = r.h * [0.45, 0.8, 1.0, 0.6, 0.3][i];
                p.fill(rect(r.x + i as f32 * 5.6, r.cy() - h / 2.0, 3.4, h), 1.7, c);
            }
        }
        if let Some((r, t, s)) = &out.marquee {
            p.text(t, *r, *s);
        }
        if let Some((r, _)) = out.spin {
            views::widget::record(p, st, &pal, r);
        }
        if let Some((r, c, style, n, _)) = out.spectrum {
            views::widget::spectrum_still(p, r, c, style, n);
        }
        if let Some((r, kind, _)) = out.pet {
            views::pet::draw(p, kind, PET_FRAME.load(std::sync::atomic::Ordering::Relaxed) as usize, r, pal.dark);
        }
        if let Some(r) = out.caret {
            p.fill(r, 0.8, pal.accent);
        }
        for s in &out.thumbs {
            shot_still(p, s);
        }
        if let Some((r, h)) = out.body {
            p.clip(r);
            let down = (DOWN.load(std::sync::atomic::Ordering::Relaxed) as f32).min((h - r.h).max(0.0));
            p.inner(rect(r.x, r.y - down, r.w, h), |p| {
                let mut ui = Ui::new(p, st, ctx);
                ui.c = pal;
                views::body(&mut ui, w);
                let o = ui.out;
                for g in &o.gauges {
                    views::tiles::still(p, g);
                }
                if let Some((r, q)) = o.ring {
                    p.stroke(r, q, 2.0, pal.accent);
                }
                if let Some(c) = o.caret {
                    p.fill(c, 0.8, pal.accent);
                }
            });
            p.unclip();
        }
    });
    out
}
fn paint(gfx: &Rc<Gfx>, st: &State, list: &[What], scale: f32) -> Result<(u32, u32, Vec<u8>)> {
    let sh = &gfx.shared;
    // Large text makes everything but the windows of their own grow, as `overlay::growth` does on a screen.
    let window = matches!(list.first(), Some(What::Settings(_) | What::Lyrics | What::Desk(_)));
    let k = if window { 1.0 } else { smooth_core::config::growth(st.cfg.general.scale, views::settings::text_scale(st), 1080.0) };
    let scale = scale * k;
    let mut ctx = Ctx { apps: 10, monitor: 1, w: 1920.0 / k, h: 1080.0 / k };
    // The lyrics window is drawn at the size it opens with.
    if matches!(list.first(), Some(What::Lyrics)) {
        (ctx.w, ctx.h) = (views::lyrics::W, views::lyrics::H);
    }
    let scene = SCENE.load(std::sync::atomic::Ordering::Relaxed);
    let (w, h) = match list.first() {
        // Only at the bottom is a strip enough.
        None if matches!(scene, 1 | 2 | 4 | 5) || st.cfg.bar.edge != smooth_core::config::Edge::Bottom => (ctx.w, ctx.h),
        None => (ctx.w, 130.0),
        Some(What::Island(Island::Pill)) if scene == 3 => {
            let s = views::bar::upright_size(st);
            (s.1 + 80.0, s.0 + 80.0)
        }
        Some(x) => {
            let s = views::size(st, sh, ctx, x);
            (s.0 + 80.0, s.1 + 80.0)
        }
    };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let px = gfx.offscreen(pw, ph, scale, |p| {
        match &st.wallpaper {
            Some(b) => p.image(b, p.area(), 0.0, 1.0),
            None => p.fill_gradient(p.area(), 0.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true),
        }
        match list.first() {
            None if scene == 4 => {
                let items = st.cfg.widgets.on_screen("D1", (1920.0, 1080.0));
                for (id, r) in items {
                    desk(p, st, ctx, id, r);
                }
            }
            Some(What::Desk(id)) => {
                let s = views::size(st, sh, ctx, &What::Desk(*id));
                desk(p, st, ctx, *id, rect(40.0, 40.0, s.0, s.1));
            }
            None => {
                let grown = (scene == 2).then(|| (Island::Pill, views::size(st, sh, ctx, &What::Home)));
                let all = layout::islands(st, sh, &mut ctx, grown);
                let parts: Vec<Rect> = all.iter().filter(|(i, _)| !(*i == Island::Pill && st.alone()) && grown.is_none_or(|g| g.0 != *i)).map(|p| p.1).collect();
                let joined = layout::backing(st, ctx, &parts);
                if let Some((r, radius)) = joined {
                    let r = r.offset(0.0, h - ctx.h);
                    glass(p, st, &What::Island(Island::Apps), r, radius);
                }
                for (i, r) in all {
                    // On the bar alone, the island on its own is up at the top, out of the picture.
                    if scene == 0 && i == Island::Pill && st.alone() {
                        continue;
                    }
                    let r = r.offset(0.0, h - ctx.h);
                    let what = if grown.is_some() && i == Island::Pill { What::Home } else { What::Island(i) };
                    let bare = joined.is_some() && matches!(what, What::Island(_)) && !(i == Island::Pill && st.alone());
                    if !bare {
                        glass(p, st, &what, r, views::radius(st, &what, r.h));
                    }
                    view(p, st, ctx, &what, r);
                }
                // Start, open beside its button.
                if scene == 5 {
                    if let Some(a) = layout::islands(st, sh, &mut ctx, None).into_iter().find(|i| i.0 == Island::Apps).map(|i| i.1) {
                        let first = if a.h > a.w { rect(a.x, a.y, a.w, a.w) } else { rect(a.x, a.y, a.h, a.h) };
                        let s = views::size(st, sh, ctx, &What::Start);
                        let r = layout::above(st, ctx, first, s, 10.0);
                        glass(p, st, &What::Start, r, views::radius(st, &What::Start, r.h));
                        view(p, st, ctx, &What::Start, r);
                    }
                }
            }
            Some(x) if st.alone() && st.cfg.island.shape == smooth_core::config::Shape::Notch && matches!(x, What::Island(Island::Pill) | What::Home) => {
                // Attached to the edge of the picture, as it is to the edge of the screen.
                let side = scene == 3;
                let r = if side { rect(0.0, 40.0, w - 80.0, h - 80.0) } else { rect(40.0, 0.0, w - 80.0, h - 80.0) };
                notch(p, st, x, r, views::radius(st, x, r.h), side);
                view(p, st, ctx, x, r);
            }
            Some(x) => {
                let r = rect(40.0, 40.0, w - 80.0, h - 80.0);
                glass(p, st, x, r, views::radius(st, x, r.h));
                view(p, st, ctx, x, r);
            }
        }
    })?;
    Ok((pw, ph, px))
}

/// A widget on the desktop: its card, or bare lettering with a soft shadow.
fn desk(p: &mut Painter, st: &State, ctx: Ctx, id: u32, r: Rect) {
    let w = What::Desk(id);
    let bare = st.cfg.widgets.get(id).is_some_and(|c| c.look == smooth_core::widgets::Look::Bare);
    if bare {
        // The shadow the compositor draws, made of a few faint dark copies.
        st.gadgets.ink.set(Some(Color::BLACK.alpha(0.16)));
        for (dx, dy) in [(0.0, 1.0), (0.0, 2.5), (1.2, 2.0), (-1.2, 2.0), (0.0, 4.0)] {
            view(p, st, ctx, &w, r.offset(dx, dy));
        }
        st.gadgets.ink.set(None);
    } else {
        glass(p, st, &w, r, views::radius(st, &w, r.h));
    }
    view(p, st, ctx, &w, r);
}

/// A made-up day, so that every view has something to show.
fn demo(dark: bool, wall: Option<&str>, accent: Option<Color>) -> State {
    let mut cfg = Config::default();
    cfg.general.name = "Ada".into();
    cfg.bar.order = vec![
        Island::Wallpaper,
        Island::Github,
        Island::Cpu,
        Island::Memory,
        Island::Bell,
        Island::Status,
        Island::Quick,
        Island::Lang,
        Island::Tray,
        Island::Widgets,
        Island::Pill,
        Island::Apps,
        Island::Ai,
        Island::Disk,
    ];
    cfg.weather.town = Some(Town { name: "Lisbon".into(), region: "Portugal".into(), lat: 38.72, lon: -9.14 });
    cfg.feeds.github = "ada".into();
    cfg.bar.hidden_apps = vec!["Hidden".into()];
    let mut st = State::new(cfg, os::util::SystemLook { dark, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false });
    st.pc = smooth_core::modes::Pc { ram: 8 << 30, gpu: smooth_core::modes::Gpu::Shared, battery: true };
    let used = |mb: u64, cpu: f64, gpu: f32| os::own::Usage { pid: 0, memory: mb << 20, asked: 0, cpu_ms: cpu, over_ms: 1000.0, gpu };
    st.usage = vec![(Proc::Shell, used(31, 4.0, 0.0)), (Proc::Wallpaper, used(112, 63.0, 9.0)), (Proc::Guard, used(1, 0.0, 0.0))];
    let day = Date::new(2026, 5, 14);
    (st.now, st.day) = (day.at(16 * 60 + 29), day);
    st.user = "Ada Nowak".into();
    let picture = match wall {
        Some(f) => os::image::load(f, if accent.is_some() { 4096 } else { 480 }).ok(),
        None => None,
    };
    if let (None, Some(a)) = (&picture, accent) {
        st.accent = a;
        st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
    }
    if let Some(mut p) = picture {
        match accent {
            Some(a) => {
                st.accent = a;
                st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
            }
            None => {
                st.accent = smooth_core::color::accent(&p.rgba()).unwrap_or(st.accent);
                p.blur(9);
            }
        }
        st.wallpaper = Some(Bitmap::new(p.w, p.h, p.bgra));
    }
    st.pal = Palette::new(dark, st.accent, st.cfg.look.tint);
    parts(&mut st, dark);
    let app = |id: &str, name: &str, t: &str| os::apps::App { id: id.into(), name: name.into(), target: t.into(), ..Default::default() };
    st.apps = vec![
        app("Microsoft.Windows.Explorer", "Explorer", ""),
        app("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Notepad", ""),
        app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculator", ""),
        app("Microsoft.Paint_8wekyb3d8bbwe!App", "Paint", ""),
        app("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", ""),
        app("MSEdge", "Microsoft Edge", ""),
        app("Notes", "Notes", ""),
        app("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", "Settings", ""),
    ];
    let notes = &mut st.apps[6];
    (notes.target, notes.remove) = (r"C:\Program Files\Notes\notes.exe".into(), Remove::Entry(Entry { name: "Notes".into(), ..Default::default() }));
    let ids: Vec<String> = st.apps.iter().map(|a| a.id.clone()).collect();
    st.taskbar_pins = ids[..5].to_vec();
    st.tasks = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Task { id: id.clone(), windows: if i % 2 == 0 { (0..1 + i as isize / 3).map(|k| (i * 10) as isize + k + 1).collect() } else { vec![] }, pinned: i < 5 })
        .collect();
    for t in &st.tasks {
        for w in &t.windows {
            st.owner.insert(*w, t.id.clone());
            let title = match w {
                1 => "Pictures",
                21 => "Calculator",
                41 => "cargo build",
                42 => "~/projects",
                61 => "Packing list",
                62 => "Recipes",
                _ => "Ideas for the garden",
            };
            st.wins.push(os::wins::Win { hwnd: *w, title: title.into(), aumid: t.id.clone(), exe: String::new(), pid: 1, minimized: w % 4 == 3, monitor: 1 });
        }
    }
    st.active = 21;
    st.attention.insert(61);
    st.switch = st.wins.iter().map(|w| w.hwnd).collect();
    st.selected = 1;
    let mut cover = vec![];
    for y in 0..96u32 {
        for x in 0..96u32 {
            let d = ((x as f32 - 60.0).hypot(y as f32 - 38.0) / 26.0).min(1.0);
            cover.extend_from_slice(&[(150.0 - 70.0 * d) as u8, (120.0 + 60.0 * (1.0 - d)) as u8, (240.0 - 60.0 * d - y as f32 * 0.6) as u8, 255]);
        }
    }
    let cover = Arc::new(Pixels { w: 96, h: 96, bgra: cover });
    let tint = smooth_core::color::accent(&cover.rgba());
    st.cover = Some((cover.clone(), Bitmap::new(96, 96, cover.bgra.clone()), tint));
    st.track = Some(os::media::Track {
        app: "MSEdge".into(),
        title: "Northern Lights".into(),
        artist: "The Quiet Hours".into(),
        album: String::new(),
        video: false,
        genres: vec![],
        cover: Some(cover),
        playing: true,
        position: 83.0,
        duration: 214.0,
        rate: 1.0,
        at: Instant::now(),
        can_next: true,
        can_prev: true,
        can_seek: true,
        sources: 2,
    });
    let dev = |id: &str, name: &str, h| os::audio::Device { id: id.into(), name: name.into(), headphones: h };
    let ses = |exe: &str, volume, muted| os::audio::Session { exe: exe.into(), volume, muted, playing: true };
    st.sound = os::audio::Sound {
        volume: 0.62,
        muted: false,
        device: "a".into(),
        devices: vec![dev("a", "Headphones", true), dev("b", "Desk speakers", false)],
        sessions: vec![ses(r"C:\Windows\explorer.exe", 0.8, false), ses(r"C:\Windows\notepad.exe", 0.4, true), ses("", 0.5, false)],
    };
    let wifi = |s: &str, signal, secure, known, connected| os::net::Wifi { ssid: s.into(), signal, secure, known, connected, profile: String::new() };
    let bt = |n: &str, connected, battery| os::net::Bluetooth { name: n.into(), connected, battery };
    st.net = os::net::Net {
        online: true,
        name: "Lighthouse".into(),
        wireless: true,
        bars: 3,
        wifi: Some(true),
        bluetooth: Some(true),
        networks: vec![wifi("Lighthouse", 90, true, true, true), wifi("Harbour Guest", 70, false, false, false), wifi("Library", 40, true, false, false)],
        blocked: false,
        failed: Some("Harbour Guest".into()),
        devices: vec![bt("Headphones", true, Some(80)), bt("Keyboard", false, None)],
    };
    st.wifi_ask = Some("Library".into());
    st.battery = Some(os::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: Some(312) });
    st.screens = vec![os::power::Screen { monitor: 1, level: 0.7 }];
    st.mode = Some(os::power::Mode::Balanced);
    st.plans = vec![os::power::Plan { id: 1, name: "Balanced".into(), active: true }, os::power::Plan { id: 2, name: "High performance".into(), active: false }];
    const GB: u64 = 1 << 30;
    let disk = |letter, label: &str, free, total, busy| os::stats::Disk { letter, label: label.into(), free: free * GB, total: total * GB, busy };
    st.stats = os::stats::Stats { cpu: 0.41, mem_used: 27 * GB, mem_total: 32 * GB, disks: vec![disk('C', "", 296, 953, 0.23), disk('D', "Games", 120, 1862, 0.04)], down: 1.4e6, up: 9.2e4 };
    st.cpu = (0..60).map(|i| 0.25 + 0.2 * (i as f32 * 0.35).sin().abs() + if i % 13 == 0 { 0.25 } else { 0.0 }).collect();
    st.traffic = (0..60).map(|i| (6e5 + 5e5 * (i as f32 * 0.3).sin(), 1e5 + 8e4 * (i as f32 * 0.5).cos())).collect();
    st.top = [("explorer", 0.12, 900), ("notepad", 0.06, 420), ("regedit", 0.02, 300), ("write", 0.01, 210), ("hh", 0.01, 120), ("splwow64", 0.0, 80)]
        .iter()
        .map(|p| os::stats::Process { exe: format!(r"C:\Windows\{}.exe", p.0), cpu: p.1, memory: p.2 << 20 })
        .collect();
    let utc = os::util::now();
    let note = |id, app: &str, aumid: &str, title: &str, body: &str, ago| os::notify::Note {
        id,
        app: app.into(),
        aumid: aumid.into(),
        title: title.into(),
        body: body.into(),
        at: utc - ago,
        face: None,
        link: None,
    };
    st.notes = vec![
        note(1, "Mail", "MSEdge", "Olek Kowal", "Are we still on for tomorrow? I can bring the prints.", 240),
        note(2, "Calendar", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Design review", "Starts in 15 minutes in the small room", 3000),
    ];
    st.code = Some(Code { digits: "482913".into(), from: "Messages".into(), copied: false, until: Instant::now() + Duration::from_secs(60) });
    for (t, k) in [
        (500, StashKind::Text("https://www.rust-lang.org/learn".into())),
        (90, StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), "b".into()])),
        (40, StashKind::Text("Meet at the north entrance, 13:00".into())),
        (5, StashKind::Code { code: "482913".into(), from: "Messages".into() }),
    ] {
        st.stash.push(k, utc - t, None);
    }
    st.stash.items[1].pinned = true;
    st.todos = [("Send the invoice", false), ("Water the plants", false), ("Book train tickets", true)].iter().map(|t| Todo { text: t.0.into(), done: t.1, day }).collect();
    let ev = |t: &str, place: &str, d: i64, m: i64, len: i64| Event { title: t.into(), place: place.into(), start: day.add(d).at(m), end: day.add(d).at(m + len), all_day: false };
    st.events = vec![ev("Design review", "Small room", 0, 990, 45), ev("Dinner with Ola", "", 0, 1140, 90), ev("Dentist", "", 2, 600, 30), ev("Release day", "", 4, 540, 60)];
    st.own = vec![OwnEvent { title: "Call the bank".into(), start: day.at(17 * 60 + 30) }];
    st.weather = Some(Weather {
        temp: 17.0,
        feels: 15.4,
        wind: 14.0,
        humidity: 62.0,
        sky: Sky::Partly,
        day: true,
        hours: (0..24).map(|i| (((16 + i) % 24) as u8, 17.0 - i as f32 * 0.4, if i % 5 == 3 { Sky::Rain } else { Sky::Partly }, i as f32 * 7.0 % 60.0)).collect(),
        days: (0..7).map(|i| (day.add(i), 6.0 + i as f32, 15.0 + (i % 3) as f32 * 2.0, [Sky::Partly, Sky::Rain, Sky::Clear][i as usize % 3])).collect(),
    });
    let win = |label: &str, used, left, length| Window { label: label.into(), used, resets_at: utc + left, length };
    let plan = |id: &str, name: &str, maker: &str, windows, ago| Plan { id: id.into(), name: name.into(), maker: maker.into(), windows, seen: utc - ago, spare: 0 };
    st.accounts = vec![
        plan("claude", "Claude", "Claude", vec![win("", 58.0, 7200, 18000), win("", 34.0, 4 * 86400, 7 * 86400)], 0),
        plan("codex", "Codex", "Codex", vec![win("", 81.0, 9000, 18000), win("", 61.0, 2 * 86400, 7 * 86400)], 4000),
    ];
    st.found = crate::jobs::Found { t3: Some(2), own: vec![] };
    st.github = (0..200).map(|i| (day.add(i - 199), [0, 2, 1, 3, 4, 0, 1][(i * i) as usize % 7], (i * i) as u32 % 7 * 2)).map(|(d, l, n)| (d, l, if l == 0 { 0 } else { n.max(1) })).collect();
    for d in 0..7 {
        for (i, a) in ids.iter().enumerate().take(5) {
            st.screen.add(day.add(-d), a, 900 * (5 - i as i64) + d * 700);
        }
    }
    st.recent = vec![("notepad.exe".into(), r"C:\Windows\notepad.exe".into()), ("win.ini".into(), r"C:\Windows\win.ini".into())];
    st.wallpapers = os::wallpaper::choices(12);
    st.towns = vec![];
    // Two videos for the Wallpaper page: the test clip (with its picture, if one was made) and a missing file.
    let clip = std::path::Path::new("target/clips/test1080.mp4");
    let thumb = std::path::Path::new("target/clips/thumb.png");
    let clip = std::fs::canonicalize(clip).map_or_else(|_| r"C:\Videos\waves.mp4".to_string(), |p| p.display().to_string().trim_start_matches(r"\\?\").to_string());
    let thumb = std::fs::canonicalize(thumb).map(|p| p.display().to_string().trim_start_matches(r"\\?\").to_string()).unwrap_or_default();
    st.live.videos.insert(clip.clone(), crate::live::VideoInfo { ok: Some(true), size: [1920, 1080], hardware: true, why: String::new(), thumb });
    st.live.videos.insert(r"D:\Clips\gone.webm".into(), crate::live::VideoInfo::default());
    st.live.monitors = vec![(r"\\.\DISPLAY1".into(), 1920, 1080)];
    st.cfg.live.videos = vec![clip.clone(), r"D:\Clips\gone.webm".into()];
    st.cfg.live.video = clip;
    widget_data(&mut st);
    st
}

/// Made-up data for the widgets: what the gallery and the pictures show.
fn widget_data(st: &mut State) {
    use smooth_core::widgets::Site;
    let g = &mut st.gadgets;
    g.offset = 7200;
    let sunday = |month, week, hour: i64| Some(smooth_core::zones::Change { month, week, weekday: 0, secs: hour * 3600, ..Default::default() });
    g.zones.insert("Tokyo Standard Time".into(), smooth_core::zones::Rule { bias: -540, ..Default::default() });
    g.zones.insert("Eastern Standard Time".into(), smooth_core::zones::Rule { bias: 300, std_bias: 0, dst_bias: -60, to_std: sunday(11, 1, 2), to_dst: sunday(3, 2, 2) });
    let day = smooth_core::date::Date::new(2026, 5, 13);
    g.rates.insert("EUR".into(), smooth_core::feeds::Rates { base: "EUR".into(), date: day, rates: vec![("GBP".into(), 0.8461), ("INR".into(), 93.742), ("USD".into(), 1.0832)] });
    let utc = st.now - 7200;
    g.sites = vec![
        Site { url: "https://example.org/".into(), up: Some(true), ms: Some(142), since: utc - 3 * 86_400, code: Some(200) },
        Site { url: "https://status.example.net/".into(), up: Some(false), ms: None, since: utc - 1260, code: None },
    ];
    g.pings.insert("1.1.1.1".into(), (0..30).map(|i| if i == 17 { None } else { Some(18.0 + (i as f32 * 0.9).sin() * 4.0 + if i % 7 == 0 { 9.0 } else { 0.0 }) }).collect());
    g.air = Some(smooth_core::feeds::Air { us: Some(42.0), eu: Some(31.0), pm25: Some(9.8) });
    g.displays = vec![
        os::gadgets::Display { name: "Studio 27".into(), device: r"\\.\DISPLAY1".into(), w: 2560, h: 1440, scale: 1.25, hz: 144.0, primary: true },
        os::gadgets::Display { name: String::new(), device: r"\\.\DISPLAY2".into(), w: 1920, h: 1080, scale: 1.0, hz: 60.0, primary: false },
    ];
    // A picture of soft hills, painted here: no photo of anybody's is used.
    let (w, h) = (480u32, 360u32);
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let hill = 0.62 + 0.08 * (fx * 6.0).sin() + 0.05 * (fx * 13.0 + 1.0).sin();
            let far = 0.5 + 0.06 * (fx * 4.0 + 2.0).sin();
            let (r, gg, b) = if fy > hill {
                (0.20 + 0.1 * fx, 0.42 - 0.1 * fy, 0.30)
            } else if fy > far {
                (0.36, 0.55, 0.52)
            } else {
                (0.98 - 0.3 * fy, 0.72 - 0.2 * fy, 0.52 + 0.4 * fy)
            };
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
            px.extend_from_slice(&[q(b), q(gg), q(r), 255]);
        }
    }
    g.photos.insert(0, (String::new(), Bitmap::new(w, h, px), Instant::now()));
}

/// The made-up state the gallery paints its pictures from, in the theme of the settings.
pub fn gallery_state(dark: bool, accent: Color) -> State {
    let mut st = demo(dark, None, Some(accent));
    parts(&mut st, dark);
    st.wallpapers.clear();
    st
}

/// Lines written for the pictures; no real song's words are kept anywhere.
fn made_up_lyrics(st: &mut State) {
    (st.cfg.music.lyrics, st.cfg.music.lyrics_agreed) = (true, true);
    let text = "[01:08.00]Paper boats along the gutter\n[01:15.00]Carry what the morning said\n[01:22.00]Every window hums a little\n[01:29.00]Like a kettle left for bed\n[01:36.00]\n[01:40.00]Count the lamps and count the corners\n[01:47.00]Till the street forgets its name";
    let lyrics = smooth_core::lyrics::Lyrics { lines: smooth_core::lyrics::parse_lrc(text), synced: true, instrumental: false };
    if let Some((key, _)) = st.song() {
        st.sung = Some(crate::state::Sung { key, lyrics });
    }
}
/// The soft cover picture, as the shell makes it once per song.
fn soft(st: &mut State) {
    if let Some(c) = &st.cover {
        let dark = st.pal.dark;
        st.soft = Some((0, dark, Rc::new(smooth_core::music::soft_backdrop(&c.0.rgba(), c.0.w, c.0.h, dark))));
    }
}

/// What stands in for a live picture of a window in a still picture of a view, turned as the real one would be.
fn shot_still(p: &Painter, s: &Thumb) {
    let c = smooth_compose::thumbs::corners(s.at, s.tilt, (s.at.w, s.at.h));
    let a = s.tilt.fade;
    p.quad(c, &[(0.0, rgb(0x2b3350).alpha(a)), (1.0, rgb(0x10131f).alpha(a))], rgb(0x6b7390).alpha(0.6 * a));
}
