# §912. Another RGB mosaic, through bilinear

A Fujifilm S100FS's RAF converted to DNG by Adobe's converter carries a
4x2 RGBGBGRG pattern (issue 556). rawler reads it, pattern and all, and
the develop refused it at the door, since it demosaiced 2x2 Bayer and
6x6 X-Trans alone. This opens it at the plainest quality there is, and
no more.

**A third kind of mosaic.** `Mosaic::OtherRgb` is any pattern of red,
green and blue filters alone, with all three in it, that is neither
Bayer nor X-Trans. Bilinear is its one method (`DemosaicMethod::for_kind`):
it reads each color's neighbors wherever the pattern puts them, 3x3 and
then 5x5 (`wider_mean`), which a 4x2 always fills. Every other method
resolves to it (`DemosaicMethod::for_mosaic`), so a stored AMaZE+VNG4
develops a frame of it without a word, and the menu offers bilinear
alone. A pattern with a color that is not red, green, or blue, or one
missing a color, is still `Mosaic::Other` and refused as before; the
refusal's test moved to a 3x3 with no blue, since its old 3x3 GRGBGBGRG
now develops. The index keeps the new kind as `other-rgb`.

**What stands down.** Each step that reads a Bayer or X-Trans layout
already asked its own test, and they answer no for the new kind: the
noise measure (`noise::measures`), so the profiled denoise has no model
and does nothing; the hot pixels (`hotpixels::repairs`); the CA
correction (`ca::corrects`, and the engine's `measures_ca`); the
learned highlight fill (`highlight_fill_skip`). Two did not:

- Opposed and segments take any RGB pattern, so the highlight
  reconstruction would have run. `resolve_settings` sets it to Clip
  for the new kind; the edit keeps what it asked for.
- The learned denoiser has a Bayer network and an X-Trans one. The
  stage list skips it on the new kind as unavailable, as it does a file
  with no mosaic.

**The reduced develop's bin.** A bin of two holds each color of a
Bayer cell; X-Trans takes three. Another RGB pattern takes the smallest
square from two up whose every cell holds all three colors, checked
over the period of the bin and the pattern together, and the pattern's
longer side when nothing smaller does, since a cell that wide covers a
whole repeat (`reduced::cell_of`). The 4x2 takes two at every phase; a
4x1 RGBG would take four. A bin asked between goes up to a multiple of
it (`fit_bin`), as X-Trans's does.

**Left.** No device version: bilinear runs on the CPU, as it does on
Bayer. A demosaic made for the pattern, and the steps above taught it,
wait on whether anyone shoots it beyond this one body. The S100FS's own
RAF arrives staggered and unrotated (§777) and is still refused; that is
a separate read, not this.

Two of the DNG's own tags are not read yet, and a frame of it comes out
the wrong shape. Its `DefaultScale` (3840/5440 across, 3840/2720 down)
asks for the 5440x2040 crop to be resampled to 3840x2880, 4:3; the
develop does not read the tag, so the picture is about twice as long as
it should be on one side and half on the other. Its `CFALayout` is 2,
staggered: every other column of sites sits half a row down, the same
layout §777 refuses in the RAF, and this reads it as a square grid, so
fine edges zigzag a little. The color is right. Reading `DefaultScale`
touches the geometry of every file, and a staggered read is a demosaic
of its own; both wait on whether this first version is wanted.
