# Handoff: prompt 05 (the island on its own), in progress

Commits: 6d33510 (layout decision), cf98066 (placement, show/line/hide, stats in the island, open card), 627258e (open card stays open with the pointer in the gap above it; the thin line casts no shadow). The last two are **not pushed**: github.com could not be reached. Run `git push origin main`.

## Works, checked live (release, `--try`, Balanced, 1920x1080, VS Code maximised)
- Island alone at top centre. Over a maximised window it is a 120x6 thin line with no shadow.
- Resting on it for the delay (450 ms over a maximised window) opens the card: greeting, tabs, music with the real song, timer, five rings with live values. Leaving puts it back to the line.
- A click opens it the hard way; it stays open.
- Clicking the processor ring grows the Processor details out of the island.
- Memory, idle with the thin line, 60 s: 19.2 MB private working set, 28.8 MB private bytes (baseline 31.4 MB). CPU median 0.76 % of one core.

## Not done in prompt 05
1. A1 notch: the setting exists, no curves are drawn.
2. Drag to move, double click to put back.
3. A6 open size and I7 reverse wheel: settings exist but do nothing yet. Wire them or mark them planned.
4. Card tabs: drag to reorder, sideways slide between tabs, a shortcut per tab.
5. G4 "pick from a file" for app rules (running programs work).
6. I4 on a screen without a bar: overlays exist only where there is a bar.
7. T13 bar song and timer parts (planned entries only).
8. A4 pet.
9. Pictures still missing: the notice state, the notch, both sides, dark and light.
10. PARITY rows to tick once checked: A3, I1, I26, I27, T25, G3, G4, G5, I2, I3, I5, I6 (partly).

## Notes
- NotchPixel sits over the top centre and takes the pointer. Stop it before testing hover there.
- PowerShell 5 `Set-Content -Encoding utf8` writes a BOM, which breaks config.toml. `welcomed` lives under `[general]`.

---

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

# Prompt 04 (surfaces, themes, motion): where it stands

## Done
- `crates/core/src/surface.rs`: sixteen surfaces as a table (frosted, wallpaper glass, clear, liquid, black, pure black, graphite, white, steel, silver, apricot, mint, lavender, sky, aurora, snowfall). Tests: contrast of text and secondary text at least 4.5 to 1 over white, black and busy backgrounds at the lowest tint (this set each surface's tint floor), the rule `base()` (transparency, battery saver, video behind, liquid fallback, recordings), moving surfaces only near the pointer or for 4 s, the solid-bar wait.
- Config: `look.surface`, `surface_bar`, `surface_panels`, `blur` (100–300 %: Windows' blur cannot be made weaker), `saturation`, `rim`, `corners`, `rate`, `bar_solid`, `video_still`, `hide_capture`, `liquid_recordings`, `general.scale` (70–160 %). Old `glass` and `size` are read once and migrated.
- Shell: a palette per part (`st.pals`, `State::pal_for`); `Cx.pal`; a glass style per part in `Overlay`; clear and painted (metal) backdrops; extra blur and saturation on live glass; corners on glass and cards; size; the settings preview shows the surface; `--render` takes `surface=`, `bar=`, `panels=`, `corners=`.
- T24: `Glass::solid` fades a veil in over 200 ms and hides the live backdrop only once solid; back shows the backdrop first. 120 ms wait. Seen turning solid (132 ms) with a maximised window. An island that grows into a panel takes the panel's glass and drops the veil (fixes dark text on dark glass in Start when bar and panels had different surfaces).
- Pictures: every surface for bar, open island and quick settings over white, dark and busy wallpapers, dark and light, were looked at (contact sheets). All readable.

## Not done yet
1. I23 hide from capture: the setting exists, `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` on the overlay windows is not wired.
2. A7 rate: the setting exists; Saver and Balanced-on-battery should shorten and calm the springs in `smooth_motion` (the compositor's rate cannot be limited). Not wired.
3. A12: twelve prepared accent colours, a wheel and a hex field in the settings row.
4. A9 fonts: bundle Geist, Inter, Roboto, Noto Sans, Manrope, Nunito (OFL / Apache; check each, CREDITS.md, `fonts` folder beside the exe), load privately with a DirectWrite font set, fall back to Segoe UI Variable; equal-width numbers; Hindi fallback. Memory per font.
5. Moving surfaces: sheen on metal following the pointer, snow on the island; only near the pointer or 4 s after a change, never on battery saver.
6. Liquid glass helper (`--glass-host`), two capture ways and two hand-over ways compared, `docs/glass.md`, I24. Big; a session of its own.
7. Glass over live wallpaper: the switch to the still picture works by `restyle_if_needed`, but without the fade.
8. Section 6 motion audit, frame times with a busy main thread, idle-draws-nothing proof per surface, GPU numbers.
9. Polish lines for the new texts; check that the turning-back of the solid bar works (needs a window that stops touching the bar; VS Code maximised kept it solid).
