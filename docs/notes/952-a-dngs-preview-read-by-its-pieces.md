# §952. A DNG's preview read by its pieces

A DNG's preview was read with the whole file in memory: 65 MB at
60 MP for a picture of a megabyte or two, and over a share every byte
of it fetched. The memory gate of §947 counted the whole length too.

**The directories are walked first, then only the preview's bytes are
fetched.** `decode::sparse` walks the file's TIFF directories in
blocks, plans the preview rawler would choose, fetches that preview's
strips or tiles, and hands rawler a file that is zeros everywhere
else. On the 81 DNG and GPR files we keep, 72 read this way, 4.8% of
their bytes, each with the answer the whole file gives; the other nine
are files rawler cannot open at all.

**Anything the walk leaves out reads the file whole.** Zeros where
rawler expects a value are an answer, a wrong one: a review built a
DNG whose long row-interleave list made the pieces return the small
thumbnail, and one whose long Exif pointer list lost the rotation. So
the rule is inverted from the first try's. A value inside the file
that the walk does not fetch (bulk, over the cap, a failed fetch)
makes the walk incomplete and the file is read whole, unless its tag
is on a short list rawler's preview, thumbnail, and orientation paths
never read: XMP, IPTC, the ICC profiles, the maker note, the original
raw, the profile tables, the opcode lists, and the gain table maps,
each checked against rawler's reader at the pinned commit. A directory
past the walk's caps, or a sub-directory pointer of a type it does not
follow, does the same. A rare file costs a whole read; none gets a
wrong picture.

- **The re-check is bounded:** sixteen previews and the thumbnail at
  most, no re-planning, and a file that changed between fetches goes
  to the whole read.
- **A differential fuzz target** (`dng_preview_pieces`) holds the
  pieces to the whole bytes' answer, seeded with five hand-built DNGs.
- **Other formats** go through the same walk for their metadata and
  are unchanged in practice.

Left: JPEG XL, tiled, and 9 to 16 bit previews are still passed over
for the next one, upstream in rawler's `preview_image`.
