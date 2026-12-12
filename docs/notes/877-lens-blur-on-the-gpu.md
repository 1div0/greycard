# §877. Lens blur on the GPU

The lens blur of §875 gets its GPU twin: the reference of §873, kernel
for kernel, in one shader file. A move of Amount or Boost at 24 MP
costs about 0.1 s on an RTX 5070 Ti where the CPU took 2 to 3 s; a
move of the Focus, which prepares again, about 0.45 s. At 100 MP the
two are about 0.45 s and 1.9 s.

**Two halves.** The prepare makes what depends on the picture, the
depth, and the focus: the circle of confusion, the layers' shares,
and the background estimated behind the in-focus edge (PyMatting's
solve, as in the reference). The apply gathers the discs and
composites, and is all an Amount or a Boost changes. In the viewport
the prepared planes are kept between walks, 32 bytes a pixel on the
card, keyed by the input picture itself, the depth, and the focus, so
an edit upstream prepares again. Exports never keep them.

**Memory.** The prepare peaks near 69 bytes a pixel, 1.7 GB at 24 MP
and 6.9 GB at 100 MP, so the lens blur gets its own place in §851's
step-down:

- Out of memory twice, the lens blur goes to the CPU for pictures of
  that size for the usual while, by a shortage of its own. The other
  ops stay on the card; before, the card-wide shortage would have
  sent them all to the CPU.
- A walk made again for want of room neither reads nor keeps the
  planes, and where a walk had to drop them to fit, none are kept at
  that size for a while, by a third shortage. Otherwise each frame of
  a drag would prepare twice.
- On a discrete card the planes are kept while the frame is open. On
  integrated and unified-memory cards they are kept through a drag
  and let go when the picture rests, the sharpen's rule.
- A frame too wide for the row sums (within 79 px of the card's
  texture limit) is refused before anything is uploaded, and goes to
  the CPU.

**Agreement.** On lavapipe the twin is the reference to the bit
nearly everywhere. On the RTX 5070 Ti the worst pixel differs by
about 1e-4 on a peak near 3, and the mean by 2e-8 of the peak; the
tests' bounds are about ten times that measurement. Divisions and two
cancelling subtractions make the circle of confusion differ by parts
in ten million near the focus, so its bound is absolute, not in ULPs.
The tests cover the steps real frames use (6 to 22, on strips up to
11,700 px long), single rows and columns, NaN and infinite samples,
and strips against the whole.

Left: the Subject matte for hair, the depth from the filled picture,
the blur under a mask, and blades (§875's list).
