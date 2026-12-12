//! Bloom, halation, and diffusion: light spread past where it fell,
//! in the scene-linear picture, before the tone curve and the look,
//! where the lens, the filter, and the film spread it.
//!
//! Each is a scatter kernel laid on a source the picture gives, and
//! each kernel a sum of Gaussians whose widths step by three or four,
//! so a point opens into a smooth long-tailed falloff with no edge
//! anywhere, as a lens's or a film's point-spread function does:
//!
//! - **Bloom** is the lens's veiling glare: a bright narrow core (the
//!   source as it was recorded, left as it is) and a faint wide skirt
//!   ([`BLOOM_KERNEL`], out to sixteen times the radius). The source is
//!   the light above a threshold, read on the picture at the exposure
//!   the finish puts on it (the baseline and the Exposure), in the
//!   pixel's own color, so the glow is the source's color: an orange
//!   lantern glows orange. The skirt carries [`BLOOM_GLOW`] of that
//!   light at an Amount of one and is added, not taken from the source:
//!   the sources that bloom are mostly past the clip, whose real light
//!   is unknown and more than their samples say, so the skirt is taken
//!   as light the recorded core is missing. Little lands back on the
//!   source itself, so a lamp keeps its detail and color under its glow.
//!   It rolls off toward a veil that grows with the Amount
//!   ([`BLOOM_CAP`]), so a sheet of clipped light does not fog over.
//! - **Halation** is the film's: light that passes the emulsion,
//!   reflects off the base, and exposes the red-sensitive layer again a
//!   little way from where it entered. Its source is the red-weighted
//!   light gathered over a soft disc ([`HALATION_AREA`]) above a
//!   threshold of its own at the same exposure, so a source counts by
//!   its light over an area and a canopy's pinholes of sky do not,
//!   spread by a soft core and a long tail ([`HALATION_KERNEL`]), and
//!   added as a
//!   second exposure in one color, [`HALATION_COLOR`]'s red-orange by
//!   default. It scales with how far over the threshold the light is,
//!   and over a pixel already near the film's shoulder (an exposed
//!   red-weighted [`HALATION_SHOULDER`]) the second exposure is lost in
//!   the first ([`shoulder`]): over a bright lamp nothing shows, beside
//!   it, against the dark, a soft red-orange fringe fades with distance.
//!   It reads about as much on a lit wall as on near-black leaves, and
//!   rolls off toward a red that grows with the Amount
//!   ([`HALATION_CAP`]), so a dark gap between bright shapes does not
//!   fill with a hot orange.
//! - **Diffusion** is a mist filter's veil: a share of all the light
//!   spread by three Gaussians out to eight times a wider radius,
//!   weighted toward the core, linear in the picture with no threshold,
//!   so it eases the contrast and the highlights, the most light,
//!   spread widest. Its widest Gaussian carries little, so the veil
//!   lifts the blacks near the lights and hardly far from them. Moved,
//!   never added: away from the frame's edges the picture's sum stands
//!   (a window cut by the edge is divided by what is left inside it, so
//!   there it holds only roughly).
//!
//! The three are read off one picture and added in one pass, not one
//! after another: at the strengths they take their crossed terms are
//! second order, and the result does not depend on an order.
//!
//! Every radius is a fraction of the long edge of the whole frame as
//! developed, before the crop, so the picture at any size spreads its
//! light alike: a thumbnail, the viewport's develop, and an export.
//!
//! The kernels are wide (Diffusion's tail reaches nearly half the
//! frame), so each source is summed in blocks to a grid (each effect
//! its own, its block about a quarter of its narrowest Gaussian and
//! its long edge no more than [`GRID_EDGE`]), blurred there, and read
//! back at each pixel bilinearly, as the dehaze reads its model
//! ([`super::dehaze::taps`]). The Gaussians on the grid are three
//! passes of an extended box (Gwosdek, Grewenig, Bruhn and Weickert,
//! "Theoretical Foundations of Gaussian Convolution by Extended Box
//! Filtering", SSVM 2011), whose variance is any the radius asks for,
//! not the nearest an integer box gives, so the spread moves smoothly
//! with its slider and with the picture's size. What is taken from a
//! pixel (the bloom's source and the veil's share) is taken at full
//! size, so a pixel keeps every edge it had; only the light laid back
//! is smooth, as it is in a lens.
//!
//! The GPU's twin (`greycard-gpu`'s `effects.rs`) sums the blocks and
//! makes the apply; the blur between is this module's on the grid,
//! read back, as the dehaze's fit is.

