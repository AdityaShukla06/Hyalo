"""Uses Hyalo by itself for a long time and looks for what grows.

    python scripts/soak.py [--seconds 7200] [--drill soak|toggles] [--exe target/release/hyalo.exe] [--out docs/perf/soak]

A trial copy with its own data runs beside the real taskbar, with cloaked windows, so nothing of it is seen. Every ten
seconds the private working set, private bytes, handles, threads, GDI and USER objects of the shell are written to
<out>.csv, and at the end the curves to <out>.svg. The comparison is between the calmest look of the ten minutes after
the first ten and the calmest look of the last ten minutes: what is open at a moment does not count, what stays does.
Python's standard library is enough. Only the copy this script started is ever ended.
"""
import argparse, ctypes as c, os, shutil, subprocess, sys, time
from ctypes import wintypes as w

k32, psapi, user = c.WinDLL("kernel32"), c.WinDLL("psapi"), c.WinDLL("user32")
k32.OpenProcess.restype = w.HANDLE
k32.CreateToolhelp32Snapshot.restype = w.HANDLE


class Mem(c.Structure):
    _fields_ = [("cb", w.DWORD), ("faults", w.DWORD)] + [
        (n, c.c_size_t)
        for n in "peak ws qpp qp qpnp qnp pagefile peakpf private private_ws shared".split()
    ]


class Entry(c.Structure):
    _fields_ = [
        ("size", w.DWORD), ("usage", w.DWORD), ("pid", w.DWORD), ("heap", c.c_size_t), ("module", w.DWORD),
        ("threads", w.DWORD), ("parent", w.DWORD), ("prio", c.c_long), ("flags", w.DWORD), ("name", w.WCHAR * 260),
    ]


def threads(pid):
    s = w.HANDLE(k32.CreateToolhelp32Snapshot(2, 0))
    e = Entry(size=c.sizeof(Entry))
    ok = k32.Process32FirstW(s, c.byref(e))
    while ok and e.pid != pid:
        ok = k32.Process32NextW(s, c.byref(e))
    k32.CloseHandle(s)
    return e.threads if ok else 0


def look(h, pid):
    m, n = Mem(cb=c.sizeof(Mem)), w.DWORD()
    if not psapi.GetProcessMemoryInfo(h, c.byref(m), m.cb):
        psapi.GetProcessMemoryInfo(h, c.byref(m), 80)
    k32.GetProcessHandleCount(h, c.byref(n))
    return [m.private_ws / 1048576, m.private / 1048576, n.value, threads(pid), user.GetGuiResources(h, 0), user.GetGuiResources(h, 1)]


NAMES = ["private working set, MB", "private bytes, MB", "handles", "threads", "GDI objects", "USER objects"]


def chart(rows, path):
    W, H, L = 900, 150, 70
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H * len(NAMES) + 40}" font-family="Segoe UI, sans-serif" font-size="12"><rect width="100%" height="100%" fill="#fff"/>']
    end = max(r[0] for r in rows) or 1
    for i, name in enumerate(NAMES):
        v = [r[i + 1] for r in rows]
        lo, hi, top = min(v), max(v), i * H + 30
        lo, hi = max(0, lo - (hi - lo) * 0.1 - 1), hi + (hi - lo) * 0.1 + 1
        y = lambda x: top + (H - 45) * (1 - (x - lo) / (hi - lo))
        x = lambda t: L + (W - L - 20) * t / end
        out.append(f'<text x="{L}" y="{top - 8}" fill="#222">{name}</text>')
        for g in (lo, (lo + hi) / 2, hi):
            out.append(f'<line x1="{L}" x2="{W - 20}" y1="{y(g):.1f}" y2="{y(g):.1f}" stroke="#ddd"/><text x="{L - 6}" y="{y(g) + 4:.1f}" text-anchor="end" fill="#666">{g:.0f}</text>')
        out.append(f'<polyline fill="none" stroke="#2a6fb0" stroke-width="1.2" points="{" ".join(f"{x(r[0]):.1f},{y(r[i + 1]):.1f}" for r in rows)}"/>')
    out.append(f'<text x="{W / 2}" y="{H * len(NAMES) + 30}" text-anchor="middle" fill="#666">{end / 60:.0f} minutes</text></svg>')
    open(path, "w", encoding="utf8", newline="\n").write("".join(out))


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--seconds", type=int, default=7200)
    a.add_argument("--drill", default="soak")
    a.add_argument("--exe", default="target/release/hyalo.exe")
    a.add_argument("--out", default="target/soak/soak")
    a.add_argument("--every", type=float, default=10)
    a = a.parse_args()
    home = os.path.abspath(f"target/soak/home-{a.drill}")
    shutil.rmtree(home, ignore_errors=True)
    os.makedirs(home)
    os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
    env = dict(os.environ, HYALO_TEST="1", HYALO_HOME=home, HYALO_SOAK=str(a.seconds), HYALO_NET_LOG=os.path.join(home, "net.txt"))
    p = subprocess.Popen([os.path.abspath(a.exe), "--try", "--drill", a.drill], env=env)
    h = w.HANDLE(k32.OpenProcess(0x1000, False, p.pid))
    t0, rows = time.time(), []
    csv = open(a.out + ".csv", "w", encoding="utf8", newline="\n")
    csv.write("seconds,private_ws_mb,private_mb,handles,threads,gdi,user\n")
    while p.poll() is None and time.time() - t0 < a.seconds + 900:
        r = [round(time.time() - t0, 1)] + look(h, p.pid)
        if r[1] > 0:
            rows.append(r)
            csv.write(",".join(f"{x:.2f}" if isinstance(x, float) else str(x) for x in r) + "\n")
            csv.flush()
        time.sleep(a.every)
    if p.poll() is None:
        print("did not end by itself; ending the copy this script started")
        p.kill()
    print("exit code", p.wait(), "after", round(time.time() - t0), "s")
    crash = os.path.join(home, "crash.txt")
    if os.path.exists(crash):
        print(open(crash, encoding="utf8").read()[:3000])
    if len(rows) < 3:
        sys.exit(1)
    chart(rows, a.out + ".svg")
    end = rows[-1][0]
    part = min(600, end / 6)
    first = [r for r in rows if part <= r[0] < 2 * part]
    last = [r for r in rows if r[0] >= end - part]
    for i, name in enumerate(NAMES):
        f, l = min(r[i + 1] for r in first), min(r[i + 1] for r in last)
        print(f"{name:28} {f:9.1f} -> {l:9.1f}  ({l - f:+.1f})  highest {max(r[i + 1] for r in rows):.1f}")


main()
