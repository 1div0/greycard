# §879. Fujifilm Color, Color Chrome Effect, and Color Chrome FX Blue are not fixed

Fujifilm's `Color` (`0x1003`), `ColorChromeEffect` (`0x1048`), and
`ColorChromeFXBlue` (`0x104e`) alter a film simulation's colors in the
camera JPEG just as `HighlightTone` (`0x1041`) and `ShadowTone`
(`0x1040`) alter its tone curve.

Previously, `fujifilm_from_note` only read `0x1003` when `FilmMode`
(`0x1401`) was absent (for Monochrome, Sepia, and Acros) and never read
`0x1048` or `0x104e`, so frames with custom Color saturation or Color
Chrome effects on counted as fixed and mixed into plain film-simulation
fits.

## The rule

Verified across 1,948 `.RAF` files spanning X-Pro1, X-Pro2, and X-H2:

- When `FilmMode` (`0x1401`) is present (color simulations), any
  nonzero `Color` (`0x1003`) pushes `Adaptive::known("Color", true)`.
  When `FilmMode` is absent, `0x1003` continues to name the monochrome
  simulation without flagging `Color`.
- Any nonzero `ColorChromeEffect` (`0x1048`: `0` Off, `32` Weak, `64`
  Strong) pushes `Adaptive::known("Color Chrome Effect", true)`.
- Any nonzero `ColorChromeFXBlue` (`0x104e`: `0` Off, `32` Weak, `64`
  Strong) pushes `Adaptive::known("Color Chrome FX Blue", true)`.
- Older bodies that omit `0x1048`/`0x104e` (X-Pro1, X-Pro2) are treated
  as Off. `WhiteBalanceFineTune` (`0x100a`) is already baked into
  `WB_GRBLevels`, and `Clarity` (`0x100f`) is a spatial filter like
  Sharpness and Grain, so neither is flagged.
- Library schema bumps from 29 to 30, resetting `style_read = 0` on
  `.raf` rows with `style_fixed = 1` so previously fixed Fujifilm rows
  re-read their maker note on the next pass without touching `lift` or
  already-unfixed rows.