use crate::image::WorkingImage;
use rayon::prelude::*;

/// Luminance weights of the working space, Rec.2020.
pub const LUMA: [f32; 3] = super::local_contrast::LUMA;

/// The halation's source: how much of each channel reaches the base
/// and is reflected into the red layer. Blue is taken by the top layer
/// and the yellow filter under it, green by the middle layer; red goes
/// through both, so the light that comes back is mostly the red's.
pub const HALATION_WEIGHTS: [f32; 3] = [0.75, 0.2, 0.05];

/// The ceiling a source is held under, exposed or not: far over any
/// light a raw records or a reconstruction makes, and finite, so an
/// infinite or overflowing sample spreads a bright light and not a NaN
/// over the frame.
pub const CEILING: f32 = 1.0e4;

/// The knee each threshold is taken over, as a share of the threshold
/// either side of it: under `t (1 - KNEE)` nothing spreads, over
/// `t (1 + KNEE)` all the light over `t` does, and a quadratic between.
pub const KNEE: f32 = 0.5;

/// The grid's long edge at most: what the GPU reads back and the CPU
/// blurs is no larger than this, whatever the picture's size.
pub const GRID_EDGE: usize = 2048;

/// The narrowest Gaussian of an effect, in its grid's cells, at least:
/// where the bilinear read of the grid stays within a percent of the
/// Gaussian it samples.
pub const CELLS_PER_SIGMA: f32 = 4.0;

/// The light the bloom's skirt lays around a source at an Amount of
/// one, for each unit over the threshold, before [`BLOOM_CAP`]'s
/// roll-off. Set by eye on night frames with lanterns, lamps, and
/// candles: at 30 a lamp's glow is just there, at 60 a warm veil
/// reaches well into the wall around it, at 100 it is strong.
pub const BLOOM_GLOW: f32 = 3.0;
/// The most light, exposed, the bloom's glow lays anywhere at an Amount
/// of one, approached smoothly and scaled with the Amount: a lamp's
/// glow on a dark wall is all there, and a row of candles or a sky past
/// the clip, whose light the lens would scatter in sheets, lays a veil
/// and not a white fog, a stronger one at each step of the Amount.
pub const BLOOM_CAP: f32 = 0.18;

/// The halation's strength at an Amount of one, over the red-weighted
/// light past the threshold, before the roll-off. Set by eye: at 50 a
/// clear red-orange fringe a few lamp widths out around a lantern, a
/// red rim on a lit box, and red on the branches against a clipped sky.
pub const HALATION_GAIN: f32 = 7.0;
/// The exposed red-weighted light at which the halation's second
/// exposure starts to be lost in the first: a diffuse white, near where
/// a negative's red layer starts into its shoulder.
pub const HALATION_SHOULDER: f32 = 1.0;
/// The exposed light under which the ground a halation lands on counts
/// as black: over a ground at mid grey the second exposure comes back
/// whole, over black at a seventh of that, so a fringe reads as much
/// on a lit orange wall as on near-black leaves.
pub const HALATION_GROUND: f32 = 0.03;
/// The halation's source is gathered over a Gaussian this many times
/// its radius before its threshold: a gap of sky a few pixels wide in a
/// canopy holds too little light to reach it, a lantern or a sky past
/// a tree's edge holds plenty.
pub const HALATION_AREA: f32 = 2.0;
/// The most light, exposed, the halation's second exposure comes back
/// as anywhere at an Amount of one, approached smoothly and scaled with
/// the Amount: a dark gap between bright shapes, where the spread is
/// the whole of their light, fills with a red that grows with each
/// step of the Amount and never a hot orange blotch.
pub const HALATION_CAP: f32 = 0.7;

