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
