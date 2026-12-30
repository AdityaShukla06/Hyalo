# Known issues

What is open in 0.6.0. No crash is known. **How likely** is for an ordinary user, **how bad** when it happens.
What was tried, and how, is in [test-matrix.md](test-matrix.md).

## Faults and limits

| What | How likely | How bad | Way around, or how much work |
|---|---|---|---|
| "Send to phone" is not encrypted: somebody listening in the same network can read the file | low; only while the code is shown, only in a private network | high for private files | Do not use it in networks you do not trust. Encryption needs a certificate the phone accepts: large |
| Somebody in the same network can keep the few places of the phone server busy | very low | low: your phone waits | Close and open the panel; small |
| "Keep the history" stores past notices without encryption | only when switched on (off at first) | medium | Leave it off; small |
| Memory grows with long heavy use: 6.3 MB more after two hours and 11,500 actions (limit 5 MB). Most of it comes in the first 8,000 actions, then it slows; no single kind of action causes it | certain with heavy use | low; days of use are not measured | Restart Hyalo; medium |
| About 7 MB stay after panels were opened twenty times (icons and code that was needed) | certain | low | None needed |
| The files are not signed, so Windows warns on the first start | certain | low | [signing.md](signing.md) |
| Liquid glass is drawn as frosted glass | certain when chosen | low, the setting says so | Needs a helper process of its own: large |
| Snow on Snowfall and light on the metal surfaces do not move | certain when chosen | low, the setting says so | Medium |
| Windows' own volume pop-up still shows beside ours | certain | low | Not possible on build 26300: no window appears that could be hidden |
| Of 100 notifications in a second most never arrive | very low | low | Windows keeps only about 20 per app |
| A click on a WhatsApp message opens WhatsApp, not the chat | certain | low | WhatsApp does not say which chat it was |
| Brightness of screens on a cable shows no notice | certain with such a screen | low | Windows tells nobody |
| Browser downloads show no progress | certain | low | Browsers do not tell the size |
| Lyrics come from one source; a song it does not have shows none | low to medium | low | A second source: small |
| Graphics load in the stats widget says "n/a" | certain | low | Medium |
| Sunrise and sunset of a town in another time zone show in this PC's time | low | low | Small |
| With all eight tabs and a wide font such as Georgia, two labels of the open island are cut | low | low; the screen reader gets the full name | Switch a tab off; small |
| Geist, Inter, Roboto, Noto Sans, Manrope and Nunito are offered only when they are installed | certain | low | Install the font |
| The wallpaper process uses 5 to 6 % of one core with a 1080p video at 30 frames | certain while a video plays | low | Pause on battery is a setting; medium |
| A second program of the same Windows user can send tiles or messages to Hyalo | low | low: it could do far more without Hyalo | None needed |

## Never seen on real hardware

These are built, and the deciding code has tests. A fault here is more likely than elsewhere.

| What | How likely is a fault | How bad |
|---|---|---|
| Two or more screens, a different scale on each, a screen unplugged | medium | medium: bar or island on the wrong screen |
| Real sleep and wake, another user, remote desktop | low to medium | medium: something missing until the next change |
| Explorer restarting while Hyalo replaces the taskbar or shows a video (tried once) | low | low: the taskbar can flash while Explorer starts |
| The still picture of a video set as the Windows wallpaper, and the own one brought back | low | medium: the still picture stays; `hyalo --restore` |
| Videos other than MP4, or ones the graphics card cannot decode | medium | low: the wallpaper stays as it was |
| Days of use as the only taskbar, with dragging, tray icons and widgets by hand | medium | low |
| A real phone, a recorded shortcut another program holds, two keyboard languages | low to medium | low |
| Lite on battery with a real charger; Bluetooth devices with a battery | low | low |
| How Narrator sounds. The names it reads were checked | medium | medium for those who need it |
| A full disk | low | low: the last change is not kept |
