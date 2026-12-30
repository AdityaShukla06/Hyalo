# What came from Smooth after the fork

Hyalo was forked from Smooth at `54532c464760`. Up to `a4284bf9e347` (28 December 2026) Smooth has 592 later commits. This is what was looked at: fixes for crashes, hangs, the taskbar, windows and memory.

Every fix has a commit of its own here, with the name of its author, the upstream commit and the pull request in the message. Two were joined because they change the same lines. Where our code had moved on, the fix was written again for it; the author of the idea is still named.

## Taken (79)

| upstream | what | author |
|---|---|---|
| 007c6fc | Read the brightness of a laptop screen for the power source in use (#532) | D666 |
| 06ed0ea | Send clicks to a tray icon the way it asked for (#701) | spartaque12 |
| 075b74c | Bring window previews back after a reset of the graphics device (#477) | Xiasts |
| 07d4f48 | Never write login codes to the disk | fursonek |
| 0832d9d | Refuse pictures that claim to be too big for the memory (#1156) | Stanislav |
| 087a12c | Keep repeating events to the months they name (#160) | Rudy Mizrahi Celekli |
| 08b8541 | Do not miss what is copied while the clipboard is busy (#984) | Catt |
| 08c175e | Put a limit on the files of other programs that are read | fursonek |
| 0c9656a | Ask Windows whether a window is minimised when its app is clicked (#738) | Yu Wen |
| 108e48e | Lose one entry of a list in the settings, not the whole list (#1197) | Sourabh |
| 10d3af4 | Slip no key in when Ctrl, Alt or Shift is held before Win (#705) | dxrk666 |
| 11e1151 | Look at power mode and brightness again after sleep and on the charger (#560) | D666 |
| 1421d4a | Keep an unclosed alarm from hiding the events after it (#1247) | Phạm Thanh Huy |
| 14a761e | Give the keyboard back when a menu of the bar closes (#1157) | feelvm |
| 15fa435 | Reserve the space of the bar once at the start (#431) | CosmologicalButter |
| 1a3abd5 | Put the islands back in place when the screen comes back on (#990) | sTim1312 |
| 1d6426e | Read calendar rules in any capitals (#1251) | Phạm Thanh Huy |
| 1f8b2cc | Give the bar its space once after the start, not many times | fursonek |
| 204f8c9 | Find the tray icons of programs that were there before Smooth (#627) | Tugay Acar |
| 22c9ad3 | Read backslashes in calendars one at a time (#163) | Rudy Mizrahi Celekli |
| 24c28c7 | Keep tray icons with a GUID and those with a number apart (#1261) | Phạm Thanh Huy |
| 2f6f4fc | Do not hold up Explorer while it starts its taskbar (#221) | Diza Dezire |
| 3461c34 | Sleep also on computers with Modern Standby | fursonek |
| 34add31 | Open Start only when Win was pressed alone (#581) | 9050nasser |
| 3ab5d1f | Ask apps to restore tray icons lost when Explorer restarts (#362) | Swetank Pritam |
| 3f98862 | Do not wait for a player that never answers | fursonek |
| 43513f9 | Paste once, also when Ctrl+V is pressed right after choosing (#943) | CosmologicalButter |
| 47e420d | Try again when Windows refuses the keyboard hook (#1164) | Stanislav |
| 481fbfb | Go backwards with Alt+Shift+Tab every time (#1301) | Hash |
| 4fabddb | Ask for the players again when Windows refuses | fursonek |
| 59c5b34 | Keep all the files of a large copy (#501) | aakashmutum |
| 5b6cebb | Do not mix up processes that get the same number (#264) | Gleb |
| 5e32677 | Count the weekdays of a yearly rule through the whole year (#1263) | Phạm Thanh Huy |
| 645170a | Do not cut uninstall commands at the wrong place (#219) | Gleb |
| 64f3134 | Hear Explorer also when Smooth runs as administrator (#736) | Yu Wen |
| 66da3fb | Only take the place of a copy that is ending (#626) | Mohammed Nasser |
| 69d73e8 | Hide the taskbar when Smooth starts before Explorer (#552) | Gaurav-Rajawat |
| 6abde57 | Let the guard put the taskbar back in full, whatever it finds (#878) | Istiak Ahamed |
| 6d23aa1 | Keep the arguments of a shortcut started as administrator (#509) | aakashmutum |
| 70764a4 | Put limits on calendars from the internet | fursonek |
| 7405df6 | Show the dates that were added to an event (#162) | Rudy Mizrahi Celekli |
| 753b13c | End each event of a calendar after its real length | fursonek |
| 77f1233 | Open our Start for a Win key that a remapping tool made from Alt (#1144) | olilllioli287 |
| 7a96443 | Ask Windows for the power mode away from the interface (#255) | BlackSoul1337 |
| 7c542f7 | Keep a file that was busy at the start (#1161) | feelvm |
| 8a4aa8a | Keep the Start menu of Windows closed under load (#546) | KST_Ghost |
| 8d7b8c4 | Ignore the bar behind an open menu (#285) | ulquiorra. |
| 941dd74 | Keep daily events to the days of the month their rule names (#872) | aakashmutum |
| 94c4c3a | Free what the clipboard could not take (#1517) | Archibaiti |
| 9601b04 | Get over a failed repaint (#667) | Najeeb Jarrar |
| 97db6fc | Keep cleared notifications from coming back (#310) | Francisco Sobral |
| 98c0b00 | Lose one entry of a file, not all of them (#1205) | Stanislav |
| 9c37613 | Close the gap at once when a window is closed in Alt+Tab (#598) | KST_Ghost |
| a4284bf | Leave volume keys with Ctrl, Shift or Alt to other programs (#1681) | fursonek |
| a95b203 | Keep calendars whole and up to date (#665) | Najeeb Jarrar |
| a9fb98d | Ask for missing tray icons when their panel is opened (#1612) | fursonek |
| ab95649 | Do not take the overlays of tools for programs in full screen (#1279) | e1car0 |
| ad20899 | Get along with other programs that hold back the Windows key (#449) | Shizhuo Liu |
| b1602cf | Make room for the bar when space is reserved for it (#482) | Xiasts |
| b3245de | Free the text of a drag that nobody takes over (#876) | Istiak Ahamed |
| bbd5d72 | Keep a damaged UTF-16 file before it is written again (#1240) | Phạm Thanh Huy |
| bbf24fe | Find the first or last day of a week that a rule asks for (#1250) | Phạm Thanh Huy |
| bfbf2df | Reserve the strip again when Explorer dropped it unheard (#725) | Kasım |
| c6a4622 | Leave the taskbar with Windows when Smooth keeps crashing (#1149) | Majd Mawas |
| d719744 | Let no notification open a search or a troubleshooter (#1635) | 23xjzjdfqif123175 |
| dbec88b | Find the events and time zones of a calendar in any capitals | fursonek |
| defa30b | Know a pinned tray icon again after its program was restarted (#1654) | fursonek |
| e33333f | Begin the weeks of a repeating event where its calendar does (#161) | Rudy Mizrahi Celekli |
| e5a47cd | Take a Win key sent by a program for a press | fursonek |
| ea18c20 | Do not let a slow page hold up the other limits (#1160) | Stanislav |
| ebd6d48 | Keep the first days of a calendar that is too full (#649) | Yash Rawalkar |
| f186e32 | Leave the stand-ins of file dialogs off the bar | fursonek |
| f2f1a97 | Give everyone who writes a file a temporary one of their own (#1270) | Phạm Thanh Huy |
| f541d76 | Leave out calendar times that do not exist (#1213) | Stanislav |
| fc0ea8b | Look at a bounded number of calendar entries | fursonek |
| fc9081f | Keep the bar while the menu of a tray icon is open | fursonek |
| fe24005 | Ask for tray icons again after Explorer was in front (#1194) | MihCWats |
| 988824b | Keep a preview until its window has really closed (#825) | Querido-Fue |
| 455cd02 | Start on a Windows without the Visual C++ runtime (#1122) | Pistoine |

## Fixes looked at and left (42)

**It would change how the Windows taskbar is hidden. Our own way is proven (killed with taskkill /F, the taskbar is back in under a second); changing it needs a day with the real taskbar hidden.**

- 6b860b7 Keep the Windows taskbar from flashing when Explorer shows it again (#1200)
- a29f031 Tell Explorer to hide its taskbar only if it does not already
- e1ae5e1 Keep the hidden taskbar a window that Windows sees
- c3b9654 Leave no gap beside a maximised Windows Terminal (#1601)
- e2298aa Take maximised windows along when the room for them changes

**About keys and the bar while a game is in front. Each needs games that refuse input to try it, and part of it builds on features we do not have.**

- 66d8544 Keep the Start menu of Windows closed while a game refuses our keys
- 2ff0799 Open our Start with Ctrl+Esc during a game too (#1177)
- 2b5db58 Slip a key in at the press of Win only where it is needed
- 5b43c62 Stay aside while the Start menu of Windows is open over a game (#483)
- 3e9755f Bring the bar back when Win+D shows the desktop over a game (#739)
- 3cbe9ab Bring the bar back with Win+D over a game
- 5f402e5 Leave the screen to games in exclusive full screen (#1392)
- 88d8122 Take clicks on the screens a game leaves free (#1201)
- d35e14c Show Store games in full screen on the bar, and let Alt+Tab leave them (#1579)
- 568b9fa Hide the bar where Lossless Scaling fills the screen (#1610)
- 5c4be14 Let Alt+Tab and the bar leave a small Store window on top (#1613)

**We solved the same thing in our own way already.**

- a32f6ac Read notifications only while something needs them
- f9b4318 Read notifications without asking Windows for the list (#779)
- c08614d Ask the disks only when something shows them (#268)
- a1352d7 Open the microphones only when they have something to say (#1303)
- 135e1dd Look less often when little can have changed (#668)
- 0572902 Write what the user keeps on a thread of its own (#669)
- 3211179 Keep only one copy of what follows a changed setting
- 9ace39d Close the preview with its last window (#257)

**Our windows are laid out differently (the island on its own), so the patch does not fit and the fault was not seen here.**

- f978e7e Keep the input window as small as the bar and its panels (#415)
- 6c0517b Cover no more of the screen than the bar needs (#1448)
- c80da6a Leave the bar where it is while a screenshot is taken (#1629)
- 1306bcf Redraw the live glass once a panel has closed (#1266)
- 4f3db7c Keep the glass from flashing when something opens above the bar (#1508)

**It needs something we do not have: a second Wi-Fi adapter to try it, or a feature that came later in Smooth.**

- 4498463 Join Wi-Fi with the right adapter and the right kind of security (#539)
- a309017 Keep a second attempt to join a network when the first one fails (#1159)
- 5897e1e Tell programs the size of their tray icon
- b493418 Leave a window with its app when the title fits two (#1600)
- 9a24c33 Do not mix up two Bluetooth devices of the same model (#1653)
- 23f4c4f Let an icon in the tray be clicked twice (#303)
- d14e063 Keep the panel with the rest of the apps on the screen (#1210)

**Looks, not a fault.**

- 81afc0a Keep the strips of a panel from sharing a pixel (#345)
- 92ed0aa Show the icon of a window whose program has none (#208)
- 47e7883 Light up the edge only when the pointer is there (#324)
- ef7fd8d Keep islands in place at a full load (#1404)

**Concerns the updater, which was switched off here at that time.**

- 6181dcf Fetch updates only from the address of the release (#1634)

**Only about the tests of Smooth; ours do not draw.**

- c365787 Keep the compositor loaded while the tests run

## Not looked at one by one

The other 471 commits are features, translations, looks, texts and work on the tests and the website of Smooth. They were left out on purpose.

To look again later: `git log --oneline 54532c464760..upstream/main -- crates`.