/// The bloom's kernel: its Gaussians' widths as multiples of the
/// radius, and their weights, summing to one. Most of the light in the
/// wider two, so the glow falls off over a wide radius and little of
/// it lands on the source.
pub const BLOOM_KERNEL: [(f32, f32); 3] = [(1.0, 0.1), (4.0, 0.5), (16.0, 0.4)];
/// The halation's: a soft core and a tail nine times wider.
pub const HALATION_KERNEL: [(f32, f32); 3] = [(1.0, 0.3), (3.0, 0.45), (9.0, 0.25)];
/// The diffusion's: weighted toward the core, its widest Gaussian
/// light, so the veil follows the light and is no flat haze over the
/// frame.
pub const DIFFUSION_KERNEL: [(f32, f32); 3] = [(1.0, 0.62), (3.0, 0.30), (8.0, 0.08)];

/// The bloom: what share of the light over the threshold is spread.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bloom {
    /// 0 to 1: the strength of the glow laid around the light over the
    /// threshold ([`BLOOM_GLOW`] at one), added to where it fell, not
    /// taken from it.
    pub amount: f32,
    /// The core Gaussian's standard deviation, a fraction of the long
    /// edge.
    pub radius: f32,
    /// The threshold, exposed scene-linear light.
    pub threshold: f32,
}

/// The halation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Halation {
    /// The second exposure's strength: at one, the red-weighted light
    /// over the threshold comes back [`HALATION_GAIN`] times over in the
    /// tint, before the roll-off.
    pub amount: f32,
    /// As the bloom's.
    pub radius: f32,
    /// As the bloom's, read on the red-weighted light.
    pub threshold: f32,
    /// The color it comes back in, working-space RGB as bright as
    /// [`HALATION_COLOR`] ([`halation_tint`]).
    pub tint: [f32; 3],
}

/// The diffusion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Diffusion {
    /// 0 to 1: the share of all the light spread.
    pub amount: f32,
    /// As the bloom's.
    pub radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectsOptions {
    pub bloom: Option<Bloom>,
    pub halation: Option<Halation>,
    pub diffusion: Option<Diffusion>,
    /// The gain the finish's exposure puts on the picture, `2^stops`:
    /// the thresholds are read on the picture at it.
    pub gain: f32,
}

impl EffectsOptions {
    /// Whether nothing acts: every effect absent or at no amount.
    pub fn is_identity(&self) -> bool {
        self.bloom.is_none_or(|b| b.amount <= 0.0)
            && self.halation.is_none_or(|h| h.amount <= 0.0)
            && self.diffusion.is_none_or(|d| d.amount <= 0.0)
    }
}

/// The halation's color at its default hue, scene-linear working-space
/// RGB: the red layer's second exposure, with the little the green and
/// blue layers take of it.
pub const HALATION_COLOR: [f32; 3] = [1.0, 0.25, 0.05];

/// The working-space tint of an Oklab hue in degrees: [`HALATION_COLOR`]'s
/// lightness and chroma turned to the hue, held out of negatives, and
/// scaled to [`HALATION_COLOR`]'s luminance, so every hue comes back as
/// bright. At [`HALATION_COLOR`]'s own hue (about 39 degrees) it is that
/// color.
pub fn halation_tint(hue_degrees: f32) -> [f32; 3] {
    let ok = crate::color::Oklab::for_working_space();
    let lab = ok.of(HALATION_COLOR);
    let chroma = lab[1].hypot(lab[2]);
    let (s, c) = hue_degrees.to_radians().sin_cos();
    let rgb = ok
        .to_rgb([lab[0], chroma * c, chroma * s])
        .map(|v| v.max(0.0));
    let luma = |v: [f32; 3]| LUMA[0] * v[0] + LUMA[1] * v[1] + LUMA[2] * v[2];
    let k = luma(HALATION_COLOR) / luma(rgb).max(1e-6);
    rgb.map(|v| v * k)
}

