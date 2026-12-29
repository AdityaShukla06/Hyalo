# Test matrix

What was tried to break Hyalo for prompt 14, on 2026-12-29. Windows 11 build 26300, one screen of 1920×1080 at 100 %, see
[machine.md](perf/machine.md). Everything ran as a trial copy (`--try`, own data folder) and mostly unseen, except where it says "real desktop": there Hyalo
replaced the Windows taskbar, with the owner's yes.

**passed**: tried in the running program. **logic only**: the deciding code has tests, the real thing was not tried.
**not tested**: needs a second screen, a sign-out, a restart of Explorer, the real taskbar or wallpaper, or ears and hands.

## Things that go wrong

| What | Result | How, and what was found |
|---|---|---|
| Shell killed while the Windows taskbar is hidden and a video plays | passed, real desktop | `taskkill /F`: taskbar back after 0.2 s, video process gone after 1.3 s, taskbar state, work area, scale and wallpaper setting as before, nothing left running |
| Still picture of the video as the Windows wallpaper, and back | not tested | The option to write the wallpaper setting was blocked for these tests |
| Explorer ended with `taskkill /F` while Hyalo replaces it and plays a video | passed with a fault, fixed | Hyalo stayed alive, hid the new taskbar and put the video under the new icons. Windows did not start Explorer again by itself within 25 s, so it was started by hand; why is not known. Found: while Explorer starts, its taskbar showed up again for moments, up to 9.6 s after it came: shown twice within 50 ms, it stayed for 0.3 s. Now 0.05 s at most, measured by showing it 20 times; not tried with a second real restart |
| Graphics device lost, wallpaper process | logic only | It now notices and ends, the shell starts it again, at most three times in ten minutes. Before, it went on drawing nothing |
| Graphics device lost, shell | logic only | The shell paints with the software device and makes a new one when it is lost |
| Sleep, wake, lock, unlock, other user, remote desktop | messages passed, real thing not tested | `scripts/events.py` says to a trial copy what Windows says, hundreds of times while it is used. No crash, slowest answer 370 ms |
| Screens added, removed, turned | messages passed, real thing not tested | `scripts/events.py`; which screen gets the bar, the island and the widgets is tested as logic |
| Scale changed to 125 %, 150 % and back while running | passed, real desktop | Bar, island and the kept strip follow within 5 s; pictures looked at. 200 %: pictures only |
| Settings file: missing, empty, random bytes, zeros, cut, wrong types, silly numbers, 5 MB, a folder in its place, BOM, read-only | passed | `scripts/odd-starts.py`, 12 of 12 |
| Settings file from a newer version | passed | Unknown settings are ignored; the file is first copied to `config.newer.toml` |
| Disk full | not tested | Files are written beside the old one and swapped at the end, so the old one stays if writing fails. Read-only passed |
| Clock or time zone changed | message passed, real change not tested | Found: the time could be wrong for up to a minute. Now it is right at once, and calendars are read again. Timers use a clock that only goes forward |
| Midnight, summer time, other zones in calendars | logic only | Tests in `core` |
| A program that does not respond, 60 windows, title of 5,000 characters, right to left, emoji, no title | passed | `scripts/crowd.py`: Hyalo always answered, 99 % within 14 ms, slowest 240 ms |
| Every switch on and off 50 times | passed | 129 switches in 6 minutes, no crash; memory back to 46 MB at the first pause, handles and GDI objects do not climb |
| No internet, a server that stays silent, sends nonsense or breaks off | passed | Local test servers. Found: an answer cut off halfway counted as whole. Now it is an error |
| Slow internet | passed | An answer may take 2 minutes in all, then it is dropped; nothing on screen waits for it |
| Phone server: wrong keys, odd names, huge requests, 100 connections | passed | Found: places were not always given back. Fixed |
| Pipe of the tiles: hasty clients, broken lines, floods | passed | Found: it could go deaf for good. Fixed |
| Connecting and disconnecting agents, three rounds | passed | On copies of real settings files: byte for byte as before, no file left |
| Lyrics, weather and other pages from the internet with strange content | passed | 10 garbage tests in `core` |

