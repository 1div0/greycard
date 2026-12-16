# §926. The filmstrip bar

The filmstrip has a 34 px header bar along its top (`StripBar` in `panel/strip-bar.slint`) that hides and shows with the strip. Together they reserve `strip-room` at the bottom of the window, increasing the window's minimum height by 34 px.

## Layout and controls

- **Left (source and status):** The source menu shows the active folder, root, or collection and lists **All photographs**, collections, recent folders, and **Clear recent folders**, using the same callbacks as the left pane so the strip and grid stay in sync. Beside it are the photo count (or `N of M photos` while a filter is active), the selection count when multiple frames are selected, and the hovered thumbnail's filename (falling back to the active photo's filename). Both the source button and status text elide before reaching the centered marks group.
- **Center (selection marks):** Flags (Picked, Unflagged, Rejected), five stars, and five color labels show the marks shared by the current selection (mixed values appear unset). Clicking applies the mark to all selected frames through `menu_change` and `meta_on_selection` over `chosen_frames`, sharing the undo, history, and sidecar-write path with keyboard shortcuts. Clicking the current shared rating clears it; clicking a shared color label toggles it off. Shared values are read from the strip's thumbnail rows so frames whose sidecars have not finished loading still count.
  - **Hover reveal:** The marks group is hidden by default and fades in over 200 ms (`Motion.glide`) while the pointer is over the filmstrip bar or thumbnails, staying visible while a button is held or the marks popover is open. When hidden, it keeps its layout slot and ignores pointer clicks while remaining activatable via accessibility. `window_events` tracks pointer bounds against `strip-area-*` and updates `StripMarks.pointer-in` (zeroed when hidden, in the lightbox, or under a modal sheet, and cleared on focus loss).
  - **Compact mode:** When the bar is too narrow for the full marks group plus the left text (capped at 360 px per side via `left-text-cap`), the inline controls collapse to a single **Marks** button that opens a popover above the bar. The popover stays open while setting multiple marks in sequence.
- **Right (filter and hide):** When no filter is active, a filter icon button opens a popover with rating (`>=` / `=`), flags with counts, No label and color labels, saved filters, and Clear, backed by the shared `FilterState`. While a filter is active, the button becomes a pill summarizing up to three active criteria groups (or the exact saved filter name) with an `×` to clear; below 640 px of bar width, it shows the active group count instead. `strip_bar::summary` computes the pill model in Rust.
- **Hide button, bottom handle, and queue view:** The rightmost button hides the filmstrip (`strip-hidden` + `panes-by-hand`, matching `F6`), replacing the old floating collapse arrow over the viewport. When hidden, a 14 px `EdgeStrip` (`bottom-strip`, reserving `edge-b`) appears along the bottom edge to restore it without overlapping the viewport. It stays while `Tab` has the panels away, so the strip can be brought back alone, and the lightbox hides it. In read-only export queue view (`queue-view`), the source menu, marks, and filter are hidden while keeping the count, filename, and hide button.

## Filmstrip under Library's grid

Library's grid and right sidebar stop above the filmstrip bar so the filmstrip stays available in Library as in Develop. `F6`, `Tab`, the strip's top resize handle, and the bottom expand strip work over the grid as in the Loupe; the lightbox still hides the strip. While the grid is open, the grid drives thumbnail sizing, ordering, and neighbor prefetching so the strip and grid do not compete for the worker.

## Disabling mouse-drag panning

`Filmstrip`'s flickable sets `mouse-drag-pan-enabled: false` so clicking a thumbnail always selects it rather than starting a drag pan. Mouse wheel, trackpad, scrollbar, and touch panning continue to work.

## Menus opened from a popover

The filter popover hosts the saved filters dropdown (`PopMenu`). Because Slint reports `absolute-position` relative to the enclosing popup rather than the main window, `MenuState.opening` now queries the topmost non-tooltip popup's window origin via `i-slint-core`'s `PopupWindowLocation::ChildWindow` and passes it to Slint (`MenuState.under-x`, `under-y`). `PopMenu` offsets root menus by that origin while leaving submenus at `0` (their rows already live in a full-window menu popup). This moves `i-slint-core` from `dev-dependencies` to `dependencies` at Slint's pinned version.
