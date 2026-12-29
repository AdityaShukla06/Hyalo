# Handoff: prompts 13, 14 and 15 are left

Written 2026-12-27, at the end of prompt 12. The owner is away for a few days. A new Claude Code session picks up
from here and works through prompts 13, 14 and 15, one session each.

## How to start each session

Paste this into a fresh session (`/clear` first), in the project folder `D:\project\WindowsCustomize\HYALO`:

```
Read docs/HANDOFF.md, then read ..\prompts\13-performance-modes.md and prompts/PARITY.md, and do everything in prompt 13.
```

For later sessions, change `13-performance-modes.md` and `13` to `14-hardening.md` and `14`, then to
`15-release-and-debrief.md` and `15`. If a session stops in the middle, it overwrites this file with where it
stopped, and the next one is started with `Read docs/HANDOFF.md and continue the prompt it names.`

**The prompt files are not in the repository.** They are one folder up, in `D:\project\WindowsCustomize\prompts\`
(`13-performance-modes.md`, `14-hardening.md`, `15-release-and-debrief.md`, plus `00-READ-ME.md`). Only
`prompts/PARITY.md` is inside the repository. Keep it that way: prompt 15 says the prompts folder must not go
into the public repository.

## Where things stand

| Prompt | State |
|---|---|
| 01 to 11 | Finished and committed in earlier sessions. |
| 12, tiles and agents | **Finished**, commits `2c10440` and `ca96062`, pushed to `main`. Rows D1 to D6 ticked. |
| 13, performance modes | Next. Rows E1, E2. |
| 14, hardening | After 13. No new features; fixes, privacy, test matrix, long run, code review. |
| 15, release and debrief | Last. Prepares the release; publishes nothing itself. |

`git status` was clean after the last push, apart from this file and `scripts/tiles/` (committed together with
this file).

## Rules that are not in CLAUDE.md (from the owner, kept in Claude's memory)

1. **Name.** The prompts call the app "Brim". It is **Hyalo** everywhere: `brim.exe` is `hyalo.exe`, `brimctl` is
   `hyaloctl`, Brim/brim/BRIM become Hyalo/hyalo/HYALO in code, files, interface, docs and commit messages.
   Run `grep -rni brim crates docs prompts` before every commit.
2. **English only.** Polish and the language setting were removed on purpose. Never add translations back.
3. **Git.** After each finished prompt: commit and `git push origin main` without asking. Use the existing git
   identity (Aditya Shukla). **No Co-Authored-By, no Claude or AI mention, no session links in commit messages.**
   Never commit `CLAUDE.md`, `commit.md`, `AGENTS.md`, `.claude/` or other agent files; they are listed in
   `.git/info/exclude`. Check `git status` before each commit. Messages are plain sentences about what changed,
   in the style of `git log`.
4. **Upstream.** Smooth was imported as one squashed commit. Never push upstream history. Prompt 14 asks to read
   upstream changes since `54532c464760170e32c128003fa35e560bff170e` and take fixes one commit each, keeping the
   original authors' names.
5. GitHub pushes from this PC sometimes time out. The repo has `http.version=HTTP/1.1` set. Wait and retry, then
   check `https://api.github.com/repos/AdityaShukla06/Hyalo/commits/main`.
6. Prompt 15 asks to switch the updater on again and to **ask the owner for the repository address**. The repo
   in use is `https://github.com/AdityaShukla06/Hyalo`, but ask anyway, as the prompt says.

## Things on this PC worth knowing

- Windows 11 build 26300, 1920×1080, 28 logical processors; Git Bash and Windows PowerShell 5.1 (no
  PowerShell 7, so no `-Encoding utf8NoBOM`; write files with `[IO.File]::WriteAllText`). Python 3.14,
  Node 24, npm 11 and git 2.55 are installed.
- **PowerShell does not wait for `hyalo.exe`** (it is a window program), so `$LASTEXITCODE` and its output are
  empty. Use Python's `subprocess` or `Start-Process -Wait -PassThru` for anything that needs the exit code.
- **Editing Rust files through `python - <<'EOF'` in Bash mangles backslashes and `\u{…}` escapes.** Put
  Python edit scripts in the scratchpad with the Write tool and run the file, or use the Edit tool.
- **The island is not drawn on screen here while two windows are snapped side by side** (left and right
  halves), so screen pictures from drills show nothing of it. Use `--render <view> out.png [light] [scale=1.5]`
  for looks. Never rearrange or close the owner's windows to get around it.
- No copy of Hyalo was running when this session ended, and the real Windows taskbar is in place.
- Installed agent tools: Claude Code 2.1.358 (`~/.claude`), a Codex config folder (`~/.codex`, no `codex` on
  PATH), Antigravity (`~/.gemini/antigravity`). Hermes is not installed. **Never change the real
  `~/.claude/settings.json` or other real tool files without asking.** Test on copies with `HYALO_TOOLS_HOME`.

## Running and testing (from CLAUDE.md plus what prompt 12 added)

