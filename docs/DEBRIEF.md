# Debrief: how Hyalo works, for someone new to Rust and Windows

Written for a reader who knows Python and Java. Read it with the code open beside it. [DESIGN.md](DESIGN.md) goes deeper.

## 1. How it is put together

Hyalo is one program, `hyalo.exe`. It is split into crates; a crate is what Java calls a module and Python a package.

```mermaid
flowchart TB
  ctl["ctl: hyaloctl.exe, for scripts"] -- "one JSON line through a named pipe" --> platform
  platform["platform: talks to Windows<br>windows, media, sound, keys, taskbar, pipe"] -- "messages" --> shell
  core["core: rules without Windows<br>settings, parsers, decisions"] --> shell
  shell["shell: the state, the views, one loop"] --> compose
  compose["compose, motion, shapes<br>glass, text, springs"] --> dwm["Windows compositor<br>moves things on the screen"]
  shell -. "starts and stops" .-> host["wallpaper process<br>plays the video"]
  guard["guard process<br>waits for hyalo to die"] -. "gives the taskbar back" .-> taskbar["Windows taskbar"]
```

Three ideas carry the rest:

- **One thread owns the state.** The struct `App` in `crates/shell/src/app.rs` holds everything the screen shows. Other threads never touch it; they send it messages. It is
  the event loop of a Swing program or of `asyncio`.
- **It sleeps.** The loop waits in a Windows call, `GetMessageW`, which returns when there is news. There is no "every 16 milliseconds do this".
- **The compositor does the moving.** Hyalo paints a panel once and says "be there, with this spring". Windows moves it on its own thread, at the speed of the screen. That is why
  a busy program does not stutter, and why the processor has so little to do.

Three processes run at most. The shell; a tiny guard, whose only job is to bring the Windows taskbar back if the shell is killed; and the wallpaper process, only while a video is needed.

## 2. Three journeys through the code

### A song changes

1. The player tells Windows. Windows calls us through `MediaPropertiesChanged` in `crates/platform/src/media.rs`. That file runs on a thread of its own and reads the title, artist and cover.
2. It sends `Msg::Track(...)` through a `Link` (`crates/shell/src/jobs.rs`). The link also wakes the main loop, which is asleep.
3. `App::message` in `crates/shell/src/app.rs` takes it. It keeps the cover, works out an accent colour from it (`crates/core/src/color.rs`), and sets a flag: `self.dirty |= topic::MEDIA`.
4. Before going back to sleep, the loop asks each view "do you show anything from MEDIA?" and repaints only those: `views/bar.rs`, `views/home.rs`. Lyrics get a question of their own in `lyrics.rs`.
5. The painted picture goes to the compositor (`crates/shell/src/surface.rs`, `crates/compose`). If the island has to grow, a spring from `crates/motion` says how.

### You maximise a window over the live wallpaper

1. Windows announces that a window changed place. `crates/platform/src/wins.rs` listens for that, without a hook inside other programs.
2. `App::look_around` in `app.rs` looks at all windows once, and calls `live_update` in `crates/shell/src/live.rs`.
3. `live_update` collects facts per screen: covered, full screen, locked, on battery. The decision is made in `crates/core/src/playback.rs`, which knows nothing of Windows and is therefore easy to test:
   covered for one second means pause; not needed for a minute means end the process.
4. The answer goes to the wallpaper process as a line of JSON. `crates/platform/src/live.rs` runs there and stops the video.
5. When you make the window small again, the same way leads back to "play".

### `hyaloctl` sends a tile

