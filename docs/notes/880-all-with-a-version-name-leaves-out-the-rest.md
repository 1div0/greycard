# §880. `--all` with `--version-name` leaves out the frames without it

Issue 548. A version named for one use, such as `IG` for a 4:5 crop,
is on some frames of a shoot and not the rest. `greycard export --all
--version-name IG <shoot> <out>/` stopped before writing anything at
the first frame without it, so exporting those frames took a script
that read the sidecars for the name and passed the files one by one,
and that script was bash.

**What this changes.** §376 kept the stop on purpose when it added
`--all`: "a frame with no version `--version-name` names still stops
the run before anything is written, as with `--also`." That fits a
version every frame of a folder has. It does not fit a version kept
for some frames only, where the stop makes `--all` unusable with
`--version-name`, so this section turns it into a skip for the frames
a folder brought in. `--also` rows are not brought in by `--all`, and
keep §376's stop.

**The rule.** With `--all`, the set is the frames that have the
version. A frame a folder brought in without it is left out: one line
on stderr names it (`b.RAF: no version named IG, left out`), and the
run's last line counts them (`, 3 frames left out with no version
named IG`). The run exits 2, `LEFT_OUT`, the code for a run that
wrote every frame it could but not all a script might expect, as one
written without a look its edit names does: nothing failed, and a
script can still tell the set was smaller than the folder.
`Finished::no_version` carries the count to `Finished::code`.

**What still stops.** A file named on its own was asked for by name,
with `--all` beside a folder as without it, and still stops the run
with the file named, exit 1. The files named are taken through the
same listing as the set and compared canonicalized, so a sidecar named
(`b.dng.gcd`) stands for its frame and `shoot/../shoot/b.dng` is
`shoot/b.dng`. A frame whose sidecar can't be read has no versions to
look in, which is not the same as having none, so it stops the run
too, `--all` or not, rather than drop a frame that may have it. A
folder none of whose frames has the version stops it too (`none of the
40 frames has a version named Cool`), so a misspelled name is not a
quiet export of nothing.

**Where.** `headless::plan`, at the version lookup: the frames of the
paths named that are files are kept as `named_alone`, a frame not
among them is pushed onto `Plan::no_version` and the loop goes on.
`run_on` adds the count to the last line, under the name the set's
frames carry.

Tests: `headless::tests::all_with_a_version_named_leaves_out_the_frames_without_it`
(the set, the count on the line, exit 2, a file named beside the
folder three ways, a sidecar that won't read, the folder with none)
and `headless::tests::the_exit_code_tells_written_from_left_out_from_failed`.
