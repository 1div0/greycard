# §874. Bloom, Halation, and Diffusion

Three ways light spreads on its way to the picture, as one develop op
and one EFFECTS section beside the Grain. Each is modeled on what
happens in the optics or the film and works on exposed scene-linear
light before the tone curve, so a lamp that clips in the picture still
glows by how bright it was. The look's constants and the section's
words are provisional until they are judged in the app.

**Bloom** is a lens's glow: the light over the Threshold, spread and
added. The kernel is three Gaussians at 1×, 4×, and 16× the Radius
(weights 0.10, 0.50, 0.40), a core with a long skirt, since one
Gaussian reads as a blur and not as a glow. The glow eases toward a
ceiling that scales with the Amount and keeps the source's color;
without the ceiling a row of candles fogs white at a low Amount.

**Halation** is a film's second exposure: light that passed through
the emulsion, scattered off the base, and came back into the
red-sensitive layer. The source is the red-weighted light gathered
over an area of twice the Radius and only then held to the Threshold,
so a lamp or a sky beside a branch glows and the small gaps of a
canopy do not. It comes back in a Hue (red-orange by default), over a
kernel at 1×, 3×, and 9× the Radius, with a ceiling that scales with
the Amount, a shoulder so a bright source is not itself reddened, and
less on near-black ground, so the fringe reads alike on a lit wall
and on dark leaves.

**Diffusion** is a mist filter: a share of all the light, not only
the highlights, spread wide (1×, 3×, and 8× the Radius) and the same
share taken from where it fell, so contrast eases and no light is
added.

**Units.** A sidecar holds each Amount as a share, each Radius as a
fraction of the frame's long edge, each Threshold in stops over a
diffuse white, and the Hue in Oklab degrees, so the panel's ranges
can be retuned without changing a saved edit, and a preview and an
export of any size draw the same spread. The edit is left out of a
sidecar at its default, and holds feature level 19 whenever any
Amount is over zero, the section switched on or off: a level held
only when the section draws would let an earlier build drop a
switched-off section's settings on its next write.

**CPU and GPU.** The spreads run on a grid of block sums no longer
than 2048 on its long edge, which is what keeps all three at 79 ms
at 24 MP and 119 ms at 45 MP on the CPU. On a device the shader makes
the sums and lays the result; the spread itself is the CPU's own
code on the small grid, so the two agree by construction and the
tests hold them together over random settings, and over NaN,
infinite, and negative samples. The shader holds a sample by its
bits and not by `min` and `max`, whose answer for a NaN WGSL leaves
to the implementation.

**Known gap.** Bloom's Threshold is taken per pixel at the size
being developed. A lamp smaller than a reduced develop's pixel is
averaged below the Threshold there and blooms far less in a preview
than in the export; an ignored test states it. Gathering before the
Threshold, as Halation does, would close it and stop small glints
blooming at all, so it waits on a decision. Effects in a mask, Light
leaks, and Film burn are not built.
