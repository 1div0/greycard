# §886. The film model, per pixel

Stage two of the film simulation (§878): the model for one pixel on
the CPU, without its spatial and random parts. Nothing uses it yet.

**The chain.** A scene color is upsampled to a spectrum and exposes
the negative (`upsample`); the density curves develop it, with the
couplers' inhibition (`curves`); the enlarger prints it on the paper
through its dichroic filters, or the film is scanned directly; the
scan's color is converted and compressed into the output gamut
(`color`, `gamut`). Output compression is CAM16-UCS by default, as
upstream's is now; OkLCh is kept because upstream's baselines were
made with it.

**Three paths.** `Exact` computes every spectrum. `Table` bakes the
print and the scan into 3D tables read by cubic Hermite, the form a
GPU twin will take. `Folded` folds the output conversion into the
same table, one lookup from density to output. The parts that cost
the build are cached by what each reads (`parts`), so moving one
slider rebuilds only what it reaches.

**Total on any input.** A film model is fed whatever the develop
gives it. Every stage is defined for NaN, infinities, and values far
out of range: a NaN anywhere blacks out its pixel, scene values are
held to a limit the curves have margin for, and parameters outside
what renders are refused with an error, never a panic: the exposure
past ±80 EV, each enlarger filter (the pack's neutral plus the
shift) past ±1000 CC, a table size outside 2 to 65. A pack is
untrusted, so its neutral filters are bounded where they are summed.
Upstream ends a NaN pixel black too, but only by a clamp before the
log; with spatial passes a NaN would spread first, so we stop it at
the entry.

**What checks it.** Upstream's five shipped baselines, met to 3e-7
in log exposure and density and 3.6e-5 in linear output on the exact
path. The tables against the exact path measure ΔE 0.015 at most at
33³. The fold against the tables measures 0.19, except OkLCh into
sRGB: 0.55 over the test colors and up to 1.7 between them, falling
to 0.27 at 65³. We checked that this is not a jump: the reference is
continuous, and the error falls with the table's size. The cause is
creases, where the bilinear chroma-limit table and the gamut cube's
faces bend the output sharply inside one cell. The test asserts the
bounds at two sizes and that the mean error falls with size.

**Against upstream's own renders.** Reference arrays made once in
the sandbox (three stock pairs and a Rec.2020 case, both
compressions, a 17³ cube and a ramp, every tap) are met on the exact
path to 3.3e-6 in density and 1.2e-6 in output, ΔE 1e-4. They found
one difference: upstream encodes through the output space's two
rounded matrices, whose product is not the identity for sRGB and
ProPhoto, and we applied the curve alone, 1.6e-4 off at worst. We
now do as upstream does, which also brought the shipped baselines
from 3.6e-5 to 1.9e-7.

**Not yet checked** against upstream: other stocks, the filter
shifts and the other print settings, ProPhoto as an output, and
upstream's own table path.
