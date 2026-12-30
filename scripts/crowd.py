"""Sixty windows, some of a program that does not respond, with the oddest titles, while Hyalo runs unseen.

    python scripts/crowd.py [path to hyalo.exe]

The windows are small, start minimised and never take the keyboard; they are gone after about forty seconds. Meanwhile
every window of Hyalo is asked for a sign of life; the slowest answers are printed, without and with the crowd.
"""
import ctypes as c, ctypes.wintypes as w, os, shutil, subprocess, sys, time

u = c.WinDLL("user32", use_last_error=True)
u.CreateWindowExW.argtypes = [w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD] + [c.c_int] * 4 + [w.HWND, w.HMENU, w.HINSTANCE, w.LPVOID]
u.CreateWindowExW.restype = w.HWND
u.ShowWindow.argtypes = [w.HWND, c.c_int]
u.SendMessageTimeoutW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM, w.UINT, w.UINT, c.POINTER(c.c_size_t)]
u.SendMessageTimeoutW.restype = c.c_ssize_t
EACH = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)

TITLES = ["W" * 5000, "مرحبا بالعالم: ملف مهم جدا (2).docx", "שלום עולם mixed ימין 123", "\U0001f469\u200d\U0001f469\u200d\U0001f467\u200d\U0001f466\U0001f3f3\ufe0f\u200d\U0001f308\U0001f1ee\U0001f1f3 emoji \U0001f44d\U0001f3fd 家族", "नमस्ते दुनिया " * 60,
          "\u202egnp.exe\u202c \u200b\ufeff\u0301\u0301", " ", "tab\tline\nbreak", "plain"]


def windows(n, hung):
    made = []
    for i in range(n):
        # An ordinary framed window of the class "Static", shown minimised without being activated.
        h = u.CreateWindowExW(0x08000000 | 0x00040000, "Static", TITLES[i % len(TITLES)], 0x00CF0000, 50, 50, 200, 120, None, None, None, None)
        u.ShowWindow(h, 7)
        made.append(h)
    print(sum(bool(h) for h in made), flush=True)
    end, m = time.time() + 60, w.MSG()
    while time.time() < end:
        if not hung:
            while u.PeekMessageW(c.byref(m), None, 0, 0, 1):
                u.DispatchMessageW(c.byref(m))
        time.sleep(0.01)


def of(pid):
    found = []

    def f(h, _):
        p = w.DWORD()
        u.GetWindowThreadProcessId(h, c.byref(p))
        if p.value == pid:
            found.append(h)
        return True

    u.EnumWindows(EACH(f), 0)
    return found


def ask(p, seconds):
    slow, silent, end = [], 0, time.time() + seconds
    while time.time() < end and p.poll() is None:
        for h in of(p.pid):
            r, t = c.c_size_t(), time.perf_counter()
            if u.SendMessageTimeoutW(h, 0, 0, 0, 0, 3000, c.byref(r)) == 0 and u.IsWindow(h):
                silent += 1
            slow.append((time.perf_counter() - t) * 1000)
        time.sleep(0.03)
    slow.sort()
    return f"{len(slow)} questions, median {slow[len(slow) // 2]:.1f} ms, 99 % under {slow[int(len(slow) * .99)]:.0f} ms, slowest {slow[-1]:.0f} ms, no answer {silent}"


def main():
    if sys.argv[1:2] == ["--windows"]:
        return windows(int(sys.argv[2]), sys.argv[3] == "hung")
    exe = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "target/fast/hyalo.exe")
    home = os.path.abspath("target/crowd")
    shutil.rmtree(home, ignore_errors=True)
    os.makedirs(home)
    p = subprocess.Popen([exe, "--try", "--drill", "soak"], env=dict(os.environ, HYALO_TEST="1", HYALO_HOME=home, HYALO_SOAK="50"))
    time.sleep(5)
    print("alone:", ask(p, 15))
    kids = [subprocess.Popen([sys.executable, __file__, "--windows", str(n), k], stdout=subprocess.PIPE, text=True) for n, k in ((50, "well"), (10, "hung"))]
    try:
        print("windows made:", [k.stdout.readline().strip() for k in kids])
        print("crowd:", ask(p, 25))
    finally:
        for k in kids:
            k.kill()
    print("exit code", p.wait(60), "crash" if os.path.exists(os.path.join(home, "crash.txt")) else "no crash")


main()
