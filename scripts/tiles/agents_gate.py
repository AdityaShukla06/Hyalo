# Drives `hyaloctl hook claude` the way Claude Code does (JSON on stdin), while the `agents` drill watches.
import json, os, subprocess, sys, time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
CTL = ROOT + r"\target\fast\hyaloctl.exe"
env = dict(os.environ, HYALO_HOME=ROOT + r"\target\tiles-home", HYALO_TOOLS_HOME=ROOT + r"\target\tools-home", HYALO_TEST="1")
drill = subprocess.Popen([ROOT + r"\target\fast\hyalo.exe", "--try", "--drill", "agents"], env=env)
time.sleep(4)


def hook(event, **more):
    payload = {"session_id": "3f2a9c1e-gate", "cwd": ROOT, "hook_event_name": event, **more}
    t = time.perf_counter()
    p = subprocess.run([CTL, "hook", "claude"], input=json.dumps(payload).encode(), capture_output=True, env=env)
    ms = (time.perf_counter() - t) * 1000
    print(f"{event:18} exit {p.returncode}, printed {len(p.stdout) + len(p.stderr)} bytes, {ms:.0f} ms")
    return ms


times = [hook("SessionStart", source="startup"), hook("UserPromptSubmit", prompt="Fix the failing test in tiles.rs")]
times.append(hook("PreToolUse", tool_name="Bash", tool_input={"command": "cargo test -p smooth-core"}))
times.append(hook("Notification", notification_type="permission_prompt", message="Claude needs your permission to use Bash"))
time.sleep(3)
times.append(hook("PostToolUse", tool_name="Bash", tool_input={"command": "cargo test -p smooth-core"}))
time.sleep(0.5)
times.append(hook("Stop"))
time.sleep(1.5)
times.append(hook("SessionEnd", reason="other"))
drill.wait(90)
print(open(ROOT + r"\target\tiles-home\drill.txt", encoding="utf-8").read())
print(f"hook times: worst {max(times):.0f} ms")
