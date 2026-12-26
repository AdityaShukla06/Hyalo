# Handoff: prompt 02 (the control centre), part 1 of 2

Delete this file when prompt 02 is finished.

## Done
- Step 0: rules 10–12 and the "Long sessions" note are in CLAUDE.md. Prompt 01's gate was checked: tests pass, `UPDATES` is false, the baseline file is there.
- **Registry** (`crates/core/src/features.rs`): every Smooth setting plus every PARITY row; planned rows keep their values in `Config::more`. It has tests for unique ids, descriptions of 20–240 characters, needs that exist and have no circles, set-then-get for every entry (also after saving), every PARITY row covered, defaults equal `Config::default()`, everything off and back to defaults, levels, search ("blur", "mute", "startup"), and old config files loading.
- **Shortcuts table** (`core/src/shortcuts.rs`): record, clear, reset, clashes with each other, and a list of known Windows keys. Tested.
- **Profiles and backup** (`core/src/profiles.rs`): profiles leave data alone. Neither a profile nor a copy holds secrets (calendar addresses, https limit sources). Restore refuses foreign files and files from newer versions. Tested.
- **Settings view**: all rows come from the registry. It has search with "Show" (jumps and lights up the row), the All features page (Turn everything off / Back to defaults, with Undo), profiles (save, use, copy, rename, delete, with Undo), Save a copy (to Documents) and Restore (asks first, keeps `config.before-restore.toml`). The Keys page records, clears and resets. Tags show "Uses internet", "Costs more" and "Coming"; a setting greys out with "Needs …" when what it needs is off. The page used last is remembered.
- **Accessibility**: text size (settings window only, see below), higher contrast (`Palette::contrast`, follows Windows contrast themes), reduce motion (follows Windows, on or off), keep notices longer (doubles every notice).
- **Off means off**: the notifications thread (it polled every 1.5 s), music, the clipboard thread and listener, and the stats thread now start and stop with their settings. The 2-second window look runs only while something can hide the bar. Limits are read only when they are shown or warned about. The update clean-up timer runs only when an update left files.
- `--try --probe-idle [off]` writes `probe.txt` in `HYALO_HOME`.

## Next (part 2)
1. **The settings window** (step 3): an ordinary top-level window (title, icon, minimise, resize, Alt+Tab), one at a time. It opens on a second start, `--settings`, the bar menu and a gear in the open island. Plan: a new window class in `win.rs` with WS_OVERLAPPEDWINDOW, a `DesktopWindowTarget` on it, and one `Surface` with `Backdrop::Solid` drawing `What::Settings`. Route its `Ev::Move/Press/Key` to that surface (input.rs is keyed by the overlay's input windows today). Closing must free its surfaces (within 2 MB of before). Today the settings are still the sheet in the middle of the bar's overlay.
2. **Live preview (G10)**: `general.preview` is planned until this exists. Use the same view code with made-up data (`render.rs::demo` has the data), our own cover, and resting/open buttons.
3. **First start** (step 8): three steps (Lite/Balanced/Full with one line each, replace the taskbar or not, done); suggest Lite at 8 GB of RAM or less. `views/welcome.rs` is the place; apply with `features::apply_tier`.
4. **Shortcuts at runtime (K1)**: the page and the config work, but the hook still uses its fixed keys. To do: one flag per hook shortcut in `platform/keys.rs` (Win+A/B/S/V can then be cleared one by one), and `RegisterHotKey` on the host window for recorded keys and island actions. A failed registration is the clash "Windows tells us" about.
5. **Text size everywhere (C1)**: only the settings view scales its text now. The panels and islands use fixed sizes.
6. **Translations**: the new `tr("…")` texts in the shell have Polish lines. The registry's titles and descriptions (about 400 texts) have none yet, so they show in English when Polish is chosen. Add them, and a test that every registry text is known.
7. Renders still to make: General, Look and All features in dark and light, at 200% and with higher contrast. Made so far: general (dark, 200%), look (dark, light with contrast), all (light), keys, accessibility.
8. PARITY rows still open from this prompt: G10, C1, K1.

## Open problems
- After switching everything off at runtime, the process keeps 2 more unnamed threads than an empty start (23 against 21). These are Windows pool threads left by the WinRT media and notification APIs, which our code does not own. The named threads and the timers match exactly.
- The privacy thread (microphone and camera dot) always runs. It waits on a registry notification and never polls. Its switch `mic.dot` is planned for prompt 06.

## Numbers (release, `--try`, idle, this machine)
| | PWS med MB | Private med MB | CPU med % |
|---|---|---|---|
| Baseline (prompt 01) | 21.6 | 31.4 | 1.55 |
| Prompt 02, defaults | 20.5 | 29.7 | 1.54 |
| Prompt 02, everything off | 17.5 | 26.6 | 0 |