/// The light over the threshold `t` of a value `v`, on the knee: none
/// under `t (1 - KNEE)`, `v - t` over `t (1 + KNEE)`.
#[inline]
pub fn excess(v: f32, t: f32) -> f32 {
    let w = KNEE * t;
    if v <= t - w {
        0.0
    } else if v >= t + w {
        v - t
    } else {
        let d = v - t + w;
        d * d / (4.0 * w)
    }
}

/// A sample as a source takes it: not under zero, not over
/// [`CEILING`], and a NaN as nothing.
#[inline]
pub fn held(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, CEILING)
    }
}

/// What share of a pixel spreads whose value read at the exposure is
/// `v`: its excess over `t` as a share of it.
#[inline]
pub fn share(v: f32, t: f32) -> f32 {
    if v > 0.0 { excess(v, t) / v } else { 0.0 }
}

/// What of the halation's second exposure a pixel keeps, by its own
/// exposed red-weighted light `r` (over [`HALATION_SHOULDER`]): first
/// the share its exposure leaves, falling as `r` passes the shoulder, so
/// over a source near the clip the red it adds is lost in the source's
/// own, as a negative's red layer, already near its shoulder, records
/// little more; then the share of what is left that shows on its ground,
/// less from mid grey down toward black ([`HALATION_GROUND`]), taken
/// after the roll-off so a near-black ground's ceiling is lower too.
#[inline]
pub fn shoulder(px: &[f32; 3], gain: f32) -> (f32, f32) {
    let x = px.map(held);
    let r = (HALATION_WEIGHTS[0] * x[0] + HALATION_WEIGHTS[1] * x[1] + HALATION_WEIGHTS[2] * x[2])
        * gain
        / HALATION_SHOULDER;
    let ground = ((r + HALATION_GROUND) / (0.18 + HALATION_GROUND)).min(1.0);
    (1.0 / (1.0 + r * r), ground)
}

/// Which effect a grid is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bloom,
    Halation,
    Diffusion,
}

impl Kind {
    /// The channels its source has.
    pub fn channels(self) -> usize {
        match self {
            Kind::Halation => 1,
            Kind::Bloom | Kind::Diffusion => 3,
        }
    }
}

/// One effect's grid: its blocks, and its Gaussians in its cells.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub kind: Kind,
    /// The block's edge in pixels.
    pub factor: usize,
    /// The grid's size, in blocks.
    pub grid: (usize, usize),
    /// Each Gaussian's standard deviation in cells, and its weight.
    pub sigmas: Vec<(f32, f32)>,
    /// Where the source is the light itself and its excess is taken on
    /// the grid after a Gaussian of its own, the halation's: that
    /// Gaussian's standard deviation in cells, the threshold, and the
    /// exposure's gain.
    pub pre: Option<Pre>,
}

/// The halation's source as the grid reads it: the red-weighted light
/// gathered over a soft disc before its threshold, so a source counts
/// by its light over an area and not one pixel's ([`HALATION_AREA`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pre {
    pub sigma: f32,
    pub threshold: f32,
    pub gain: f32,
}

impl Part {
    fn new(
        kind: Kind,
        radius: f32,
        kernel: &[(f32, f32)],
        (w, h): (usize, usize),
        long: usize,
    ) -> Self {
        let sigma = radius * long as f32;
        // From the frame's long edge, not the picture's, so a tile's
        // blocks are its frame's.
        let floor = long.div_ceil(GRID_EDGE).max(1);
        let factor = ((sigma / CELLS_PER_SIGMA).floor() as usize).max(floor);
        Self {
            kind,
            factor,
            grid: (w.div_ceil(factor), h.div_ceil(factor)),
            sigmas: kernel
                .iter()
                .map(|&(m, wt)| (m * sigma / factor as f32, wt))
                .collect(),
            pre: None,
        }
    }

