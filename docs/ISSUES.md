# Open issues

Things left from earlier prompts, to be resolved later. Tick a line off by deleting it once it works and was checked.

## Prompt 02 (control centre)
- Text size (C1) applies only to the settings window and first start, not to the bar and panels.
- Memory after closing the settings window: +2.5 MB in release, target 2 MB.
- Untested: a recorded key another program already holds, screen reader use of the settings window, a second monitor with a different DPI.

## Prompt 03 (live wallpaper)
- Untested on the real desktop: setting the still picture as the Windows wallpaper, writing wallpaper-before.json, and restoring it (switch off, `--restore`, uninstall, guard after a crash). Needs the user's permission.
- Explorer restart: re-finding the desktop layer is written but not tried. Needs the user's permission.
- Uncovered → playing within 1 s without a flash: only the host start time (0.34 s) was measured.
- Untested: changing resolution, scaling or screens; sleep and wake; two screens sharing one decoder; a video the graphics card cannot decode.
- Only MP4 was tried; MOV, MKV, WebM, WMV and AVI are not.
- Host CPU is 5–6 % of one core at 1080p30 because the compositor clock wakes it at 60 Hz; waking at the video's rate could lower it.

## Prompt 04 (surfaces, themes, motion)
- **Check by hand:** Start opened from the bar when bar and panels have different surfaces (was dark text on dark glass; fixed in 64b7ebd, not seen on screen yet).
- **Check by hand:** the solid bar turning back when the maximised window leaves (only turning solid was seen).
- I23 hide from screenshots: setting exists, `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` not wired.
- A7 motion quality: setting exists; Saver and Balanced-on-battery should shorten and calm the springs. Not wired.
- A12: twelve prepared accent colours, a colour wheel and a hex field.
- A9 fonts: bundle Geist, Inter, Roboto, Noto Sans, Manrope, Nunito (check licences, CREDITS.md, `fonts` folder), load privately, fall back to Segoe UI Variable, equal-width numbers, Hindi fallback, memory per font.
- Moving surfaces: metal sheen following the pointer, snow on the island; only near the pointer or 4 s after a change, never on battery saver.
- Liquid glass helper (`--glass-host`): two capture ways and two hand-over ways compared, `docs/glass.md`, I24. Until then liquid glass shows as frosted.
- Glass over a live wallpaper switches to the still picture, but without the fade.
- "Clear" cannot be lightly tinted and stay readable over a white window; the contrast rule won. Decide if that is acceptable.
- Offscreen renders cannot show blur: clear, frosted and liquid look alike in `--render` pictures.
- Section 6 motion audit, frame times with a busy main thread, proof that idle draws nothing on every surface, GPU numbers.
- The Notepad started for the maximise test (pid 27600) was left open; closing it was blocked.

## Prompt 05 (the island on its own)
- I4 with several screens: island-only overlays on screens without the bar, "all screens", a chosen screen and unplugging were only tested as logic; this PC has one screen.
- **Check by hand:** a rule that hides the island over VS Code (G4), autohide until the pointer rests on the edge (I5), and a full screen video (island gone).
- **Check by hand:** the island upright on the left or right side, opened sideways; only pictures were checked.
- **Check by hand:** the notch's inward curves on a light window behind them (only seen over dark VS Code).
- T13: the switches for quick settings, clock and notifications on the bar come with prompt 09; song and timer work.
- Tab shortcuts are Ctrl+1 to Ctrl+8 and Ctrl+Tab while the card has the keyboard (opened by a click); a card opened by pointing has no keyboard.
- The open size (A6) gives the card more room; text stays the same size, it is not a zoom.
- Idle CPU read 1.5 % of one core in every layout while VS Code was busy next to it; one quiet stretch read 0 %. Measure again on a quiet desktop.


## Prompt 06 (notices, live activities, notifications)
- I10 is not possible on Windows 11 build 26300. After a volume key, no new window appears that could be hidden: the shell draws the pop-up itself. The setting is greyed out and says so. Windows' pop-ups are never touched, so nothing has to be brought back on exit.
- Windows keeps only about 20 notifications per app in its own list. Of 100 sent within a second, most never reached Hyalo; every one that did arrive was counted.
- WhatsApp (5319275A.WhatsAppDesktop 2.2649) gives:
  - two lines: the chat or sender, then the message;
  - a profile picture as an https address on whatsapp.net, which is not fetched;
  - a click target meant only for WhatsApp itself: the toast has no protocol link, and its key is WhatsApp's private "lid" id, not a phone number.
  A click opens WhatsApp, not the exact chat.
