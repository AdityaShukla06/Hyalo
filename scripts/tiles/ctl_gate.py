# hyaloctl run against the same command run bare: exit codes, output, input and Ctrl+C must match.
# Run once with Hyalo closed and once with a test copy running (same HYALO_HOME, so the same pipe).
import ctypes, os, subprocess, sys, time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
CTL = ROOT + r"\target\fast\hyaloctl.exe"
PY = sys.executable
ok = True


def both(cmd, stdin=None):
    bare = subprocess.run(cmd, input=stdin, capture_output=True)
    via = subprocess.run([CTL, "run", "--", *cmd], input=stdin, capture_output=True)
    return bare, via


def check(name, cmd, stdin=None):
    global ok
    bare, via = both(cmd, stdin)
    same_code = bare.returncode == via.returncode
    same_out = bare.stdout == via.stdout
    extra = via.stderr[len(bare.stderr):].decode("utf-8", "replace").strip()
    good = same_code and same_out
    ok &= good
    print(f"{name}: exit bare {bare.returncode} / via {via.returncode}; stdout {len(bare.stdout)} bytes, same: {same_out}; said: {extra or '(nothing)'} -> {'ok' if good else 'DIFFERENT'}")


check("succeeds", ["cmd", "/c", "exit 0"])
check("fails with 3", ["cmd", "/c", "exit 3"])
check("fails with 255", ["cmd", "/c", "exit 255"])
check("fails with -1", ["cmd", "/c", "exit -1"])
check("prints a lot", [PY, "-c", "import sys\nfor i in range(200000): sys.stdout.write(f'line {i} ' + 'x' * 60 + '\\n')"])
check("colours (escape codes)", [PY, "-c", "print('\\x1b[31mred\\x1b[0m \\x1b[1;32mbold green\\x1b[0m')"])
check("reads input", [PY, "-c", "import sys; d = sys.stdin.buffer.read(); print(len(d)); sys.exit(len(d) % 256)"], stdin=os.urandom(300_000))
check("stderr too", [PY, "-c", "import sys; sys.stderr.write('warn\\n'); sys.exit(7)"])

# Ctrl+C: the command runs in a console of its own, and the key goes to everything on that console.
SENDER = """
import ctypes, sys, time
k = ctypes.windll.kernel32
k.FreeConsole()
if not k.AttachConsole(int(sys.argv[1])): sys.exit(1)
k.SetConsoleCtrlHandler(None, True)
k.GenerateConsoleCtrlEvent(0, 0)
time.sleep(0.5)
"""


# Processes started from here inherit "ignore Ctrl+C". The starter switches it back on for what it starts, stays
# alive through the key itself and ends with the exit code of what it started.
STARTER = """
import ctypes, subprocess, sys
k = ctypes.windll.kernel32
k.SetConsoleCtrlHandler(None, False)
H = ctypes.WINFUNCTYPE(ctypes.c_int, ctypes.c_uint)(lambda t: 1)
k.SetConsoleCtrlHandler(H, True)
sys.exit(subprocess.call(sys.argv[1:]) & 0xFFFFFFFF)
"""


def ctrl_c(cmd):
    p = subprocess.Popen([PY, "-c", STARTER, *cmd], creationflags=subprocess.CREATE_NEW_CONSOLE)
    time.sleep(1.5)
    subprocess.run([PY, "-c", SENDER, str(p.pid)])
    try:
        return p.wait(15)
    except subprocess.TimeoutExpired:
        p.kill()
        return "did not end"


sleeper = [PY, "-c", "import time; time.sleep(30)"]
for name, cmd in [("Ctrl+C to python", sleeper), ("Ctrl+C to ping -t", ["ping", "-t", "127.0.0.1"])]:
    bare = ctrl_c(cmd)
    via = ctrl_c([CTL, "run", "--", *cmd])
    good = bare == via and bare != "did not end"
    ok &= good
    print(f"{name}: exit bare {bare} / via {via} -> {'ok' if good else 'DIFFERENT'}")

# Time: what run adds, and how long push takes.
def timed(cmd, n=40):
    ts = []
    for _ in range(n):
        t = time.perf_counter()
        subprocess.run(cmd, capture_output=True)
        ts.append((time.perf_counter() - t) * 1000)
    ts.sort()
    return ts[len(ts) // 2], ts[int(len(ts) * 0.9)]

b = timed(["cmd", "/c", "exit 0"])
v = timed([CTL, "run", "--", "cmd", "/c", "exit 0"])
p = timed([CTL, "push", "--id", "gate", "--title", "Gate", "--progress", "0.5"])
c = timed([CTL, "clear", "--id", "gate"])
hk = timed([CTL, "hook", "claude"], 20)
print(f"cmd /c exit 0 bare: median {b[0]:.1f} ms, 90% {b[1]:.1f}; via run: median {v[0]:.1f} ms, 90% {v[1]:.1f}; run adds {v[0] - b[0]:.1f} ms")
print(f"push: median {p[0]:.1f} ms, 90% {p[1]:.1f}; clear: median {c[0]:.1f} ms; hook with nothing on stdin: median {hk[0]:.1f} ms, 90% {hk[1]:.1f}")
print("ALL OK" if ok else "SOMETHING DIFFERED")
