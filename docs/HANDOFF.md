# Handoff: prompt 10 (taskbar at the side, liquid effects, Alt+Tab styles)

## Done
1. **T3, taskbar left or right** (commit 0a9917e). `bar.edge` has four edges. Parts are columns (`Flow` with `Col` in
   `views/bar.rs`), `taskbar::lay` / `run` / `along` / `edge_on` in core, layout and popovers for every edge, strip at
   the side (`Strip::set` takes an `Edge`), lens, hop, dip, emerge and lift sideways, drags along the bar. Tests in
   `layout.rs` run for four edges. Renders: `--render screen out.png edge=left`, `screen-start`, `style=attached`.
   Seen live on the left with `--try`.
2. **T10, rising like a drop** (commit 89afb4f). `Glass::drop_in` / `drop_out` / `Join` in `compose/glass.rs`;
   overlay decides which popovers drop (`drop_from` in `Overlay::refresh`) and revives a draining one. Setting
   `bar.drop`. Drill `HYALO_TEST=1 hyalo --try --drill drop` (`shell/drill.rs`, `platform/check.rs`).
   Measured at 144 Hz: median 6.9 ms a frame with and without the drop; 40 interruptions, 112 visuals before and after.

## Next
3. **T11, liquid minimise** (`bar.pour`, planned row exists, off). Spike with a limit, as the prompt says: notice the
   minimise early (EVENT_SYSTEM_MINIMIZESTART), picture from `compose/thumbs.rs` or a capture, 24–40 strips following
   a curve, under 20 ms to first movement. Three honest tries; if not good, write `docs/liquid-minimise.md`, mark the
   row "tried, not good enough" and leave the code out.
4. **T20, Alt+Tab styles** (`keys.alt_tab_style`, planned row exists; remove `.planned()` and give it a field; the test
   `planned_values_keep_their_place` uses this row and must switch to another planned one, e.g. `island.no_capture`).
   First find out whether DWM thumbnails follow 3D transforms; if not, still pictures per window freed on close,
   under 60 MB with 30 windows. Ring, fan, flip positions in core with tests for 1, 2, 5, 30 windows. Add a drill
   `switcher` (time from key to first picture, frames, memory before/during/after, 20 interruptions).
5. Gate pictures: bar at four edges exist in `target/p10` (copy what is needed); Alt+Tab styles with 2, 6, 20 windows.

## Open problems
- In `--try` the bar steps aside from any window that reaches it (`hides_when_covered`), so over a maximised window it
  leaves and comes back with every panel. That is what looked like heavy glitching during the first drill. Drills now
  keep the bar in place; normal `--try` is unchanged.
- Hidden icons grow out of the quick settings island (one shape already) when that part is on the bar; no neck there.
- The drill shows Start flashing on the real screen for about 15 s; tell the user before running it.
- Untested: the reserved strip at a side with a maximised window (trial mode reserves nothing), two screens.
