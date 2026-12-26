# Baseline

Hyalo 0.5.0 as forked from Smooth 0.5.0, before any new feature: release build (`cargo build -p smooth-shell --release`), started
with `--try` and `HYALO_HOME` inside `target`, measured with `scripts/measure.ps1`. Machine: [machine.md](machine.md).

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
- Processor time is over the 1 % budget of CLAUDE.md. About 1.25 % of one core is one thread, which fits the bar repainting once a
  second for the live processor and memory islands it shows by default (Smooth polls those while they are on screen). Left as it is
  here, since this session adds nothing; it is a target for the optimisation prompt.
- GPU use of the process itself is zero: the movement and blur are drawn by the Windows compositor (dwm), which is not counted here.

### Music playing

Not measured yet. Measuring it needs music playing on this machine, which was left to the owner. Run with something playing:
`.\scripts\measure.ps1 -Seconds 120 -Label "Music playing" -Out docs\perf\baseline.md`

### After opening and closing Start ten times

Not measured yet. Opening Start from the bar means clicking on the live screen, which was left to the owner. Open and close Start ten
times from the bar, then run: `.\scripts\measure.ps1 -Seconds 120 -Label "After Start x10" -Out docs\perf\baseline.md`
