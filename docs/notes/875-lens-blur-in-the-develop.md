# §875. Lens blur in the develop

The lens blur's reference (§873) becomes a stage, an edit, and a LENS
BLUR section, on the CPU end to end. The GPU twin is the next landing;
until then a move of a slider costs seconds on a large frame. The
section's words are provisional.

**The edit.** Amount, Focus, Focus range, Boost, and a Shape with one
value, Round, so blades can come. Focus is either a depth or Auto,
and Auto is the default: the frame's AF point where the file gives
one, else the nearest tenth of the ground. A sync, a paste, and a
preset carry everything but the Focus, which goes back to Auto, since
one frame's focus distance means nothing on another. The section is
off by default and left out of a sidecar at its default; it holds
feature level 20 whenever it has an Amount, on or off, by the rule of
§874.

**The stage** sits after the retouch and the masks' taps and before
local contrast, dehaze, and sharpening, so what is sharpened is the
blurred picture and a move in Detail resumes from a kept blurred
picture rather than blurring again. The effects of §874 come later
still, as light spreads in a lens after it is focused. The stage
brings the 504 px depth up to the picture by §873's edge-aware
upsample and calls the reference. Frames past 12 MP are blurred in
full-width strips, with a margin of the widest layer's reach, to the
bit the picture one pass gives: at 100 MP the peak falls from 11.8 GB
to 5.7 GB at the same nine seconds.

**The key.** An acting lens blur hashes its own version and the depth
map's into the develop key, so a change to the model, the map, or the
op remakes every picture drawn from them. An edit without it hashes
nothing more, and no existing key moves.

**Without the map.** The window draws its first picture without the
blur and walks again from the kept picture when the map arrives
(§870). A reduced develop never runs the model: with no cached map it
draws without the blur, and that picture stands only until the map's
file exists, by a check of the file where the picture is looked up
and again after it is stored, so a map made meanwhile by the window
or by an export ends it. A map's file that cannot be read is
remembered by its size and time, so a damaged one costs one develop
and not one for every ask. An export makes the map before its walk;
without the model it writes the file without the blur and says so,
and the model is never fetched unasked.

**Pick focus and Show focus.** Pick focus takes a click, maps it back
through the geometry to the develop's frame, and sets Focus to the
median depth near it. Show focus draws the reference's own in-focus
share through the Show mask overlay. Both let go of the map when
another frame opens.

**Not built.** The GPU twin. The Subject matte for hair. A depth made
from the filled picture, so a removed object can leave its depth in
the blur. A cache for an Amount-only drag. Lens blur under a mask,
and blades. A command-line export beside an open window does not tell
its grid; those thumbnails are redrawn when next looked up.
