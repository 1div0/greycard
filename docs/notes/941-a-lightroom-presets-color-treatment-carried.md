# §941. A Lightroom preset's color treatment, carried

§77 read a Lightroom preset's grey mix only when the preset asked for
black and white, and carried nothing of the section otherwise: Lightroom
leaves its auto grey mix in a color preset's file, and laying that over a
mono picture should not be an accident of leftover keys. That left the
other case wrong. A color preset laid over a black and white picture kept
it mono, where Lightroom turns it back to color (issue 712).

**Three states, not two.** The reader now tells a treatment said from one
not said. Black and white, when either key asks for it: the section on,
with the preset's mix, as before. Color, when a key says so and neither
asks for black and white: the section carried at rest, switch off, as our
shipped color looks carry it. Silent on the treatment: nothing of the
section carried, and a mono picture stays mono with its mix. The leftover
grey mix in a color preset's file is still never read.

**What goes with it.** A preset lays a section whole, so a color preset
also puts back the default mix a picture had kept under its switch. That
is Lightroom's behavior too: its color treatment drops the grey mix.

**Presets imported before.** A preset is read once, at import, so one
imported before this carries no section and behaves as it did. Importing
it again brings the treatment. A catalog imported again does the same for
its frames.

**Checked.** Tests in `greycard-edit-io` cover every form the treatment is
said in (attribute, element, a catalog's `false`, the treatment's word),
the switch winning over the other key's color, silence, and a black and
white preset followed by a color one.
