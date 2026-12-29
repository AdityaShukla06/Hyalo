"""Starts Hyalo with settings and data that are empty, broken, from the future, enormous or read-only (prompt 14).

    python scripts/odd-starts.py [--exe target/release/hyalo.exe]

Each case is a trial copy with a folder of its own under target/odd, unseen, used by itself for a few seconds. It has to
end by itself with code 0 and without crash.txt, and what it could not read has to be kept beside the file. Four cases
run at a time. Only copies this script started are ever ended.
"""
import argparse, json, os, shutil, stat, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

DATA = ["config.toml", "todos.json", "events.json", "history.json", "screen.json", "timer.json", "stash/stash.sealed", "shelf.json", "profiles.toml", "hooks.json", "update.json", "claude.json"]
CASES = {
    "nothing": {},
    "empty files": {f: b"" for f in DATA},
    "random bytes": {f: bytes((i * 197 + 31) % 256 for i in range(5000)) for f in DATA},
    "only zeros (power cut)": {f: b"\0" * 4096 for f in DATA},
    "cut in the middle": {"config.toml": b'[general]\ntier = "full"\n[look]\nsurface = "gla', "todos.json": b'[{"id":1,"text":"a'},
    "wrong types": {"config.toml": b'general = 3\nlook = [1,2]\n[bar]\norder = "x"\nedge = 9\nicon_size = "big"\n[widgets]\nitems = [1, {id="a"}]\n', "todos.json": b'{"a":1}', "screen.json": b"[1,2,3]", "history.json": b'"x"', "timer.json": b"[]"},
    "from the future": {"config.toml": b'version = 99\n[general]\ntier = "ultra"\nwelcomed = true\n[look]\nsurface = "plasma"\ncorners = "star"\n[holograms]\non = true\n[bar]\nedge = "ceiling"\norder = ["pill","teleport","apps"]\nwidgets = ["cpu","mind"]\n[more]\n"future.thing" = [1,2]\n'},
    "silly numbers": {"config.toml": b'[general]\nwelcomed = true\nscale = 1e30\n[look]\ntint = -5000\nblur = nan\ngap = inf\nrim = -inf\n[bar]\nicon_size = 99999999\nheight = -40\n[access]\ntext = 1e9\n[island]\nwidth = 0\n'},
    "five megabytes": {"config.toml": b"# x\n" * 1_300_000 + b"[general]\nwelcomed = true\n"},
    "read-only": {"config.toml": b"[general]\nwelcomed = true\n", "todos.json": b"[]"},
    "folder instead of file": {"config.toml/": b"", "todos.json/": b"", "stash": b"a file"},
    "BOM and Windows lines": {"config.toml": b'\xef\xbb\xbf[general]\r\nwelcomed = true\r\ntier = "lite"\r\n'},
}


def run(name, exe):
    home = os.path.abspath("target/odd/" + "".join(c if c.isalnum() else "-" for c in name))
    for d, _, fs in os.walk(home):
        for f in fs:
            os.chmod(os.path.join(d, f), stat.S_IWRITE)
    shutil.rmtree(home, ignore_errors=True)
    os.makedirs(home)
    for f, b in CASES[name].items():
        p = os.path.join(home, f)
        if f.endswith("/"):
            os.makedirs(p)
            continue
        os.makedirs(os.path.dirname(p), exist_ok=True)
        open(p, "wb").write(b)
        if name == "read-only":
            os.chmod(p, stat.S_IREAD)
    p = subprocess.Popen([exe, "--try", "--drill", "soak"], env=dict(os.environ, HYALO_TEST="1", HYALO_HOME=home, HYALO_SOAK="8"))
    try:
        code = p.wait(60)
    except subprocess.TimeoutExpired:
        p.kill()
        code = "did not end"
    crash = os.path.join(home, "crash.txt")
    said = open(crash, encoding="utf8").read()[:600] if os.path.exists(crash) else ""
    kept = sorted(os.path.relpath(os.path.join(d, f), home) for d, _, fs in os.walk(home) for f in fs if ".bad" in f)
    same = name != "read-only" or all(open(os.path.join(home, f), "rb").read() == b for f, b in CASES[name].items())
    left = [f for d, _, fs in os.walk(home) for f in fs if f.endswith(".tmp")]
    return name, code == 0 and not said and same and not left, f"code {code}, set aside: {', '.join(kept) or 'nothing'}{'' if same else ', READ-ONLY FILE CHANGED'}{', left ' + str(left) if left else ''} {said}"


a = argparse.ArgumentParser()
a.add_argument("--exe", default="target/release/hyalo.exe")
a = a.parse_args()
with ThreadPoolExecutor(4) as pool:
    all_ = list(pool.map(lambda n: run(n, os.path.abspath(a.exe)), CASES))
for name, ok, what in all_:
    print("passed" if ok else "FAILED", "|", name, "|", what)
sys.exit(not all(ok for _, ok, _ in all_))