- Build: `cargo build -p smooth-shell -p smooth-ctl --profile fast` (both programs land in `target\fast\`).
  Release for measurements: `cargo build --release -p smooth-shell -p smooth-ctl` (about 20 minutes, fat LTO).
- Run only with `--try` and `HYALO_HOME` set to a folder inside `target`. Also set `HYALO_TEST=1` for automatic
  checks (no focus, no clipboard) and `HYALO_TOOLS_HOME=<folder in target>` so the agent buttons cannot reach
  the real tool files. Stop it with `hyalo.exe --quit` (same `HYALO_HOME`) or by ending the process.
- Before each commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. At the end of prompt 12 all passed: 337 core tests, 10 garbage tests, 51 shell tests.
- Drills: `HYALO_TEST=1 hyalo --try --drill <drop|switcher|pour|tiles|agents>`; results in
  `<HYALO_HOME>\drill.txt` and `drill\*.png`.
- Idle measurement: `scripts\measure.ps1 -Seconds 60` on a release build, fresh `HYALO_HOME`, 15 s to settle;
  "every new feature off" is a first start with `--probe-idle off`, then a second start. `probe.txt` lists
  threads, timers, ports and whether the tiles pipe is open.
- Gate scripts of prompt 12, kept in `scripts/tiles/` (they expect the fast build and, where noted, a running
  test copy with the same `HYALO_HOME`):
  - `hooks_gate.py`: connect and disconnect on copies of the real settings files, edited and broken files.
  - `ctl_gate.py`: `hyaloctl run` against the bare commands (exit codes, output, input, Ctrl+C) and timings.
  - `agents_gate.py`: starts the `agents` drill and sends Claude Code hooks like Claude Code does.
  - `examples_gate.py`: every example in `docs/tiles.md`.

## What prompt 12 built (for orientation)

Read `docs/DESIGN.md`, section "Live tiles and agents", and `docs/tiles.md`. In short:

- `crates/ctl` builds `hyaloctl.exe`: `run [--after S]`, `push`, `ask`, `done`, `clear`, `agent`, `hook <tool>`.
- `crates/platform/src/pipe.rs`: the pipe (one overlapped thread, explicit security descriptor, remote clients
  refused) and the client; `console.rs` keeps hyaloctl alive through Ctrl+C.
- `crates/core/src/tiles.rs`: protocol, limits, line cutter, rate gate, the board with all lifetimes, hook
  payloads of the four tools, PATH rules. `crates/core/src/hookfile.rs`: editing the tools' hook files as text.
- `crates/shell/src/tiles.rs` (pipe glue, connectors, PATH, snippets, `hyalo --hooks` for checks),
  `tiles_app.rs` (App side: services, events, notices, timers, clicks), `views/tiles.rs` (pill, rows, stills).
- `crates/compose/src/meter.rs`: `Gauge`, the ring and bar moved by the compositor; synced by key in
  `shell/src/surface.rs`.
- Settings live in `Config::tiles` (`TilesCfg`) and in `features.rs` under Page::Agents: `alerts.agents`
  (default now "all"), `agents.finished`, `agents.tab`, `agents.say`, `agents.connect`, `agents.own`,
  `agents.tiles`, `tiles.done_seconds`, `tiles.grey_minutes`, `tiles.leave_minutes`, `tiles.path`, `tiles.test`.
- The T3 Code database is now looked at every 2 s only where T3 Code is installed (it used to be off by
  default; the default for agents in the island changed to on).

## Numbers to start prompt 13 from

Release build, idle, 1080p, `--try`, 2026-12-27 (also in `docs/perf/baseline.md`):

| Run | Private working set | Private bytes | CPU, share of one core |
|---|---|---|---|
| Defaults (Balanced) | 23.8 MB | 34.7 MB | 3.07 % median |
| Every new feature off | 18.5 MB | 30.1 MB | 0 |

- **Processor time at idle with the defaults is over the 1 % budget** (it has been since prompts 02-09; earlier
  sessions traced it to the bar's live stats and other features on by default). Prompt 13 section 4 is the place
  to fix it.
- `hyaloctl` with Hyalo closed: push 8 ms, run adds 30 ms, hook 17 ms.

## Open problems and untested parts

From prompt 12 (also in its report):
- How the tiles look in the live island was checked only in rendered pictures (the snapped-windows problem above).
- A click on an agent found its window through the fallback (window in front when the session began); finding a
  Windows Terminal window through the agent's own processes is untested.
- The Settings › Agents buttons were not clicked by hand; the same functions were driven by `hyalo --hooks` on
  copies. Real Codex, Antigravity and Hermes sessions are untested (Codex and Hermes not installed).
- The owner's hand check is still to do: `hyaloctl run -- cargo build`; `hyaloctl run -- cmd /c exit 3` then
  `echo $LASTEXITCODE` says 3; connect Claude Code with the button, read the lines, use it, disconnect.

PARITY rows from earlier prompts that are still `todo` or `partly` (prompt 14 section 0 deals with these):
C1, A7, A9, A11, A12, I4, I8, I18, I21, I23, I24, I25, T4, T15 and T24, plus many rows marked "built, waits for
a live check" (T2, T5-T8, T13, T14, T16-T19, T21, T23, P6, P8, P9, W1-W25). E1 and E2 belong to prompt 13.
I10 is impossible on this Windows build and says so.

## After each prompt

1. Update PARITY, write the report (what works, what is untested, numbers before and after, what to check by
   hand), commit and push.
2. Rewrite this file for the next prompt, or delete it when prompt 15 is finished (CLAUDE.md: the handoff goes
   when its prompt is done).
