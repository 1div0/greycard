# §928. The film printed on the GPU

The film's per-pixel model had a GPU twin (§909); its spatial passes,
the halation, the couplers' spread, the grain, the glare, and the
unsharp mask (§897), ran on the CPU, and so did the stage: a 24 MP
print took 8.6 s on four threads. The passes now run on the GPU, and
the walk prints the film there wherever it holds a device.

**The CPU stays the reference.** The blurs use the CPU's own kernels
tap for tap and sum in the same order; the grain uses the same keys,
pixels, counters, and Poisson algorithms, in f32 where the CPU works
in f64. With the grain off, a print matches the CPU's to about 1e-6
on an RTX 5070 Ti, a Radeon, and lavapipe. With it on, the same field
is drawn, and a draw tips to another count in under 1% of values (0.2
to 0.7% measured), because a rounding in f32 turns an acceptance. A
tipped acceptance draws a fresh candidate, so one tip can move a value
by more than one grain; the tests bound the share, the worst against
the CPU's own change from one seed to the next, and the most in any
row or column, which is what catches a wrong stream along an edge.

**One search, written out.** The real stocks' density axes are not in
order (20 to 27 small wiggles a channel in Portra 400), so the grain's
lookup depends on how the binary search steps. The CPU's search is now
written out in `frame::partition_point`, the shader repeats it step
for step, and a test pins its answers on an axis out of order. No
print changed.

**Paced, banded, and declined.** Every dispatch is paced by §922's
rule, and a banded print is the whole one to the bit. An encoded
output with glare or the unsharp mask is declined, as is a model built
without the fold; any decline or failure prints that frame on the CPU.

**Memory.** A print holds up to 80 bytes a pixel (the two pictures
and every plane the run makes); we ask the card for 96 before anything
is made, where its free memory is known. The film has its own
shortage, as the lens blur has: a print that runs out of memory holds
back the film alone, at the frame's size, so a quick round that ran
short holds back the next, and the demosaic, the denoise, and the
sharpen stay on the card.

**What it costs.** On the RTX 5070 Ti a 24 MP print takes 0.13 s once
the rates are known, 0.46 s the first time, with no submission past
38 ms. Thumbnails and other reduced develops have no device and print
on the CPU, so they differ from the view by the grain's tips alone.

**A drag prints whole where the card is quick.** The quick print of
§917, the picture shrunk, printed, and enlarged while a slider moves,
read as a fault to a tester: nothing else in the editor draws coarse
and then sharp. Where the film will print on the device, a drag now
prints the frame whole and no settle follows; the drag's print is the
settled picture. The device must have shown it is quick: each whole
print that lands leaves its seconds a megapixel on the context, and a
drag prints whole only when that rate puts the frame within a quarter
second. With no rate yet, a slow one, the film's shortage, a card short
of room, or no device, the quick print is made as before; and a print
that fails in a drag falls back to the quick print on the CPU, with
the settle after it, not to eight seconds of the whole.

**Left.** The unfolded path on the GPU, and the uploaded tables kept
between prints (about 6.6 MB is sent again each time).
