# Privacy

Hyalo has no account, no server of its own, no statistics and no crash reports that leave the PC. A fresh start asks
one address, GitHub, whether there is a new version. Every other line below is off until you switch it on or fill it in, and stops when you switch it
off or clear it.
The same list, with what is on right now, is in Settings › Privacy.

## Every request to the network

| What | Who is asked | When, and what is sent | Ends with |
|---|---|---|---|
| New versions | `api.github.com` | 40 seconds after the start and every six hours. Sends nothing about you. On at first. | Settings › About › Look for new versions |
| Fetching a new version | `github.com` and the server it sends files from | Only when you click Update. | Not clicking |
| Weather | `api.open-meteo.com` | Every half hour while a town is chosen. Sends the position of the town. | Settings › Widgets › Town |
| Finding your town | `geocoding-api.open-meteo.com` | While you look for a town. Sends the name you type. | Settings › Widgets › Town |
| The name of the place you are in | `nominatim.openstreetmap.org` | At most every three hours while the weather follows this PC. Sends the position Windows gives. | Settings › Widgets › Follow this PC's location |
| Air quality | `air-quality-api.open-meteo.com` | Now and then while the widget is seen. Sends the position of the town. | Settings › Widgets › Air quality |
| Currency rates | `api.frankfurter.dev` | Once a day while the widget is seen. Sends the currency codes. | Settings › Widgets › Currency rates |
| Lyrics | `lrclib.net` | Once for each new song. Sends its title, artist, album and length. | Settings › Island › Lyrics |
| GitHub contributions | `github.com` | Once an hour while a user is named. Sends the user name. | Settings › Widgets › GitHub user |
| GitHub followers | `api.github.com` | Once an hour while the widget is on the bar. Sends the user name. | Settings › Taskbar › Which widgets |
| YouTube followers and views | `www.googleapis.com` | Once an hour while one of the widgets is on the bar. Sends the channel and your own key. | Settings › Taskbar › YouTube channel |
| Your calendars | the address you chose | Each address you added, every half hour. Sends only the address. | Settings › Widgets › Calendars |
| AI limits from your own addresses | the address you chose | The https addresses you added, every five minutes at most. Sends only the address. | Settings › Agents › Other sources |
| Website check | the address you chose | The addresses you added, every five minutes while the widget is seen. A plain request with nothing else. | Settings › Widgets › Website check |
| Ping | the address you chose | The address you chose, every two seconds while the widget is seen. 32 empty bytes. | Settings › Widgets › Ping |
| Send to phone | nobody | Nothing is asked. While the code is shown, one phone on your own network can reach this PC. | Settings › Panels › Send to the phone |

Also worth knowing:

- Every server sees your internet address, as with any website. No cookie is kept or sent.
- Requests say they come from Hyalo and its version; those for lyrics and for the name of a place also name the project
  page, because these services ask for it. Nothing in them says who you are.
- "Use my location" asks Windows. Windows itself may ask Microsoft where you are; that is a setting of Windows.
- A web search, a link or a calendar meeting you click opens in your browser. From there on it is the browser's request.
- A new version is never installed without a click. Before it runs, the file is compared with the SHA-256 sum GitHub gives for it.
- Pictures and names of songs come from Windows' own media session, not from the internet.
- Coding tools, scripts and `hyaloctl` talk to Hyalo through a named pipe that only your own Windows user can open,
  and that cannot be reached from another PC.

### Send to phone

While the panel with the code is open, a small web server listens on this PC's address in a private network and on no
other. The address holds a random key of 128 bits that is new each time; without it every answer is the same "not
found". The first phone keeps the code; another one needs your yes, and so does every phone that wants to send. Only
files you put on the shelf can be fetched. The port closes with the panel or after five minutes without a request.
The connection is not encrypted: someone in the same network who listens could read what is sent. Someone in the same
network can also keep the few places busy, so that your phone has to wait.

## What stays on this PC

Everything is in `%LOCALAPPDATA%\Hyalo` (Settings › Privacy › Your data opens it):

| File | What is in it |
|---|---|
| `config.toml`, `profiles.toml` | your settings, with the addresses of your calendars and your own keys |
| `stash` | copied texts and pictures, encrypted for your Windows user, and the shelf; only while the clipboard list is on |
| `todos.json`, `events.json`, `timer.json` | to-dos, events, the running timer |
| `history.json` | past notices, without login codes; only while "keep the history" is on (it is off at first). **Not** encrypted |
| `screen.json` | how long each app was used, by day |
| `lyrics`, `calendars`, `icons`, `live` | what was fetched or made before, so that it is not fetched again |
| `bin` | `hyaloctl.exe`, unpacked from `hyalo.exe` when it is needed and not already beside it |
| `update.json` | which version ran last, and which new one you were told about |
| `hooks.json` | what was written into the settings of your coding tools, to take it out again |
| `crash.txt` | after a crash: the version, the place in the code and the way there |

Copies marked as private by the program they came from (password managers do this) are never kept. `crash.txt` holds no
window title, no copied text and no notice: of a message only words that are part of Hyalo or Rust are kept
(`crates/core/src/crash.rs`). Nothing sends it anywhere.

## Check it yourself

Start Hyalo with the variable `HYALO_NET_LOG` set to the path of a file. Each server that is asked is written there with
the time; never the rest of the address. Ping and "Send to phone" do not go through that place and are not in it. A tool such as TCPView or Wireshark shows the same
from outside: on 2026-12-29 weather, GitHub, followers and a calendar were compared with `netstat`, and both named the same four servers.

This page and the list in the settings come from `crates/core/src/online.rs`. A test there fails when the code holds an
address that is not in the list.
