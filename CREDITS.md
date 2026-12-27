# Credits

Hyalo stands on the work of others.

- **[Smooth](https://github.com/fursonek/smooth)** by fursonek and contributors (GPL-3.0). Hyalo is a fork of Smooth v0.5.0: the shell,
  the compositor work, the springs, the taskbar handling and nearly everything else that works today comes from there. The internal
  crates keep their `smooth-*` names. Smooth v0.5.0 was imported as one commit; its full history is in the Smooth repository.
- **[ManagedShell](https://github.com/cairoshell/ManagedShell)** (Apache-2.0). Its notes were the source for the undocumented layout of
  the messages programs send to the notification area (see docs/DESIGN.md).
- **[Lively Wallpaper](https://github.com/rocksdanister/lively)** by rocksdanister and contributors (GPL-3.0). How to find the layer between
  the wallpaper and the desktop icons, how to attach to it and recover, and when to pause, were learned from its `WinDesktopCore.cs`
  and `Playback.cs` (commit `bbffe03`) and written again in Rust (see docs/wallpaper.md). None of its video players is used.
- **[Open-Meteo](https://open-meteo.com)**. Weather data, used only when the weather is switched on.
- **[LRCLIB](https://lrclib.net)**. Timed lyrics, asked for once per song and only after the user agreed to it.
