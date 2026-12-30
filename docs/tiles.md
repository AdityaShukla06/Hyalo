# Live tiles and agents

Any script, build or coding agent can show how it is doing in the island, with `hyaloctl`, a small console
program that comes inside `hyalo.exe`. Settings › Agents can put it in your PATH. Until then use its full path:
`%LOCALAPPDATA%\Programs\Hyalo\hyaloctl.exe` when Hyalo is installed, else `%LOCALAPPDATA%\Hyalo\bin\hyaloctl.exe`.

```text
hyaloctl run -- cargo test
hyaloctl push --id deploy --title "Deploying" --progress 0.4
hyaloctl push --id deploy --detail "Uploading files" --progress 0.7
hyaloctl done --id deploy --status ok
hyaloctl ask  --id agent --title "Claude needs an answer"
hyaloctl clear --id deploy
```

- `run` runs the command exactly as it would run on its own: input, output, colours and Ctrl+C go through
  unchanged, and `hyaloctl` ends with the command's exit code. At the end it says on stderr how long it took
  and whether it passed. With `--after 20` the tile appears only if the command is still running after 20 s.
- `push` shows a tile or changes it; what is left out stays. `--progress` is 0 to 1, or `unknown` for a calm
  movement instead of a bar. `--link https://…` adds a link that only a click opens.
- `done --status ok|failed|stopped` ends it. A finished tile leaves after the time set in Settings › Agents, a
  failed one stays until you have seen it.
- `ask` marks it as waiting for you: it comes first in the island, and the island says so.
- When Hyalo is not running, or live tiles are off, everything still works and nothing is printed: `run` runs
  the command, the others end at once (8 ms measured).

There is no `--progress auto` that reads progress from a tool's output. To read it, `hyaloctl` would have to
take the command's terminal away, and cargo, npm and most others then drop their colours and their own progress
bars. That is not "runs exactly the same", so it is left out.

A tile that hears nothing for 10 minutes turns grey and leaves after an hour (both can be changed). A command
started with `run` keeps its connection open; if `hyaloctl` is killed, its tile says "stopped" and leaves
after 30 seconds.

## Examples

Each of these was run against Hyalo while this page was written (`scripts/tiles/examples_gate.py`).

### PowerShell: a tile for commands that take longer than 20 seconds

In your profile (`notepad $PROFILE`):

```powershell
function long { hyaloctl run --title ($args -join ' ') --after 20 -- @args; }
```

Then `long cargo build --release` or `long npm run build`. Quick commands show nothing; slow ones get a tile, a
time and a passed or failed at the end. `$LASTEXITCODE` is the command's own.

### git: run the tests before every push

`.git/hooks/pre-push` (no file ending; Git for Windows runs it with its own `sh`):

```sh
#!/bin/sh
exec hyaloctl run --title "Tests before push" -- cargo test --quiet
```

A failing test stops the push, as it would without `hyaloctl`.

### npm

In `package.json`, or straight in the terminal:

```json
"scripts": {
  "build": "vite build",
  "build:tile": "hyaloctl run --title \"Building the site\" -- npm run build"
}
```

`hyaloctl run -- npm test` finds `npm.cmd` by itself.

### Python: a training loop with epochs and progress

```python
import subprocess

def tile(*args):
    subprocess.run(["hyaloctl", *args], check=False)

epochs, steps = 10, 400
for epoch in range(epochs):
    for step in range(steps):
        loss = train_step()
        if step % 50 == 0:
            done = (epoch + step / steps) / epochs
            tile("push", "--id", "train", "--title", "Training", "--progress", f"{done:.3f}",
                 "--detail", f"Epoch {epoch + 1} of {epochs} · loss {loss:.3f}")
tile("done", "--id", "train", "--status", "ok")
```

Hyalo takes up to 20 messages a second from one connection; there is no need to send more often than a few
times a second.

## Agents

Settings › Agents has a button for each tool. It first shows exactly which lines go into which file; after a
yes it keeps a copy of the file beside it (`*.hyalo-backup`), adds only those lines and leaves everything else
as it was, order and comments included. Disconnect removes exactly those lines, also from a file you edited
since; a file not touched since comes back byte for byte. Uninstalling Hyalo disconnects everything. A file
that cannot be read safely is never changed.