1. You type `hyaloctl push --id build --title "Building" --progress 0.4`. `crates/ctl/src/main.rs` turns that into one line of JSON.
2. `crates/platform/src/pipe.rs` carries it over a named pipe: a file name both programs know, through which bytes go from one to the other. Only your own Windows user may open it.
3. The listening thread in the shell cuts the bytes into lines, and `crates/shell/src/tiles.rs` sends each to the main loop.
4. `App::tile_event` in `crates/shell/src/tiles_app.rs` checks that tiles are on and gives the message to the `Board` in `crates/core/src/tiles.rs`. The board holds all rules: at most 20 tiles, when one turns grey, when it leaves.
5. `views/tiles.rs` draws the row. The bar itself is a `Gauge` from `crates/compose/src/meter.rs`; the compositor slides it to 40 percent.

If Hyalo is not running, step 2 fails within milliseconds and `hyaloctl` ends quietly.

## 3. The Rust that matters here

### Ownership

In Java and Python the garbage collector decides when an object goes. In Rust every value has one owner, and it goes when the owner goes. You can *lend* a value (`&x` to read, `&mut x` to change);
the compiler checks that nobody changes it while someone else reads it.

This matters most for things Windows gives us, such as handles, because nobody collects them. From `crates/platform/src/util.rs`:

```rust
pub struct Stop(windows::Win32::Foundation::HANDLE);

impl Drop for Stop {
    fn drop(&mut self) {
        // SAFETY: our own event, and nobody else holds it any more.
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}
```

`Drop` runs when the owner goes, whichever way the function ends. It is Python's `with` or Java's `try`-with-resources, except that you cannot forget it. When two threads need the same `Stop`, they share it through an `Arc`,
a counter of owners; the last one closes it.

### Threads and channels

Python threads share objects and hope for the lock. Here a thread gives the value away: once a cover has been sent, the sender cannot use it any more, and the compiler says so if you try.

```rust
let link = link.clone();
thread("schemes", move || {        // move: the thread now owns what it uses
    // slow question to Windows here
    link.send(Msg::...);           // the answer goes to the main loop
});
```

`Link` in `crates/shell/src/jobs.rs` is a channel (like `queue.Queue`) plus one trick: a flag that says "the loop is already woken", so a hundred messages wake it once.

### `unsafe`

Windows is written in C and C++. The compiler cannot check what happens there, so such calls stand in `unsafe { }`. It does not mean "dangerous"; it means "a person promises this is right", and the comment `// SAFETY:` says why.

```rust
// SAFETY: an event handle may be signalled and waited for from any thread.
unsafe impl Send for Stop {}
```

`Send` tells the compiler that a value may move to another thread. For a raw handle it cannot know that; we do, because the Windows documentation says so. The rule in this project: `unsafe` stays in `platform`, `compose` and
the few window files of `shell`. `core` has none, so a crash of that kind cannot come from there.

## 4. Five decisions

| Decision | The other way | What it cost |
|---|---|---|
| **Build on Smooth** instead of starting empty | Write the shell from nothing; months before the first window | Its design is ours to live with, its licence (GPL-3.0) too, and every fix from there must be looked at and fitted by hand: 79 so far |
| **The compositor moves things** | A loop that draws 60 frames a second, as games do. Simpler to understand | Movement must be put in terms of springs and layers. Effects that need each frame, such as pouring a window into its button, are limited or left out |
| **One registry of features** (`crates/core/src/features.rs`) | Each settings page written by hand | A long file and some machinery. In return the pages, the search, the three modes, the tests and the privacy list come from one place |
| **The wallpaper plays in a process of its own** | Play it inside the shell | About 112 MB while a video plays, a start of 0.34 s and messages between two programs. In return the shell keeps its 20 MB, and a crash of a video driver does not take the bar away |
| **Nothing is injected into other programs, no administrator** | Hook into Explorer, as several taskbar tools do. More would be possible: the volume pop-up, the minimise animation | Those two stay as Windows makes them. In return a Windows update can hardly break other programs through us |

## 5. Three hard bugs

### An idle program that was not idle