    /// How far its spread reaches from a pixel, in pixels: the widest
    /// Gaussian's three extended boxes and the bilinear read. The tests'
    /// alone: the develop runs the effects on the whole frame, never in
    /// tiles.
    #[cfg(test)]
    pub fn reach(&self) -> usize {
        let widest = self.sigmas.iter().map(|s| s.0).fold(0.0, f32::max);
        let (r, _) = extended_box(widest * widest / 3.0);
        let pre = self
            .pre
            .map_or(0, |p| 3 * (extended_box(p.sigma * p.sigma / 3.0).0 + 1));
        (3 * (r + 1) + pre + 2) * self.factor
    }
}

/// What a run of the effects does on a picture of one size: each
/// effect's grid, and the constants of the apply.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub size: (usize, usize),
    pub parts: Vec<Part>,
    /// The bloom's threshold and the light its skirt lays back for each
    /// unit over it ([`BLOOM_GLOW`] times the Amount), the halation's
    /// threshold, tint, and strength (its Amount times
    /// [`HALATION_GAIN`]), the diffusion's share: zero where one is off.
    pub threshold: f32,
    pub glow: f32,
    pub bloom_cap: f32,
    pub halation_threshold: f32,
    pub halation: [f32; 3],
    pub halation_strength: f32,
    pub halation_cap: f32,
    pub diffusion: f32,
    pub gain: f32,
}

impl Plan {
    /// The plan for a `w` by `h` picture whose radii are fractions of
    /// `long`, the whole frame's long edge (the picture's own for a
    /// whole frame; a tile's frame's for a tile).
    pub fn new(options: &EffectsOptions, (w, h): (usize, usize), long: usize) -> Self {
        let mut parts = Vec::new();
        let mut plan = Plan {
            size: (w, h),
            parts: Vec::new(),
            threshold: 1.0,
            glow: 0.0,
            bloom_cap: 1.0,
            halation_threshold: 1.0,
            halation: [0.0; 3],
            halation_strength: 0.0,
            halation_cap: 1.0,
            diffusion: 0.0,
            gain: options.gain.max(1e-6),
        };
        if let Some(b) = options.bloom.filter(|b| b.amount > 0.0) {
            let a = b.amount.min(1.0);
            plan.glow = a * BLOOM_GLOW;
            plan.bloom_cap = a * BLOOM_CAP;
            plan.threshold = b.threshold.max(1e-4);
            parts.push(Part::new(
                Kind::Bloom,
                b.radius,
                &BLOOM_KERNEL,
                (w, h),
                long,
            ));
        }
        if let Some(hl) = options.halation.filter(|h| h.amount > 0.0) {
            plan.halation = hl.tint;
            plan.halation_cap = hl.amount.min(1.0) * HALATION_CAP;
            plan.halation_strength = hl.amount * HALATION_GAIN;
            plan.halation_threshold = hl.threshold.max(1e-4);
            let mut part = Part::new(Kind::Halation, hl.radius, &HALATION_KERNEL, (w, h), long);
            part.pre = Some(Pre {
                sigma: HALATION_AREA * hl.radius * long as f32 / part.factor as f32,
                threshold: plan.halation_threshold,
                gain: plan.gain,
            });
            parts.push(part);
        }
        if let Some(d) = options.diffusion.filter(|d| d.amount > 0.0) {
            plan.diffusion = d.amount.min(1.0);
            parts.push(Part::new(
                Kind::Diffusion,
                d.radius,
                &DIFFUSION_KERNEL,
                (w, h),
                long,
            ));
        }
        plan.parts = parts;
        plan
    }

    /// The margin a tile needs around it to come out as the whole
    /// frame does inside it, in pixels. The tests' alone, as
    /// [`Part::reach`] is.
    #[cfg(test)]
    pub fn reach(&self) -> usize {
        self.parts.iter().map(Part::reach).max().unwrap_or(0)
    }

