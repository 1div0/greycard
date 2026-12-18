# §950. Roots never walked go first

Issue 389. A launch re-walks every root for what changed while the
editor was closed. Over a large share that took hours from the top, and
a root added after it waited behind it, empty, the whole time.

**A root no walk has read whole goes ahead of the re-walks.** Its walk
is queued ahead of the launch's and the timer's re-walks and of a root
back from being away, and behind the roots like it asked for before it,
so new roots are walked in the order they were added. The watcher's
passes stay ahead of all of them.

**A mark says a root was walked, not its rows.** The first try asked
whether the index held rows under the root. It does long before the
walk is done: a folder opened under a root writes its rows at once, so
a root still being read counted as walked at the next launch. Now a
walk that runs to its end writes a `walked_whole` name for the root in
the library's `meta`, read by the root's exact path. A walk cut short
by a quit leaves none, and the root goes first again.

- **A library from before the marks** is seeded once, at the first
  launch: each root with rows is marked walked, so its walks keep the
  order they had. A second `meta` name says the seed ran; no schema
  step is needed. A root asked for as never walked in that same session
  is left out of the seed.
- **A root taken out and added again** loses its mark and is walked as
  one never walked. Its rows stay, so nothing is read twice.
- **A root back from being away** is walked behind the roots never
  walked: what changed on it waits, its rows as they were.

The seed's limit: a root whose first walk was cut short before this
build is marked walked with the rest, and is read to its end by the
launch's re-walk, or at once when it is taken out and added again.

Left for later: a re-walk still asks the share about every file, about
five round trips each. Skipping a folder whose own time has not changed
would cut that; it is in the backlog.
