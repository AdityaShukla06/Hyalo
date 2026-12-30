# How Hyalo works

Hyalo is a fork of [Smooth](https://github.com/fursonek/smooth) v0.5.0 (GPL-3.0). The internal crates keep their `smooth-*` names so that
fixes from upstream stay easy to merge.

This is the map: what the parts are, which rules hold them together, and the reasons that cannot be read from the code.

## Rules

1. **The taskbar can always be brought back.** Everything that touches it is written so that the program may die on the next line.
2. **Nothing runs when nothing happens.** The program sleeps in `GetMessageW`. There are no frames, no polling for things that can
   announce themselves, and what must be polled (processor load, for example) is polled only while it is on screen.
3. **What moves is moved by the compositor.** The program says where things should end up; Windows' own compositor gets them
   there, on its own thread and at the refresh rate of each screen. A busy program does not make a movement stutter.
4. **What can be decided without Windows is decided in `core`** and has tests.
5. **No guest code in other programs.** No injection, no hooks inside other processes, no changed system files.

## Crates

```
motion   springs; no dependencies            ┐
shapes   colours, palettes, rectangles       ├ MIT or Apache-2.0, usable on their own
compose  glass, text, small moving parts     ┘
core     settings, dates, search, parsers, which button belongs to which window
platform windows, keys, sound, media, network, notifications, taskbar, tray
shell    state, views, input, and the loop that ties them together
```

`compose` knows nothing about the shell, `platform` draws nothing, and `core` has no Windows in it.

## One screen

Each monitor has a pair of windows covering all of it:

- the **showing** window has no redirection bitmap, holds the tree of visuals and lets every click through;
- the **input** window is invisible and has a region cut to the islands and panels, so clicks elsewhere reach whatever is below.

One pair per screen, however many islands there are, is what makes a pill able to grow into a panel without any window being
resized. With *Floating panels* enabled, the same pair draws the panel separately and leaves the islands in place.
Neither window ever takes part in Alt+Tab, Win+Tab or “show desktop”.

Above the painted content come live window pictures from the window manager (`compose/thumbs.rs`).

## Glass

A `Glass` is a backdrop, a tint, a rim, a shadow and content. All of them are tied by expressions to **five numbers in one property
set**: x, y, width, height, corner radius. The springs run on those numbers. The parts cannot drift apart while the shape
changes, because none of them has a size of its own.

Three backdrops: *live* (blurred windows behind, from the host backdrop brush), *wallpaper* (a blurred picture painted once, the
cheapest that still looks like glass) and *solid* (also used when Windows is told to show no transparency).

The live backdrop shows what is behind the *window*, never the glass below in the same window. So a menu, which opens over panels, has a second
blur between backdrop and tint that takes care of those (`Glass::over`).

## Movement

`motion` describes springs by angular frequency and damping, and keeps an exact model of each one that runs. When a movement is
interrupted, the model supplies the position and the velocity at that moment and the next spring starts from there. This avoids asking
the compositor, whose answer would be a frame old.

Measured, because the documentation says otherwise: what the Windows spring animation calls `Period` is `1/ω`, not the time of one
oscillation.

Three things move on layers of their own, so that they never have to know about each other:

- An island sits in a *carrier* (`compose/play.rs`) that takes it over the edge of the screen and back. All islands set out from the pointer: the delay grows
  with the distance to it, and what is close starts smaller and is damped less, so it swings further. That is why the bar looks fullest where the
  pointer is. A carrier that is called back halfway turns around where it is.
- An app icon is two visuals. The outer one glides along the bar and grows under the pointer, by an expression; the inner one is squashed by a click
  and hops.
- The highlight of a button is squeezed, and a round light clipped to the button spreads from the click. It is thrown away afterwards.

To put a moving value somewhere *at once*, start an animation of a millisecond (`glass::put`). Stopping the old one and setting the value looks right
and is wrong now and then: the compositor skips a value it believes to be there already, and does not know where an animation has left it.
For the same reason a spring from a value to the same value is not started at all.

If Windows is set to show no animations, values jump and only short fades remain.

### Rising like a drop

Start, menus and other popovers that open from a part of the bar start as a round blob on that part and spring to
their place, joined to the bar by a neck that thins as it stretches and lets go (`Glass::drop_in`); closing pulls
them back in the same way (`drop_out`). The neck is a body and four inward curves, made like the notch's curves: the
layers of the glass again, clipped. Where each piece is comes from expressions of the glass's five numbers and one
more, the neck's strength, which runs on a spring of its own. So nothing is painted per frame, and a drop that is
called back halfway turns round where it is: the overlay takes it back from the surfaces on their way out.

- The pieces draw the backdrop only inside the neck's box. Drawn over the whole screen and clipped, five live blurs
  per frame made the bar stutter. A wallpaper or metal backdrop is laid over the whole screen, so there they must.
- The panel's rim would cross the neck's mouth, so it shows only once the neck has let go.
- A bar still coming back (a maximised window had sent it away) is not there to rise out of: then it is the plain
  fade, and the same for a bar that leaves as the panel closes.
- Content fades in after the shape; the panel takes clicks at its final place at once.

Measured with the drill below on a 144 Hz screen: frames at a median of 6.9 ms during every drop, the same as with
the drop switched off; forty interruptions left no visual behind.

## Painting

A view is a function `fn(&mut Ui)`. It draws itself and, in the same pass, records what it is made of: clickable spots with their action and
accessible name, and things that must move (progress, wave, caret, running text). The record is then used for hit
testing, keyboard focus, hover frames and screen readers. There is no tree of widgets that could disagree with the picture.

Everything that changes has a topic (a bit). A message sets bits, and a surface repaints if it cares about one of them. Long lists are
painted in strips, only near what is visible.

Direct2D draws into composition surfaces. The device is WARP, Windows' software rasteriser: the pictures are small and
rarely change, and on the computer this was written on the driver of a hardware device alone took the program from 31 to 110 MB. The blur, the springs and the blending are done by
the compositor on the graphics card either way. The device can be lost at any time, so everything on it can be rebuilt.

Icons are taken straight from the files they are in. The usual way, `IShellItemImageFactory`, leaves every icon it has touched in a list of the shell's, at
256×256 and for as long as the process lives, which made 48 MB for some 230 apps.

## The loop

```
wait → window procedures write events into a queue → events and messages from
threads change the state and set topics → repaint what cares → publish names
for screen readers → wait
```

A window procedure only writes down what happened. Nothing re-enters the program halfway through a change, which is what makes one
mutable `App` possible without locks.

Four things learned the hard way:

- wait in `GetMessageW` with a timer, not in `MsgWaitForMultipleObjects`: the compositor sends out changes from inside `GetMessageW`;
- `GetMessageW` handles *sent* messages without returning, so an event written down there is followed by a posted one;
- the dispatcher queue controller must live as long as its thread;
- do not touch the compositor in a tick that changes nothing, because every touch makes it draw a frame.

Slow work (files, network, icons, sound, media) lives on other threads and answers with messages.

## Keys

The low-level keyboard hook has a thread to itself and only runs a small state machine (`platform/keys.rs`, tested key by key). If the hook did
not return within the time Windows allows, it would be removed without notice, so nothing else may happen there. The machine also compares
its idea of the held keys with the real one, since key releases disappear behind the lock screen and administrator prompts. And a release always
goes where its press went: if Windows saw Ctrl go down and not come up, it would stay down for every program.

## Handing on the keyboard

Start needs the keyboard, so its window is the one in front when something is launched from it. Windows lets a program we start take over from there,
but takes that right back at the next key, and the release of Enter is one. A browser that is running already never had it. The new window would then
lie on top without the keyboard. So whoever starts something says so (`App::expect`), and the first window that is new, or that flashes because it may
not come forward, is brought to the front by us. If the keyboard has moved on in the meantime, nothing happens. If no window comes, the keyboard
goes back to where it was before Start.

## What was copied

`core/stash.rs` keeps the list, `shell/clips.rs` does everything with it. Pictures are saved the way they were copied, each in a folder
of its own, so that the file can have a name that says something wherever it is dragged to. The folder is named after the
picture, so the same one is never there twice. By default there is room for 60 pictures and 150 other things (pictures get two
fifths of the chosen number); what is kept for good does not count. Things older than the chosen age go when something is copied
or the list is opened, never by a timer.

- **Sealed.** The list (`stash.sealed`) and every picture (`<name>.png.sealed`) are encrypted with DPAPI for the current Windows
  account (`platform/secret.rs`, `core/vault.rs`); a mark at the start of each file keeps anything else from being taken for one.
  Pictures are opened in memory only. A program that needs a file (a drag, the editor, "Open") gets a plain copy in
  `%TEMP%\Hyalo-out`, which goes a minute after the drop (half an hour for an editor) and at every start and end.
  "Save to Pictures" leaves a plain copy on purpose.
- **Moving over.** A plain `stash.json` from an older version is moved once: every picture is sealed and read back, then the
  list, and only when all of it reads back the same are the plain files removed. If anything fails, the plain list stays and is used.
- **Private copies.** `stash::private` decides from the marks a copy carries: `ExcludeClipboardContentFromMonitorProcessing`,
  `Clipboard Viewer Ignore`, or `CanIncludeInClipboardHistory` set to 0 (and a mark that cannot be read counts as private).
  Programs on the ignore list are not read at all. With the history off nothing is read and the list is not even decrypted;
  "Forget everything" deletes it either way.

Pasting is a short wait rather than an action. The thing goes on the clipboard, the window from before gets the keyboard back, and Ctrl+V is only
pressed once that window has had it for a moment and *every key is up*. An Enter still held down would repeat in the other window, and in a chat that
sends the message. If the window does not come, or runs as administrator, it stays with copying, and the pill says so.

A picture counts as a screenshot if it comes from a program that takes them, or right after the keys for one. It then flies from
the pointer to its place in the pill. While the editor of the Snipping Tool is in front, each stroke copies the picture again;
only the last version is worth keeping, so it replaces the one before.

Windows runs a drag in a loop of its own until the button is let go. That loop has a thread for itself (`shell/take.rs`), which borrows the state of the
mouse from ours, or the bar would stand still for as long. Only copying is offered, so no program can take the file out of the list.
The picture on the pointer is ours: Windows draws one only over programs that ask for it, and none on the way there. It leans back from the way it
goes, and a screenshot that nobody took flies back into the pill.

## The file shelf

`core/shelf.rs` keeps what was put on the island: files and folders by their path, links, and texts. Never a copy, so a
file that was moved or deleted shows as missing; whether a path still exists is asked on a worker thread, because a
network drive can keep Windows busy for seconds. The list is sealed like the clipboard history (`shelf.sealed`) and is
written only while "Keep over a restart" is on.

- **In.** Anything dropped on the island, resting or open, goes onto the shelf, unless the open card shows the clipboard
  tab. A drag that touches the island (or the edge above it, which belongs to it) opens the card on the Files tab.
  Windows tells a window of a drag only once it is over it, so "near" means touching the island or its edge.
- **Out.** One thing, or every file at once, is dragged with the same object Explorer makes, offering copy, move and
  link; the program it is dropped on decides, as with any drag from Explorer. Texts and links go as text.
- **Thumbnails** come from Windows at 88 pixels, the size of a tile at 2.5 times, and are let go when the card closes.
- **Captures.** One thread watches the Screenshots known folder and `Videos\Screen Recordings` and `Videos\Captures`
  with `ReadDirectoryChangesW`, names only. A finished name that appears or is renamed into place goes onto the shelf;
  passing names (`.tmp`, `~…`, `.part`) do not. Off, or with the shelf off, there is no thread.

## Sending to the phone

The phone needs no app and no account: it opens a page from this PC. That opens a door into the PC, so the server
(`shell/phone.rs`, rules in `core/phone.rs`) is small and strict, and written for this alone with `std::net`; no web
framework and no new crate.

- **When.** Only while the panel with the code is open, or a transfer that started then is still going. Closing the
  panel, or another panel taking its place, closes the port at once (`Server::stop` wakes `accept` with a connection of
  its own and the listener is dropped). Five minutes without a request stop it too. Off by default.
- **Where.** Only on the IPv4 address of a network Windows calls private (`platform/lan.rs`, from the Network List
  Manager and the adapter list), on a port Windows picks. On a public network nothing listens; the panel says how to
  change that. The first time, the panel explains Windows Firewall's question before anything listens; no rule is changed.
- **Who.** Each start makes a new key of 128 random bits (BCryptGenRandom), 26 characters of base32 in the address.
  Without it, with another `Host` than this address, another `Origin`, a cross-site fetch, a bad or too long head (8 KiB,
  40 headers, 10 s), two lengths or `Transfer-Encoding`, every request gets the same short "not found". The first phone
  gets a cookie and keeps the code; another phone is refused until it is allowed on the PC. A phone may send only after
  the PC said yes. At most eight connections at once.
- **Not encrypted.** Plain HTTP inside the Wi-Fi: the panel and the page both say that others on the same network could
  see what is sent. No certificate warnings to click through, and no claim of more safety than that.
- **To the phone.** Only files of the shelf, by their number; a path from outside is never used. Byte ranges, so videos
  play. Several files or a folder go as a ZIP made while it is sent: stored, each checksum after its file (so nothing is
  read twice), ZIP64 when needed, its length known beforehand. Python's and .NET's readers check it in tests. A file is
  served in a sandbox, and anything that could run in the page only as a download.
- **To the PC.** Into `Downloads\Hyalo`, under a cleaned name (`core/names.rs`: no folders, no device names, no invisible
  direction marks, never over an existing file), first as `name.hyalo-part`, renamed only once all of it arrived; a cut
  transfer removes the part. Size limit (changeable) and free space are checked first. Each file is marked as coming from
  the internet zone, as browsers do, and is never opened by itself. It lands on the shelf. Texts land on the shelf too.
- **Texts.** With their own switch, the page lists the last copied texts with a copy button; private copies were
  never kept, codes from messages are left out, and only while the code is shown.
- **The QR code** is made in `core/qr.rs` (versions 1 to 6, level M), dark on white with four modules of margin; the
  address is all capitals so it fits the compact alphanumeric mode. OpenCV decodes it in a check, also from the
  rendered panel.
- Measured over loopback: 2 GB to the phone in 6.8 s and back in 7.7 s with at most 0.4 MB more memory; a transfer cut
  at 512 MB left nothing behind.

## Taskbar

1. `hide` writes the current state of the taskbar to `taskbar.txt`, then sets it to hide itself and hides its windows. While the file
   exists there is something to put back.
2. The guard process waits for the main one to end, for whatever reason, and puts it back. It is started by an intermediate process that ends at once,
   so it does not belong to the process tree of the main one and “End process tree” does not reach it.
   If Explorer is down at that moment, the guard keeps trying for ten minutes.
3. If both die, the next start (or `hyalo --restore`) finds the file.
4. If Explorer restarts, it broadcasts `TaskbarCreated`. The new taskbar is hidden again.

Whoever asks Explorer for something waits for its answer. That is what the thread `taskbar` is for: the interface only ever leaves a
request there and goes on, even if Explorer never answers. On the way out it waits two seconds, and leaves the rest to the guard.

The bar reserves its strip as an ordinary app bar, so maximised windows end above it. A bar that hides by itself reserves nothing.
A second copy of the program (`--strip`, gone at once) says where the strip is: Windows hands the rectangle over in shared memory, but only
between two processes, and the first `Shell_TrayWnd` it finds is our own.

### Parts of the bar

The bar is a row of parts, each a value of `Island` in `bar.order`: the bell, the clock, quick settings, the keyboard
language, tray icons, widgets, Start with the apps, and the islands. `core/taskbar.rs` decides
without Windows: where a part goes when it is switched on (`put`), which parts a screen shows (`parts`: minimal keeps
Start and the apps; the song and the timer take the island's place only while it is on its own), and who gives way
on a narrow bar (`fit`: widgets first, the clock last, the apps never; at least four apps keep their place). A part
with nothing to show, such as one keyboard language, keeps its place in the order and takes no room.

- **Edges.** The bar sits on any of the four edges. On the left or right every part is a column
  (`Flow` in `views/bar.rs`): what does not fit beside the last thing starts a new line, a first pass measures the
  lines so that the second can centre them, text too wide gets smaller and is never turned, and the clock stacks
  its hours over its minutes. `taskbar::lay` turns a place along the bar into a place on the screen, so the row
  maths stays one-dimensional. Panels, menus, tips and previews open away from the edge, Start beside its button;
  icons grow, hop and come out sideways; the strip is reserved at the side (`ABE_LEFT`, `ABE_RIGHT`). A side that
  another screen touches would let the pointer slide past the bar, so that screen keeps it at the bottom
  (`taskbar::edge_on`). The island on its own goes to the top when the bar takes its side.
- **Styles.** Islands apart, one bar, or attached. The last two put one glass behind all parts (`taskbar::backing`,
  `Overlay::back`) and make the parts bare while they rest; a part that grows into a panel takes its own glass again.
- **Hiding.** "Hide when not in use" and one choice for a window that reaches the bar: turn solid, stay or hide.
  The speed changes only the bar's own movements. Only hiding the Windows taskbar builds no bar at all and
  keeps the same guard: killed, the taskbar was back after 0.6 s.
- **Apps on each screen** can follow Windows' own setting, `MMTaskbarMode`. An app started from a bar is asked to
  open on that screen (`ShellExecuteEx` with `SEE_MASK_HMONITOR`); the app may still decide otherwise.
- **Keyboard language.** Windows tells nobody but the shell when the window in front changes its language. Hyalo
  looks when the window in front changes, when the shell hook says `HSHELL_LANGUAGE`, and 200 ms after Win+Space,
  Alt+Shift or Ctrl+Shift went by in the key hook, which only looks at them. Switching posts
  `WM_INPUTLANGCHANGEREQUEST` to the window in front.
- **Tray icons.** The chosen ones with the rest behind an arrow, all, or those Windows promotes (its own list in
  `Control Panel\NotifyIconSettings`, not documented). An icon whose picture changes three times within four seconds,
  or that shows a balloon, comes out for ten seconds; one wake-up puts it back. Dragging an icon onto the bar's
  icons pins it there, anywhere else puts it behind the arrow.
- **Widgets on the bar** (`views/bar.rs`, `widgets`). Each source runs only while its widget is seen: the bin is
  watched by the shell's change notices (only things coming and going: asking for the size touches the bin's own
  files, and "updated" notices would answer every look with another), storage reads the existing sampler,
  batteries come from the paired-device list every ten minutes, followers and views once an hour. GitHub followers
  come from `api.github.com/users/<name>` without a key (60 requests an hour allowed); YouTube from the Data API's
  `channels.list` with the user's own key (1 unit of 10,000 a day), kept encrypted with DPAPI (`platform/secret.rs`).
  Other services need a login or the reading of web pages, so they are left out.
- **The GIF** is decoded once, its frames put together as a viewer would (disposal and offsets), at bar height, no
  wider than three times that, and thinned to every n-th frame so that the frames take at most 4 MB and stand in one
  strip of at most 8192 pixels (`taskbar::gif_plan`). The compositor steps through the strip with a stepped
  animation; nothing in Hyalo wakes for it. Paused, or on battery saver, it rests on its first frame.

## Hiding

What a screen shows of the bar is one of four things (`Side` in `shell/overlay.rs`): all of it, only the pill, only a panel in the middle
of the screen, or nothing. A pure function decides, from whether the bar is unwanted there (a full-screen window, the setting, a window that
reaches it), whether the pointer called it back, whether something of it is open, and whether the pill has something to say.

- The islands are one row in the middle of the screen. A pill that comes out alone takes the middle itself, and slides to its place in the row
  if the rest of the bar follows.
- With nothing to show, the window is hidden too, so the system can hand the screen to a video or a game directly.
- The input window keeps a thread of two pixels along the edge. Touching it lights up the place at once, and 30 ms later the bar comes out
  from there. It leaves once the pointer is 80 units away.
- What is full screen has the edge to itself, without the thread. A video has buttons down there, and in many games the pointer wanders about
  unseen while the mouse turns the view.
- The space between an island and the edge belongs to the island. The pointer that called the bar is right there, so it already points at something,
  and the edge is easy to hit.
- To notice windows that come close, Hyalo listens to the end of every move, and to changes of place only from the thread of the window in
  front: listened to globally, they are reported for everything that moves, the pointer included. A look every two seconds catches the rest.

## Moving windows

A preview dragged out of the bar becomes a card of its own (`Overlay::haul`). It follows the pointer without a spring, on every
screen it touches, so between two screens each shows its part. The outline is where the window will go; no outline means that
letting go changes nothing: over the bar, over the place the preview came from, or on the same screen for a maximised window.

`wins::landing` works that out from the window as it is now, and `wins::move_to` does it. An ordinary window keeps its size,
corrected for the scale of the other screen, and its invisible edges do not count. A maximised one has to be restored first:
Windows keeps it on its screen otherwise. Everything is posted, never sent, so a program that hangs cannot take the bar with it.

The live picture is moved, not registered again, or it would blink with every step of the mouse.

## Notification-area icons

Programs send their icons to the window of class `Shell_TrayWnd`. Hyalo has one of the same name in front of Explorer's, reads each request, and
passes it on unchanged, so Explorer stays up to date and takes over without a gap when Hyalo ends. The layout of those requests is
not documented by Microsoft; the notes of the [ManagedShell](https://github.com/cairoshell/ManagedShell) project (Apache-2.0) were the source.
The parser accepts any bytes without panicking.

## Limits and faces

Plan limits are read, never asked for. `core/usage.rs` turns each source into the same accounts: the files T3 Code refreshes in
`~/.t3/caches` (only the limits; the rest of those files is left alone), the sessions Codex writes down, what Claude Code hands to its status
line, and files or addresses in a format of our own. The same account from two sources is one account, with the newer numbers. An
account T3 Code has not refreshed for a day longer than the others is a leftover and is not shown. Numbers, bars and rings say what is left, unless the settings ask for what is used.

The agents of T3 Code come from its database, `userdata/statev2.sqlite`. It is opened read-only and only for the length of one query (3 ms on a
database of 1.2 GB), because T3 Code replaces the file when it tidies up, and only after its write-ahead log has changed. The query asks for
titles and states, never for messages. `core/agents.rs` decides what they mean, by the rules T3 Code applies itself. A database this does not
understand is the same as none.

Windows gives other programs the words of a notification but not its picture. That is in the original text, which Windows keeps in
`wpndatabase.db`; it is opened read-only, with the SQLite that comes with Windows, and only when there is a new notification. If that ever stops working, the icon of the app
is shown instead.

The same text can say where a click leads. An address that anybody can open is opened; what only the sender understands is not guessed at, and the app
comes forward instead. A message never puts a window away, as a click on the icon does.

## Live tiles and agents

Scripts, builds and coding agents tell the island how they are doing through a named pipe; `hyaloctl`
(`crates/ctl`) is the small console program that talks to it. It is a program of its own because `hyalo.exe` is a
window program: a terminal would not wait for it, and its output would be lost. Its Windows calls come from
`platform`, so `unsafe` stays where it belongs. Usage and examples: [tiles.md](tiles.md).

- **The pipe** (`platform/pipe.rs`). Open while live tiles are on, or while agents are shown and a tool or an own
  agent is connected; otherwise it does not exist. One thread waits for every connection at once with overlapped
  I/O and sleeps while nothing comes. The security descriptor is set explicitly, `O:<SID>G:<SID>D:P(D;;GA;;;NU)(A;;GA;;;<SID>)`:
  owned by the user, network logons denied, the user allowed and nobody else; remote clients are refused
  (`PIPE_REJECT_REMOTE_CLIENTS`), and the first instance is made with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so a pipe
  of the same name made by someone else is noticed. `hyaloctl` checks that the pipe's owner is the user before it
  writes. Checked: a token of the same user with its user SID made deny-only is refused.
- **Lines** (`core/tiles.rs`). One JSON object per line with `"v": 1`, at most 8 KB; cut, rate-limited (20 a
  second per connection) and parsed on the pipe's thread, so garbage never wakes the interface. Text is data:
  control and invisible characters go, titles are cut at 80 characters and details at 160, a link must be plain
  `https://` and is opened only by a click. A client that connects between two instances of the pipe gets
  `ERROR_PIPE_CONNECTED` instead of a pending wait; that is a connection too (it was lost once, in a drill).
- **The board** decides what shows: needs an answer, failed, running, done, stopped, resting agents; at most 20
  tiles, the oldest finished one making room. A finished tile leaves after the time set, a failed one only after
  it was seen, a command whose connection broke says "stopped" for 30 seconds, one without news turns grey and
  then leaves. Nothing ticks: `Board::next` says when the next of these happens, and one timer waits for it.
  The time shown is repainted once a second only while a running tile is on screen.
- **Moving.** A ring in the island and a bar in the list (`compose/meter.rs`, `Gauge`), shapes of the compositor:
  a new value springs from where the last one is, and "not known" is a short piece going slowly round or back
  and forth, one animation started once. Every state has a shape and a word, never only a colour.
- **Agents.** Hooks run `hyaloctl hook <tool>`, which turns the tool's own payload into a line (`tiles::hook`),
  prints nothing and always ends with success within 100 ms. T3 Code's threads, read from its database as before,
  go through the same board. The pipe tells which process connected; the processes above it, up to Explorer
  (which starts nearly everything), are kept for each agent, and a click brings forward the first of them with a
  window, else the window that was in front when the agent was first heard. Notices are kept back while the
  agent's own window (found that way, not guessed) is in front.
- **Hooks in other programs' settings** (`core/hookfile.rs`). Added and removed by editing the text: a small JSON
  parser that knows where each value starts and ends, and for Hermes the `hooks:` block of its YAML read line by
  line. What connecting created is written down (`hooks.json`); disconnecting removes exactly that, also from a
  file edited since, and a file not touched since comes back from its copy, byte for byte. Anything that does not
  parse is left alone. `hyalo --hooks` drives the same functions for checks, only with `HYALO_TOOLS_HOME`
  pointing at copies.

## Lite, Balanced, Full

A mode is nothing but the defaults of the registry: every entry of `core/features.rs` says what it is in Lite, Balanced and
Full, and `core/modes.rs` does the rest, with tests and without Windows.

- **Choosing** (`modes::plan`, `modes::choose`): the settings whose defaults differ between modes are *governed*; the others are
  the user's and are never touched. Neither are `YOURS` (switches a mode must not flip), places, lists and accounts. A mode never
  switches on anything that goes online. The settings show the plan, "from → to", and change nothing before "Change".
- **Custom** is counted, not stored: `modes::custom` is the number of governed settings that are not as the mode has them.
- **Lite on battery** (on by default, greyed out without a battery): `State::cfg` is what counts now, `State::own_cfg` is the
  user's own while it is lowered, `State::mine()` is the user's own always. What is shown, changed and saved is `mine()`, so a
  power cut or a crash can never save the lowered settings. `modes::on_battery` only lowers: it switches off, calms and
  makes simpler, and does not move the island or take the bar from a screen. "Not now" holds until the charger was in again
  (`modes::Saving`).
- **The suggestion** on the first start (`modes::suggest`): memory, graphics (from DXGI, without loading a driver) and battery.

### What things cost

- `scripts/cost.ps1` starts one copy per feature with `--try --cost <id>`: everything off, measure, the feature on with made-up
  data, measure, in use, measure (`shell/cost.rs`). Its windows are cloaked through DWM: they are painted as always and nobody
  sees them, so many copies run at once. `--costs` lists the ids. The numbers go to `docs/perf/features.md` and
  `core/costs.tsv`, which is built into the program.
- Three more things to pass to `--cost`: `mode.lite`, `mode.balanced`, `mode.full` (a fresh start, then the same after twenty
  changes of mode) and `extra.open20` (after opening and closing panels).
- The resource page reads our own processes (`platform/own.rs`) once a second and only while it is open: private working set
  as Task Manager shows it, processor time, and the graphics counters of Windows. The rest of the page is the measured table,
  and says so: Windows cannot tell which feature a megabyte belongs to.

## Uninstalling

Windows has a list of apps and a list of uninstallers, and nothing that ties one to the other. `core/removal.rs` does, by the name without its
version, the program the entry shows as its icon, and the folder. A folder that holds several entries proves nothing, and two entries that fit equally
well are none. Then, and for everything without an entry, the menu leads to *Installed apps* in the settings of Windows.

Packages are removed by Windows directly, games by Steam, and the rest by their own uninstaller. Quite a few of those ask nothing, so Hyalo does, and
names what the entry says: “Git”, not the “Git Bash” that was clicked. As uninstallers copy themselves elsewhere and end at once, the end of the
process means nothing. An app counts as gone when its entry is, and only then do its pins go.

## Updating

`release::REPO` names the repository that is asked. A test fails if it ever points at the original project, which would offer to replace Hyalo
with Smooth.

`shell/update.rs` does it, `core/release.rs` reads what GitHub says. Hyalo looks 40 seconds after it starts and every six hours, and tells about each
version once. It never installs anything by itself.

A release counts if it is neither a draft nor a preview, its number is higher, and it has a file `hyalo.exe` in this repository with a
SHA-256 sum. The sum is the one GitHub works out for every uploaded file, and nothing is run before it matches. It guards against a broken download, not
against somebody who can publish releases here; that would take a signature.

A running program cannot be overwritten, but it can be renamed. So:

1. The download goes next to the program as `hyalo.new.exe`, and has to answer `--version` with `Hyalo x.y.z`, the version it was announced as.
   A file for another processor, or one that a virus scanner took away, fails here, while nothing has changed yet.
2. The program is renamed to `hyalo.old.exe`, the new one to `hyalo.exe`.
3. `hyalo.old.exe --handover` waits for the running copy to end, starts the new one and watches it for 20 seconds. If it ends badly or has no
   windows by then, the names are changed back, the old version starts, and says what happened.
4. The new copy deletes `hyalo.old.exe` once that is over.

So two things have to stay as they are, because older versions rely on them: the name of the file in a release, and the answer to `--version`.

`hyalo.exe` carries `hyaloctl.exe` inside it (`shell/build.rs` packs it, `shell/ctl.rs` puts it in its place), so one file in a release updates
both. If there is a `hyaloctl.exe` beside the program, it is replaced by the packed one after an update; if not, it is unpacked to `bin` in the data folder
the first time something needs it. The one font Hyalo brings along is part of the program too, so there is no fonts folder to keep in step.

`scripts/update_gate.py` builds two versions that ask a server on this PC instead of GitHub, and tries: no release, a download that breaks off, a wrong
sum, a version that does not start, and a good one. The address of the server is built in (`HYALO_TEST_SERVER` at compile time); a normal build cannot be
pointed elsewhere.

## Widgets

One widget is one row of `core/widgets.rs` (what it is, its sizes, the data it needs, how often it changes, whether it
goes online) and one drawing function in `shell/views/widget.rs`. The same function draws it on the island card, on
the desktop and in the gallery. A *copy* has its own size, look and options, so there can be a clock for each city.

- **Data by topic.** A widget names what it needs. The frame asks which copies can be seen (on a desktop that is not
  covered, or on the open card) and starts a source only while one of them needs it, once for all (`shell/gadgets.rs`).
  The stats come from the sampler the island already uses; the weather from its job; time zones from Windows' own
  rules (`GetTimeZoneInformationForYear`), worked out in `core/zones.rs`.
- **One wake-up.** No widget has a timer. Clocks repaint on the minute the program already keeps; the frame plans one
  wake-up for the next second hand or the next source that is due (`widgets::plan`).
- **Going online** is one polite fetcher (`core/fetch.rs`): the widget's own interval, longer waits after each error,
  what a server asks for in `Retry-After`, and nothing while offline. Rates come from Frankfurter
  (`api.frankfurter.dev/v1/latest`, the European Central Bank's reference rates, no key, caching encouraged), asked
  again only once the bank should have published newer ones. Air quality comes from Open-Meteo for the weather's town.
  Website checks may use plain `http://`; nothing but the request is sent.
- **The gallery** paints from made-up data (`render::gallery_state`) and starts nothing.
- **The town** for weather, air and sun is searched by name, or follows this PC: Windows' location service gives the
  position (`gadgets::locate`, which asks Windows' permission), and Nominatim (OpenStreetMap) names the town once, with
  an identifying user agent as its policy asks. A move of less than 5 km changes nothing; it looks again at most every three
  hours. A town chosen by hand switches the following off.
- **The wide lettering** of the day clock's first style is Michroma (SIL OFL), bundled in `compose/fonts` and loaded from
  memory only when that clock is drawn; Anurati is preferred when installed. A written reason, as for any dependency: the
  look the user asked for needs a wide display face, and Windows has none.

### On the desktop

`shell/desk.rs`. Each screen with widgets has a pair of windows like the bar: one shows, one takes the pointer with a
region cut to the widgets. They are ordinary windows of ours at the very bottom of the window order, not children of the
desktop, so they stay clickable when Explorer rebuilds its own. Tool windows, excluded from Peek: never in Alt+Tab or
Win+Tab. The keyboard comes only while the user writes into a note, a sum or a list, and the windows stay at the
bottom meanwhile.

Show desktop (Win+D) raises the desktop above every normal window. Rainmeter notices that with a foreground hook *and*
a timer four times a second, then moves its windows into the band of topmost windows until another window comes
forward. Hyalo does the same moving, but only on events: the shell hook and the foreground hook already report every
change of the front window, and `gadgets::is_desktop` recognises the desktop (`Progman`, or the `WorkerW` that holds the
icons before Windows 11 24H2).

A place is a screen, a corner and a distance in units of the interface: the corner follows a new resolution, the units
follow the scaling. A copy whose screen is gone waits. Moving snaps to the screen's edges, to the others and, in arrange
mode, to a grid (`widgets::snap`); every move and resize can be undone there. Bare widgets are only their lettering; the
compositor draws a soft shadow from the painted letters themselves.

While a window fills a screen, the screen is off or the session is locked, nothing there is painted. When it shows again
it is painted first, so it never shows an old time. A record turns and a visualizer moves by the compositor
(`parts::spin`, `parts::Spectrum`); the visualizer shares the one sound listener, asking for as many bands as the widest
wants, and fades out with the music.

The photo widget loads its picture at the size it is shown. Its path is kept in the settings and nowhere else: not in
logs, reports or the settings page.

## Files

In `%LOCALAPPDATA%\Hyalo` (or the folder in `HYALO_HOME`):

| | |
|---|---|
| `config.toml` | settings; a wrong value falls back alone, an unreadable file is kept as `config.broken.toml`, one with settings this version does not know as `config.newer.toml` |
| `todos.json`, `events.json`, `screen.json` | your data |
| `stash.sealed`, `stash` | what was copied, encrypted for this Windows user, and the pictures |
| `icons` | app icons as Windows gave them, so the app list shows them at once; at most 16 MB, each fetched again after a week |
| `lyrics` | lyrics that were fetched, at most 20 MB, and `missing.json`: songs that had none, so they are not asked for again |
| `taskbar.txt` | there only while the taskbar is hidden |
| `timer.json` | there only during an update: the timer that was running |
| `update.json` | which version ran last, and which one you have been told about |
| `claude.json` | the last plan limits Claude Code reported |
| `hooks.json` | which coding tools are connected, and what connecting created in their settings |
| `crash.txt` | the last panic, if there was one: place, thread, way there, and of its message only our own words; it is not sent anywhere |

Every file is written next to the old one and then swapped in, so a power cut leaves either the old or the new version.

## When something goes wrong

What was tried is in [test-matrix.md](test-matrix.md), what is open in [known-issues.md](known-issues.md). The rules that came out of it:

- **Outside data is never trusted to be whole.** `platform/web.rs` compares what arrived with the length the server promised,
  because Windows reports a broken connection as a normal end. One answer may take two minutes at most.
- **A place that was taken is given back by a guard**, not by the last line of a function (`Place` in `shell/phone.rs`,
  `util::Stop` for threads that wait for an event): the way out through `?` or a panic is the one that gets forgotten.
- **A server keeps listening whatever a client does.** The pipe treats a client that is already gone as one that came, and
  tries again after 100 ms when it cannot listen.
- **A lost graphics device** is looked for where a frame is made. The shell makes a new device (`Gfx::recover`); the wallpaper
  process ends with code 4 and is started again, at most three times in ten minutes.
- **What Windows announces is enough.** `WM_TIMECHANGE` sets the clock at once; sleep, lock, screens and a new Explorer each
  have an event of their own in `shell/win.rs`. Nothing looks for these things on a timer.
- **No lock is held while Windows is asked.** Explorer is asked on a thread of its own (`taskbar::ask`).
- **Names of outside things can be missing.** A window without a title is called by its app (`State::window_name`).

Text size is read once, in `core::config::growth`: bar, island and panels grow as a whole, up to 160 percent and as far
as the screen has room; in the settings window the rows grow with the text. No font files come with Hyalo besides the one
for its name; every installed font can be chosen.

## Trying things

- `python scripts/soak.py [--seconds 7200]` uses the app unseen and draws memory, handles, threads and GDI objects;
  `--drill toggles` switches everything on and off fifty times.
- `python scripts/looks.py` paints every surface, font, text size and placement onto sheets to look at; it only finds empty ones by itself.
- `python scripts/odd-starts.py`, `scripts/crowd.py`, `scripts/events.py` and `scripts/reader.ps1`: broken settings files, sixty
  odd windows, what Windows announces, and the names a screen reader gets. None of them changes anything on the PC.
- `HYALO_NET_LOG=<file>` writes down the name of each server that is asked, never the rest of the address.

- `hyalo --try` starts beside the taskbar and takes no keys.
- `hyalo --render <view> out.png [light] [scale=1.5] [wall=picture.jpg]` paints one view with made-up data and no window: `bar`, `home`,
  `month`, `notes`, `start`, `search`, `clips`, `clips-pictures`, `shot`, `quick`, `wifi`, `sound`, `weather`, `switcher`, `settings-look`, `widget-ai`, `pill-timer`, `update`, `updating`…
- Widgets: `w-<kind>[-s|-m|-l][-bare][-<style>]` (`w-day-clock-l-outline`, `w-clock-m-tokyo`), `desk` and `desk-bare` (a desktop with eight), `island-widgets`.
  `python scripts/widget-sheets.py [light] [wall=…]` puts every widget in every size on one sheet.
- `HYALO_DESK_SEEN=1` paints desktop widgets even while a window covers them, for measuring; `scripts/widget-homes.py` makes test homes.
- `hyalo --render layers <folder> <view>…` takes views apart: the content without the glass, icons on their own, and `layers.json` with where it all goes.
  Views can have a value there, such as `pill-volume:0.4` or `search:timer 10`. Pictures are put together from these.
- `HYALO_HOME` is the data folder. Two copies with different folders can run at once.
- `HYALO_SCREEN=1` uses that monitor only, counted from 0; `1,2` uses both. `HYALO_TEST=1` is for automatic checks: the program takes neither the focus nor the clipboard.
- `cargo run -p smooth-platform --example probe -- <part>` prints what the platform layer sees.
- `hyalo --try --cost <id> [seconds]` measures one feature unseen and adds the numbers to `cost.txt`; see "What things cost".
- `HYALO_TEST=1 hyalo --try --drill <name>` runs a drill: the program does something on a timetable (`drop`: Start
  and a menu, looked at while they move, then each interrupted twenty times), times the compositor's frames with
  `DwmFlush` on a thread, counts its visuals before and after, takes pictures into `drill/`, writes `drill.txt` and
  ends. During a drill the bar stays where it is over maximised and full-screen windows, so it can be measured.
  Windows' own frame counters (`DwmGetCompositionTimingInfo` for the desktop) only count calls on this build.

## Left out on purpose

- An assistant to chat with: not before 1.0. It needs keys, a renderer for answers, and a good reason to be in a shell.
- Updates that install themselves: a shell should not restart in the middle of something.
- Replacing Win+Tab and virtual desktops: Windows has no public interface for them.