    /// The halation's second exposure at a pixel whose spread source is
    /// `spread` (its grid's read), in its tint's units: the spread at the
    /// strength, less what the pixel's own exposure holds, rolled off
    /// toward [`HALATION_CAP`] of exposed light, and as much as shows on
    /// its ground ([`shoulder`]).
    #[inline]
    pub fn halation_light(&self, spread: f32, px: &[f32; 3]) -> f32 {
        let (kept, ground) = shoulder(px, self.gain);
        let v = self.halation_strength * spread * kept;
        ground * v / (1.0 + v * self.gain / self.halation_cap)
    }

    /// The bloom's glow at a pixel whose spread source is `spread` (its
    /// grid's read): the spread at the strength, rolled off in its
    /// luminance toward [`BLOOM_CAP`] of exposed light, its color kept.
    #[inline]
    pub fn bloom_light(&self, spread: [f32; 3]) -> [f32; 3] {
        let v = spread.map(|s| s * self.glow);
        let y = (LUMA[0] * v[0] + LUMA[1] * v[1] + LUMA[2] * v[2]).max(0.0);
        let k = 1.0 / (1.0 + y * self.gain / self.bloom_cap);
        v.map(|v| v * k)
    }

    /// One pixel's source for `kind`, into `out` (its channels).
    #[inline]
    pub fn source(&self, kind: Kind, px: &[f32; 3], out: &mut [f32; 3]) {
        let x = px.map(held);
        match kind {
            Kind::Bloom => {
                let y = LUMA[0] * x[0] + LUMA[1] * x[1] + LUMA[2] * x[2];
                let s = share(y * self.gain, self.threshold);
                *out = x.map(|v| v * s);
            }
            Kind::Halation => {
                let r = HALATION_WEIGHTS[0] * x[0]
                    + HALATION_WEIGHTS[1] * x[1]
                    + HALATION_WEIGHTS[2] * x[2];
                out[0] = r;
            }
            Kind::Diffusion => *out = x,
        }
    }
}

/// The effects on `image` in place, its radii fractions of its own
/// long edge.
pub fn effects(image: &mut WorkingImage, options: &EffectsOptions) {
    let long = image.width.max(image.height);
    effects_at(image, options, long);
}

/// The effects on `image` in place, its radii fractions of `long`: a
/// tile of a frame whose long edge that is, its origin on every grid's
/// blocks ([`Plan::new`]'s factors) and its margin [`Plan::reach`]. The
/// develop never tiles the effects; [`effects`] is its, and this the
/// tests' check that a tile with its margin is the whole frame.
pub fn effects_at(image: &mut WorkingImage, options: &EffectsOptions, long: usize) {
    if options.is_identity() || image.width == 0 || image.height == 0 {
        return;
    }
    let plan = Plan::new(options, (image.width, image.height), long);
    let spreads: Vec<Vec<f32>> = plan
        .parts
        .iter()
        .map(|part| spread(part, plan.size, block_sums(image, &plan, part)))
        .collect();
    apply(image, &plan, &spreads);
}

/// `part`'s source summed over its blocks, its channels interleaved on
/// the grid: each sum from zero, along each row of the block and the
/// rows in order, as the GPU adds them; a block the edge cuts sums
/// what is there.
pub fn block_sums(image: &WorkingImage, plan: &Plan, part: &Part) -> Vec<f32> {
    let (w, _) = plan.size;
    let (gw, gh) = part.grid;
    let c = part.kind.channels();
    let f = part.factor;
    let mut out = vec![0f32; gw * gh * c];
    out.par_chunks_mut(gw * c)
        .zip(image.data.par_chunks(w * 3 * f))
        .for_each(|(out, rows)| {
            let mut s = [0f32; 3];
            for row in rows.chunks_exact(w * 3) {
                for (i, px) in row.as_chunks::<3>().0.iter().enumerate() {
                    plan.source(part.kind, px, &mut s);
                    let o = &mut out[(i / f) * c..(i / f) * c + c];
                    for (o, s) in o.iter_mut().zip(&s) {
                        *o += s;
                    }
                }
            }
        });
    out
}

