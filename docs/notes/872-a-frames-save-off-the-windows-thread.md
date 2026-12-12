# §872. A frame's save off the window's thread

A single frame's save ran on the window's thread: the stats, the
temporary file with its sync, the rename, and the XMP beside it. On a
local disk nobody notices. On a network share each slider's rest, each
rating, and each undo held the window for the share's round trips, and
editing stuttered (issue 470). A batch's saves already ran off the
thread; one frame's now do too.

**Writers.** A save is made on the window's thread, as a copy of what
is to be written, and handed to a writer thread: one for each library
root, keyed by the root's path with no I/O to pick it, and one for
every frame under no root. A share that hangs holds its own writer and
nothing else. The synchronous saves stay for what needs the file on
disk before it goes on: a move, a look's rename, an archive's join.

**Order.** Every writer and every batch share one set of claims,
taken in order on the window's thread. A save queued behind a newer
one of the same file is skipped; a newer save waits for an older one
already in its rename. So a file's saves never land out of order,
across writers, across a writer started again, and against a
synchronous save taking a queued one back.

**What a skipped save owed.** A rating's save writes the XMP; a
slider's does not. Where the rating's save is skipped for a newer
slider's, the XMP is owed (`Saves::xmp_owed`) and the next save of the
file writes it, a synchronous one included. The debt is cleared when
the save that wrote the XMP lands.

**What the last save left.** Each writer's commit records what it put
on disk, under the commit's gate, and the next save of the file
carries that record where it was made from the very same sidecar in
memory (`OnDisk::same_as`). That is what lets our own earlier write be
told from another program's without reading the file over the share
again (§244's check is unchanged, and still meets anything another
program wrote in between). A join drops the record.

**Nothing says saved early.** A frame's state turns when its save
lands. A failed write surfaces then, with the retry it always had.

**Leaving.** A folder change, a backup's start, and the quit wait for
saves still out, up to 2 s without progress (`LEAVE_WRITE_WAIT`). What
is still writing then is held as not saved and said so; if the write
lands after all, the word comes off, and only when every frame it
named has landed. A process ended mid-write leaves the old file whole
and at worst a temporary file beside it.

**A writer that dies.** Each queued save carries a guard that marks
it failed if its writer ends without finishing it, so the frame is
listed as not saved and tried again; the next save starts a new
writer.

**Left.** A hung share still holds a delete, a move, or a cull of any
frame until the bound, since those wait for every save out. Idle
writers live as long as the window.
