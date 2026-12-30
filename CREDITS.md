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
- **[Open-Meteo](https://open-meteo.com)**. Weather and air quality, used only when they are switched on (data CC BY 4.0).
- **[LRCLIB](https://lrclib.net)**. Timed lyrics, asked for once per song and only after the user agreed to it.
- **[Michroma](https://github.com/googlefonts/Michroma-font)** by Vernon Adams (SIL Open Font License 1.1, `crates/compose/fonts/OFL-Michroma.txt`).
  The wide lettering of the day clock; loaded from memory for Hyalo's own drawing, never installed. Anurati is used instead when it is
  installed, since it is not free to pass on.
- **[OpenStreetMap](https://www.openstreetmap.org/copyright)** through Nominatim. The name of the town at this PC's position, asked once
  when the town follows the PC's location. Place names © OpenStreetMap contributors (ODbL).
- **[Frankfurter](https://frankfurter.dev)**. Reference rates of the European Central Bank for the currency widget, once a day.
- **Rust libraries**: `windows` and its companions, `serde`, `serde_json`, `toml`, `winresource` and what they need, all under MIT, Apache-2.0,
  Zlib or Unicode-3.0. `cargo metadata` lists them with their licences.