All four tools can run a command as a hook, so none needs a web request, and Hyalo opens no port for them.
The hooks run `hyaloctl hook <tool>`. It reads what the tool tells it, passes it on, prints nothing and always
ends with success within 100 ms (20 to 35 ms measured), also when Hyalo is not running. It never answers,
approves or sends anything to an agent.

| Tool | File | Events | Notes |
|---|---|---|---|
| Claude Code | `~/.claude/settings.json` (or `CLAUDE_CONFIG_DIR`) | SessionStart, UserPromptSubmit, PreToolUse, PostToolUse, Notification, Stop, SessionEnd | Takes effect in the next session. |
| Codex | `~/.codex/hooks.json` (or `CODEX_HOME`) | SessionStart, UserPromptSubmit, PreToolUse, PostToolUse, PermissionRequest, Stop, SessionEnd | Codex asks once to trust new hooks: `/hooks` in Codex. If your hooks are in `config.toml`, Hyalo leaves it to you (below). |
| Antigravity | `~/.gemini/config/hooks.json`, as the hook `hyalo-tiles` | SessionStart, PreInvocation, PreToolUse, PostToolUse, Stop | Antigravity has no event for "waiting for you", so the island shows its work and finished turns but cannot say when it needs you. |
| Hermes | `~/.hermes/config.yaml`, under `hooks:` | on_session_start, pre_llm_call, pre_tool_call, pre_approval_request, on_human_input_request, on_session_end, on_session_finalize | Hermes asks once for each new hook when it starts. |

None of the four documents a lowest version for hooks, except that Claude Code has had them since 1.0.38; the
page says "needs a newer version" only for a Claude Code older than that.

Only the tool's name, the project folder's name and the kind of step (running a command, editing files…) are
shown. Prompts, commands and file names are neither shown nor kept unless you switch on "Show what it says".

A click on an agent brings its terminal or editor forward: the window of the nearest process that started
its hooks, or else the window that was in front when the session began. If neither is there any more, the
island says so.

### Codex with hooks in config.toml

Add, under your own hooks, one table per event (the path is that of your `hyaloctl.exe`):

```toml
[[hooks.Stop]]
[[hooks.Stop.hooks]]
type = "command"
command = "C:/Users/you/AppData/Local/Programs/Hyalo/hyaloctl.exe hook codex"
timeout = 5
```

and the same for `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PermissionRequest` and
`SessionEnd`.

### Agents of your own

Give it a name in Settings › Agents and copy the lines for PowerShell, Python or Node. They call

```text
hyaloctl agent --name my-agent --session <id> --state working|answer|permission|done|failed|stopped|end [--project NAME] [--doing TEXT]
```

Only names on that list are heard.

## The pipe

For programs that would rather write to it than start `hyaloctl`:

- Name: `\\.\pipe\hyalo-tiles-<your SID>`, for example `\\.\pipe\hyalo-tiles-S-1-5-21-…-1001`. Only your own
  account can open it (its security descriptor is `O:<SID>G:<SID>D:P(D;;GA;;;NU)(A;;GA;;;<SID>)`), never from
  another computer, and it exists only while live tiles are on or an agent is connected. There is no network
  port.
- One JSON object per line, at most 8 KB, with `"v": 1`:

```json
{"v":1,"op":"push","id":"deploy","title":"Deploying","detail":"Uploading files","progress":0.4,"link":"https://example.com/run/1"}
{"v":1,"op":"done","id":"deploy","status":"failed","detail":"Exit code 3"}
{"v":1,"op":"ask","id":"agent","title":"Claude needs an answer"}
{"v":1,"op":"clear","id":"deploy"}
{"v":1,"op":"agent","tool":"my-agent","session":"42","state":"working","project":"site","doing":"Bash"}
```

- `id`: letters, digits and `._:@/-`, at most 64. Titles are cut at 80 characters, details at 160. At most 20
  tiles; when full, the oldest finished one makes room. At most 20 messages a second from one connection.
- Everything is shown as plain text: control and invisible characters are removed. Nothing is ever run or
  opened because a message says so; a link must start with `https://` and is opened only by a click.
