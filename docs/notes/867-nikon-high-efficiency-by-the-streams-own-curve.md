# §867. Nikon High Efficiency by the stream's own curve

§266 put Nikon's High Efficiency raws behind the `nikon-he` build
feature on dnglab/dnglab#835's decoder, and refit that decoder's tone
curve against the camera's own JPEGs: continued below black where #835
floored it at 1050, its offset lowered to 1018. The fit was a guess at
something the file states. It left a curve unsettled above 1000 DN and
midtones about 3% magenta.

**What changed.** The pin now carries dnglab/dnglab#1023 in #835's
place. It reads the transfer curve's offset, gain, and knee from the
vendor bytes of the stream's picture header and applies that piecewise
curve, and it inverts the star-tetrix transform in Nikon's own layout
of the four sites (red, the first green, the second green as a
difference, blue). Its author checked the samples against Adobe DNG
Converter, LibRaw, and ticoraw. Our refit is gone with the fitted
curve it corrected.

**What it does to a picture.** On 73 HE* frames of a Z6 III the black
and white levels are the same and the mean moves by about 10 to 25 DN
a channel, but single samples move by 54 to 85 DN on average and more
toward the highlights: the layout fix puts values on other sites. An
edit made on the old decode renders a little differently. The feature
is in no published build, so no process version keeps the old
rendering.

**Speed.** The slices decode in parallel: 31 ms a frame where the old
decoder took 336 ms.

**With the merge.** #1023 sits on upstream main, so the pin moves to
main at 33499b00. Four things the pin carried are upstream now, and
the Hasselblad X2D II 100C is in upstream's camera table, so the test
of a body the table lacks names one that does not exist.
