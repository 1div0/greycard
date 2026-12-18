# §943. A deep hole over a smooth surface

A fill hundreds of pixels deep is made small and scaled up (§916), and
both engines, LaMa and the generative remove, then continue whatever
they see at the hole's edge. Over a seamless backdrop at a frame's
corner that goes wrong twice. A sliver of the set left outside the
stroke is carried across the hole as a dark wedge, and even without one
the fill comes back blotchy, a tenth off the paper at its worst. The
seam's gain and the middle's correction, which come after, can take out
neither.

**The surface is the fill.** Where everything round the hole is one
smooth surface, that surface carried on is a better fill than any model
draws. We read the surround in blocks, as far out as the hole is deep,
each block the mean of its known pixels so the grain averages out, and
fit it per channel with a cubic in logs. The fit is robust: blocks are
screened against their median first, so a sliver of the removed thing is
out of the fit from the start. Sides of the hole on the frame's border
are simply absent. The fill is then the band's plane carried on, with
the cubic's departure from it held to what the band showed and faded out
over twice the band's thickness, so a thin band gives the plane and a
curve cannot turn back on itself or part the channels into a cast. The
pass runs before the seam, for both engines, and the regrain puts the
frame's grain back.

**Where it stands down.** The pass must never paint a surface that is
not there. An edge in the surround that runs to the far side of what is
read is another surface (a horizon, a tabletop, a shadow's edge), and
blocks off the fit that reach from the hole far out are the picture's
own (a shelf, a hot spot): either way the fill is left to the model. So
is texture at every scale, a plaster wall or skin.

**How far the band decides it.** We fit again with each quarter of the
band left out. Where that moves the surface in the hole (a ripple in
the paper), the surface is trusted less, and the model's fill stands
wherever it is within twice that doubt; the surface replaces it only
where the model departs by more, which is the sliver and the ghost.

**Measured.** On a synthetic corner over lit paper with real LaMa, the
worst block went from 10% to 3% off the paper, and with a sliver of the
set past the stroke from a wedge two stops dark to under 4%. Through the
engine, with the remove and the regrain, the RMS went from 1.02 to 0.017
in logs and the grain in the hole is 0.89 of the frame's.

**What it does not fix.** A vignette with a sharp knee inside the hole
is a little worse with the pass than without. A band of known picture
thinner than about a tenth of the hole's depth is refused, and the
model's fill stands. A rippled backdrop gains nothing. These are in the
backlog.

**Kept fills.** The fill's version goes to 9, so every kept fill is made
again once.
