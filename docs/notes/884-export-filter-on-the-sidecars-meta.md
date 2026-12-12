# §884. `greycard export --filter`, on the sidecar's meta

Exporting a shoot's picks from the command line took `greycard
library list flag:pick --paths` piped through `xargs` into `greycard
export`: a shell that has both, and a library with the shoot under a
root. With an archive root beside it, the list also holds the
archive's copy of every pick, so a `grep` on the shoot's folder name
exported each pick twice.

**The flag.** `--filter 'TERMS'` takes the filter bar's text, parsed by
`Filter::parse`, as the bar parses it, and quoted as one argument:
one term an argument, as `library list` takes them, cannot say where
the terms end and the paths begin. Every term must be one
`Term::is_meta` answers, so `Term::on_meta` decides it from the
frame's sidecar alone: rating, flag, label, name, keyword, kind, and a
bare word. A term only the index answers (`camera:`, `iso`, `date`,
`focus`, ...) is refused by name before a frame is read, since an
export reads no index and would otherwise pass every frame or none.
Those can come later for a folder under a root.

**The set.** The filter goes first in `headless::plan`, on the meta
the loop already reads, and a frame it leaves out is pushed onto
`Plan::filtered` and not asked about its version. A file named on its
own is left out like any other, unlike a file without the version
`--version-name` names (see "`--all` with `--version-name` leaves out
the frames without it"): leaving frames out is the filter's job, and
the filter bar hides a frame however it came to be there. Only the
count says so on the last line (`, 57 frames left out by the
filter`); a line each, as the version's skip has, would be most of a
shoot. Each is at info in the log. A filter no frame passes stops the
run (`none of the 65 frames passes the filter 'flag:reject'`), as a
version no frame has does, and with both the reason names both.

**The exit code.** A run the filter left frames out of still exits 0:
leaving them out is what was asked, unlike a folder's frames left out
without a version, which exits 2 as `LEFT_OUT` (see the note on
`--all` with `--version-name`). `Plan::filtered` is not counted into
`Finished::code`.

**An unreadable sidecar** reads as the meta of none: no flag, no
stars. A pick whose `.gcd` was cut short would fail `flag:pick` and be
left out with a success, and a reject would pass `flag!=reject`,
`rating<3` or `label:none` and be written. So under `--filter` any
frame whose sidecar did not read stops the run, whichever way the
filter would have gone, as one without the version does for
`--version-name`.

**What is refused before a frame is read.** `missing:` is answered by
`on_meta` (a frame on screen is not missing) but is about the index's
rows, and every frame an export lists is there, so it is refused with
the index terms. `--no-sidecars` reads no sidecar, so every frame
would fail and the run would blame the filter: the pair is refused. A
folder without `--all` opens one frame of it (the last open, else the
first), so the filter would test that one and not the folder:
`--filter` on a folder asks for `--all`. Files named one by one need
no `--all`.

**With `--version-name`.** The filter picks frames and
`--version-name` picks which edit of each is written. A version shares
its frame's rating, flag, label, keywords and turn, so a filter cannot
tell a frame's versions apart, and the name stays a flag of its own
rather than a term.

**The editor's `--export`** takes no `--filter`: it gives way to
`greycard export`, as it takes no `--author`.

Tests: `headless::tests::a_filter_keeps_the_frames_whose_meta_passes_it`
(a flag, two terms together, the filter before the version, a file
named on its own, an index term and `missing` refused, an unreadable
sidecar under four filters, `--no-sidecars`, a folder without `--all`,
a filter nothing passes).