With nothing on the screen moving, Hyalo used 3.6 percent of one core. The question was which part. Windows can say how much time each *thread* used, and nearly all of it, 33 of 36 milliseconds in every second, was in one thread, and that one belonged to Windows itself. What kept it busy was the list of notifications.
Hyalo asked Windows for that list again and again, and one such question cost 45 milliseconds. The answer was nearly always "the same as before".

The fix (commit `d58b79a`, `crates/platform/src/notify.rs`): Windows writes notifications into a small database, and its journal file changes only when there is one. Looking at the size and time of a file costs almost nothing. Now the expensive question is asked only
after the file changed. The next measurement said 0.2 percent. The lesson: ask which thread is busy before guessing.

### The pipe that went deaf

Tiles worked, then for no visible reason no script could reach Hyalo until it was started again. It never happened by hand. It showed up in a test that let many clients write one line and leave at once.

A pipe server says "I am ready", then a client connects. If the client connects, writes and leaves *before* the server has asked who is there, Windows answers with an error that means "someone was here". The code took it for a real failure and stopped listening on that place.
The fix (commit `5c5c05e`, `crates/platform/src/pipe.rs`): a client that is already gone counts as one that came, and what it wrote is still read. If listening fails for another reason, it tries again after 100 milliseconds. The lesson: test with impatient clients, not polite ones.

### Memory that grew, but was no leak

After hours of use the memory was higher, yet no list and no picture had grown. `scripts/soak.py` uses the app by itself, unseen, thousands of times, and draws the memory. The run was then taught to tell a leak (memory that is in use) from holes (memory that is free, but in pieces between used parts,
so Windows does not get it back). It was mostly holes.

Windows 11 has a newer memory manager, the segment heap, which gives such pieces back. One line in `crates/shell/res/hyalo.manifest` asks for it (commit `cbbc3b1`); memory at rest fell by about 2 MB, after many opened panels by about 3.5. It did not solve everything: two hours of constant use still leave 6.3 MB, over our limit
of 5. We looked for one action that causes it and found none, so it is listed as open in [known-issues.md](known-issues.md). Saying so is part of the work.

## 6. What came from Smooth, and what we built

Counted with git on 30 December 2026. The fork point is commit `4643156`, which is Smooth v0.5.0 in one piece.

| | |
|---|---|
| Rust in Smooth v0.5.0 | 27,751 lines in 91 files |
| Rust in Hyalo 0.6.0 | about 68,400 lines in 164 files |
| Lines of today that are still exactly from Smooth | about 25,650, or 37 % |
| Lines added or changed since | about 42,800, or 63 % |
| Commits after the fork | 158 before this release, of which 78 bring in 79 fixes made by Smooth's contributors |

Those 63 percent are not all our own ideas: the 79 fixes are in them, with the names of their authors in the commits ([upstream.md](upstream.md)). The line count also says nothing about difficulty. The hardest parts to get right the first time were Smooth's.

**From Smooth:** the main loop and the way views are painted, the glass and the springs, hiding and restoring the Windows taskbar, the guard process, the pill in the bar that the island grew out of with its music card, Start and search, quick settings, the window switcher, calendar, weather, timer and to-dos, the first clipboard panel, tray icons, notifications, the updater, and the plan limits of coding tools.

**Built on top of it here:** the island on its own with notices and live activities, the registry of features and the settings that come from it, the three modes and the measuring of each feature, live wallpaper with its own process, desktop widgets, lyrics, the microphone key, the file shelf and sending to a phone,
live tiles with `hyaloctl` and the agents, more taskbar parts and styles, 16 surfaces, the hardening tests, and the installer that carries both programs in one file.

An honest sentence for an interview: *"Hyalo is a fork of an open-source shell called Smooth. The rendering and taskbar core come from there. I directed the work on top of it: about 60 percent of today's code is new since the fork, among it the feature registry, the live wallpaper
process, the widgets and the tile protocol. I can show you which part is which with git blame."* Say how you worked, too, if you are asked: which decisions were yours, how you checked the result, and which tools wrote code.
