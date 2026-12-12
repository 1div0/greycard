# §876. The camera's number in a name

Asked for in issue 382: a name that keeps the camera's frame number
and drops the rest of its name, as Lightroom's "Original number
suffix" does, so `IMG_0042.CR3` imports as `2026-09-24-0042.CR3`.
`{name}` keeps the whole name and `{seq}` counts this import, so
neither does it.

## The token

`{num}`, short as `{seq}` and `{ms}` are, in both the import's
patterns and an export's Name (`naming::TOKENS`, `EXPORT_TOKENS`); it
is filled from the source's name, which both already have.

It is the last run of ASCII digits in the name, as the camera wrote
it, leading zeros kept: `0042` of `IMG_0042`, `01234` of `DSC01234`.
It works much as Lightroom's suffix does. The last run rather than
the first, so a Nikon prefix set in the camera, such as `Z9A_1234`,
does not count, and a copy's `IMG_0042-5` gives `5`. The run need not
end the name: `IMG_0042-Edit`, `P1000123 copy`, and DJI's
`DJI_20260924143005_0042_D` keep their number, where Lightroom's
suffix is said to give nothing for a name that ends in a word.

The digits are matched as bytes, but the name is cut only beside an
ASCII digit, so a name such as `été2026` gives `2026` without cutting
a character.

Olympus and OM System write the month and day before the number
(`P9240042`), Panasonic and Leica the folder (`P1000123`): all
digits, so `{num}` keeps them; telling them apart would take a rule a
brand. It takes no argument; a width or a start is `{seq}`'s.

## A name with no digits

`{num}` is then empty, and takes a separator beside it with it as an
empty `{folder}` does (`fill`'s `blank`), so `{date}-{num}` names
`sunset.jpg` `2026-09-24.jpg` rather than `2026-09-24-.jpg`. A pattern
of `{num}` alone that fills to nothing falls back to the camera's
name, as any empty import name does; an export names that frame as
its source is (`export_name::stems`) and says so in the log.
Two such frames of one day meet as any two names do, and the import's
and export's collision rules part them.
