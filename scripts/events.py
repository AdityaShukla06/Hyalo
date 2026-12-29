"""What Windows says when a PC sleeps, wakes, is locked, gets another screen, another scale, another time or a new
Explorer, said to the windows of a trial copy of Hyalo only, a hundred times over while it is being used unseen.

    python scripts/events.py [path to hyalo.exe]

Nothing on the PC changes. It shows that Hyalo comes through its own part; whether Windows does what it announces, and
in which order, only a real sleep or a real screen can show.
"""
import ctypes as c, ctypes.wintypes as w, os, random, shutil, subprocess, sys, time

u = c.WinDLL("user32", use_last_error=True)
u.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
u.SendMessageTimeoutW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM, w.UINT, w.UINT, c.POINTER(c.c_size_t)]
EACH = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
SAID = {
    "display change": [(0x7E, 32, 1080 << 16 | 1920)],
    "wakes": [(0x218, 4, 0), (0x218, 18, 0), (0x218, 7, 0)],
    "locked and unlocked": [(0x2B1, 7, 0), (0x2B1, 8, 0)],
    "locked, woken, screens, unlocked": [(0x2B1, 7, 0), (0x218, 18, 0), (0x7E, 32, 0), (0x2B1, 8, 0)],
    "another user, remote desktop": [(0x2B1, k, 0) for k in (2, 3, 4, 1)],
    "time set": [(0x1E, 0, 0)],
    "Explorer new": [(u.RegisterWindowMessageW("TaskbarCreated"), 0, 0)],
    "settings, theme, colours": [(0x1A, 0, 0), (0x31A, 0, 0), (0x320, 0, 0)],
    "session asked to end, then not": [(0x11, 0, 0), (0x16, 0, 0)],
}


def windows(pid):
    found = []

    def f(h, _):
        p = w.DWORD()
        u.GetWindowThreadProcessId(h, c.byref(p))
        if p.value == pid:
            found.append(h)
        return True

    u.EnumWindows(EACH(f), 0)
    return found


def main():
    exe = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "target/fast/hyalo.exe")
    home = os.path.abspath("target/events")
    shutil.rmtree(home, ignore_errors=True)
    os.makedirs(home)
    p = subprocess.Popen([exe, "--try", "--drill", "soak"], env=dict(os.environ, HYALO_TEST="1", HYALO_HOME=home, HYALO_SOAK="60"))
    time.sleep(5)
    random.seed(14)
    bad = 0
    for name, msgs in SAID.items():
        worst, silent = 0, 0
        end = time.time() + 5
        while time.time() < end and p.poll() is None:
            for h in windows(p.pid):
                for m in msgs:
                    u.PostMessageW(h, *m)
            time.sleep(random.choice((0.01, 0.05, 0.45)))
            for h in windows(p.pid)[:3]:
                r, t = c.c_size_t(), time.perf_counter()
                if not u.SendMessageTimeoutW(h, 0, 0, 0, 0, 3000, c.byref(r)) and u.IsWindow(h):
                    silent += 1
                worst = max(worst, (time.perf_counter() - t) * 1000)
        ok = p.poll() is None and not silent
        bad += not ok
        print(f"{'passed' if ok else 'FAILED'}  {name}: slowest answer {worst:.0f} ms, {len(windows(p.pid))} windows")
    crash = os.path.join(home, "crash.txt")
    code = p.wait(60)
    print("exit code", code, open(crash).read()[:2000] if os.path.exists(crash) else "no crash")
    sys.exit(bool(bad or code or os.path.exists(crash)))


main()