/// The spread of `part`'s source from its block sums: each sum made
/// a mean by the pixels its block holds, then the kernel's Gaussians
/// on the grid, weighted and added. Interleaved as the sums are.
pub fn spread(part: &Part, (w, h): (usize, usize), mut sums: Vec<f32>) -> Vec<f32> {
    let (gw, gh) = part.grid;
    let c = part.kind.channels();
    let f = part.factor;
    sums.par_chunks_mut(gw * c)
        .enumerate()
        .for_each(|(y, row)| {
            let rows_here = (h - y * f).min(f);
            for (i, cell) in row.chunks_exact_mut(c).enumerate() {
                let count = (rows_here * (w - i * f).min(f)) as f32;
                for v in cell {
                    *v /= count;
                }
            }
        });
    let mut planes: Vec<Vec<f32>> = (0..c)
        .map(|ch| sums.iter().skip(ch).step_by(c).copied().collect())
        .collect();
    if let Some(pre) = part.pre {
        for plane in &mut planes {
            *plane = gaussian(plane, gw, gh, pre.sigma);
            for v in plane.iter_mut() {
                *v = excess(*v * pre.gain, pre.threshold) / pre.gain;
            }
        }
    }
    let spread: Vec<Vec<f32>> = planes
        .par_iter()
        .map(|plane| {
            let mut out = vec![0f32; gw * gh];
            for &(sigma, weight) in &part.sigmas {
                let g = gaussian(plane, gw, gh, sigma);
                for (o, g) in out.iter_mut().zip(&g) {
                    *o += weight * g;
                }
            }
            out
        })
        .collect();
    let mut out = vec![0f32; gw * gh * c];
    for (ch, plane) in spread.iter().enumerate() {
        for (i, v) in plane.iter().enumerate() {
            out[i * c + ch] = *v;
        }
    }
    out
}

/// The extended box that one of three passes of makes a Gaussian of
/// variance `3 v`: its integer radius `r` and the weight of the two
/// samples just past it, so that its variance is `v` exactly.
pub fn extended_box(v: f32) -> (usize, f32) {
    let v = v.max(0.0);
    let mut r = ((0.25 + 3.0 * v).sqrt() - 0.5).floor().max(0.0) as usize;
    while ((r + 1) * (r + 2)) as f32 / 3.0 <= v {
        r += 1;
    }
    while r > 0 && (r * (r + 1)) as f32 / 3.0 > v {
        r -= 1;
    }
    let rf = r as f32;
    let alpha = (2.0 * rf + 1.0) * (v - rf * (rf + 1.0) / 3.0) / (2.0 * ((rf + 1.0).powi(2) - v));
    (r, alpha.clamp(0.0, 1.0))
}

/// A Gaussian of standard deviation `sigma` on a `w` by `h` plane:
/// three extended boxes along the rows, then down the columns, each
/// window cut by the edge divided by the weight left inside it.
pub fn gaussian(plane: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let (r, alpha) = extended_box(sigma * sigma / 3.0);
    let mut a = plane.to_vec();
    let mut b = vec![0f32; w * h];
    for _ in 0..3 {
        box_rows(&a, &mut b, w, r, alpha);
        std::mem::swap(&mut a, &mut b);
    }
    transpose(&a, &mut b, w, h);
    std::mem::swap(&mut a, &mut b);
    for _ in 0..3 {
        box_rows(&a, &mut b, h, r, alpha);
        std::mem::swap(&mut a, &mut b);
    }
    transpose(&a, &mut b, h, w);
    b
}

fn box_rows(src: &[f32], dst: &mut [f32], w: usize, r: usize, alpha: f32) {
    dst.par_chunks_mut(w).zip(src.par_chunks(w)).for_each_init(
        || vec![0f64; w + 1],
        |prefix, (out, row)| box_line(row, out, prefix, r, alpha),
    );
}

