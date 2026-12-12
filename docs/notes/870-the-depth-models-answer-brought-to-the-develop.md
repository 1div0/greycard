# §870. The depth model's answer brought to the develop

Lens blur and a relight both need the scene's depth inside the
develop, at every pixel and in a measure that means something. The
Depth mask (§770) keeps only a picture normalized to its own
range, made for a mask's edge, and only the masks could reach it.
This is the plumbing under both features; nothing a user sees changes
yet, and no develop reads the depth outside the tests.

**The answer is kept.** The model's own answer, metric depth and its
sky score, is held as half floats (`depth::through_f16`) beside the
mask's map, in a slot of its own. From it comes the disparity
`q = z_near / z` (`depth::disparity`): 1 at the near plane, the 1st
percentile of the depths that are not sky, falling to 0 at infinity,
and 0 for sky. A blur's circle of confusion is linear in that
measure, which is why it is the one kept. A depth that is not a
number, or not positive, counts as 0 and stays out of the percentile.

**Written only when read.** A Depth mask's run writes its map alone,
as before, and holds the answer in memory; the answer's file is
written once, when a develop first asks for it. A develop that asks
on a frame with no Depth mask runs the model and writes the answer
alone, no map. An entry of the cache from before this has no answer:
the model runs once more for it, the first time a develop asks, and
the map's file is left as it is.

**How the develop gets it.** A `DepthRef` (the 504 px disparity over
the develop's frame, after the lens and the turn and before the
geometry, compared by its key) is handed to the walk, and
`Meta::depth` records what a picture was made with.

- The window's develop reads the cache alone. A miss reports
  `DepthReport::Pending`, and a round on the machinery the fills use
  (§719) makes the map and walks again from the kept point, so the
  first picture is never held for the model. A drag runs the model
  once, after it settles.
- An export makes the map before its walk. Without the model it says
  what was left out and writes the file; nothing is fetched.
- A reduced develop reads the cache alone and, on a miss, leaves the
  frame to its opening.

**A card short of room.** A run the card refused is asked once more
after the other models give the card back. Short twice, it is kept as
failed until the frame is reopened or a give-back frees something, so
a slider's every settle does not load the model again. Only a failure
that would come again (no model, no runtime, an answer that is not
plausible) is kept otherwise.

**Decided for the stages to come.** The develop's depth will be keyed
on the fills' print, so a removed object does not leave its depth
behind in a blur, with the unfilled answer standing in for the first
picture. A reduced develop with no map cached will draw without the
blur under a key that says so, and be redone when the map exists,
where it now waits for the frame's opening. The model is never
fetched for a develop: without it the effect is left out and said so.

**Measured.** On six frames of our test set, the depth's edge
upsampled by a joint bilateral on the picture lies a median 2.5 to 5
px from the picture's edge where the two differ in color (bilinear:
9 to 11 px), and no nearer than bilinear on a night scene or a face
against a wall. Outlines hold at 504 px; loose hair and thin branches
do not, and want the Subject matte (`examples/lens_blur_trial.rs`).
