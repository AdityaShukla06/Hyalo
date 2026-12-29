# What was tried to bring the numbers down

Processor time is a share of one core, memory is the private working set. Machine: [machine.md](machine.md). Unless it says
otherwise: `--try`, nothing playing, no panel open, optimised build without whole-program link-time optimisation.

| Date | Change | Before | After | Kept |
|---|---|---|---|---|
| 2026-12-29 | Notifications: ask Windows for the list only after it wrote something (size and time of its journal file), and once a minute | 3.6 % (32.8 of 36.5 ms a second in one thread of Windows, busy 45 ms per question) | 0.06 to 0.3 % | yes |
| 2026-12-29 | Give back freed memory 15 s after the start and 5 s after a change of settings, not only after a panel closed | 22.5 MB (ordinary start, middle of three, side by side); 23.5 MB after everything was switched off while running (middle of 285) | 21.7 MB; 19.6 MB | yes |
| 2026-12-29 | Drop the copy of each picture the drawing device holds once nothing is open; the pixels stay | 11.5 MB stay after Start was opened | about 7 MB | yes |
| 2026-12-29 | Resting island: painted again when one of its numbers reads differently, not on every measurement | its numbers were up to a minute old | every 2 s, 0.2 % with three stats | yes |
| 2026-12-29 | EcoQoS for all background threads | 0.19 % (three stats), 0.03 % (notifications) | 0.03 %, 0.12 %: within the noise of a 25 s run | no: nothing to gain, and work somebody waits for would get slower |
| 2026-12-29 | The segment heap of Windows 11 (one line in the manifest), because freed memory left holes the old heap could not give back | private bytes 71 to 75 MB after 2,900 actions; 29.4 and 30.3 MB working set after the panels | 55 to 58 MB; 26.1 and 26.3 MB | yes |

## Looked at and left

- **Start until the bar is a visible window:** 125 to 161 ms, six starts of the release build (target 300 ms). The first start of a newly built file took
  1.4 s, most likely the virus scanner reading it.
- **What a long run leaves:** the bytes asked for are flat (22 to 24 MB from action 1,000 to 8,900), in a fast run; but the two-hour run with the new heap still ended 6.3 MB higher (limit 5), see
  [test-matrix.md](../test-matrix.md). It slows after about 8,000 actions; no single kind of action
  causes it. App icons are kept
  at 96 instead of 64 pixels when a screen is scaled over 155 %, which is about 3.5 MB.
- **The 7 MB that stay after Start:** the pixels of 166 app icons (about 3 MB) and program code that was needed for the first time. Letting the
  icons go would make them appear one after another each time Start opens.
- **Timers that repeat at rest:** the clock (once a minute), stats (2 s, only while a stat is shown), the look at what covers the screen (2 s,
  only with hiding or stepping aside on), notifications (1.5 s, reads the size of a file), T3 Code (2 s, only where it is installed). In the
  replaced taskbar the tray window also keeps itself on top every 2 s.
- **Graphics:** no process of ours draws at rest. What the compositor (dwm) needs for the live blur is not measured: it is another
  process, and the copies measured by `cost.ps1` are cloaked, so dwm does not blur for them.
- **Working-set tricks** (emptying it, limits): not used. They make Task Manager look better and the program slower.
