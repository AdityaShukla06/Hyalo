# Known issues

Everything open after prompt 14. No crash is known. **How likely** is for an ordinary user, **how bad** when it happens.
What was never tried at all is in [test-matrix.md](test-matrix.md); notes from single prompts are in [ISSUES.md](ISSUES.md).

## Faults and limits

| What | How likely | How bad | Way around, or how much work |
|---|---|---|---|
| "Send to phone" is not encrypted: somebody listening in the same network can read the file | low; only while the code is shown, only in a private network | high for private files | Do not use it in networks you do not trust. Encryption needs a certificate the phone accepts: large |
| Somebody in the same network can keep the few places of the phone server busy | very low | low: your phone waits | Close and open the panel; small |
| "Keep the history" stores past notices without encryption | only when switched on (off at first) | medium | Leave it off; small, the encryption of the clipboard could be used |
| Liquid glass is drawn as frosted glass | certain when chosen | low, the setting says so | Needs a helper process of its own: large |
| Snow on Snowfall and light on the metal surfaces do not move | certain when chosen | low, the setting says so | Medium |
| With all eight tabs and a wide font such as Georgia, two labels of the open island are cut | low | low; the screen reader gets the full name | Switch a tab off; small |
| About 7 MB stay after panels were opened twenty times (icons and code that was needed) | certain | low | Looked at in prompt 13 and left |
| Memory grows with long heavy use: 6.3 MB more after two hours and 11,500 actions (limit 5 MB). Most of it comes in the first 8,000 actions, then it slows; no single kind of action causes it | certain with heavy use | low; days of use are not measured | Restart Hyalo; medium |
| Windows' own volume pop-up still shows (I10) | certain | low | Not possible on build 26300 |
| Of 100 notifications in a second most never arrive | very low | low | Windows keeps only about 20 per app |
| A second program of the same Windows user can send tiles or messages to Hyalo | low | low: it could do far more without Hyalo | None needed |
| Brightness of screens on a cable shows no notice | certain with such a screen | low | Windows tells nobody |

## Never seen on real hardware

These are built and tested as logic. A fault here is more likely than elsewhere.

| What | How likely is a fault | How bad |
|---|---|---|
| Two or more screens, different scale each, a screen unplugged | medium | medium: bar or island on the wrong screen |
| Real sleep and wake, another user, remote desktop | low to medium | medium: something missing until the next change |
| Explorer restarting while Hyalo replaces the taskbar or shows a video (tried once, see the matrix) | low | low: the taskbar can flash for moments while Explorer starts |
| The still picture of a video set as the Windows wallpaper, and the own one brought back | low | medium: the still picture stays; `hyalo --restore` |
| A full disk | low | low: the last change is not kept |
| Two keyboard languages (T17) | low | low |
| A real phone (P8, P9) | low to medium | low |

## Not finished from PARITY

| Row | What is missing | Work |
|---|---|---|
| A9 | Geist, Inter, Roboto, Noto Sans, Manrope and Nunito are offered only when installed; no font files come along | medium: licences, about 2 to 5 MB, loading them privately |
| A11 | Liquid glass, moving metal, falling snow | large, and medium |
| I24 | Has nothing to do before liquid glass exists; greyed out and says so | with A11 |
| I10 | Not possible, see above | none |
| I18, I21, I25 | Built; a real song, a real browser video and the real key are left | an hour by hand |
| I4, T4, T5 | Built; a second screen is left | an hour with a second screen |
| T2, T6 to T8, T13 to T19, T21, T23, T24 | Built; the real desktop is left | the three days as the only taskbar |
| W1 to W25 | Built and pictured; clicking and dragging them on the real desktop is left | the same |
| P6, P8, P9 | Built; drag and drop by hand, and a real phone | an hour |
