# §947. A memory gate on the background's decodes

Issue 328. A folder of 64 MP three-channel scans with no previews in
them got the editor killed for memory on a 48 GB machine. Nothing
bounded the background's whole-frame work by size: the thumbnails' pool
runs half the cores, the edit's pictures one or two beside it, and each
thread decoded and developed one frame at full size, over 2 GB apiece.
The decoder's own gate counts a file's bytes while they are read, not
the frames made from them.

**Each job states its cost first.** A background develop of a raw, a
picture file decoded at full size, and an edit's pictures each say what
they will hold before they decode, and a gate
(`greycard_engine::decode_gate`) lets in as many as fit a budget.

- **The budget** is a quarter of physical memory, and never under
  2 GiB or half the machine, whichever is less. `GREYCARD_BACKGROUND_MB`
  sets it by hand.
- **A raw's cost** is its pixels times `8 × channels + 12` bytes, plus
  the file's bytes: 20 bytes a pixel for a mosaic, 36 for a linear DNG.
  A picture file's is its decoded size, the converted copy where a
  profile is applied, and three bytes a pixel for the result.
- **The size comes from the tags, not a decode.** A DNG's is read from
  the raw image rawler would take (the one whose subfile type is 0, the
  largest of several), through a reader that keeps each block it has
  read and stops at 16 MiB; past that, or on any error, the cost is
  counted from the file's length, which over-counts and is safe. Other
  raws take the index's reading of the pieces.
- **Thumbnails go first.** The window shows them, so they wait in a
  line ahead of previews and the edit's pictures; a job behind them
  that has waited 30 seconds takes its turn among them, so nothing
  waits for good.
- **A job larger than the whole budget runs alone**, when nothing else
  is in: never refused, never deadlocked.
- **Only the background waits.** The open frame, an export, and the
  loupe pass straight through and are not counted.
- A waiting job asks whether it was canceled every 100 ms, and what a
  job holds is given back when it ends, however it ends.

**What it does not count.** The graphics card's memory, the worker
thread's own reads ahead, masks, and depth, and the open frame. These
are in the backlog.
