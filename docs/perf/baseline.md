# Baseline

Hyalo 0.5.0 as forked from Smooth 0.5.0, before any new feature: release build (`cargo build -p smooth-shell --release`), started
with `--try` and `HYALO_HOME` inside `target`, measured with `scripts/measure.ps1`. Machine: [machine.md](machine.md).
The "stages" below are the steps Hyalo was built in, in order; the last one is the state of the release.

`--try` runs a single process (no guard, the Windows taskbar stays). Smooth's author reports 25 MB on a fast desktop.
Settings are the defaults of a first start.


### Idle (nothing playing, no panel open)

Sampled for 120 s from 2026-12-26 12:22. CPU is a share of one core (100 % = one core busy; this machine has 28 logical processors). GPU is summed over the engines a process uses.

| Process | Samples | PWS med MB | PWS max MB | Priv med MB | Priv max MB | CPU med % | CPU max % | GPU med % | GPU max % | Handles med | Handles max |
|---|---|---|---|---|---|---|---|---|---|---|---|
| hyalo (17240) | 121 | 21.6 | 23 | 31.4 | 33.1 | 1.55 | 5.01 | 0 | 0 | 707 | 709 |
| total | 121 | 21.6 | 23 | 31.4 | 33.1 | 1.55 | 5.01 | 0 | 0 | 707 | 709 |

Notes on idle:

- No TCP or UDP endpoint was open at any time: nothing goes online at idle with the default settings.
- Processor time is over the 1 % budget of the project. About 1.25 % of one core is one thread, which fits the bar repainting once a
  second for the live processor and memory islands it shows by default (Smooth polls those while they are on screen). Left as it is
  here, since this stage adds nothing; it is a target for the optimisation stage.
- GPU use of the process itself is zero: the movement and blur are drawn by the Windows compositor (dwm), which is not counted here.

### Music playing

Not measured yet. Measuring it needs music playing on this machine, which was left to the owner. Run with something playing:
`.\scripts\measure.ps1 -Seconds 120 -Label "Music playing" -Out docs\perf\baseline.md`

### After opening and closing Start ten times

Not measured yet. Opening Start from the bar means clicking on the live screen, which was left to the owner. Open and close Start ten
times from the bar, then run: `.\scripts\measure.ps1 -Seconds 120 -Label "After Start x10" -Out docs\perf\baseline.md`

## After stage 10 (2026-12-27)

Same way as above: release build, `--try`, a fresh `HYALO_HOME`, 120 s after 15 s to settle. "Every new feature off" is a
first start switched off with `--probe-idle off`, then started again.
### Idle after stage 10

Sampled for 120 s from 2026-12-27 17:56. CPU is a share of one core (100 % = one core busy; this machine has 28 logical processors). GPU is summed over the engines a process uses.

| Process | Samples | PWS med MB | PWS max MB | Priv med MB | Priv max MB | CPU med % | CPU max % | GPU med % | GPU max % | Handles med | Handles max |
|---|---|---|---|---|---|---|---|---|---|---|---|
| hyalo (21856) | 121 | 25.9 | 26.2 | 39.5 | 39.7 | 3.08 | 9.13 | 0 | 0 | 791 | 805 |
| total | 121 | 25.9 | 26.2 | 39.5 | 39.7 | 3.08 | 9.13 | 0 | 0 | 791 | 805 |

### Idle after stage 10, every new feature off

Sampled for 120 s from 2026-12-27 17:59. CPU is a share of one core (100 % = one core busy; this machine has 28 logical processors). GPU is summed over the engines a process uses.

| Process | Samples | PWS med MB | PWS max MB | Priv med MB | Priv max MB | CPU med % | CPU max % | GPU med % | GPU max % | Handles med | Handles max |
|---|---|---|---|---|---|---|---|---|---|---|---|
| hyalo (22924) | 121 | 17.7 | 23 | 27.2 | 35.2 | 0 | 13.69 | 0 | 0 | 639 | 734 |
| total | 121 | 17.7 | 23 | 27.2 | 35.2 | 0 | 13.69 | 0 | 0 | 639 | 734 |


- With every new feature off it is below the fork baseline (17.7 MB against 21.6 MB working set, no processor time):
  within the budget of the project.
- With the defaults, processor time is 3.1 % of one core against 1.55 % at the fork, over the 1 % budget. It comes from
  features that are on by default since stage 02-09 (nothing of stage 10 runs at idle); a target for the optimisation
  stage.

## After stage 11 (2026-12-27)

Release build, `--try`, a fresh `HYALO_HOME`, 60 s after 15 s to settle (shorter than the 120 s above).

| Run | PWS med MB | PWS max MB | Priv med MB | Priv max MB | CPU med % | CPU max % | Listening ports |
|---|---|---|---|---|---|---|---|
| Idle, defaults | 24.9 | 26 | 36.6 | 38.4 | 2.33 | 10.91 | none |
| Idle, every new feature off | 17.8 | 17.8 | 28.3 | 28.4 | 0 | 0 | none |

