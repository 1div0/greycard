# §868. Words read from inside a picture

A JPEG, a TIFF, or a DNG that another program finished often carries
its title, caption, keywords, rating, and label in an XMP packet inside
the file, with no `.xmp` beside it. We read only the one beside, so
a folder of such pictures came into the library with no words at all
(issue 558).

**What is read.** The packet in a JPEG's APP1 segment, and the one
under tag 700 of a TIFF's or a DNG's first directory, by the bounded
reader that already finds the camera's rating (`decode::rating`), with
a cap of 2 MiB a packet. Title, caption, keywords, rating, and label
come out of it through the same reader a `.xmp` beside the file goes
through, so the two agree on every field. Only those five extensions'
heads are opened for words (`decode::may_hold_words`): a raw's head
holds none worth a read on every index.

**Who wins.** What we wrote wins: a `.gcd`'s words stand. A `.xmp`
beside the file blocks the embedded packet whole, so one file's words
never come from two places. Where there is a `.gcd` and no `.xmp` beside,
the embedded words fill only the fields the `.gcd` leaves empty and
never said anything about: a title cleared here stays cleared, a
rating is never filled (zero is a rating), and two keyword lists are
never merged.

**Nothing is written.** The index keeps the words in a column of
their own (`camera_words`, schema 29) and a load reads them; neither
writes a sidecar. They reach the `.gcd` the first time something else
saves the frame.

**Left out.** ExtendedXMP (a packet over 64 KiB split across
segments), the older IPTC block, HEIF, PNG, and WebP, a rating of -1
(another program's reject), and the location fields. With a JPEG and a
raw shown as one frame, the raw's words show and the companion JPEG's
are not read.
