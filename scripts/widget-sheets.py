"""Pictures of every widget in every size, put together into contact sheets to look at.

    python scripts/widget-sheets.py [light] [wall=C:\\path\\picture.jpg]

Needs a built `target/fast/hyalo.exe`; writes `target/shots/sheet-<size>[-light][-wall].png`.
"""
import os
import subprocess
import sys

from PIL import Image

KINDS = ["day-clock", "today", "focus", "weather", "stats", "clock-tokyo", "todo", "photo", "analogue", "text", "note", "countdown", "calc",
         "currency", "website", "ping", "play-time", "screen-time", "air", "sun-moon", "progress", "cover", "record", "visualizer", "screens"]
extra = [a for a in sys.argv[1:]]
tag = ("-light" if "light" in extra else "") + ("-wall" if any(a.startswith("wall=") for a in extra) else "")
os.makedirs("target/shots/w", exist_ok=True)
env = dict(os.environ, HYALO_HOME=os.path.abspath("target/home-test"))
for size in ["s", "m", "l"]:
    pics = []
    for k in KINDS:
        out = f"target/shots/w/{k}-{size}{tag}.png"
        subprocess.run([os.path.abspath("target/fast/hyalo.exe"), "--render", f"w-{k}-{size}", out] + extra, env=env, check=True)
        pics.append(Image.open(out))
    cols = 5
    cw = max(p.width for p in pics)
    ch = max(p.height for p in pics)
    sheet = Image.new("RGB", (cw * cols, ch * ((len(pics) + cols - 1) // cols)), (30, 30, 30))
    for i, p in enumerate(pics):
        sheet.paste(p, ((i % cols) * cw, (i // cols) * ch))
    sheet.save(f"target/shots/sheet-{size}{tag}.png")
    print(f"target/shots/sheet-{size}{tag}.png", sheet.size)
