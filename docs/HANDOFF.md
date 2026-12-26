# Handoff: prompt 06 (notices, live activities, notifications)

The full prompt text is in prompts/ (06). Rows: I9–I17, I22, P1–P5, P11, C4. The layout rule is CLAUDE.md rule 13: notices show only in the top island.

## Done
- `crates/core/src/notices.rs`, the one queue (section 1), with 37 tests.
  - `Kind` (12 kinds), each with a `priority`, a `length` (P2 for messages, clamped 2–20 s) and a `patience`, which is how long it may wait before it is dropped.
  - Rules:
    - A higher priority interrupts. The interrupted one comes back with the time it had left, unless it was only for now, like a song.
    - The same kind and the same thing joins. All volume steps are one notice; brightness is joined per screen; messages are joined per chat key and counted within `join_ms`.
    - The newest of a kind replaces the one waiting.
    - `hold` keeps a notice while the pointer rests on it, plus 1.5 s after the pointer leaves.
    - `quiet` (do not disturb or focus) silences all but alarms, and `hush()` clears what is already there.
    - C4 is `Rules.longer`, which doubles every time.
  - `next_wake()` gives the one moment to set a timer for. It returns None when nothing will change by itself. Never poll.
  - Also in that file:
    - `unfinished(name)` and `finished_name(name)` for downloads.
    - `downloads_line(sizes)`, which reports progress only when every total is known.
    - `lock_on(GetKeyState)`.
    - `ago(secs)` and `ago_changes_in(secs)`, so P5 repaints exactly when the text changes, and only while it is seen.
- It is NOT wired into the shell yet. `State::pill()` (crates/shell/src/state.rs, around line 743) still picks the pill in this order: Volume > Shot/Toast > Code > Timer > playing Media > Next event > Agents > Media > Idle.

## Next, in order
1. **Wire the queue.**
   - The shell gets one `notices::Queue` in `State`.
   - Every source calls `push`.
   - One timer is set to `next_wake()`.
   - `pill()` shows `queue.showing` first.
   - Hover on the island calls `hold`.
2. **Settings** in features.rs:
   - One switch per kind, with title and description.
   - The P2 length slider and C4.
   - Per app: what a message shows (sender and message, sender only, or "New message").
   - The two battery limits (I12).
   - The I17 list.
   - "Keep the list over a restart" (P4).
3. **Sources.** Most of them exist:
   - I9 volume: platform audio already sends changes. Make sure changes made by other programs also arrive. The endpoint volume callback fires for every change.
   - I10 Windows pop-ups for volume and brightness:
     - Find the window by its class or name, and hide it with ShowWindow. No injection.
     - Bring it back when the setting is switched off, on exit, and from the guard process.
     - If this Windows build makes it unreliable, say so in the setting's description.
   - I11 brightness: power.rs has `Screen` and `brightness()`. Add the WMI `WmiMonitorBrightnessEvent` subscription (root\wmi), an event, not polling. External screens have no WMI event; say that in the setting.
   - I12 and I22: `Ev::Power` exists, and `Battery` is in power.rs. Use the time left only when Windows knows it; hide it while unknown.
   - I13 Bluetooth: net.rs has `Bluetooth` and `paired()`. Use a `DeviceWatcher` only while the feature is on.
   - I14 lock keys: platform/keys.rs has the hook. On VK_CAPITAL, VK_NUMLOCK or VK_SCROLL key-up, read `GetKeyState` and pass it to `lock_on`.
   - P11: there is already a "Copied" text. Use the clipboard listener (AddClipboardFormatListener) and never read the content.
   - I15 downloads:
     - The folder is `SHGetKnownFolderPath(FOLDERID_Downloads)`, which follows a moved folder.
     - Watch it with `ReadDirectoryChangesW` on a thread that exists only while the feature is on.
     - A notice appears only for a file that first appeared with an unfinished name. A file that simply appears causes none.
     - Read only sizes, never the contents.
     - When it is finished, offer open, show in folder and drag.
   - I16 and I17 dot: platform/privacy.rs has `InUse` and `watch()` for the microphone and camera.
     - Check whether CapabilityAccessManager\ConsentStore has `graphicsCaptureProgrammatic` or `graphicsCaptureWithoutBorder` with LastUsedTimeStart/Stop. If it does, add screen capture; if not, say it cannot be seen.
     - Give each use a different colour and shape. Hovering says which app and since when.
4. **Notifications.**
   - What exists: platform/notify.rs (`Note`, `Event`, `Cmd`, `start()`) and core/toast.rs (`lines`, `face`, `link`).
   - P1: the click opens `link` when the program gives one.
   - P3: a button that opens `ms-settings:notifications`, with one line explaining what to switch off.
   - P4: the last 24 notices in a tab, grouped by app, with dismiss, dismiss all and mute this app. It is saved only if the user switches that on.
   - Chat grouping: the key is app + sender/chat.
5. **WhatsApp check (extra).** Send a real message on this PC and write down what UserNotificationListener gives: sender, text, picture, and whether there is a launch argument that opens the exact chat. Report it honestly.
6. **Gate.**
   - 100 notifications in a second: the island stays calm, the tab keeps all of them, memory stays flat.
   - Idle with everything on: CPU at baseline and no new polling timer.
   - A picture of each notice in the top island, side and bar, dark and light (`--render`).
   - The Windows pop-ups come back after exit.
   - Tick the rows in prompts/PARITY.md, and in the outer copy too.

## Open problems
- None yet in the queue. One choice to review: an interrupted Feedback notice (volume) is put back to wait, but its patience is 0.5 s, so it is usually dropped. That is intended.
- NotchPixel was stopped at the user's request in the last session. The user must restart it themselves.
