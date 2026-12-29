"""Draws every view in every surface, font, text size, theme, edge and island position (prompt 14).

    python scripts/looks.py [--exe target/release/hyalo.exe]

Pictures go to target/looks. A view passes when it is drawn, is not empty, and is not the same as the one with normal
text when it was asked for large text. Whether it is beautiful has to be seen: the sheets named sheet-*.png put many
beside each other. Needs nothing but Python; eight pictures are made at a time.
"""
import argparse, itertools, os, struct, subprocess, sys, zlib
from concurrent.futures import ThreadPoolExecutor

SURFACES = "frosted wallpaper clear liquid black pure-black graphite white steel silver apricot mint lavender sky aurora snowfall".split()
FONTS = ["", "Arial", "Georgia", "Consolas", "No such font"]
VIEWS = ["island-open", "taskbar", "start", "quick", "settings-look", "notice-low"]
OUT = "target/looks"


def png(path):
    b = open(path, "rb").read()
    w, h = struct.unpack(">II", b[16:24])
    at, data = 8, b""
    while at < len(b):
        n = struct.unpack(">I", b[at : at + 4])[0]
        if b[at + 4 : at + 8] == b"IDAT":
            data += b[at + 8 : at + 8 + n]
        at += n + 12
    raw = zlib.decompress(data)
    return w, h, raw


def draw(job):
    name, view, opts = job
    path = f"{OUT}/{name}.png"
    p = subprocess.run([EXE, "--render", view, path] + opts, capture_output=True, text=True, timeout=60)
    if p.returncode or not os.path.exists(path):
        return name, None, f"code {p.returncode} {p.stderr.strip()[:200]}"
    w, h, raw = png(path)
    if len(set(raw[:: max(1, len(raw) // 5000)])) < 8:
        return name, None, "empty picture"
    return name, zlib.crc32(raw), ""


a = argparse.ArgumentParser()
a.add_argument("--exe", default="target/release/hyalo.exe")
a.add_argument("--jobs", type=int, default=8)
a = a.parse_args()
EXE = os.path.abspath(a.exe)
os.makedirs(OUT, exist_ok=True)
jobs = []
slug = lambda s: "".join(c if c.isalnum() else "-" for c in s) or "own"
for (s, v), theme in itertools.product(itertools.product(SURFACES, VIEWS), ["dark", "light"]):
    jobs.append((f"surface-{s}-{v}-{theme}", v, [f"surface={s}", f"bar={s}", f"panels={s}"] + ([] if theme == "dark" else ["light"])))
for f, v, t in itertools.product(FONTS, VIEWS, ["100", "200"]):
    jobs.append((f"font-{slug(f)}-{v}-{t}", v, [f"set=look.font:{f}", f"text={t}"]))
for s, v in itertools.product(SURFACES, VIEWS):
    jobs.append((f"large-{s}-{v}", v, [f"surface={s}", f"bar={s}", f"panels={s}", "text=200", "contrast"]))
for e, i, v in itertools.product(["bottom", "top", "left", "right"], ["left", "centre", "right", "side-left", "side-right"], ["screen", "screen-open", "screen-start"]):
    jobs.append((f"place-{e}-{i}-{v}", v, [f"edge={e}", f"set=island.position:{i}"]))
with ThreadPoolExecutor(a.jobs) as pool:
    done = list(pool.map(draw, jobs))
bad = [(n, w) for n, c, w in done if c is None]
crc = {n: c for n, c, _ in done}
for f, v in itertools.product(FONTS, VIEWS):
    k = f"font-{slug(f)}-{v}-"
    if crc.get(k + "100") and crc.get(k + "100") == crc.get(k + "200"):
        bad.append((k + "200", "large text looks like normal text"))
# Drawn again, close together: the pictures show the time.
again = lambda f, v: draw((f"again-{slug(f)}-{v}", v, [f"set=look.font:{f}", "text=100"]))[1]
if any(crc[f"font-No-such-font-{v}-100"] != crc[f"font-own-{v}-100"] and all(again("", v) != again("No such font", v) for _ in range(2)) for v in VIEWS):
    bad.append(("font-No-such-font", "does not fall back to the font of Windows"))
for n, w in bad:
    print("FAILED", n, "|", w)
print(len(done) - len({n for n, _ in bad}), "of", len(done), "passed")
sys.exit(bool(bad))
