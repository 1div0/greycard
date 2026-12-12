# §881. Focus peaking on the pixel grid, at a fixed level

§869's floor left two faults (issue 513): a frame blurred throughout
still painted at 1:1, and the paint grew, shrank, and went as the
picture was panned. Three causes, each shown by a test that failed
before:

- **The view was drawn wherever a drag left it.** At 1:1 a center a
  fraction of a pixel off makes the bilinear blend four pixels, which
  takes 3.7 octaves off the grain's measure. One blurred, grainy view
  painted 91% of its pixels at one pan and none half a pixel over.
- **The threshold came from the view.** The 99.5th percentile was
  taken over the visible rectangle, so panning a sharp part out of
  view lowered it and the blurred parts painted.
- **Grain alone cleared the floor** at ISO 250.

**The grid.** The window's views are drawn with the source's pixel
grid on the target's: the center is moved by under half a target
pixel so that the position the shader samples, the center plus the
crop's origin, lands on a whole pixel. A pan then moves the picture
by whole pixels, and 1:1 shows the frame's own pixels, cropped or
turned a quarter. Under a straighten or a perspective no shift aligns
every pixel; the rule still holds a pan to whole pixels. Everything
that maps the pointer to the picture (the droppers, brushes, pins,
crop handles, heal sources, a click's zoom) reads the same drawn
center, and a zoom about the pointer keeps the pixel under it within
half a pixel. The scopes and the navigator are not snapped. While the
camera's picture stands in for a develop, the pointer maps by the raw
center, under half a pixel off.

**The measure** is smoothed 1 2 1 each way before the Laplacian,
which takes about 5.6 octaves off independent grain and 1.5 to 3 off
an edge in focus.

**The level is fixed:** -4.0 at 1:1 and below; past 1:1 it falls 2.5
octaves an octave of zoom, to -10.5; with Show actual pixels on it
falls 1.25 at 200% and stays, since a block's edge is one pixel wide
at any zoom. Nothing is taken from the view.

**The relative rule is gone, by measurement.** We built a
pan-invariant one, the top of the whole picture at the shown zoom,
and measured it on 21 developed frames from ten bodies, ISO 80 to
6400, six of them defocused copies with their grain put back. Under a
floor high enough to keep a missed focus bare it changed almost
nothing: it can only raise the threshold, so it cannot help a
low-contrast frame, and at high ISO the grain is the picture's own
top. The defocused copies paint at most 0.12% at 1:1, 200%, and 400%.

**What it costs, and what is left.** A soft-lit portrait at f/1.2
paints its eyes and hair and little else, 0.6% where it was 15%. At
Fit a blur of a few pixels is under a pixel of what is shown, and
still paints. ISO 3200 speckles, 14% of a view where it was 83%. All
three are limits of measuring the picture as shown at one fixed
contrast; the answer is to measure focus once on the full-size
picture, against that frame's noise, and show the result at any zoom
(the backlog).

§869's floor, and §542's threshold paragraph, are superseded by this
section.
