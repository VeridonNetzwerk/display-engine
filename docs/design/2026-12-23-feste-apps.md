# Fixed Apps and Mouse Pointer on the Display

**Goal:** A program (e.g. Claude) sits fixed on the small display, starts with the PC and
can be operated with mouse and keyboard. Windows knows no additional screen for this,
so there is also no taskbar there.

**Approaches:** (a) virtual screen with a driver, (b) park a window at the screen edge and
mirror it. Chosen: (b), because Windows should not see the display as a screen and no
signed driver is needed.

## Procedure
- Entry "Program window" with switch "Pin" (`pinned`), launch command
  (`launch`) and edge for the mouse pointer (`edge`).
- `dock.rs`: The window gets the size of the display and sits in the bottom-right corner of the
  screen, one pixel protruding into it, nearly transparent and permeable for the mouse. Keeping it
  entirely outside makes Chromium programs (including Electron) stop drawing; that was tested.
- Old position and window style are stored as properties on the window itself. That way it can also be
  moved back after a crash (at start and shutdown of Display Engine).
- `cursor.rs`: If you press the mouse over the chosen edge, it goes onto the display. Movement, buttons
  and wheel are sent as messages to the window, a click gives it keyboard focus. Going back happens over the same edge.
- Safety: If the image source delivers nothing for 3 s, the mouse is released. In games
  (mouse captured or hidden) it does not switch.

## Limits
- Selection lists and right-click menus are often separate windows and are then missing on the display.
- Programs with a minimum size are shown scaled down.

