# Hyalo parity list

Meaning of "start": "has" = the forked code already does it, check it and connect it to the new settings. "partly" = extend it. "new" = build it.

Defaults are for Balanced. When a row works and is tested, change `todo` to `done` and add the setting's id.

This list says WHAT the app can do. Looks, texts, icons and artwork are our own.

## General (prompt 02, G3 to G5 in prompt 05)

| id | function | start | default | status |
|---|---|---|---|---|
| G1 | Language: English only (the user's decision; Polish and the language setting were removed) | removed | English | removed |
| G2 | Start with Windows | has | off | done (general.autostart) |
| G3 | Over a maximised window the island shrinks to a thin line and opens on touch | new | on | done (island.over_max) |
| G4 | Rules for one app: hide the island, keep it, or thin line | new | none | done (island.rules) |
| G5 | Island opens on the last tab, or always on music | new | last tab | done (island.first_tab) |
| G6 | Draw with the processor, for broken graphics drivers | has, it is the normal way here | on | done (general.software) |
| G7 | Save all settings as a named profile, switch, rename, delete | new | | done (general.profiles) |
| G8 | Save a copy of all settings to a file and restore it | new | | done (general.backup, general.restore) |
| G9 | Search in the settings | new | | done (general.search) |
| G10 | Live preview of the island in the settings, resting and open, usable | new | | done (general.preview) |

## Accessibility (prompt 02)

| id | function | start | default | status |
|---|---|---|---|---|
| C1 | Text size: same as Windows or chosen | partly | Windows | done (access.text: settings, bar, island and panels; up to 160 % and as far as the screen has room) |
| C2 | Higher contrast text | new | Windows | done (access.contrast) |
| C3 | Reduce motion | has | Windows | done (access.motion) |
| C4 | Keep notices twice as long | partly | off | done (access.longer) |

## Appearance (prompts 04, 05, 07)

| id | function | start | default | status |
|---|---|---|---|---|
| A1 | Shape: floating island, or notch attached to the edge | new | island | done (look.shape) |
| A2 | Distance from the edge | new | 6 px | done (look.gap) |
| A3 | Resting island shows: nothing, clock, date, weather, battery, up to three chosen stats (processor, memory, storage, network), or a pet. While something plays, cover and sound bars come first; stats only if there is room | partly | clock | done (look.resting, island.stats) |
| A4 | Pet: three original animals that walk, sit, blink and nap | new | off | done (look.pet) |
| A5 | Size of the whole island | partly | 100% | done (general.scale, 70–160 %) |
| A6 | Size of the open island | new | 100% | done (look.open_size) |
| A7 | Motion: full refresh rate, balanced, battery saver | partly | balanced | done (look.rate; saver, and balanced on battery, move less) |
| A8 | Visualizer beside the cover: square pixels or round bars | partly | bars | done (look.visualizer) |
| A9 | Font: Segoe UI Variable, Geist, Inter, Roboto, Noto Sans, Manrope, Nunito, or any installed one | partly | Segoe UI Variable | partly (look.font: every installed font; none come with Hyalo, so Geist, Inter and the like only when installed) |
| A10 | Corners from square to fully round | new | 100% | done (look.corners) |
| A11 | Surfaces: black, pure black, white, graphite, clear, frosted, wallpaper glass, liquid glass, metal dark, metal light, four soft colour themes, one tinted glass, one seasonal theme with snow | partly | frosted | partly (look.surface: table, per part, tint, blur, saturation, rim; liquid glass is drawn as frosted, metal and snow stand still, and the setting says so) |
| A12 | Accent: from wallpaper, from Windows, at least 12 colours, or any colour | partly | wallpaper | done (look.accent: wallpaper, Windows, 12 colours, a wheel and a hex code) |
| A13 | Music card background: cover colours or plain | partly | cover colours | done (look.music_back) |
| A14 | Progress bar: wave, pixels, comet, song shape, simple, hearts | partly | wave | done (look.progress) |

## Island (prompts 04, 05, 06, 07)

| id | function | start | default | status |
|---|---|---|---|---|
| I1 | Position: top left, centre, right, or upright on the left or right side. On its own at the top centre in Balanced and Full, in the bar in Lite | new | top centre, on its own | done (island.position) |
| I2 | Distance from the corner for left and right | new | 24 px | done (island.corner_gap) |
| I3 | Height on the side | new | 50% | done (island.side_height) |
| I4 | Screen: main, all or a chosen one, with fallback when unplugged | partly | main | partly (island.screen): one screen checked; fallback tested |
| I5 | Hidden until the pointer rests on the edge | partly | off | done (island.autohide) |
| I6 | Open delay | new | 150 ms | done (island.open_delay) |
| I7 | Reverse the wheel on the island | new | off | done (island.reverse_wheel) |
| I8 | Animation speed: relaxed, normal, quick | has | normal | done (look.speed) |
| I9 | Notice: volume | has | on | done (general.media_keys; also when another program changes it) |
| I10 | Hide the Windows volume and brightness pop-ups | partly | on | not possible on Windows 11 build 26300: the pop-up has no window of its own; the setting says so |
| I11 | Notice: brightness | partly | on | done (island.brightness; laptop panel by WMI event; screens on a cable have no event) |
| I12 | Notice: battery charging, unplugged, low | partly | on | done (island.battery, island.battery_low, island.battery_very_low) |
| I13 | Notice: Bluetooth devices with battery level | partly | on | done (island.bluetooth; device watcher) - untested without a device |
| I14 | Notice: Caps Lock, Num Lock, Scroll Lock | new | on | done (island.locks) |
| I15 | Live: downloads arriving in the Downloads folder | new | on | done (island.downloads) |
| I16 | Live: dot for microphone, camera and screen capture | partly | on | done (mic.dot; screen capture from the same Windows record) |
| I17 | Apps that never light the dot | new | none | done (mic.ignore) |
| I18 | Lyrics: the line being sung | new | off, goes online | built (island.lyrics), waits for a live check with a song |
| I19 | Song title in the closed island | partly | off | done (island.song_title) |
| I20 | Lyrics window, with the cover or the island's surface behind it | new | cover | done (island.lyrics_window) |
| I21 | Music from: every app, only these, or all but these | new | every app | built (island.music_from, island.music_apps), waits for a live check |
| I22 | Battery time left | partly | on | done (island.battery_time) |
| I23 | Hide the island from screenshots and recordings | new | off | done (island window left out of captures while it is on) |
| I24 | Show liquid glass in recordings | new | off | greyed out and says why: nothing to show before liquid glass exists (A11) |
| I25 | Microphone mute key and state | new | on | built, waits for a live check |
| I26 | Music, video, timers and notices show only in the top island while it is on its own | partly | on | done (island.alone) |
| I27 | Open island: a row of small rings for processor, memory, storage, network and battery. A click opens the existing details panel, growing out of the island. Updates every 2 s only while visible, from the existing sampler | partly | on | done (island.alone) |

## Taskbar (prompts 09, 10, T24 in prompt 04)

| id | function | start | default | status |
|---|---|---|---|---|
| T1 | Our taskbar in place of the Windows one | has | on | done (general.replace_taskbar): killed with taskkill /F, the taskbar was back after 0.9 s |
| T2 | Style: attached to the edge or floating | partly | floating | built (bar.style): islands, one bar, attached; pictures checked, waits for a live check |
| T3 | Position: bottom, top, left, right | partly | bottom | done (bar.edge): four edges tested and pictured, seen live on the left; with the taskbar replaced and the bar on the left, 58 px were reserved and a maximised window filled the rest; the Windows taskbar came back after --quit and after taskkill /F; a second screen untested |
| T4 | On every screen | has | on | built (bar.all_screens): one screen only here, untested with two |
| T5 | Apps on each: own screen, as Windows, all | partly | as Windows | built (bar.apps_on, "as in Windows" from MMTaskbarMode; launch on the asking screen): one screen only here, untested with two |
| T6 | Hide when not in use | has | off | built (bar.autohide), waits for a live check |
| T7 | Hide over maximised windows | has | off | built (bar.covered: solid, stay, hide), waits for a live check |
| T8 | Speed of showing and hiding, or off | partly | normal | built (bar.speed), waits for a live check |
| T9 | Battery percentage | partly | off | done (bar.battery_percent) |
| T10 | Start, menus and hidden icons rise out of the bar like a drop | partly | on | done (bar.drop): Start and menus measured and pictured by the drill; hidden icons grow out of the quick settings part as one shape when it is on the bar, and rise as a drop otherwise |
| T11 | Minimised windows pour into their button | new | off, experimental | done as an option (bar.pour, off): only for windows put away from the bar, and only while Windows' own minimise animation is off, greyed out with the reason otherwise (docs/liquid-minimise.md); drill `pour`: 32-40 strips handed to the compositor 1.7-2.4 ms after the click, frame median 6.9 ms at 144 Hz, nothing left after twenty pours cut short; with the Windows setting itself switched off not tried |
| T12 | Minimal: only Start and apps | new | off | done (bar.minimal; test: other settings kept) |
| T13 | Parts with a switch each: song, timer, quick settings, clock, notifications. Song and timer are off by default while the island is on its own | partly | quick settings, clock, notifications on; song, timer off | built (bar.island.quick, bar.island.clock, bar.island.bell, bar.song, bar.timer; Win+N): pictures checked, waits for a live check |
| T14 | Live window previews | has | on | built (bar.previews; several windows show a choice, off goes to the next): click logic tested, waits for a live check |
| T15 | Our Start with the Windows key | has | on | built, waits for a live check: a trial copy does not take the Windows key |
| T16 | Windows key + 1 to 9 and 0 | partly, no 0 yet | on | built (bar.number_keys; Win+0 tested in the key machine), waits for a live check |
| T17 | Keyboard language, click for the next | new | on with 2 or more | built (bar.island.lang; looks on front-window change, HSHELL_LANGUAGE and after Win+Space, Alt+Shift, Ctrl+Shift): untested with two languages |
| T18 | Growing icons and how much they grow | partly | on, 140% | built (bar.grow 100–200 %), waits for a live check |
| T19 | Up to three widgets on the bar: song with controls, AI use, GitHub, device batteries, GIF, followers, views, microphone, storage, Recycle Bin | partly | none | built (bar.widgets, bar.gif, bar.youtube, bar.youtube_key): pictures and tests checked, GIF within 4 MB measured; followers only GitHub and YouTube, other services need logins or page reading and are left out |
| T20 | Alt+Tab styles: grid, ring, fan, flip | partly, grid exists | grid | done (keys.alt_tab_style): live pictures turned in perspective by the compositor and moved on a spring; places tested for 1, 2, 5 and 30 windows; drill `switcher` with 29 windows: first picture 157-181 ms after the key (90 ms of it the wait for a quick press), frame median 7.4-8.6 ms at 144 Hz, 43-46 MB private while open, nothing left behind; a minimised window is a drawn card under the live pictures |
| T21 | Show every tray icon or choose which | partly | choose | built (bar.tray: chosen with arrow, all, as Windows; drag; blinking icons out for 10 s): logic tested, waits for a live check |
| T22 | Only hide the Windows taskbar, without ours | new | off | done (bar.windows_only): killed with taskkill /F, the taskbar was back after 0.6 s |
| T23 | Hide the taskbar while the island is on a side | new | off | built (bar.side_hides), waits for a live check |
| T24 | Bar turns solid when a window is maximised | new | on | built (bar.covered = solid): turning solid was seen, turning back waits for a live check |
| T25 | Stat pills on the taskbar (storage, memory, processor, network), each with a switch in the Control Centre | has | off | done (bar.island.memory, bar.island.cpu, bar.island.disk, bar.island.network) |

## Panels (P1 to P5 and P11 in prompt 06, P6 to P10 in prompt 11)

| id | function | start | default | status |
|---|---|---|---|---|
| P1 | Notifications appear in the island, click opens the app | has | on | done (alerts.in_pill; a click opens the link when the program gives one) |
| P2 | How long they stay | has | 5 s | done (alerts.seconds) |
| P3 | Help to switch off the Windows banners | has | | done (alerts.banners) |
| P4 | Notifications tab with the last 24 things | partly | on | done (home.notifications, alerts.keep_history) |
| P5 | Show the time instead of "22 min ago" | new | off | done (panels.clock_times) |
| P6 | Files tab: drop files, drag them out | partly | on | built (panels.files, shelf.keep): paths only, sealed, missing files shown, thumbnails let go on close, drag one or all out with copy or move; pictures checked; dropping in and dragging out wait for a hand check |
| P7 | Screenshots and recordings go onto the shelf | partly | on | done (shelf.shots): Screenshots known folder, Screen Recordings and Captures watched by name; a file renamed into Screenshots landed on the shelf live, a .tmp did not |
| P8 | Send files to the phone and back with a QR code | new | off | built (panels.phone, phone.max_mb, phone.open): server only while the code is shown, private network only, 128-bit key, first phone keeps it, same "not found" for everything else; 2 GB both ways under 1 MB more, cut transfers leave nothing, no port once closed (tests); QR decoded by OpenCV; pictures checked; this PC's Wi-Fi is public, so a real phone waits for a hand check |
| P9 | Last copied texts on the phone page | new | off | built (panels.phone_texts): never private copies or codes, only while the code is shown; pictured; waits for a hand check with a phone |
| P10 | Clipboard history, encrypted, with pins | partly, not encrypted yet | on | done (feeds.clipboard, clip.count, clip.days, clip.pictures, clip.forget_at_exit, clip.ignore, clip.clear): list and pictures sealed with DPAPI, an old plain list moved over and read back first; private copies and ignored apps never read, checked live |
| P11 | Say "Copied" for a moment | new | off | done (panels.copied) |

## Widgets (prompt 08), each for the open island (up to four) and the desktop

| id | function | start | default | status |
|---|---|---|---|---|
| W1 | Day clock on the desktop, five styles, size, any colour | new | | built (widgets.day_clock): pictures and tests checked, waits for a live check |
| W2 | Today: date, week, next events | partly | | built (widgets.today): pictures and tests checked, waits for a live check |
| W3 | Focus timer | partly | | built (widgets.focus): pictures and tests checked, waits for a live check |
| W4 | Weather, card and plain text | partly, online | | built (widgets.weather): pictures and tests checked, waits for a live check |
| W5 | System stats | partly | | built (widgets.stats): pictures and tests checked, waits for a live check |
| W6 | Clock with a second city | new | | built (widgets.clock): pictures and tests checked, waits for a live check |
| W7 | To-do | partly | | built (widgets.todo): pictures and tests checked, waits for a live check |
| W8 | Photo | new | | built (widgets.photo): pictures and tests checked, waits for a live check |
| W9 | Analogue clock | new | | built (widgets.analogue): pictures and tests checked, waits for a live check |
| W10 | Own text in decorative letters | new | | built (widgets.text): pictures and tests checked, waits for a live check |
| W11 | Note | new | | built (widgets.note): pictures and tests checked, waits for a live check |
| W12 | Countdown to a date | new | | built (widgets.countdown): pictures and tests checked, waits for a live check |
| W13 | Calculator with percentages and units | partly | | built (widgets.calc): pictures and tests checked, waits for a live check |
| W14 | Currency rates | new, online | | built (widgets.currency): pictures and tests checked, waits for a live check |
| W15 | Website check | new, online | | built (widgets.website): pictures and tests checked, waits for a live check |
| W16 | Ping: delay, jitter, loss | new, online | | built (widgets.ping): pictures and tests checked, waits for a live check |
| W17 | Play time today | new | | built (widgets.play_time): pictures and tests checked, waits for a live check |
| W18 | Screen time today | partly | | built (widgets.screen_time): pictures and tests checked, waits for a live check |
| W19 | Air quality | new, online | | built (widgets.air): pictures and tests checked, waits for a live check |
| W20 | Sun and moon | new | | built (widgets.sun_moon): pictures and tests checked, waits for a live check |
| W21 | Progress of day, week, month, year | new | | built (widgets.progress): pictures and tests checked, waits for a live check |
| W22 | Music as a big cover | new | | built (widgets.cover): pictures and tests checked, waits for a live check |
| W23 | Music as a spinning record | new | | built (widgets.record): pictures and tests checked, waits for a live check |
| W24 | Desktop music visualizer | new | | built (widgets.visualizer): pictures and tests checked, waits for a live check |
| W25 | Screens: name, size, refresh rate | new | | built (widgets.screens): pictures and tests checked, waits for a live check |

## Live wallpaper (prompt 03)

| id | function | start | default | status |
|---|---|---|---|---|
| L1 | A video behind the icons, paused when unseen, memory freed after a minute | new | off | done (wallpaper.video; screen changes, sleep and the real still picture untested) |
| L2 | MP4, MOV, MKV, WebM, WMV, AVI | new | | done (wallpaper.library; only MP4 tried) |
| L3 | Hue, saturation, brightness, contrast, reset | new | | done (wallpaper.hue … wallpaper.as_made) |

## Agents and tiles (prompt 12)

| id | function | start | default | status |
|---|---|---|---|---|
| D1 | Show what AI agents are doing and when one needs me | partly | on | done (alerts.agents, agents.say): the island shows the most important tile, a notice when one needs you; checked live with hooks run like Claude Code runs them; T3 Code's threads through the same board |
| D2 | Say when one finishes | partly | on | done (agents.finished): checked live; kept back while its own window is in front |
| D3 | Connect button for Claude Code, Codex, Antigravity and Hermes, with backup and clean removal | new | | done (agents.connect): lines shown first, copy kept, only our lines added and removed by editing the text; connect and disconnect checked on copies of this PC's real files (byte for byte back), edited and broken files; Antigravity has no "waits for you" event and says so; Codex asks to trust hooks, Hermes asks per hook; no tool documents a lowest version except Claude Code (1.0.38). The buttons themselves wait for a hand check |
| D4 | Own agents by name | new | | done (agents.own): lines for PowerShell, Python and Node; only listed names are heard |
| D5 | Live tiles for any script or build | new | on | done (agents.tiles, tiles.done_seconds, tiles.grey_minutes, tiles.leave_minutes, tiles.path, tiles.test): hyaloctl run, push, ask, done, clear; exit codes, output, input and Ctrl+C checked against the bare commands; 10,000 random lines without a crash or a late timer; pipe refused to a token without this user |
| D6 | Agents tab, click brings the terminal forward | new | on | done (agents.tab): window of the nearest process behind the hooks, else the one in front when the session began; checked live with the fallback; a Windows Terminal window found through the processes waits for a hand check |

## Keys (prompt 02, every prompt adds to it)

| id | function | start | default | status |
|---|---|---|---|---|
| K1 | A page with every shortcut, each can be changed, cleared or reset, conflicts shown | partly | | done (keys.table) |

## Performance (prompt 13)

| id | function | start | default | status |
|---|---|---|---|---|
| E1 | Lite, Balanced, Full | new | Balanced | done (general.tier, perf.lite_battery): the changes are shown first; "Custom, based on"; suggestion on the first start; twenty changes leave under 3 MB; unplugging a laptop waits for a live check |
| E2 | Resource page | new | on | done (perf.resources): our processes now, typical cost by feature from docs/perf/features.md, what would help, a report to copy; the comparison with Task Manager waits for a live check |

## Left out by choice

FPS strip and in-game overlays, phone as trackpad or remote, streaming tools (Twitch, YouTube chat, OBS), web browser drawer.

Followers and views of services other than GitHub and YouTube (T19): Instagram, X, TikTok and the like give counts only
to logged-in apps or through paid or reviewed access, and reading their web pages is not allowed here.
