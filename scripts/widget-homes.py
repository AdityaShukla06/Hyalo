"""Test homes for measuring desktop widgets: none, the day clock alone, and eight mixed ones.

    python scripts/widget-homes.py

Writes `target/home-w0`, `target/home-w1` and `target/home-w8`, each with a `config.toml`. Run each with
`HYALO_HOME=<folder> HYALO_DESK_SEEN=1 hyalo --try` and measure with `scripts/measure.ps1`.
"""
import os

SCREEN = "'\\\\.\\DISPLAY1'"
HEAD = """[general]
welcomed = true

[weather]
town = { name = "Kraków", region = "Małopolskie, Polska", lat = 50.06, lon = 19.94 }
"""


def item(id, kind, size, look, corner, dx, dy, opts=None):
    s = f"""
[[widgets.items]]
id = {id}
kind = "{kind}"
size = "{size}"
look = "{look}"
[widgets.items.desk]
screen = {SCREEN}
corner = "{corner}"
dx = {dx}
dy = {dy}
"""
    if opts:
        s += "[widgets.items.opts]\n" + "".join(f'{k} = "{v}"\n' for k, v in opts.items())
    return s


photo = "C:/Windows/Web/Wallpaper/ThemeA/img20.jpg"
homes = {
    "home-w0": [],
    "home-w1": [item(2, "day-clock", "m", "bare", "top-left", 80.0, 70.0)],
    "home-w8": [
        item(2, "day-clock", "m", "bare", "top-left", 80.0, 70.0),
        item(3, "clock", "m", "card", "top-right", 48.0, 48.0, {"zone": "Tokyo Standard Time", "city": "Tokyo"}),
        item(4, "weather", "s", "card", "top-right", 48.0, 228.0),
        item(5, "stats", "s", "card", "top-right", 228.0, 228.0),
        item(6, "today", "l", "card", "bottom-right", 48.0, 48.0),
        item(7, "todo", "m", "card", "bottom-left", 48.0, 48.0),
        item(8, "focus", "s", "card", "bottom-left", 48.0, 228.0),
        item(9, "photo", "s", "card", "bottom-right", 410.0, 48.0, {"path": photo}),
    ],
}
for name, items in homes.items():
    d = os.path.join("target", name)
    os.makedirs(d, exist_ok=True)
    text = HEAD + "\n[widgets]\nisland = []\nnext = 20\n" + "".join(items)
    with open(os.path.join(d, "config.toml"), "w", encoding="utf-8") as f:
        f.write(text)
    print(d)
