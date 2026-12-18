# §953. The film's slides and its black and white stocks

## Black and white

The black and white stocks are not in the pack greycard downloads,
so the editor offers none yet: what follows reads them and renders
them, checked on local copies, and shipping them waits on a pack of
its own. Upstream's main ships no black and white stock;
darktable's pack (darktable-spektrafilm 0.3.3) has three: Double-X 5222, a negative;
print film 2302; and Tri-X Reversal 7266, a slide. Their files differ
from a color profile's in shape: `null` for the window, the surface,
and the mid-scale neutral; `norm_cdfs` for the model's name (the same
sum of normal distribution functions main calls `cdfs`); bands with no
sensitivity; and, for Double-X and 2302, a family of developments: a
curve, a base, a sublayer split, and a model row a development time.

We read them as darktable does: one development picked (the middle by
default, upstream's `select_development_time(None)`; `Development`
takes another), and the one emulsion widened to three identical
channels, so nothing downstream changes shape. A black and white
stock's model rows are its developments, never its channels.

Upstream models such a stock as one channel, and reaches every
per-channel constant through `match_channels`, which takes the first.
Widened to three, each must take the first channel's too: the
couplers' same-layer gamma alone on the diagonal (a full matrix gives
each channel its column's sum), the halation's strength and scatter,
and the grain's numbers and its one random stream. The dyes are a third
each and neutral, so the print is grey either way; without these it is
grey at the mean of three channels, not at the emulsion's density, and
its grain is three draws averaged. The GPU takes the grain's keys from
the plan, so its twin follows with no shader change.

A grey ramp and a cube of colors through Double-X on 2302, and Tri-X
scanned, are grey to 2.4e-11 before the output's compression. Its
lightness knee then tints light greys by up to 7.7e-4: CAM16's
adaptation leaves the output's white a trace of chroma, kept as the
knee lowers the lightness. Every stock's greys meet it.

A black and white negative with no target prints by default on a black
and white print stock, as darktable's auto paper does. On a color
paper it needs the enlarger's neutral filters for the pair; upstream's
table has none for Double-X, and the fallback prints mid grey at Oklab
b +0.10 to +0.12 on Endura and Crystal Archive.

## Slides

The model already scanned a slide (`scan_film`), checked against
upstream's renders of Velvia 100 scanned. A slide is now offered among
the films; its paper stands down (the edit keeps the one it has, and
the paper's menu is off, still showing that paper's name, dimmed), the grey match moves the film's exposure in
place of the print's, and the Exposure brightens it. The edit's schema
is unchanged.

On the real pack the four color slides match at +0.42 to +0.55 stops
of film exposure, the negatives at -0.28 to -0.31 of print exposure.
A scanned slide's mid grey keeps its own tint (up to 1.7e-2 apart in
linear Rec.2020, Ektachrome and Kodachrome), as upstream's scan does;
we add no grey balance of our own.
