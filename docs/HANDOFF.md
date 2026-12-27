# Handoff: prompt 09 (the taskbar, part by part)

## Done (commits 58fa885, 73c2b53, cb07a69)
- **Core** `crates/core/src/taskbar.rs`: usual order and `put`, old orders split once (`island.layout` = 2), `parts`
  (minimal, song/timer beside the island), `fit` (widgets leave first, apps never), `backing` for one bar / attached,
  `AppsOn::resolve` (as Windows, `MMTaskbarMode`), `click` (T14), language labels and cycling, `tray_split`,
  `Calls` (blinking tray icons), `why_not` (greyed reasons). All tested.
- **Config**: `bar.autohide` + `bar.covered` replace `bar.hide` and `look.bar_solid` (migrated), plus style, speed,
  minimal, windows_only, side_hides, battery_percent, previews, grow, widgets (list only), gif, youtube, youtube_key, tray.
- **Features**: switched-off plain switches now count as off for `needs` (`Feature::on`). Island parts Quick, Bell,
  Lang, Widgets with switches; Status is now "Clock and date" and can be switched off.
- **Shell**: parts drawn separately (bar.rs), Bell opens the island on notifications (Act::Bell, Win+N), keyboard
  language (platform/lang.rs, wheel, right-click list), joined/attached backing glass (overlay `back`, render too),
  speed via `bar_motion`, T22 = no bar screens, T23 in `aside`, apps launched on the asking screen
  (`util::run_on`, SEE_MASK_HMONITOR), growth from `bar.grow`, Win+0, previews switch, tray arrow + drag
  (`Grab::Tray`, `drop_tray`), promoted icons from `Control Panel\NotifyIconSettings`.
- Renders: `taskbar-full`, `taskbar-joined`, `taskbar-attached`, `taskbar-minimal` (dark and light checked at 100 %).

## Next
1. **T19 widgets on the bar** (`Island::Widgets`, draws nothing yet, so it takes no room). Small forms: song (cover,
   lyric line, controls, click progress, wheel volume), AI use, GitHub, device batteries (say which do not report),
   GIF (WIC decode once into a sprite sheet, memory limit written down, played by the compositor only while visible,
   click pauses, never on battery saver), followers/views (GitHub without key; YouTube Data API with the user's key
   encrypted by DPAPI; check current rules first, write refusals into PARITY), microphone, storage (open This PC),
   Recycle Bin (SHQueryRecycleBin, right click empties after a question). Settings rows for gif path, YouTube
   channel and key. Render `taskbar-widgets`.
2. Gate: layout tests at five widths × three text sizes (use width / scale), pictures at 150 % (`scale=1.5`),
   memory of the full bar vs docs/perf/baseline.md, GIF within its limit.
3. Ask the user before the kill test with the real taskbar hidden (all modes, T22 included).
4. DESIGN.md "Taskbar" section: parts, styles, tray, language events. ISSUES.md: what stays untested.
5. Tick T19 and anything checked live; delete this file.

## Open problems / untested
- Nothing in this prompt was tried by hand on the real taskbar (needs permission): T22 kill, autohide, covered, speed.
- Keyboard language with two layouts; `HSHELL_LANGUAGE` may never reach a non-shell window (the other triggers cover it).
- Choice on click with several windows: the hover preview turning into a kept choice was not tried live.
- Tray drag and blinking icons not tried live; "as in Windows" relies on an undocumented registry key.
- One screen only: T4/T5 with two screens untested.
