# §885. The preset file format

A `.gcp` is JSON, but knowing that alone is not enough to recover its
settings. Its section and part selections determine what applies, and
local masks may hold strokes or model prompts rather than a raster.
The guide describes the serialized fields, defaults, editor ranges,
and those limits on translating a preset to another editor.

The edit's existing field and variant census checks the reference's
index, so a change to the schema points its author back to the guide.
It checks that names are present, not that their descriptions are
correct: a schema change still needs a review of the prose. The guide's
JSON examples are also read by the current preset and mask readers.
