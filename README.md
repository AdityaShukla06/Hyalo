<div align="center">

# Hyalo

**A taskbar, a live island and desktop widgets for Windows 11, in one small file that stays near 20 MB of memory.**

[Download](https://github.com/AdityaShukla06/Hyalo/releases/latest) · [First start](#install) · [What it costs](#what-it-costs) · [Privacy](#privacy) · [Build it](#build-it)

</div>

![The Hyalo desktop: the open island with music at the top, the glass taskbar at the bottom](docs/images/hero.webp)

Hyalo puts a bar of glass islands in place of the Windows taskbar, and a small island at the top of the screen that grows into
what you need: the song, a timer, a message, your files. It is written in Rust, draws with the compositor of Windows itself, and
does nothing while nothing happens.

*Every picture on this page was painted by Hyalo itself with made-up data.*

## What it does

- **The island.** Music, timers, notifications, volume, battery, downloads and a call timer in one place at the top. It opens into tabs for widgets, files, the clipboard, to-dos and controls.
- **The taskbar.** Three styles, any edge of the screen, live window previews, growing icons, tray icons, quick settings and a Start with search.
- **Widgets.** Twenty-five of them, on the desktop, in the island or on the bar: clocks, weather, notes, countdowns, system stats, a visualizer.
- **Clipboard and files.** Win+V with pictures and a search, a shelf to park files on, and a code that sends them to a phone in the same network.
- **Lyrics.** Timed lines in a window of their own or in the closed island.
- **Live wallpaper.** Your own videos, paused as soon as a window covers them.
- **Live tiles.** Any script or build can show its progress with `hyaloctl run -- cargo build`. Coding agents such as Claude Code and Codex can say when they wait for you.
- **Your look.** 16 surfaces, dark and light, colours that follow the wallpaper, and three modes: Lite, Balanced and Full. Every one of the settings says in plain words what it does.

### The island

![Six states of the closed island: music with stats, a message, the volume, a focus timer, an upcoming meeting and a pet](docs/images/island-states.webp)

| Music | Files |
|---|---|
| ![The open island on the music tab](docs/images/island-music.webp) | ![The open island on the file shelf](docs/images/file-shelf.webp) |
| **Widgets** | **Coding agents** |
| ![The open island with widgets](docs/images/island-widgets.webp) | ![The open island with agents at work](docs/images/agents.webp) |

### The taskbar

![The three styles of the taskbar: islands, joined and attached](docs/images/taskbar-styles.webp)

| Start | Quick settings |
|---|---|
| ![Start with pinned apps](docs/images/start.webp) | ![Quick settings with Wi-Fi, sound and brightness](docs/images/quick-settings.webp) |
| **Search** | **Clipboard** |
| ![Search over apps, files and sums](docs/images/search.webp) | ![The clipboard with a preview](docs/images/clipboard.webp) |

### The desktop

![A desktop with widgets in the dark theme](docs/images/desktop-widgets.webp)

![The same in the light theme](docs/images/light.webp)

## What it costs

Measured by us, on one machine, with nothing being used:

| Mode | Memory | Processor, share of one core |
|---|---|---|
| Lite | 20.1 MB | 0.3 % |
| Balanced | 19.2 MB | 0.4 % |
| Full, without a video wallpaper | 19.3 MB | 0.3 % |
| Full, while a 1080p video plays | about 131 MB | about 6.6 % |

29 December 2026, Lenovo 83DV laptop, Intel Core i7-14700HX, 15.7 GB of memory, one 1920×1080 screen, Windows 11 build 26300. Private working set,
release build, each run 60 seconds long. The three modes differ by less than such runs do from each other: a mode starts to cost when its features
are in use. The video row is the sum of two measurements, the shell and the wallpaper process. After opening panels twenty times Hyalo holds about 26 MB.
How it was measured, and what each feature costs: [docs/perf](docs/perf).

![The performance page of the settings, with what each part uses](docs/images/performance.webp)

## Install

You need Windows 11 on an x64 PC. No administrator is needed.

1. Download `hyalo.exe` from the [latest release](https://github.com/AdityaShukla06/Hyalo/releases/latest). It is the whole program; nothing else has to be fetched.
2. Open it. Windows may say **"Windows protected your PC"**, because the file is not signed. [What that means, and how to check the file](docs/signing.md).
3. The first start asks how much Hyalo should do and whether it should replace the taskbar. You can keep the Windows taskbar beside it.
4. To keep it, open Settings › About › **Install Hyalo**, or run `hyalo.exe --install`. It then has a place in the Start menu and in Installed apps.

Only want a look? `hyalo.exe --try` runs beside your taskbar and hides nothing. A right-click on the bar opens the settings.

### Get the Windows taskbar back

It comes back by itself when Hyalo ends, also when Hyalo is killed in Task Manager; a second small process watches over that. If it ever does not:

1. run `hyalo.exe --restore`, or
2. restart Windows Explorer in Task Manager, or
3. restart the PC.

### Remove it

Settings › Apps › Installed apps › Hyalo › Uninstall, or `hyalo.exe --uninstall`. It ends the running copy, brings back the taskbar and your wallpaper,
takes its lines out of the settings of connected coding tools and out of PATH, and asks whether to keep your settings.

## Known limits

- It is young, and one person has tried it on one laptop with one screen. Several screens, sleep, remote desktop and a day-long use as the only taskbar are built but not proven.
- Memory grew by 6.3 MB in two hours of constant use, more than the 5 MB we allow ourselves. The cause is still open.
- Liquid glass is drawn as frosted glass for now, and says so.
- The volume pop-up of Windows still shows beside ours. Current Windows offers no clean way to switch it off.
- "Send to phone" is not encrypted. Use it only in a network you trust.
- The files are not signed, so Windows warns on the first start.
- English only.

The full list, with how likely and how bad each one is: [docs/known-issues.md](docs/known-issues.md).

## Privacy

Hyalo has no account, no server and no statistics, and nothing you do is sent to us. By default it asks one address, GitHub, whether there is a new
version; you can switch that off. Weather, lyrics and other online parts ask their own service only once you turn them on.
Every address is listed in [docs/PRIVACY.md](docs/PRIVACY.md).

## Build it

You need [Rust](https://rustup.rs) 1.90 or newer and the Visual Studio C++ build tools ("Desktop development with C++").

```
git clone https://github.com/AdityaShukla06/Hyalo
cd Hyalo
cargo build -p smooth-shell -p smooth-ctl --profile fast
target\fast\hyalo.exe --try
```

`powershell -ExecutionPolicy Bypass -File scripts\package.ps1` builds the release: one `hyalo.exe` with everything inside, in [dist](dist).

### How it is made

```mermaid
flowchart LR
  subgraph W[Windows]
    E[events: windows, media, sound, keys]
    C[compositor: moves everything]
  end
  E --> P[platform<br>talks to Windows]
  P -- messages --> S[shell<br>state, views, one loop]
  K[core<br>rules and parsers, tested] --- S
  S --> M[compose, motion, shapes<br>glass, text, springs]
  M --> C
  T[hyaloctl<br>scripts and agents] -- named pipe --> P
  S -. starts when needed .-> V[wallpaper process]
  G[guard process] -. brings the taskbar back .-> S
```

The program sleeps until Windows has news. It then changes its state, repaints only the views that show that state, and tells the compositor where things
should end up. More in [docs/DESIGN.md](docs/DESIGN.md).

### Add a feature

Every feature is one entry in [crates/core/src/features.rs](crates/core/src/features.rs). The entry gives it a title, a description, a default for each
mode and its place in the settings; the settings page, the search and the modes come from there.

```rust
f("bar.battery_percent", Taskbar, "Parts", "Battery percentage", "The charge of the battery as a number beside its icon.")
    .switch(false)
    .io(b!(bar.battery_percent))
    .feature()
    .needs(&["bar.island.quick"]),
```

1. Add the field to `Config` in `crates/core/src/config.rs`, with a default.
2. Add the entry. Say what it does in words your neighbour would understand.
3. Read `st.cfg.bar.battery_percent` in the view, and start nothing while it is off.
4. Run the tests: they check that every entry has a text, a default and a place.

[CONTRIBUTING.md](CONTRIBUTING.md) has the rest.

## Credits

Hyalo is a fork of [Smooth](https://github.com/fursonek/smooth) v0.5.0 by fursonek and contributors, which is where the shell, the glass and the springs come from.
How to play a video behind the desktop icons was learned from [Lively Wallpaper](https://github.com/rocksdanister/lively). Lyrics come from
[LRCLIB](https://lrclib.net), weather from [Open-Meteo](https://open-meteo.com). The idea of an island on a desktop comes from phones and from the
Mac and Windows apps that followed them; Hyalo has no connection with any of them. Everyone else is in [CREDITS.md](CREDITS.md).

## Licence

[GPL-3.0](LICENSE), like Smooth. The crates `motion`, `shapes` and `compose` are also available under MIT or Apache-2.0.
