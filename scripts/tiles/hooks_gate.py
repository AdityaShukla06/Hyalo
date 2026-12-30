# Connect and disconnect on COPIES of the real settings files. Prints hashes and results, never contents.
import hashlib, json, os, shutil, subprocess, sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
EXE = ROOT + r"\target\fast\hyalo.exe"
HOME = ROOT + r"\target\tools-copies"
REAL = os.environ["USERPROFILE"]
shutil.rmtree(HOME, ignore_errors=True)
for d in [r"\.claude", r"\.codex", r"\.gemini\antigravity", r"\.gemini\config", r"\.hermes"]:
    os.makedirs(HOME + d)
shutil.copy(REAL + r"\.claude\settings.json", HOME + r"\.claude\settings.json")
if os.path.exists(REAL + r"\.codex\config.toml"):
    shutil.copy(REAL + r"\.codex\config.toml", HOME + r"\.codex\config.toml")
if os.path.exists(REAL + r"\.codex\hooks.json"):
    shutil.copy(REAL + r"\.codex\hooks.json", HOME + r"\.codex\hooks.json")
open(HOME + r"\.hermes\config.yaml", "w", newline="").write(
    'model:\n  default: anthropic/claude-sonnet-4\n# my own hooks\nhooks:\n  post_tool_call:\n    - matcher: "write_file"\n      command: "~/.hermes/agent-hooks/fmt.sh"\n\nhooks_auto_accept: false\n')
env = dict(os.environ, HYALO_TOOLS_HOME=HOME, HYALO_HOME=ROOT + r"\target\tiles-home")
try:
    os.remove(ROOT + r"\target\tiles-home\hooks.json")
except FileNotFoundError:
    pass
real_stamp = os.path.getmtime(REAL + r"\.claude\settings.json")


def run(*a, e=env):
    p = subprocess.run([EXE, "--hooks", *a], env=e, capture_output=True, text=True)
    return p.returncode, (p.stdout + p.stderr).strip()


def h(p):
    return hashlib.sha256(open(p, "rb").read()).hexdigest()[:16] if os.path.exists(p) else "(no file)"


files = {"claude": r"\.claude\settings.json", "codex": r"\.codex\hooks.json", "antigravity": r"\.gemini\config\hooks.json", "hermes": r"\.hermes\config.yaml"}
ok = True
for t, rel in files.items():
    f = HOME + rel
    before = h(f)
    s0 = run("state", t)[1]
    c = run("connect", t)
    mid = h(f)
    s1 = run("state", t)[1]
    valid = "n/a"
    if t != "hermes" and os.path.exists(f):
        try:
            json.load(open(f, encoding="utf-8-sig"))
            valid = "valid JSON"
        except Exception as x:
            valid = f"INVALID JSON {x}"
    backup = os.path.exists(f + ".hyalo-backup")
    d = run("disconnect", t)
    after = h(f)
    s2 = run("state", t)[1]
    same = before == after
    ok &= same and c[0] == 0 and d[0] == 0 and s1 == "Connected"
    print(f"{t}: before {before} [{s0}] -> connect {c[0]} {c[1]} -> {mid} [{s1}, {valid}, backup kept: {backup}] -> disconnect {d[0]} -> {after} [{s2}]; same as before: {same}")

# Edited in between: a key and a hook of one's own added after connecting, then disconnect.
f = HOME + files["claude"]
run("connect", "claude")
j = json.load(open(f, encoding="utf-8-sig"))
j["hyaloGateMarker"] = "kept"
j["hooks"]["Stop"].append({"hooks": [{"type": "command", "command": "echo mine"}]})
j["hooks"]["PreToolUse"][0]["hooks"].append({"type": "command", "command": "mine.sh"})
open(f, "w", encoding="utf-8").write(json.dumps(j, indent=4))
d = run("disconnect", "claude")
raw = open(f, encoding="utf-8").read()
k = json.loads(raw)
stops = [x["command"] for g in k.get("hooks", {}).get("Stop", []) for x in g["hooks"]]
pre = [x["command"] for g in k.get("hooks", {}).get("PreToolUse", []) for x in g["hooks"]]
res = d[0] == 0 and "hyaloctl" not in raw and k.get("hyaloGateMarker") == "kept" and "echo mine" in stops and "mine.sh" in pre
ok &= res
print(f"claude edited since: disconnect {d[0]}; hyaloctl left: {'hyaloctl' in raw}; own key kept: {k.get('hyaloGateMarker') == 'kept'}; own Stop hook kept: {'echo mine' in stops}; own handler in our group kept: {'mine.sh' in pre}")

# Broken content: nothing is changed.
for t, text in [("claude", '{ "model": "opus", '), ("hermes", "hooks: {}\n"), ("codex", "{\"hooks\": [1,2]}")]:
    f = HOME + files[t]
    open(f, "w", newline="").write(text)
    b = h(f)
    c = run("connect", t)
    same = b == h(f)
    ok &= c[0] == 1 and same
    print(f"broken {t} file: connect {c[0]} ({c[1]}); unchanged: {same}")

# Without the variable the switch refuses, and the real file is not touched.
e = dict(os.environ)
e.pop("HYALO_TOOLS_HOME", None)
c = run("connect", "claude", e=e)
untouched = os.path.getmtime(REAL + r"\.claude\settings.json") == real_stamp
ok &= c[0] == 2 and untouched
print(f"without HYALO_TOOLS_HOME: exit {c[0]} (2 = refused); real Claude Code settings untouched: {untouched}")
print("ALL OK" if ok else "SOMETHING FAILED")
sys.exit(0 if ok else 1)
