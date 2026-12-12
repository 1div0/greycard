# §869. A floor under focus peaking's threshold

Focus peaking paints what stands within 3 octaves of the frame's own
sharpest level (§542). That rule has no way to say "nothing here is
sharp": a frame blurred throughout still has a sharpest level, and its
least-blurred parts were painted as if in focus (issue 513).

**The floor.** Under the relative threshold lies an absolute one: the
threshold is the higher of the two. At 1:1 and below it is -6.0, in
octaves of the measure (`peaking::FLOOR`). The measure is the
Laplacian of the log of the luminance, so the floor is a statement
about stops across an edge, the same at any exposure. It clips the
threshold and not the frame's sharpest level, so a sharp frame paints
as it did; a frame whose own threshold lay under the floor paints only
what clears it, and a frame blurred throughout paints nothing.

**Past 1:1.** Magnified, a frame pixel is spread over `zoom` display
pixels and the measure of the same detail falls, so the floor falls
with it: 4 octaves an octave of zoom (`FLOOR_FALL`), down to -9.5
(`FLOOR_LOWEST`). The zoom is counted in display pixels a texel of
the texture covers, so a picture too large for the card, shown from a
halved texture, takes the floor of twice its zoom.

**One number for both paths.** The floor's bin is computed once on the
CPU and handed to the shader, which only takes the higher of it and
the frame's threshold, so the two cannot drift.

**What it does not do.** The measure is taken on the picture as shown,
as before: at Fit a blur of a few pixels shrinks to about one and
still paints, which is true of what the view shows; 1:1 is where a
missed focus is judged. A night frame keeps its paint on its moon and
lights only. Should a low-contrast frame want more, the next rule to
try is the sharpest level's height over the frame's median; it needs
measuring on a folder first (the ignored `measure_a_folder`, which
reads `GREYCARD_PEAKING_DIR`).