/// One line through the extended box, by prefix sums in double so a
/// dark cell beside a bright one keeps its own value.
/// `prefix` is the thread's, `src.len() + 1` long, written over.
fn box_line(src: &[f32], dst: &mut [f32], prefix: &mut [f64], r: usize, alpha: f32) {
    let n = src.len();
    prefix[0] = 0.0;
    for (i, v) in src.iter().enumerate() {
        prefix[i + 1] = prefix[i] + f64::from(*v);
    }
    let alpha = f64::from(alpha);
    for (x, o) in dst.iter_mut().enumerate() {
        let a = x.saturating_sub(r);
        let b = (x + r + 1).min(n);
        let mut sum = prefix[b] - prefix[a];
        let mut weight = (b - a) as f64;
        if x > r {
            sum += alpha * f64::from(src[x - r - 1]);
            weight += alpha;
        }
        if x + r + 1 < n {
            sum += alpha * f64::from(src[x + r + 1]);
            weight += alpha;
        }
        *o = (sum / weight) as f32;
    }
}

fn transpose(src: &[f32], dst: &mut [f32], w: usize, h: usize) {
    dst.par_chunks_mut(h).enumerate().for_each(|(x, col)| {
        for (y, v) in col.iter_mut().enumerate() {
            *v = src[y * w + x];
        }
    });
}

/// The bilinear read of an interleaved grid `g`, `gw` wide with `c`
/// channels, at a pixel's taps, channel `ch`: along the row on the two
/// rows, then down between them, as the GPU reads it.
#[inline]
fn read(
    g: &[f32],
    gw: usize,
    c: usize,
    ch: usize,
    tx: (usize, usize, f32),
    ty: (usize, usize, f32),
) -> f32 {
    let at = |y: usize, x: usize| g[(y * gw + x) * c + ch];
    let (a, b) = (at(ty.0, tx.0), at(ty.0, tx.1));
    let (cc, d) = (at(ty.1, tx.0), at(ty.1, tx.1));
    let top = a + (b - a) * tx.2;
    let bottom = cc + (d - cc) * tx.2;
    top + (bottom - top) * ty.2
}

/// The spread light put on the picture: the bloom's spread, the
/// halation's in its tint past the pixel's [`shoulder`], and the
/// diffusion's spread less
/// the share of the picture it took, each by its strength. `spreads`
/// are [`spread`]'s, one for each of the plan's parts in order.
pub fn apply(image: &mut WorkingImage, plan: &Plan, spreads: &[Vec<f32>]) {
    let (w, h) = plan.size;
    assert_eq!(
        (image.width, image.height),
        (w, h),
        "a plan for another size"
    );
    assert_eq!(spreads.len(), plan.parts.len());
    let taps: Vec<_> = plan
        .parts
        .iter()
        .map(|p| {
            (
                super::dehaze::taps(w, p.grid.0, p.factor),
                super::dehaze::taps(h, p.grid.1, p.factor),
            )
        })
        .collect();
    image
        .data
        .par_chunks_mut(w * 3)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let mut add = [0f32; 3];
                for ((part, g), (cols, rows)) in plan.parts.iter().zip(spreads).zip(&taps) {
                    let (tx, ty) = (cols[x], rows[y]);
                    let (gw, c) = (part.grid.0, part.kind.channels());
                    match part.kind {
                        Kind::Bloom => {
                            let glow =
                                plan.bloom_light([0, 1, 2].map(|ch| read(g, gw, c, ch, tx, ty)));
                            for (a, v) in add.iter_mut().zip(glow) {
                                *a += v;
                            }
                        }
                        Kind::Halation => {
                            let v = plan.halation_light(read(g, gw, c, 0, tx, ty), px);
                            for ch in 0..3 {
                                add[ch] += plan.halation[ch] * v;
                            }
                        }
                        Kind::Diffusion => {
                            for ch in 0..3 {
                                add[ch] +=
                                    plan.diffusion * (read(g, gw, c, ch, tx, ty) - held(px[ch]));
                            }
                        }
                    }
                }
                for ch in 0..3 {
                    px[ch] += add[ch];
                }
            }
        });
}

#[cfg(test)]
mod tests;
