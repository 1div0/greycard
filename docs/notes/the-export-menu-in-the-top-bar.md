# The Export menu in the top bar (2026-12-15)

Exporting was previously accessible from the **Export...** button at the bottom
of the Develop panel, the frame context menu, and keyboard shortcuts. Moving
Export to a top-bar menu makes it reachable from any module (Library, Develop,
etc.) and for multi-image selections, adds quick JPEG and recent-preset exports,
and reclaims the footer height in the Develop panel.

## Removing the Develop panel button

The Develop panel's footer held a single button: **Export...**, which switched
to **Stop export** while an export was running. **Export...** is now the first
item in the top-bar menu, and running exports can still be stopped via the
bottom job card, the jobs popover, or Escape (all wired to `export-stop`).
Removing the footer gives the Develop adjustments list that vertical space back.

## Menu kit additions (`PopMenu`)

The jobs and update popovers are simple `PopupWindow`s with clickable rows and
no keyboard navigation. The Export menu has up to eight rows plus a submenu, so
it uses `PopMenu` (§907) like Help, gaining keyboard navigation, scrolling in
short windows, and submenus. Four reusable additions were added to `kit/menu.slint`:

- **`PopMenu.popover`**: applies the top bar's popover styling (`Theme.raised`,
  larger corner radius, wider drop shadow).
- **`PopMenu.menu-width`**: sets a fixed card width so long preset subtitles
  elide instead of stretching the menu across the window.
- **Two-line `PopItem`**: setting `detail` (subtitle text) or `place` (a folder
  destination rendered next to a folder icon) switches the row to a 42 px
  two-line layout with `overflow: elide` and `min-width: 0px`. `icon-size`
  controls the row icon size, and `code` exposes a stable `accessible-id` for
  tests.
- **`PopHead`**: non-interactive section heading or menu title (`title: true`).
  Because `MenuSizes.is-asked` only bridges up to two separators, `PopHead`
  forwards focus queries from its far edge so arrow keys skip headings cleanly.

`PopSub` gained `roomy` (30 px height and matching insets for two-line menus),
`sub-width`, `popover` (forwarded to its child `PopMenu`), and `code`.

`StripIcon` gained `enabled` (dims the icon to `Theme.text-muted` at 60% opacity
and ignores clicks while keeping the hover card) and `expandable` (exposes
`accessible-expandable` / `accessible-expanded` for menu buttons with
`checkable: false`).

## Button enablement

`TopBar.export-enabled` binds directly to `can-export()`, the same guard used by
`Ctrl+Shift+E` (a frame is selected, not culling, dialog closed, no develop
running, no export or queue run active). Sharing one guard keeps the button,
shortcuts, and context menu in sync. If `export-enabled` becomes `false` while
the menu is open, the menu closes automatically.

## Populating rows on open

`ExportMenuState.opening` fires just before the popup opens, and Rust populates
all rows in `panel::export_menu::show`. Nothing needs to stay synced while the
menu is closed because the popup grabs pointer and keyboard focus while open.

Menu rows, shortcut labels, and quick/preset pick callbacks live in the
`ExportMenuState` global (`stores/export-menu.slint`), shared directly between
Rust and `TopBar` instead of passing through `App`. `App` only passes what it
owns: `can-export()`, the selection count, and the handlers for the built-in
commands.

- **Export...** and **Export with the last settings** dispatch in `app.slint` to
  `export-asked()` and `export-again()` (the same functions bound to
  `Ctrl+Shift+E` and `Ctrl+E`). Their shortcut hints read `keys::bound_now` so
  user rebindings appear automatically.
- Each row type has its own callback (`export-dialog-picked`,
  `export-last-picked`, `export-quick-picked(id)`, and
  `export-preset-picked(name)`), so a preset named `"dialog"` or `"last"`
  cannot trigger a built-in command. Preset rows also prefix their
  `accessible-id` (`code`) with `preset:` to keep test/accessibility IDs
  disjoint.
- **Export with the last settings** is hidden until `deliver::exported_before`
  is true (before that, `Ctrl+E` opens the dialog). Its subtitle shows the
  dialog's active preset name when unedited, or the dialog's format and size,
  followed by the destination folder's leaf name (or subfolder).

## Exporting without modifying the dialog