## Looks

| What | Result | How |
|---|---|---|
| Four taskbar edges × five island places × resting, playing, open | passed, one screen, pictures | `scripts/looks.py`; nothing overlaps. Island and bar on the same side: the island goes to the top centre |
| The same with two screens, hidden and shown | not tested | One screen here |
| 16 surfaces × 6 views × dark and light | passed, pictures | 192 pictures |
| 5 fonts at 100 and 200 % text | passed, pictures | Found: text size reached only the settings. Now everything grows |
| High contrast with 200 % text | passed, pictures | |

## Ways of using it

| What | Result | How |
|---|---|---|
| Only the keyboard | logic only | Everything that can be clicked is in the order of Tab by construction. Nobody worked a day with it |
| Screen reader: what it can read | passed | `scripts/reader.ps1` reads bar, panels and settings from outside: about 220 different elements. Found: windows without a title had no name. Fixed |
| Screen reader: how it sounds | not tested | Needs Narrator and ears |
| Reduced motion | logic only | Tests; to be looked at |

## Two hours of use

`scripts/soak.py` uses the app unseen: opens panels and settings, plays made-up songs, copies, tiles, notices, changes settings and modes.

| Run | Actions | Crash | Memory after the start → at the end | Handles | Threads | GDI objects |
|---|---|---|---|---|---|---|
| Two hours, old heap | 11,700 | none | 44.0 → 49.9 MB, **5.8 MB more: failed** (limit 5) | 854 → 861 | 38 → 39 | 49 → 49 |
| 25 minutes at ten times the pace, new heap | 10,800 | none | 34.7 → 37.7 MB, 3.0 MB more: passed | 866 → 874 | 44 → 47 | 49 → 49 |
| Two hours, new heap | 11,500 | none | 32.8 → 39.2 MB, **6.3 MB more: failed** (limit 5) | 839 → 857 | 39 → 39 | 49 → 49 |

**Open.** The new heap lowers the level but does not stop the growth. At rest, with everything closed and the default settings, the shell of the
second two-hour run held 55 MB private bytes in the first twenty minutes and 63 MB in the last twenty. About 5 MB of that is memory the heap keeps, about 3 MB
lies outside the heap. The bytes in use went from 22.6 to 24.9 MB, with swings from 20 to 28 MB between rests, so a small leak is not ruled out.

It slows down. A fast run of 17,800 actions (50 minutes, ten times the pace), private bytes at rest, mean of about 22 rests each:

| Around action | 1,150 | 3,350 | 5,550 | 7,750 | 9,950 | 12,150 | 14,350 | 16,550 |
|---|---|---|---|---|---|---|---|---|
| Private bytes, MB | 56.2 | 57.8 | 60.0 | 61.9 | 62.2 | 62.1 | 63.1 | 64.5 |
| In use on the heap, MB | 21.9 | 22.3 | 22.9 | 23.4 | 23.2 | 23.3 | 23.4 | 24.2 |

Five more copies did only some of the actions, about 8,500 to 10,600 each: panels alone 2.9 MB more, panels and songs 2.2, panels and messages 4.1 (its last group is
one short one; 1.6 before it), panels and settings 4.1, everything but single settings 7.4. No single kind stands out. With panels alone the bytes in use stay
at 13.6 to 13.9 MB, so there it is memory the heap keeps. Whether days of use add more is not known.
Curves: [old heap](perf/soak-old-heap.svg), [new heap](perf/soak.svg).

## Requests to the network

A trial copy with weather, a GitHub name, a calendar and the followers widget (all made up or public) ran while its connections were
watched from outside with `netstat`. The log of `HYALO_NET_LOG` and the outside view named the same four servers and no
other: `api.open-meteo.com`, `github.com`, `api.github.com`, `www.gov.uk` (the calendar). Two hours with the defaults: no request at all.
Not compared from outside: air quality, currency rates, website check, ping, lyrics, finding a town, the place name, YouTube.
