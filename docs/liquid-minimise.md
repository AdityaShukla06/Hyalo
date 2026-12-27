# Liquid minimise (T11): an option with limits

The idea: when a window is minimised, the picture of it pours into its button on the bar instead of the usual
shrink. Setting `bar.pour`, row T11. Spiked on 2026-12-27 with three tries, as prompt 10 asks; not good enough in
general, so it was then built only where it works (see the end).

## How it was built
- Notice: `EVENT_SYSTEM_MINIMIZESTART` through the out-of-context event hook the shell already has
  (`platform/wins.rs`). At that moment the window is already at -32000, so its last place has to be kept from earlier.
- Picture: one DWM thumbnail per strip (the shared-visual export `compose/thumbs.rs` uses), each with `rcSource` set to
  its own band of the window, on a click-through, topmost window with `WS_EX_NOREDIRECTIONBITMAP`.
- Movement: DirectComposition animations (cubic segments) for offset, scale and opacity. The compositor plays them;
  no frame loop. Laying out 40 strips took 1.6 to 4 ms. Frames stayed at a 7 ms median at 144 Hz.

## The three tries
1. **Blinds.** 32 strips falling with gravity, the bottom first, each narrowing and flattening. Ready 2 to 8 ms after the
   minimise. It looked like window blinds with gaps, not liquid.
2. **Funnel.** 40 strips that keep their height, so they stay joined. The funnel forms in 120 ms, then the whole window
   slides down it at one speed. Each strip's width (`(1-u)²`) and middle (a smoothstep bend towards the button) depend
   only on where it is. With Windows' own animation turned off for the window, this looked right: one joined shape that
   bends into the button, first movement about 4 ms after the minimise.
3. **Funnel on another program's window**, which is what users would see:
   - Windows' own minimise animation cannot be turned off for another program's window.
     `DwmSetWindowAttribute(DWMWA_TRANSITIONS_FORCEDISABLED)` returns `E_HANDLE` across processes. So a second copy of
     the window shrinks towards Windows' own button for 100 to 150 ms, next to and under the pour.
   - The minimise event from another process arrives 31 to 47 ms after it was raised (measured with the event's own
     time stamp, the hook thread waiting in `MsgWaitForMultipleObjects`). That is over the 20 ms budget for first movement.

## What would make it work, and why it is not done
- With "Animate windows when minimising and maximising" off in Windows (`SPI_GETANIMATION`, `iMinAnimate = 0`), the
  second copy goes away. Changing that setting for the user changes every program, so Hyalo must not do it by itself.
  An option would be to offer the pour only when that setting is already off, greyed out otherwise with the reason.
  That was not tried here, because it needs the setting changed on this computer.
- The lateness stays for the window's own minimise button. A minimise started from Hyalo's bar (a click on the active
  window's button) could start the pour before it calls `ShowWindow`, with no delay.
- An in-process hook would hear the minimise at once, but that means code injected into other programs (rule 5).

If someone picks this up again: start with the funnel (try 2), gated on `iMinAnimate = 0`, and only for minimises that
start on the bar.

## Built as an option (2026-12-27)
At the owner's request, the funnel (try 2) was built where it works, off by default:
- Only for a window put away by a click on its button on Hyalo's bar. The pour is handed to the compositor before
  `ShowWindowAsync`, so there is no delay and nothing is seen in between.
- Only while "Animate windows when minimising and maximising" is off in Windows. Otherwise the setting is greyed out
  and says why; Hyalo never changes that setting.
- Never with reduced motion. It works with the bar on every edge (strips become columns at a side).
- The paths are worked out in `crates/motion/src/pour.rs` (tested), played in `compose/thumbs.rs`, and taken away
  700 ms later. Nothing runs while it is off.
- Drill: `HYALO_TEST=1 hyalo --try --drill pour`. Its helper window turns Windows' animation off for itself, so the
  owner's Windows setting stays as it is. Measured: 32 to 40 strips handed over in 1.7 to 2.4 ms after the click,
  frame median 6.9 ms at 144 Hz, no thumbnail left after twenty pours each cut short by the next.
- Not tried: with the Windows setting itself switched off, and on a second screen.