`Ctrl+E` reads the Export dialog's live fields (`read_sheet(app)`), and Cancel
preserves any unsaved edits. Menu exports must not overwrite those fields.

`export_gathered` now accepts a `With` parameter:

- `With::Dialog`: reads the dialog's live fields, active preset, and folder.
- `With::Menu { menu, folder }`: uses a `MenuSheet` (`Sheet` + optional preset
  name) and the folder chosen in the picker, without reading or modifying the
  dialog's fields.

`export_gathered` unpacks `With` once up front into an optional `MenuSheet` and
optional folder override. `refuse` takes `Option<&MenuSheet>` directly, so a
post-chooser folder validation failure reuses the same `MenuSheet` without
cloning or reconstructing it.

Both paths share validation, naming, overwrite handling, and `start_or_ask`.
Menu exports differ in three ways:

1. **Folder chooser first**: if the sheet has no subfolder, the menu opens
   `ask_folder` starting at `sheet_folder` before loading sidecars. On confirm,
   `remember_export_last_folder` updates the remembered folder (the only shared
   state a menu export changes). Unlike the dialog's **Choose...** button, this
   does not clear a typed Subfolder field in the dialog. Sheets with a subfolder
   export immediately next to each original without opening the chooser.
2. **Snapshot of selection**: the active frame and selection are captured when
   the menu item is clicked so changes while the chooser is open cannot alter
   which frames export.
3. **Does not set `exported`**: `remember_exported` stays untouched by menu
   exports because the dialog's own settings have not been exported.

## Validation and error handling

`deliver::sheet_problem` consolidates the three pre-export checks: empty
watermark text, missing/unreadable ICC profile (`space.check()`), and invalid
subfolder path. Menu exports run `sheet_problem` before opening the folder
chooser so the user is not prompted for a folder for an invalid preset. Folder
validation (`check_folder`) runs after a folder is chosen.

If any check fails, nothing is written and `deliver::refuse` loads the menu's
sheet and preset into the Export dialog, opens the dialog, and shows the error
on the status bar so the user can fix it. Unlike the dialog's own path, a folder
check failure from the menu opens the dialog instead of immediately reopening
the chooser.

Filename collisions follow `start_or_ask` and the sheet's `If it exists` rule:
quick exports use `Sheet::default()` (`Number`), which appends a numeric suffix
without prompting; presets with `Overwrite` or `Overwrite if changed` open the
overwrite confirmation sheet.

## Recent presets

`Settings.export_recent_presets` stores up to 10 recently used preset names,
most recent first. A preset is moved to the front (deduplicated
case-insensitively) when a direct export under that preset actually starts from
either the menu or the dialog (not when validation or overwrite confirmation
aborts it). The list is persisted immediately and preserved across settings
saves (`startup::merged`).

`export_menu::listed` splits presets into up to 3 top-level rows (recent valid
presets first, padded alphabetically) and the remainder sorted alphabetically
under **More presets**. Deleted presets are filtered out on read
(`export_menu::pruned`).

## Copy and defaults

- Subtitles format as `{format}, quality {q} · {size}` (with original size
  written as `Full size`), appending non-sRGB color space, `Watermark`, and
  `Border` when enabled, and the subfolder after a folder icon when set.
- The menu title reuses the Export dialog's title string via `.to-uppercase()`.
- Quick exports (`Small JPEG` at 2048 px long edge and `Full-size JPEG`) are
  fixed `Sheet::default()` variants, not built-in presets.
- The existing label "Export with the last settings" is kept unchanged.
- Chooser-triggering rows omit trailing ellipses.
- Queueing remains in the Export dialog.

## Tests

- `export_menu::tests`: quick export sheets, subtitle formatting, preset
  ordering and overflow, recent-list deduplication and pruning.
- `panel::export_menu::tests`: button enablement and expanded state, menu rows
  and headings per state, shortcut rebinding display, preset names colliding
  with built-in IDs (`"dialog"`, `"last"`), quick exports leaving dialog fields
  and `exported` untouched, canceled chooser exporting nothing, subfolder
  presets exporting immediately, recent-list updates (and non-updates on
  refusal), validation failures opening the dialog, keyboard navigation over
  headings and into **More presets**, and scrolling in a 260 px window.
