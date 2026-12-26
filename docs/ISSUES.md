# Open issues

Things left from earlier prompts, to be resolved later. Tick a line off by deleting it once it works and was checked.

## Prompt 02 (control centre)
- Text size (C1) applies only to the settings window and first start, not to the bar and panels.
- About 400 registry titles and descriptions have no Polish translation; add them and a test.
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
- Polish lines for the new texts.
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
