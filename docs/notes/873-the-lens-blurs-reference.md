# §873. The lens blur's reference

The blur a lens gives is not a blur by distance laid over a picture:
what is in focus must stay sharp against a blurred background with no
halo, what is in front must spread over what is behind it, and a
light behind an in-focus edge must not show through the edge. This is
the CPU reference for that, in `greycard-core`, with the edge-aware
depth it reads. Nothing calls it yet: the stage, the schema, and the
panel are the next landings, and the GPU twin after them.

**Depth at the picture's size** (`develop/depth_edge.rs`). The 504 px
disparity of §870 is brought up by a joint bilateral over fixed 7×7
taps, guided by the picture's own log luminance and chroma, so a
depth edge lands on the picture's edge. The Depth mask's guided
filter is not reused: it turns a depth step into a ramp, right for a
feathered mask and wrong for telling layers apart. The kernel takes
any channel count and a rectangle, for a relight's shading and a
mask later.

**Circle of confusion.** `d = (q − q_f) / q_f`, taken through a smooth
hinge at the Focus range so there is no line where a face leaves the
range, and scaled so infinity is −1 at any range: Amount alone sets
the deepest blur. In front it is clamped at twice that. The radius is
1.5% of the long edge at Amount 100.

**Layers.** Twelve fixed bins of the circle of confusion. Behind the
focus a pixel is split linearly between its two bins and each layer
is divided by its alpha, so a thin object blurs at its own radius and
a ramp of depth shows no band. In front a pixel is laid whole in the
farther bin and at its share in the nearer, since laid by linear
shares the two let a quarter of what lies under both show through
mid-bin.

**The edge of what is in focus.** The composite is
`M = I + (1 − a)(B_blurred − B)`: the picture, with the background's
part of each pixel exchanged for its blur. `a` is the in-focus alpha,
from the depth and, where a Subject matte is handed in, the higher of
the two, the matte's inside being neither front nor back. `B` is the
background's color under the subject: estimated at the edge by the
fast multi-level foreground estimation of Germer, Uelwer, Conrad, and
Harmeling (ported from PyMatting, MIT; the header says what we
changed), and filled under the subject by a push-pull from background
pixels alone, so no subject color reaches the blur. Under a blurred
front object an `under` plane, the in-focus picture filled from all
that is not in front, lets its soft edge show what stands behind it.
Pixels in focus are returned to the bit.

**Discs.** Round, summed a row at a time from running sums in
frame-aligned blocks, at a scale that leaves the disc 16 px or more
in radius: a rim of about 9 px at a 90 px disc, the cost linear in
the radius, and tiles equal to the whole frame to the bit. Boost
raises a light near the clip up to four times before the blur, by how
alone it is: a lamp opens into a bright disc, a clipped sky or a row
of flames is left.

**Kept between moves.** `prepare` depends on the focus alone and
keeps 22 bytes a pixel (the circle of confusion, and the matte, the
background, its depth, and `under` as half floats); `blur` depends on
Amount and Boost alone. So an Amount drag runs the layers only. At
24 MP on 32 threads `prepare` takes about 1 s and a `blur` about 2 s.

**What it does not do.** Loose hair outside the 504 px depth's
outline is blurred with the background unless a matte holds it. A
thin front structure the depth misses (an orchid's petal tips) stays
sharp over its blurred flower; a rule that pulled near depth along
matching color helped hair and not that, crisped front grass, and was
left out. A face close up spans more than the default Focus range;
the panel's stage is to set the range from the subject's spread
(`matte_spread`). Flames closer together than their discs merge.
