# §878. A film simulation: the plan and the data reader

We are porting spektrafilm, Andrea Volpato's spectral simulation of
a negative printed on paper or print film, as a Film section. This
is the plan and its first stage.

**Why a port.** The model is Python (GPL-3.0-or-later by its
citation file) and far too slow per frame as written; darktable's
and vkdt's ports show it bakes down to tables. We rewrite it in
Rust with a CPU reference and a GPU twin, as every other op. No
Python ships or runs in greycard; upstream's own regression
baselines, and renders made once in the sandbox, are the fixtures
the port is held to.

**Where it sits.** One develop op, last in the develop, after the
capture sharpening. It takes the scene-linear picture, with
Exposure spent as the film's exposure, and gives the scan, which
the finish treats as a rendered picture: no display curve, no AgX,
no profile tone curve. While it is on, the film's own grain and
halation stand in for ours, and a fitted camera-match look is
skipped; Bloom and Diffusion stay, in front of the film. Sizes are
in microns on the film, so the viewport and an export agree.

**The data.** The film and paper profiles are CC BY-SA 4.0 and are
never part of greycard: they are fetched on first use, unmodified,
with their license file, and each edit records the pack it was made
with. Three files the model needs carry no stated license (the
spectral upsampling table, the lamp's heat filter curve, and the
neutral print filters), so the store records a license for each
file and will not offer a pack while any is unstated. That is a
question for the author before anything is fetched.

**Stage one, in now:** the crate `greycard-film`, depending on
nothing of ours.

- The pack reader: the profiles' schema with upstream's checks and
  some stricter ones, the neutral filter table, the filter curve,
  and the `.npy` spectral table. A pack is untrusted input: every
  file is size-capped and, from the store, hashed against a pinned
  list before any of it is parsed, so a damaged download reads as
  damaged, not as a format error.
- The spectra: the 81 bands from 380 to 780 nm, CIE daylight and
  the black body, the tungsten lamp behind its heat filter, the
  enlarger's dichroic filters (analytic, as upstream's default), and
  the Akima resample of a measured curve.
- The CIE's observer, daylight basis, and D65, CC BY-SA 4.0 by
  their datasets' metadata.

Read against upstream at commit 3bb2c2d: 20 films and 8 print stocks
parse, and our illuminants match the tables upstream's own code
generated for darktable to their rounding.

**Next:** the per-pixel model on the CPU, exact and tabled; the
spatial effects; a trial on real frames, where the look is judged
before any interface is built; then the edit, the section, and the
GPU twin. Two light sources two tungsten films and two cinema print
stocks ask for are not in the pack and are still to be found under
a usable license.
