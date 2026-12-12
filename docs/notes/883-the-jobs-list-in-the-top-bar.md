# §883. The jobs list in the top bar

Long work reported wherever it was started: an export on its card at
the window's foot, an import under the left pane's Import button, a
catalog's write on its sheet, camera match on its sheet, a merge and a
model download on the status line, the index's passes nowhere at all.
With two at once there was no one place that said what was running.

**One list.** `jobs::Jobs`, on the window's thread in `st.work.jobs`,
holds a row a job: its name, the line under it, `done` of `total`, and
where it stands (running, stopping, done, failed, stopped). A producer
starts a job, says how far it has got, and finishes it; after each
change the list is shown to the window as `JobRow`s. The producers:

| Work | Row's name | Progress | Stop |
|---|---|---|---|
| An export's set | Export 12 frames to Exports | frames | the export's own |
| A card's import | Import 214 frames | frames | the import's own |
| A Lightroom catalog's write | Import a Lightroom catalog | the three steps, a third each | none: it runs to its end |
| A merge | Merge 3 frames to HDR | none | none; waits its turn |
| Camera match | Fit this camera's look | the sheet's bar | the sheet's own |
| A backup or bring-back | Back up 40 frames to nas | bytes | the copy's own Cancel |
| A model download | Download Sky | percent, none until its first bytes | none |
| A root's index pass | Index 2026 | none | none |
| The open folder's index pass | Index Shoot | files | none |

The list belongs to `greycard-ui`: a job is something the window
shows, and each kind keeps its own state and its own Stop. A row's
Stop calls that Stop (`app.invoke_export_stop`, `import_stop`,
`match_cancel`, `archive_cancel`), so stopping from the list and from
the work's own button are one path. Work that runs to its end has no
Stop on its row.

**How a row ends.** Done and stopped rows stay `LINGER` (3 s) so the
end is seen, then go by themselves. A turn that finds the state
borrowed tries again 100 ms later, so a row does not wait for some
other job's change to go. A failed row (an export with a frame that
did not go, an import with a folder it could not read, a download
that did not come) stays, red, until its × dismisses it.

A model download's row begins when the download is asked for, not
with its first bytes, so a download that fails before any arrive
still ends failed on the list. Until its first bytes it has no
total and turns; then it goes by percent.

**The button.** At the top bar's right, before the update and Help:
what the first job running is doing in a word or two ("Exporting"),
then quieter how many more run, wait, or failed ("+1 · 2 pending · 1 failed"),
then the ring. When nothing is running, a failure leads ("1 failed")
and turns the ring red. The ring is last so that in the right-aligned
bar it stays put while the words change. With no jobs there is no
button. A click opens the list under the bar's right end.

A ring alone, in a strip too narrow for words, would need a count
badge on it. The top bar has the room, and the words say the count
("+1", "2 pending", "1 failed"), so there is no badge.

**The ring.** A full turn is all the running work done, averaged
across each running job's own share so jobs with different units
(frames, thousandths, percent, files) contribute equally. The track
and the arc are both `Path`s on one circle (a 20-unit view box,
radius 9, 1 px in). A track drawn as the Rectangle's 2 px border and
an arc drawn as a path round to different pixels at a fractional
scale, so the arc sat a pixel off its track.

**Work that cannot say how far it is.** A root's pass walks the tree
as it finds it, so it has no total; counting first would be a second
walk, slow over a share, and stale once the watcher adds a folder. A
merge and a root's pass have `total` 0, and their row's `progress` is
below 0. A running row with no progress slides a third of its track
across it every 1.4 s; a row waiting its turn keeps an empty track.
The ring turns its quarter arc once a second while every running job
cannot say (`jobs-share` below 0). Both read `animation-tick()` only
while they move, so nothing asks for frames otherwise.

**Work that waits its turn.** The indexer takes the launch's root
passes one at a time, in order, and the merges run one at a time, in
the order asked. Each is a row, and every one behind an unfinished one
of its own line is shown waiting (`JobRow.waiting`): in the list's
secondary text, with an empty track, counted as pending rather than
running. When the one ahead ends, is skipped, fails, or is removed,
its row closes and the next shows running.

**The open folder's pass.** Its row begins with its first progress
and is named by what it is over: the folder's name, or "3 folders"
(`views.index_of`). A pass dropped by the generation before its end,
skipped, or ended by an index failure closes its row rather than
staying stuck spinning.

**What stays where it was.** The export card and the archive card at
the window's foot stay. A queue's run says its progress across the
whole run on the export card, and the card's Stop works while the run
looks for the next set's files, between sets; per-set rows cannot say
either yet. The card is also drawn in the lightbox and with the panes
put away, where the top bar is not. The left pane's Import button and
its lines under it stay too: the button is the way into an import,
and nothing else in the window offers it yet. The status line says
what it said before.

Tests: `jobs/tests.rs` for the list, its words, its linger, in-place
model updates, averaged progress, and dismiss;
`an_export_is_a_job_whose_stop_is_the_exports`,
`a_failed_frame_makes_the_export_job_fail_until_dismissed`, and
`a_rows_stop_is_its_works_own_and_a_catalog_has_none` in
`deliver/tests.rs`; `a_dropped_folder_pass_leaves_the_jobs_list` in
`library/tests.rs`; `merges_behind_the_one_in_hand_wait` in
`jobs/tests.rs`;
`a_download_failed_before_any_bytes_ends_failed` in `models.rs`; a
row each in the merge, camera match, archive, import, model, and
Lightroom tests.
