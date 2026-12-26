# Live wallpaper: where the window goes

Windows has no public interface for a window between the wallpaper and the desktop icons. This is what was learned from
Lively Wallpaper (GPL-3.0, `WinDesktopCore.cs` at commit `bbffe03`) and then checked on a real PC. Code: `crates/platform/src/desktop.rs`;
the proof is `crates/platform/examples/wallpaper_spike.rs`.

## How the layer is found

1. Send `0x052C` (wParam `0xD`, lParam `1`) to `Progman`, with a timeout of a second. Explorer then makes a `WorkerW` that draws
   the wallpaper; if there is one already, nothing happens.
2. Look at `Progman`'s extended style. With `WS_EX_NOREDIRECTIONBITMAP` it is the **raised** layout, otherwise the **classic** one.
   Never decide by the Windows version.
   - **Raised:** `SHELLDLL_DefView` (the icons) and `WorkerW` (the wallpaper) are children of `Progman`. Our window becomes a
     layered child of `Progman`, placed just below `DefView`; `WorkerW` has to stay the lowest child.
   - **Classic:** a top-level `WorkerW` holds `SHELLDLL_DefView`; the next top-level `WorkerW` after it draws the wallpaper and
     becomes our parent.
3. When `WorkerW` is destroyed, or Explorer starts again (`TaskbarCreated`), find everything again and attach again.

## Found on this PC (Windows 11 build 26300, December 2026)

```
Progman            ex=0x00200080 (NOREDIRECTIONBITMAP | TOOLWINDOW)   1920×1080
  SHELLDLL_DefView ex=0x00080000 (LAYERED)
    SysListView32  (the icons; hidden on this PC)
  NotchPixel.Wallpaper   ex=0x082800A0   (another program's wallpaper window, present before we start)
  WorkerW          ex=0              the wallpaper
```

The raised layout. Finding it takes under 10 ms.

## What worked

| Try | Result |
|---|---|
| Pop-up window, made a child of `Progman` with `WS_CHILD`, `WS_EX_LAYERED` and alpha 255 set *before* `SetParent`, put after `DefView` in the order | Attached. `DefView` stays above it: a click in the middle of the desktop goes to `DefView`, never to us (`ChildWindowFromPointEx`). The window is also `WS_DISABLED`, so it can never take input. |
| Solid colour with GDI into that window | Painted (checked with `PrintWindow` on our window). |
| Blt-model swap chain (`DXGI_SWAP_EFFECT_DISCARD`), as Microsoft's note suggests | Plays at 30 fps, but **neither a DWM thumbnail nor `PrintWindow` of `Progman` shows it**, so its being on screen could not be checked while other windows cover the desktop. |
| Window made with `WS_EX_NOREDIRECTIONBITMAP`, flip-model swap chain (`FLIP_SEQUENTIAL`, 2 buffers) shown through DirectComposition (`CreateTargetForHwnd`) | Plays at 30 fps and **is in the DWM thumbnail of `Progman`**: the compositor draws it as part of the desktop. This is the way Hyalo uses. |
| Ending the process | The window goes with it: Windows destroys a process's windows when it ends, also after `taskkill /F`. Nothing is left in `Progman`. |

Seen on the way:

- Another program's wallpaper window in `Progman` (here NotchPixel's) took itself away while ours played, and came back with a new
  handle after ours had gone. We neither touch nor depend on such windows.
- `PrintWindow` of `Progman` shows only what is drawn with GDI or DirectComposition there, not redirected child windows.
- Per Lively's notes, `SystemParametersInfo(SPI_SETDESKWALLPAPER)` re-creates `WorkerW` in the raised layout. Setting the still
  picture as wallpaper must therefore be followed by finding the layer again; the `WorkerW`-destroyed event covers it.

## How to look at it yourself

```
cargo run -p smooth-platform --release --example make_clip -- target/clips/test1080.mp4
cargo run -p smooth-platform --release --example wallpaper_spike -- target/clips/test1080.mp4 30 --dcomp
```

Press Win+D during the 30 seconds: the colour wheel runs behind the icons. `--peek` saves what the compositor draws for the desktop
to `target/clips/peek-*.bmp`, for when other windows cover it.

## The host process

`hyalo --wallpaper-host` is the only Hyalo process with a hardware graphics device. The shell starts it when a video should show and
ends it by closing its input. Each message is one line of JSON (`crates/core/src/live.rs`):

| Shell sends (`do`) | What it does |
|---|---|
| `show` | The screens, each with its video, plus fit, colours, frames a second and where each video was |
| `run` | Play or pause per screen |
| `still` | Save the current frame of a screen as a PNG |
| `check` | Can Windows play this file, how large is it, does the graphics card decode it; writes a small picture |
| `stats` | Memory and video memory |

It answers (`is`) with `ready`, `playing`, `failed`, `still`, `checked`, `stats` and `lost` (the desktop layer went away and is
being found again). It ends within about 0.3 s when its input closes, which includes the shell being ended with `taskkill /F`.
The shell restarts it after a crash, at most 3 times in 10 minutes; after that the feature switches itself off and says why.

When to play, pause and stop is decided by `playback::Timer` in core: paused 1 s after the desktop can no longer be seen
(covered, full screen, locked, display off, remote session, battery saver, or on battery if wanted), playing again at once,
and the host ended after 60 s paused. Nothing polls: window events, power broadcasts and session changes wake the decision.

`HYALO_WALLPAPER_BLT=1` makes the host use a blt-model swap chain instead of DirectComposition, for comparing.

## Numbers (release build, one 1080p screen, test clip at 30 fps, measured on the development PC)

Presenting, host process, median over 30 s:

| Way | Working set | CPU (one core) | GPU | dwm CPU on top of idle |
|---|---|---|---|---|
| DirectComposition, flip model | 111.7 MB | 6.3 % | 9 % | +4.9 % |
| Blt model | 111.7 MB | 5.0 % | 10 % | +6.3 % |

Both cost about the same in total (about 11 % of one core with dwm). DirectComposition is kept because it is visible to the
compositor's own pictures of the desktop and shows nothing until the first frame is drawn, so it never flashes.

Video memory while playing: 162–169 MB. Private memory of the host: about 150–160 MB.

Colours (one Direct2D colour-matrix step, skipped when all four are as made): +13 MB working set, +2.2 % CPU, +3 % GPU,
+11 MB video memory.

200 and 400 rounds of pause and resume: private memory 151.8 → 163.8 → 162.3 MB, handles 709 → 705 → 699. No growth.

Ending the shell with `taskkill /F`: the host was gone after 444 ms, and nothing of ours was left in `Progman`.

With the feature off: no host process and no wallpaper thread (`--probe-idle`).