- Downloads: drag out of the finished notice is not built (open and show in folder work). Browsers never tell the folder the total size, so there is no progress bar for them.
- All notices share one movement (the island's page change). Kinds do not have movements of their own yet.
- Brightness of screens on a cable: there is no Windows event, so no notice.
- **Check by hand:**
  - the charger in and out, and low battery;
  - a Bluetooth device connecting, with its battery;
  - the camera dot, and resting on it;
  - the media keys (in a trial the hook does not take them);
  - clicking a real message notice.

## Prompt 07 (music card, lyrics, microphone key)
- Lyrics come from LRCLIB only. A song it does not have shows no lyrics; there is no second source.
- The microphone key uses the same mute Windows shows in its sound settings, so a mute stays after Hyalo ends, until it is undone there or by the key.
- Restoring the taskbar could leave it at its hiding place, a line at the screen edge, with hiding switched off. Restore now looks at where the bar is and puts it back. That was only checked when nothing needed restoring.
- Idle, Balanced, `--try`, nothing playing (2 min): 24.4 MB private working set (baseline 21.6 MB), processor 3.0 % of one core (baseline 1.55 %).
  The build at the end of prompt 06 reads about 2.5 %, so most of the rise came before this prompt.
  The main loop wakes about 18 times in 10 s and works about 1 ms of that. Nearly all the time is spent on one system worker thread
  started from shcore.dll during launch, next to the software renderer (WARP). Which call starts it is not found yet: a job for the optimisation prompt.
- Not measured: five minutes of music with the card closed, and the memory covers add. Nothing was playing on this PC.
- **Check by hand:**
  - lyric timing in your player and in the browser;
  - only your player allowed, then a browser video;
  - mute by key, then unmute in Windows Settings;
  - all six progress bars while a song plays;
  - the call pill while a call app uses the microphone.

## Prompt 08 (widgets)
- **Check by hand:** everything on the live desktop. Pictures, unit tests and the window order were checked; clicking, dragging, the wheel, the right-click menu, arrange mode with undo, typing into a note, a sum and the to-do field were not.
- **Check by hand:** Win+D and back, Win+Tab, Win+Left; icons clicked between widgets; a restart of the app and of the PC with five widgets; the island card with four reordered by dragging; the internet switched off.
- Show desktop on Windows 11 24H2 is said to minimise some tool windows (Rainmeter users report it); ours have no minimise box, but it is untested on this build.
- Record or visualizer while music plays: the 3 % CPU budget is not measured (needs music playing).
- Graphics load in the stats widget shows "n/a": Windows gives it only through the GPU performance counters, which the sampler does not read yet.
- Sun and moon use the time zone of this PC for the weather town's sunrise; a town in another zone shows its times in this PC's time.
- The colour "wheel" is three rings of swatches with a brightness row and a hex field, not a continuous wheel.
- Several monitors, different scaling per screen, and a screen being unplugged with widgets on it were only tested as logic (`widgets::place`).

## Prompt 09 (the taskbar, part by part)
- Measured with `--try`, idle, release: the default bar 19.5 MB private working set (baseline 21.6 MB); with the song,
  a GIF and the Recycle Bin on the bar 22.9 MB. Idle CPU stays near 1.6 % of one core, as in the baseline.
- Kill test passed: the Windows taskbar was back 0.9 s after `taskkill /F`, 0.6 s with only the Windows taskbar hidden.
- Untested: two screens (T4, T5, opening on the asking screen), two keyboard languages (T17), tray drag and blinking
  icons in daily use (T21), the choice on click with several windows (T14), autohide, the "reaching" choice and the
  speed on the real desktop (T6 to T8), the bin widget after a real delete, YouTube with a real key, the GIF of a real
  file larger than the test one, device batteries with a device.
- `HSHELL_LANGUAGE` may never reach a window that is not the shell; the other triggers cover it.
- "As in Windows" for tray icons reads `Control Panel\NotifyIconSettings`, which Microsoft does not document.
- The GIF keeps one average frame time; GIFs with uneven delays play evenly.
- **Check by hand:** a day with the bar; every part off and on; a second keyboard language with Win+Space; Win+0 and
  Win+N; drag a tray icon onto the bar and back; click an app with several windows.

