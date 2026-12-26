# Handoff: prompt 02 (the control centre), leftovers

Prompt 02 is done except for the items below. Delete this file when they are done or moved to a later prompt.

## Done in part 2
- **Settings window** (`crates/shell/src/window.rs`, `win.rs::page_window`): an ordinary window with title, icon, minimise, maximise, resize and Alt+Tab. Only one is open at a time. It opens on a second start, with `--settings` (from the running copy, or a new one), from the bar menu and from the gear in the open island, on the page used last. Input goes through `App::window_event`. The screen reader tree is published for it too (`uia::publish`). Closing drops the window, its target and its surface, then trims.
- **First start** (`views/welcome.rs`): three steps. 1: Lite, Balanced or Full; with 8 GB of RAM or less, Lite is marked "Suggested for this PC" (`features::suggested_tier`, tested). 2: replace the taskbar or keep it. 3: done, with Start with Windows.
- **Shortcuts at runtime (K1)**: `keys::OFF` tells the hook which of its shortcuts were cleared or moved (`shortcuts::hook_off`). Recorded keys and island actions are registered with `RegisterHotKey` on the host window (`shortcuts::hotkeys`, `App::register_keys`). Keys Windows refuses are shown on the Keys page as taken. Alt combinations can be recorded.
- **Live preview (G10)** (`views/preview.rs`): on the Accessibility, Look and Island pages. It draws the real pill and the real open island from a made-up state, with three made-up songs and a cover painted from the accent. Resting and Open buttons switch between the two; play, next, previous and scrub act only on the preview. It advances once a second, only while it is playing, on one of those pages and with the window in front.

## Left
1. **Text size everywhere (C1)**: only the settings window and the first start scale their text (up to 200%). The bar and the panels use fixed sizes. PARITY says "partly".
2. **Polish for the registry**: about 400 titles and descriptions show in English when Polish is chosen. Add them, plus a test that every registry text has a translation.
3. **Memory after closing the settings window**: in the release build, three open-and-close cycles leave it 2.5 MB above a fresh start (30.7 to 33.2 MB private). The target is 2 MB. In the fast build the first close came back within 0.2 MB, and ten cycles showed no growth. What remains is probably DirectWrite and Direct3D caches.
4. Not checked: a recorded key that another program already holds (should show "already uses these keys"), screen reader use of the window, and a second monitor with a different DPI.

## Numbers (release, `--try`, idle, this machine)
| | PWS med MB | Private med MB | CPU med % |
|---|---|---|---|
| Baseline (prompt 01) | 21.6 | 31.4 | 1.55 |
| Prompt 02 part 1, defaults | 20.5 | 29.7 | 1.54 |
| Prompt 02 part 2, defaults | 20.5–20.6 | 30.6–30.7 | 1.48 |
| Part 2, after three opens of the settings window | 22.4 | 33.2 | 1.53 |
| Settings window open | | about 50 | |
| Prompt 02 part 1, everything off | 17.5 | 26.6 | 0 |

# Prompt 03 (live wallpaper): left to check

Built and measured: host process, desktop layer, playback, colours, pause and stop, library, island, restore paths. Numbers are in docs/wallpaper.md.

Not yet tried, each needs the user or real hardware changes:
1. **Real still picture and restore**: the trial copy never changes the Windows wallpaper. Setting the still, writing wallpaper-before.json, and restoring it (switch off, `--restore`, uninstall, guard after a crash) are untested on the real desktop.
2. **Explorer restart**: re-finding the layer after TaskbarCreated is written but not tried (restarting Explorer closes the user's folders).
3. **Uncovered → playing within 1 s, without a flash**: only the host start time (0.34 s) is measured, because the desktop was covered.
4. Changing resolution, scaling or screens, sleep and wake, two screens (one decoder for the same video), and a video the graphics card cannot decode (the processor question).
5. Formats other than MP4 (MOV, MKV, WebM, WMV, AVI): only MP4 was tried.
6. Host CPU is 5–6 % of one core at 1080p30; the compositor clock wakes it at 60 Hz. Waking only at the video's rate could lower it.
