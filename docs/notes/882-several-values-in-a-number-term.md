# §882. Several values in a number term

A range answers "from here to there". It cannot pick two primes out of
a shoot, or the three ISOs a flash was used at. So a number term that
asks for equality takes a list: `focal:35,85`, `iso:400,800,1600`, and
`!=` for none of them. It is the parser's, so the filter bar, a smart
collection and `greycard library list` all take it at once.

The comma is free to separate, since a decimal is written with a full
stop. `aperture:2,8` was refused before and now reads as f/2 or f/8.

Every number field takes a list. Each value is read and checked as it
would be alone, and matched through the same window, so
`focal:35,85` is the frames of `focal:35` and of `focal:85` together.
An empty place (`iso:400,`) refuses the term. `<`, `<=`, `>` and `>=`
take one value, as before.

The list is a term of its own (`Term::NumberList`). The CULLING
section's ranges read single bounds only, so a list leaves their ends
where they are, and moving an end adds its bound beside the list.
How a range shows a list is left for later.
