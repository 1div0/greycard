# §936. The grey check counts what the frames showed

*2026-12-17*

[§517](517-the-camera-match-holds-unseen-greys.md) refuses a fitted
table whose greys drift by more than 0.015 along the ramp, because a
tint the data never showed is the fit's invention. The check could not
tell an invention from a style: a film simulation that tints its greys
on purpose, a split tone say, drifts as far, and was refused however
plainly the frames showed it (discussion 247).

**The rule.** The drift that counts is the drift where the frames
showed no greys. A step of the ramp is seen when its near-grey pairs
weigh 32 or more, come from two or more frames with 8 or more each,
and the fit follows them: mean error within 0.004, and a scatter
within 0.02 RMS in a and b. Three or more seen steps in a row make a
seen stretch. Per channel, the ranges of the unseen runs between the
stretches are added up, capped at the whole ramp's range, and the
larger channel is the measure. So a seen stretch takes off only the
change across itself, and the measure never exceeds the old one: the
rule passes everything the old check passed (`grey.rs`, `evidence`,
`seen`).

**What two reviews changed.** The first version took any seen step as
a boundary, and one stray step halved an invented tint. The second
asked for three in a row from two frames, but still judged the largest
unseen run alone, so a seen stretch in the middle cut a tint into two
pieces that each passed. Adding the runs up closed that. What still
passes is a tint just over the limit whose rise sits on a seen
stretch, which is change the frames showed.

**Measured.** On the 36 set-and-curve rows we hold, 29 pass as shot
against 27 (a 20-frame Provia set gains under both curves; none is
lost). A split tone of the testers' size added to 26 multi-frame sets
passes on all 26, against 1. Of 108 known-bad fits made with the hold
off, the same 95 are refused. The scatter bound sits 1.7 times above
the largest scatter a seen step shows on the real rows (0.0116); the
other constants are chosen, not measured.

**What it does not show.** The Classic Neg. frames we hold are one to
three a body, too few for any step to be seen from two frames, and 7
of the 8 rows are refused as before. The rule is not shown to fix the
testers' case; it needs their kind of set, twenty frames or more of
one style, to say.

**Left open.** A seen stretch excuses the fit's change across it, not
the camera's; with the mean error at 0.004 a stretch could hide 0.008
of invention placed exactly on the seen greys. Measuring the camera
greys' own change across the stretch would close it.