- The clipboard history, the shelf and the phone add nothing measurable at idle: both runs are at or below those after
  stage 10. The phone server is off by default and has no thread, socket or timer until its panel opens.
- Processor time at idle with the defaults is still over the 1 % budget, as before this stage (the bar's live stats).

## After stage 12 (2026-12-27)

Release build, `--try`, a fresh `HYALO_HOME`, 60 s after 15 s to settle.

| Run | PWS med MB | PWS max MB | Priv med MB | Priv max MB | CPU med % | CPU max % | Listening ports | Tiles pipe |
|---|---|---|---|---|---|---|---|---|
| Idle, defaults | 23.8 | 24.9 | 34.7 | 36.6 | 3.07 | 7.91 | none | open |
| Idle, every new feature off | 18.5 | 18.6 | 30.1 | 30.1 | 0 | 0 | none | none |

- The pipe of the live tiles is open by default and adds nothing measurable: its thread waits in the kernel.
- Off, there is no pipe (`\.\pipe\` listed) and no port; 0.7 MB over stage 11, still under the fork's 21.6 MB.
- `hyaloctl` with Hyalo closed: `push` 8 ms, `run` adds 30 ms, `hook` 17 ms (medians of 40 and 20 runs).
- 10,000 random lines over 20 connections (`--drill tiles`): the interface's timers came as on time as without
  them (median 10.2 ms late against 11.3 ms, Windows' timer steps), the board stayed at 20 tiles.

## After stage 13 (2026-12-29)

The first four and the last row come from `hyalo --try --cost mode.*` and `extra.open20`, three copies each, cloaked, the middle of them;
the two others from `scripts/measure.ps1` as above. Processor time at idle was 3.07 % after stage 12: the cause was the
notifications, not the live stats as noted above, see [log.md](log.md).

| Run (release, 60 s, 1080p, idle, 2026-12-29) | Private working set | Processor, share of one core | Target |
|---|---|---|---|
| Lite, fresh start | 19.9 MB | 0.16 % | 45 MB |
| Balanced, fresh start | 20.0 MB | 0.23 % | 60 MB |
| Full, fresh start, no video | 19.4 MB | 0.26 % | |
| Full with a 1080p video | about 132 MB (sum: shell and 112 MB for the wallpaper process, measured apart) | about 6.6 % while it plays | 220 MB |
| Lite / Balanced / Full after twenty changes of mode | 21.7 / 22.1 / 21.9 MB (+1.8 / +2.1 / +2.5) | | +3 MB |
| Defaults, windows visible, very first start | 24.3 MB | 0 median, 1.6 % at most in a second | 60 MB |
| Every new feature off | 20.0 MB | 0 median | 21.6 MB + 1 (fork baseline) |
| After opening and closing panels ten times | 25.4 MB (+6.8) | | |

## After stage 14 (2026-12-29)

Release build with whole-program optimisation, `--try`, other work going on on the PC. The first three rows and the panels come from `hyalo --try --cost`,
cloaked, the middle of three or four copies; the two others from `scripts/measure.ps1`, 60 s after 20 s to settle, on a second start.

| Run | Private working set | Processor, share of one core | Target |
|---|---|---|---|
| Lite, fresh start | 20.1 MB | 0.3 % | 45 MB |
| Balanced, fresh start | 19.2 MB | 0.4 % | 60 MB |
| Full, no video, fresh start | 19.3 MB | 0.3 % | |
| Full with a 1080p video | about 131 MB (sum with the 112 MB of stage 13) | about 6.6 % while it plays | 220 MB |
| Defaults, windows visible | 19.2 MB | 0 median, 4.5 % at most in a second | 60 MB |
| Every new feature off | 18.0 MB | 0 median | 21.6 MB + 1 (fork baseline) |
| After opening and closing panels twenty times | about 26 MB (+7) | 0.2 % | |

- These are with the segment heap of Windows 11 (see [log.md](log.md)). Just before it, the same build gave 21.4, 21.5 and 21.9 MB for the modes, 21.1 MB for
  the defaults, 19.1 to 20.9 MB with everything off, and 29.7 MB after the panels. The build of stage 13, measured beside that one, gave the same as it,
  although it had given less in the morning: the state of the PC moves these numbers by 1 to 4 MB.
- After twenty changes of mode, private bytes were 27.9 / 27.6 / 27.7 MB, 0.9 to 1.7 MB more than fresh. Windows trimmed idle programs during that part, so its working set
  says nothing. The number after the panels is from the comparison of old and new heap (26.1 and 26.3 MB) for the same reason.
- With `HYALO_TEST=1` about 7 MB less are used, so a run with it must not be compared with these.
- Long use: see [test-matrix.md](../test-matrix.md).
