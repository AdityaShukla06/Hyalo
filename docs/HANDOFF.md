# Handoff

**Prompt:** 07 (music card, lyrics, microphone key). Last commit: `f5dcbe9`.

## Done
- Music card: cover, app sign, transport, seek, times, volume with device, scrolling title, lyric line.
- Six progress styles run by the compositor (compose/src/meter.rs), and the soft cover background with a corner toggle.
- Visualizer bands on request, song title on the resting island, the music-from filter.
- Lyrics from LRCLIB:
  - core/src/lyrics.rs and shell/src/lyrics.rs: one request per song, a cache of 20 MB, consent asked once.
  - The lyrics window: shell/src/lyrics_win.rs and views/lyrics.rs.
- Microphone key (platform/src/mic.rs, Ctrl+Alt+M), the mic notice, the call timer.
- Fixes from the owner's testing:
  - A zero-length animation in `Wave::set` made every refresh fail: the island got stuck and the app lagged.
  - The island on its own stays when the bar steps aside, and while something plays ("Show while something plays").
  - Opening by pointing is off by default, so only a click opens the island ("Open by pointing").
  - Start rests on the bar.
  - The bar's edge is easier to hit and the bar waits 0.9 s before it goes.
  - In a trial the bar steps aside instead of covering maximised windows.
  - The edge glow lights only at the edge.
  - The scroll highlight waits for the pointer.

## Next
1. Tick PARITY rows A8, A13, A14, I18, I19, I20, I21, I25.
2. Measure with `scripts/measure.ps1`:
   - five minutes of music with the card closed: the bars must stay under 1 % of one core
   - memory before and after: covers may add at most 5 MB
3. Pictures still missing:
   - light mode for pixels, simple and hearts
   - the mic notice and the call pill
   - `--render music-<style>[-paused][-plain]`, `lyrics[-plain]`
4. Docs:
   - DESIGN files table: the `lyrics` folder
   - CREDITS: LRCLIB
   - docs/ISSUES.md
5. Final report, then delete this file.

## Open problems
- Untested live: lyrics actually fetched, the microphone key, the call timer.
- The owner should check by hand:
  - lyric timing in their player and in the browser
  - only their player allowed, then a browser video
  - mute by key, then unmute in Windows Settings
  - all six progress bars
- The owner has not yet confirmed the last two fixes (edge glow, scroll highlight).
- Bug (rule 4): after a run that hid the taskbar, `--restore` left Shell_TrayWnd at its auto-hide position (y = screen height − 2)
  with auto-hide off, so it could not be seen. Sending ABM_SETSTATE (auto-hide on, then off) put it back. `taskbar::restore` /
  `give_back` should do the same, and check the taskbar's rect afterwards, not only that it is visible.
