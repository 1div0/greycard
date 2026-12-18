# §939. The side panels

This note records the design choices for the side panel header, section header `+` menus, banded sections, the left edge handle, and the photo info card.

## Left panel head

- **Module header (`SideHead`):** A 36 px header at the top of the left panel displays the active module name (**LIBRARY** or **DEVELOP**) with action buttons on the right. Because the left panel shows different sections per module, the header identifies which set is active at a glance.
- **Hide panel button:** An open left panel collapses from its header (`left-collapse`), setting `left-hidden` and calling `panes-by-hand` (the same path as `F7`). Keeping the control in the panel header avoids overlapping the viewport.
- **Open folder icon in Library:** The full-width **Open folder...** button becomes a folder icon (`left-open`) next to Hide panel in Library. Develop omits it because Develop edits the currently open folder and uses the filmstrip bar's source menu to switch folders.

## Section headers and `+` menus

- **One `+` button per header:** `Section` accepts `adds: [SectionAdd]` (`text`, `key`, `enabled`) and renders a `+` button on the right of the header that opens a `PopMenu`. Choosing an entry emits `add-chosen(key)`.
  - ROOTS: **Add this folder**, **Add a root...**
  - COLLECTIONS: **New collection...**
  - SNAPSHOTS: **Take snapshot**
  - PRESETS: **Import preset...**, **Save current settings as preset...**, **Sync...**
- **Header placement:** Footer buttons scrolled out of sight on long lists and disappeared when a section was collapsed. Placing them in the header keeps them in a consistent spot even when collapsed, leaves the body for list rows, and avoids wrapping three buttons under PRESETS in a narrow pane.
- **Empty-list links (`EmptyLink`):** When ROOTS or COLLECTIONS is empty, an accent-colored link (**Add a root...** or **New collection...**) appears below the empty note and triggers the same action as the `+` menu.
- **Section header icons removed:** `Section` no longer renders an icon between the chevron and title. With header bands and `+` buttons, the extra icon duplicated the title. The `icon` property and its 40 assignments are removed across the panel files while keeping the SVG assets in place.

## FOLDERS and recent folders

- **FOLDERS in Library only:** `panel/order.rs` removes `folders` from Develop's section list, and the slot is hidden with zero height in Develop rather than destroyed so the tree preserves its scroll position when returning to Library.
- **Recent folders in the filmstrip bar:** The inline folder name and **Recently opened** popup (`FolderName` and `RecentMenu`) are removed from the left pane. The filmstrip bar's source menu now serves as the single place to view the open folder and pick recent folders across both modules. Missing or unreachable folders still report their error on the status line when selected.

## Hidden left panel handle

- **Edge strip instead of floating arrow:** When the left panel is hidden, `left-handle` renders a 14 px `EdgeStrip` (`Theme.edge-handle`) to the right of the module strip, running from the top bar down to the filmstrip. `edge-l` includes this width so the viewport and grid start beside it instead of underneath a floating arrow that had to dodge crop handles.
- **Filmstrip alignment (`foot-l`):** Because the left handle stops above the filmstrip, the filmstrip and bottom edge strip align to `foot-l` (the module strip edge) while the main body aligns to `edge-l`.
- **Tab and lightbox:** The handle stays visible when `Tab` hides the panels so the left panel can be restored individually, matching the bottom filmstrip handle. Lightbox mode hides both.
- **Removed `quiet_arrows` setting:** **Hide panel arrows until hovered** (`quiet_arrows`) controlled the floating viewport arrows. Because no arrows remain, the switch, its property, and `EdgeArrow` are removed. Unknown fields are ignored during JSON deserialization, so existing settings files with `quiet_arrows` still load cleanly and drop the field on the next save (`a_file_with_the_arrows_switch_still_reads`).

## Banded sections

- **Band, body, and divider:** Each section header is a 28 px borderless band (`Theme.section-head`, `Theme.head`, lightening to `Theme.head-hover` on hover). An open body sits on `Theme.section-body` with no box border. A shared 1 px `Theme.section-divider` line separates sections whether open or collapsed.
- **Header controls:** Reset, text action, and `+` buttons use `head-control` and `head-control-pressed` so they remain legible on both resting and hovered bands.
- **Full-bleed alignment:** Sections run flush to the left and top edges of both panels. The right panel keeps its right margin for the scroll bar, and the left pane's scroll bar overlays the sections' right padding. Scopes and photo cards keep their own horizontal padding.
- **Scroll divider under scopes:** `head-rule` is a 1 px divider under the right panel head that fades in over `Motion.fade` when sections scroll beneath it. The Masks tab draws its own divider below the mask list.
- **Left pane border:** The 1 px right border of the left pane is drawn after the sections so it spans the full panel height over the header bands.

## Photo info card

- **Library Loupe card:** `loupe-card` places `PhotoCard` at the top of Library's Loupe right panel above VIEW and METADATA, matching the grid's Info sidebar.
- **`PanelHead.card`:** Binding `card: shown-tab != "Cull"` hides the duplicate filename and shot lines in `PanelHead` while keeping scopes and head controls intact.
- **Single-line card in Develop:** `ExpandCard` and `PhotoCard` accept `one-line`. In Develop's Info tab, the collapsed card shows centered exposure (or a muted filename fallback when exposure is absent) and expands to show the filename, camera/lens, dimensions, capture time, and paired JPEG. Grid and Loupe keep the two-line layout.
- **Persisted state:** All three cards share `info-expanded`. Toggling any card fires `info-toggled`, and `prefs::info_toggled` persists `info_expanded` to settings (omitted when false so older settings files default to collapsed).
