# What each feature costs

Written by `scripts/cost.ps1`; do not edit by hand. Measured on Intel(R) Core(TM) i7-14700HX, 16 GB, Intel(R) UHD Graphics, NVIDIA GeForce RTX 4060 Laptop GPU, Windows build 26300, 2026-12-29, with an optimised build without whole-program link-time optimisation.

Each number is the difference to the same process with every feature off: private working set, processor time as a share of one
core, and graphics use of the process, over 60 seconds, 3 times, the middle of them. "In use" is while the feature does
something: its page open, bars moving, a notice showing. Under 1 MB and under 0.1 % is noise and written so.
What the Windows compositor (dwm) needs to blur and move things is not in here: it belongs to another process.

| Feature | Setting | Memory | Processor | Graphics | Memory in use | Processor in use | Graphics in use |
|---|---|---|---|---|---|---|---|
| Live wallpaper, 1080p video (own process) | `wallpaper.video` | 112 MB | 6.3 % | 9 % | | | |
| Eight widgets on the desktop | `extra.widgets8` | 2 MB | 0.2 % | under 0.1 % |  |  |  |
| Widgets on the desktop | `widgets.desktop` | 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Notifications | `home.notifications` | under 1 MB | 0.2 % | under 0.1 % | 2 MB | 0.2 % | under 0.1 % |
| Clock and date | `bar.island.clock` | 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Show in the island | `alerts.in_pill` | under 1 MB | 0.2 % | under 0.1 % | under 1 MB | under 0.1 % | under 0.1 % |
| Music | `home.media` | under 1 MB | 0.1 % | under 0.1 % | 5 MB | 1.4 % | 0.6 % |
| Today | `widgets.today` | 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Visualizer | `widgets.visualizer` | under 1 MB | under 0.1 % | under 0.1 % | 1 MB | 1.6 % | under 0.1 % |
| Scroll long titles | `look.marquee` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Surface: Wallpaper glass | `surface.wallpaper` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Spinning record | `widgets.record` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| System stats | `widgets.stats` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Visualizer | `look.visualizer` | under 1 MB | 0.1 % | under 0.1 % | under 1 MB | 1.4 % | under 0.1 % |
| Surface: Liquid glass | `surface.liquid` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Wallpaper island | `bar.island.wallpaper` | 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Clock | `widgets.clock` | under 1 MB | 0.1 % | under 0.1 % |  |  |  |
| Only hide the Windows taskbar | `bar.windows_only` | under 1 MB | 0.1 % | under 0.1 % |  |  |  |
| Offer login codes | `alerts.codes` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Three stats in the resting island | `extra.stats` | under 1 MB | under 0.1 % | under 0.1 % | 1 MB | 0.3 % | under 0.1 % |
| Surface: Clear | `surface.clear` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Timer and focus | `home.timer` | under 1 MB | under 0.1 % | under 0.1 % | under 1 MB | 0.3 % | 0.2 % |
| Song on the bar | `bar.song` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Send to the phone | `panels.phone` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Analogue clock | `widgets.analogue` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Day clock | `widgets.day_clock` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Big cover | `widgets.cover` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Photo | `widgets.photo` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Surface: Black | `surface.black` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Live preview | `general.preview` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Screen time | `bar.island.screen_time` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| To-do | `home.todo` | under 1 MB | under 0.1 % | under 0.1 % | 1 MB | under 0.1 % | under 0.1 % |
| Hide while the island is on a side | `bar.side_hides` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Timer on the bar | `bar.timer` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Screens | `widgets.screens` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Widgets on the bar | `bar.island.widgets` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Network | `bar.island.network` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Growing icons | `bar.magnify` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Currency rates | `widgets.currency` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| The pet in the resting island | `extra.pet` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Remember what I copy | `feeds.clipboard` | under 1 MB | under 0.1 % | under 0.1 % | 1 MB | 0.1 % | under 0.1 % |
| Caps Lock and Num Lock | `island.locks` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Play time | `widgets.play_time` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Tray icons | `bar.island.tray` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Step aside for games | `games.step_aside` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Brightness | `island.brightness` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Screenshots | `alerts.shots` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| AI limits | `bar.island.ai` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Keyboard language | `bar.island.lang` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Find files | `search.files` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Note | `widgets.note` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Codex | `ai.codex` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Files tab | `panels.files` | under 1 MB | under 0.1 % | under 0.1 % | 1 MB | under 0.1 % | under 0.1 % |
| Call timer | `mic.call_timer` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Song title in the closed island | `island.song_title` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Own text | `widgets.text` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Quick settings | `bar.island.quick` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Progress | `widgets.progress` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Volume keys | `general.media_keys` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Microphone key | `mic.mute` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Win+V | `general.clips_key` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Air quality | `widgets.air` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Screen time | `widgets.screen_time` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Sun and moon | `widgets.sun_moon` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Agents tab | `agents.tab` | under 1 MB | under 0.1 % | under 0.1 % | 1 MB | 0.2 % | under 0.1 % |
| Say when one finishes | `agents.finished` | under 1 MB | under 0.1 % | under 0.1 % | under 1 MB | under 0.1 % | under 0.1 % |
| Live tiles | `agents.tiles` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| T3 Code | `ai.t3` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Windows key | `general.win_key` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Alt+Tab | `general.alt_tab` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Tell me about my limits | `ai.warn` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Agents in the island | `alerts.agents` | under 1 MB | under 0.1 % | under 0.1 % | 1 MB | 0.1 % | under 0.1 % |
| Ping | `widgets.ping` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Downloads | `island.downloads` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Bluetooth devices | `island.bluetooth` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Battery time left | `island.battery_time` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Processor | `bar.island.cpu` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Memory | `bar.island.memory` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Battery | `island.battery` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Clipboard shelf | `home.stash` | under 1 MB | under 0.1 % | under 0.1 % | 1 MB | under 0.1 % | under 0.1 % |
| Surface: Frosted | `surface.frosted` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Calendar | `home.calendar` | under 1 MB | under 0.1 % | under 0.1 % | 1 MB | under 0.1 % | under 0.1 % |
| Hidden until pointed at | `island.autohide` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Controls | `island.controls` | under 1 MB | under 0.1 % | under 0.1 % | 2 MB | under 0.1 % | under 0.1 % |
| Disks | `bar.island.disk` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| To-do | `widgets.todo` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Weather | `widgets.weather` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Countdown | `widgets.countdown` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Website check | `widgets.website` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Calculator | `widgets.calc` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Focus timer | `widgets.focus` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Notifications | `bar.island.bell` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Battery percentage | `bar.battery_percent` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Live window previews | `bar.previews` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Minimise into the button | `bar.pour` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |
| Recent files | `search.recent` | under 1 MB | under 0.1 % | under 0.1 % |  |  |  |

Not measured here:

- `general.replace_taskbar`: would hide the Windows taskbar
- `wallpaper.video`: would play on the real desktop; measured on its own, see docs/wallpaper.md
- `island.lyrics`: goes online
- `bar.island.github`: goes online
- `weather.town`: goes online
- `feeds.calendars`: goes online
- `feeds.github`: goes online
- `general.updates`: goes online
