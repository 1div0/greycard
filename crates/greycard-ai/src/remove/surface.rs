//! A deep hole over a smooth surface: the backdrop round a removed
//! stand, a plain sky round a building. Where everything the hole
//! leaves in view round it is one smooth surface, that surface carried
//! on is the fill, and a model draws worse there: taken
//! down to fill a hole hundreds of pixels deep, LaMa and the remove
//! both continue what they see at the hole's edge, a sliver of the
//! removed thing or the line where it met the surface, into a smear or
//! a ghost across the hole, and at a frame's corner, where the hole has
//! known picture on two sides only, nothing else holds them to the
//! surface.
//!
//! The picture round the hole is read in blocks, as far out as the
//! hole is deep, each block's mean of the known pixels it holds (the
//! grain averaged out), and fitted per channel with a cubic in logs,
//! robustly: the blocks first screened against their median, so a
//! sliver of the removed thing left outside the hole is out of the
//! fit from the start, then a biweight. Sides of the hole at the window's border (the frame's)
//! are absent rather than failures: the fit is read wherever the
//! surround is. An edge in the surround that runs out to the far edge
//! of what is read is another surface (a horizon, a tabletop, a
//! shadow's edge), and blocks off the fit that run from the hole far
//! out into what is read are the picture's own (a shelf, a hot spot),
//! not a sliver; either way the fill is left to the model.
//! Where the fit holds nearly all the blocks closely and they are
//! smooth from one to the next past their grain, the fill is that
//! surface: the band's plane carried on, with the cubic's departure
//! from it (held to what the band showed, its luma a little past that
//! and its chroma not at all, so it cannot turn back on itself or part
//! the channels into a cast) faded out over twice the band's
//! thickness, so a band too thin to tell a curvature gives the plane;
//! and the band's own departure from the fit carried a short way in
//! so the edge does not step. How far the band decides that surface in
//! the hole is read by fitting it again with each quarter of the band
//! left out: where that moves it (a ripple in the paper the cubic
//! follows and runs on with), it is trusted less, and the model's fill
//! stands wherever it is within twice that of the surface; where the
//! model departs by more (a sliver carried across, a ghost), the
//! surface replaces it. The surface is left smooth: the caller
//! puts the frame's grain back, as it does for any fill taken down.

use super::scale::{to_linear, to_srgb};
use super::seam::{PEDESTAL, solve};
use crate::image::Rgbf;
use rayon::prelude::*;

/// The least depth of a hole, in the window's pixels, for its fill to
/// be made from the surface: [`crate::fill::DEPTH`], past which LaMa is
/// taken down and its fill regrained. A shallower hole is the model's,
/// filled at its own pixels, with the middle's correction
/// ([`super::evened`]) over it.
pub const DEPTH: f32 = crate::fill::DEPTH;

/// How many blocks deep the hole is read at: a block is the depth over
/// this, so a deep hole and a shallow one are read alike.
const BLOCKS: f32 = 48.0;

/// The blocks next to the hole, within this many pixels of it, are not
/// read: a removed object's rim (a fringe, a contact shadow) sits
/// there.
const RIM: usize = 8;

/// The least side of a block, in pixels: its mean holds an eighth of a
/// pixel's grain at the most.
const SMALLEST: usize = 8;

/// How far round the hole the surround is read, as a share of its
/// depth.
const REACH: f32 = 1.0;

/// How far from the band's median a block may be, in logs in any
/// channel, to be in the first fit: the screen that keeps a sliver of
/// the removed thing out.
const SCREEN: f64 = 0.15;

/// The robust fit's passes and its biweight's scale in sigmas, and the
/// least sigma, in logs.
const PASSES: usize = 6;
const TUKEY: f64 = 4.685;
const FLOOR: f64 = 0.002;

/// The surface's terms: a cubic in the two coordinates. A lamp's
/// falloff over a band as wide as the hole is deep is not a quadratic
/// in logs to better than a percent.
const TERMS: usize = 10;

/// How rough the band is round the surface, from neighboring blocks'
/// residuals (their differences' spread over root two), in logs in the
/// worst channel: wholly trusted at the first, not at all at the
/// second. A lit backdrop's blocks run a tenth of a percent or two
/// apart; a wall's or foliage's texture at the block's scale, or the
/// grain of a small block, several.
const ROUGH: (f64, f64) = (0.004, 0.008);

/// How closely the surface must fit the band's blocks, the inliers'
/// RMS in logs in the worst channel: wholly trusted at the first, not
/// at all at the second. The surface's own misfit, which a smooth
/// field the cubic cannot follow leaves, and which the fill would
/// carry as a soft error.
const FIT: (f64, f64) = (0.006, 0.01);

/// The share of the band's blocks the fit must hold as inliers: not
/// trusted at all at the first, wholly at the second. A sliver of the
/// removed thing or a soft shadow takes a few percent; a second surface
/// along a side (a horizon) a quarter or more.
const SHARE: (f64, f64) = (0.75, 0.88);

/// The least blocks the band must hold.
const LEAST: usize = 60;

/// How far into the hole the cubic is taken, in the band's thickness:
/// its departure from the plane fades as a Gaussian of the distance
/// from the known over this many thicknesses.
const FADE: f64 = 2.0;

/// How far past the range the cubic departs from the band's plane over
/// the band, in logs of the luma, it may depart in the hole.
const RANGE: f64 = 0.02;

/// How far apart, in logs in any channel, two neighboring blocks'
/// departures from the fit must be for an edge to run between them: a
/// horizon's, a tabletop's, or a sharp shadow's is a tenth or more, a
/// falloff the cubic follows less well (a lens's vignette) and the
/// blocks' grain a few thousandths.
const JUMP: f64 = 0.03;

/// The most blocks at the far edge of what is read round the hole that
/// may hold such an edge.
const EDGES: usize = 1;

/// How far the band's departure from the surface is carried into the
/// hole, in blocks.
const CARRY: f64 = 3.0;

/// How far out through the band, as a share of its depth, the blocks
/// off the surface may run from the hole: a sliver of the removed thing
/// left outside the hole runs a fifth or a quarter of it, a shelf or a
/// hot spot leaving the hole a half or more.
const RUNS_ON: f64 = 0.35;

/// How many runs round the hole the band is cut into to see how well
/// it decides the surface: the fit is made again without each.
const RUNS: usize = 4;

/// How far, in logs of the luma at the hole's blocks, leaving a run of
/// the band out may move the surface, the median over the hole, for the
/// surface to be wholly trusted, and for it not to be at all. Lit paper
/// moves a few thousandths; a ripple in it the cubic follows and runs
/// on with, two to four hundredths.
const DOUBT: (f64, f64) = (0.015, 0.03);

/// Where the model's fill departs from the surface by more than this
/// many times the surface's own doubt there (at least [`AGREE`]), the
/// model is wrong there (a sliver carried across, a ghost) and the
/// surface replaces it, wholly at twice that; nearer, the model's
/// stands, its fine shape with it.
const DOUBTS: f64 = 2.0;
const AGREE: f64 = 0.002;

/// What the surface did, for the log.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    /// The inliers' RMS round the surface, in logs, worst channel.
    pub spread: f32,
    /// How far neighboring blocks' residuals differ, in logs.
    pub rough: f32,
    /// The share of the band's blocks that are inliers.
    pub share: f32,
    /// How much of the fill is the surface, 0 to 1.
    pub strength: f32,
    /// The block's side, in pixels.
    pub block: usize,
}

/// `fill` (sRGB-encoded, in 0 to 1, like `image`) with its pixels under
/// `hole` (nonzero is in it) made the smooth surface the picture round
/// the hole describes, where the hole is deeper than [`DEPTH`] and the
/// surround is that one surface; `fill` as it was and `None` otherwise.
pub fn surfaced(image: &Rgbf, hole: &[f32], fill: &Rgbf) -> (Rgbf, Option<Surface>) {
    let (w, h) = (image.width, image.height);
    if fill.width != w || fill.height != h || hole.len() != w * h || w == 0 || h == 0 {
        return (fill.clone(), None);
    }
    let depth = crate::fill::depth(hole, w, h);
    if depth <= DEPTH {
        return (fill.clone(), None);
    }
    let b = ((depth / BLOCKS).round() as usize).max(SMALLEST);
    let (bw, bh) = (w.div_ceil(b), h.div_ceil(b));
    let nb = bw * bh;

    // Each block's known pixels' mean in linear light, how many there
    // are, whether any of the hole is in it, and its pixel-to-pixel
    // differences' squares and count, for its grain.
    type Row = (
        Vec<[f64; 3]>,
        Vec<usize>,
        Vec<bool>,
        Vec<[f64; 3]>,
        Vec<usize>,
    );
    let rows: Vec<Row> = (0..bh)
        .into_par_iter()
        .map(|by| {
            let mut sum = vec![[0.0f64; 3]; bw];
            let mut count = vec![0usize; bw];
            let mut holed = vec![false; bw];
            let mut steps = vec![[0.0f64; 3]; bw];
            let mut pairs = vec![0usize; bw];
            for y in by * b..((by + 1) * b).min(h) {
                let mut last: Option<[f64; 3]> = None;
                for x in 0..w {
                    let i = y * w + x;
                    let bx = x / b;
                    if x % b == 0 {
                        last = None;
                    }
                    if hole[i] > 0.0 {
                        holed[bx] = true;
                        last = None;
                    } else {
                        count[bx] += 1;
                        let v: [f64; 3] =
                            std::array::from_fn(|k| f64::from(to_linear(image.data[i * 3 + k])));
                        for k in 0..3 {
                            sum[bx][k] += v[k];
                        }
                        if let Some(l) = last {
                            for k in 0..3 {
                                steps[bx][k] += (v[k] - l[k]).powi(2);
                            }
                            pairs[bx] += 1;
                        }
                        last = Some(v);
                    }
                }
            }
            (sum, count, holed, steps, pairs)
        })
        .collect();
    let mut mean = vec![[0.0f64; 3]; nb];
    let mut full = vec![false; nb];
    let mut holed = vec![false; nb];
    // The grain of a block's mean, in logs: its white part alone, half
    // the mean square of the steps between neighbors, so a texture finer
    // than a block is not taken for grain.
    let mut grain = vec![[0.0f64; 3]; nb];
    for (by, (sum, count, hd, steps, pairs)) in rows.into_iter().enumerate() {
        for bx in 0..bw {
            let j = by * bw + bx;
            holed[j] = hd[bx];
            // A block cut by the window's edge counts with half of it.
            let area = (b.min(w - bx * b) * b.min(h - by * b)).max(1);
            full[j] = !hd[bx] && count[bx] * 2 >= area && count[bx] > 0;
            if count[bx] > 0 {
                mean[j] = sum[bx].map(|s| s / count[bx] as f64 + f64::from(PEDESTAL));
                let p = pairs[bx].max(1) as f64;
                grain[j] = std::array::from_fn(|k| {
                    (steps[bx][k] / (2.0 * p) / count[bx] as f64).sqrt() / mean[j][k]
                });
            }
        }
    }

    // Each block's distance from the hole's blocks, in blocks (a
    // chamfer, steps of 1 and 1.4).
    let dist = chamfer(&holed, bw, bh);
    let rim = (RIM as f64 / b as f64).ceil().max(1.0);
    let reach = (f64::from(depth) * f64::from(REACH) / b as f64).max(rim + 2.0);
    let band: Vec<usize> = (0..nb)
        .filter(|&j| full[j] && dist[j] > rim && dist[j] <= reach)
        .collect();
    if band.len() < LEAST {
        log::info!(
            "remove: the fill not made from the surface round it: {} blocks of {b} round the hole",
            band.len()
        );
        return (fill.clone(), None);
    }

    // The surface's coordinates: round the band's middle, in its size.
    let (mut cx, mut cy, mut x0, mut x1, mut y0, mut y1) =
        (0.0, 0.0, f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &j in &band {
        let (x, y) = ((j % bw) as f64, (j / bw) as f64);
        cx += x;
        cy += y;
        (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
    }
    let (cx, cy) = (cx / band.len() as f64, cy / band.len() as f64);
    let size = ((x1 - x0).max(y1 - y0) / 2.0).max(1.0);
    // At a block's middle, `x` and `y` in blocks.
    let terms = |x: f64, y: f64| -> [f64; TERMS] {
        let (u, v) = ((x - cx) / size, (y - cy) / size);
        [
            1.0,
            u,
            v,
            u * u,
            u * v,
            v * v,
            u * u * u,
            u * u * v,
            u * v * v,
            v * v * v,
        ]
    };
    let logs: Vec<[f64; 3]> = band
        .iter()
        .map(|&j| mean[j].map(|v| v.max(1e-6).ln()))
        .collect();
    let at: Vec<[f64; TERMS]> = band
        .iter()
        .map(|&j| terms((j % bw) as f64, (j / bw) as f64))
        .collect();
    let center: [f64; 3] = std::array::from_fn(|k| median(logs.iter().map(|l| l[k]).collect()));
    let mut weights: Vec<f64> = logs
        .iter()
        .map(|l| f64::from(u8::from((0..3).all(|k| (l[k] - center[k]).abs() < SCREEN))))
        .collect();
    let mut surface = [[0.0f64; TERMS]; 3];
    let mut residuals = vec![[0.0f64; 3]; band.len()];
    for _ in 0..PASSES {
        let mut m = vec![0.0f64; TERMS * TERMS];
        let mut r = [
            vec![0.0f64; TERMS],
            vec![0.0f64; TERMS],
            vec![0.0f64; TERMS],
        ];
        for ((t, l), &wt) in at.iter().zip(&logs).zip(&weights) {
            if wt <= 0.0 {
                continue;
            }
            for a in 0..TERMS {
                for c in 0..TERMS {
                    m[a * TERMS + c] += wt * t[a] * t[c];
                }
                for k in 0..3 {
                    r[k][a] += wt * t[a] * l[k];
                }
            }
        }
        for k in 0..3 {
            let Some(c) = solve(m.clone(), r[k].clone(), TERMS) else {
                return (fill.clone(), None);
            };
            surface[k].copy_from_slice(&c);
        }
        for (res, (t, l)) in residuals.iter_mut().zip(at.iter().zip(&logs)) {
            *res = std::array::from_fn(|k| l[k] - dot(&surface[k], t));
        }
        // The scale from the blocks the fit holds: a sliver thrown out
        // by the screen does not widen it.
        let cutoff: [f64; 3] = std::array::from_fn(|k| {
            let held: Vec<f64> = residuals
                .iter()
                .zip(&weights)
                .filter(|(_, w)| **w > 0.0)
                .map(|(r, _)| r[k].abs())
                .collect();
            TUKEY * (1.4826 * median(held)).max(FLOOR)
        });
        for (wt, r) in weights.iter_mut().zip(&residuals) {
            let u = (0..3).map(|k| r[k].abs() / cutoff[k]).fold(0.0, f64::max);
            *wt = if u < 1.0 { (1.0 - u * u).powi(2) } else { 0.0 };
        }
    }
    // The blocks' own grain, the inliers' median in each channel: what
    // the spread and the roughness hold besides the surface's misfit.
    let noise: [f64; 3] = std::array::from_fn(|k| {
        median(
            band.iter()
                .zip(&weights)
                .filter(|(_, w)| **w > 0.0)
                .map(|(&j, _)| grain[j][k])
                .collect(),
        )
    });
    let total = weights.iter().sum::<f64>().max(1e-12);
    let spread = (0..3)
        .map(|k| {
            let seen = weights
                .iter()
                .zip(&residuals)
                .map(|(w, r)| w * r[k] * r[k])
                .sum::<f64>()
                / total;
            (seen - noise[k] * noise[k]).max(0.0).sqrt()
        })
        .fold(0.0, f64::max);
    let inliers = weights.iter().filter(|&&w| w > 0.0).count();
    let share = inliers as f64 / band.len() as f64;
    // The roughness: neighboring inliers' residuals, right and below.
    let mut place = vec![usize::MAX; nb];
    for (p, &j) in band.iter().enumerate() {
        if weights[p] > 0.0 {
            place[j] = p;
        }
    }
    let rough = (0..3)
        .map(|k| {
            let mut d = Vec::with_capacity(2 * band.len());
            for (p, &j) in band.iter().enumerate().filter(|(p, _)| weights[*p] > 0.0) {
                let right = (j % bw + 1 < bw).then_some(j + 1);
                let below = (j + bw < nb).then_some(j + bw);
                for o in [right, below].into_iter().flatten() {
                    if place[o] != usize::MAX {
                        d.push((residuals[p][k] - residuals[place[o]][k]).abs());
                    }
                }
            }
            let seen = 1.4826 * median(d) / 2f64.sqrt();
            (seen * seen - noise[k] * noise[k]).max(0.0).sqrt()
        })
        .fold(0.0, f64::max);
    // An edge in the surround is a sliver of the removed thing only
    // while it stays near the hole: one that runs out to the far edge
    // of what is read is another surface running past the hole (a
    // horizon, a tabletop, a shadow's edge), which the fill must not
    // paint over. A falloff the cubic follows less well runs out there
    // too, but smoothly, block to block.
    let far = band.iter().map(|&j| dist[j]).fold(0.0, f64::max);
    let outer = (far - 1.0).max(rim + 1.0);
    let mut at_band = vec![usize::MAX; nb];
    for (p, &j) in band.iter().enumerate() {
        at_band[j] = p;
    }
    let edges = band
        .iter()
        .enumerate()
        .filter(|&(_, &j)| dist[j] >= outer)
        .filter(|&(p, &j)| {
            let (x, y) = (j % bw, j / bw);
            let near = [
                (x > 0).then(|| j - 1),
                (x + 1 < bw).then(|| j + 1),
                (y > 0).then(|| j - bw),
                (y + 1 < bh).then(|| j + bw),
            ];
            near.into_iter().flatten().any(|o| {
                at_band[o] != usize::MAX
                    && (0..3).any(|k| {
                        // Past the two blocks' grain, too: a step their
                        // grain alone makes is not an edge.
                        let grains = 4.0 * 2f64.sqrt() * grain[j][k].max(grain[o][k]);
                        (residuals[p][k] - residuals[at_band[o]][k]).abs() > JUMP.max(grains)
                    })
            })
        })
        .count();
    if edges > EDGES {
        log::info!(
            "remove: the fill not made from the surface round it: an edge runs past the hole through {edges} blocks of {b} at the far edge of what is read round it"
        );
        return (fill.clone(), None);
    }
    // The blocks the fit throws out that touch the hole, and how far
    // out through the band they run on, joined: a sliver of the removed
    // thing hugs the hole; a shelf, a hot spot, or anything else of the
    // picture's own that leaves the hole runs on, and the model, which
    // sees it, carries it on better than the surface, which does not.
    let mut outlier = vec![false; nb];
    for (p, &j) in band.iter().enumerate() {
        outlier[j] = weights[p] <= 0.0;
    }
    let mut queue: Vec<usize> = (0..nb)
        .filter(|&j| outlier[j] && dist[j] <= rim + 1.5)
        .collect();
    let mut seen = vec![false; nb];
    for &j in &queue {
        seen[j] = true;
    }
    let mut runs_to = rim;
    while let Some(j) = queue.pop() {
        runs_to = runs_to.max(dist[j]);
        let (bx, by) = ((j % bw) as isize, (j / bw) as isize);
        for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))) {
            let (x, y) = (bx + dx, by + dy);
            if x < 0 || y < 0 || x >= bw as isize || y >= bh as isize {
                continue;
            }
            let o = y as usize * bw + x as usize;
            if outlier[o] && !seen[o] {
                seen[o] = true;
                queue.push(o);
            }
        }
    }
    let runs = (runs_to - rim) / (far - rim).max(1.0);
    if runs > RUNS_ON {
        log::info!(
            "remove: the fill not made from the surface round it: something off it runs from the hole {:.0}% of the way out through what is read round it",
            100.0 * runs
        );
        return (fill.clone(), None);
    }
    let strength =
        ramp(FIT.1, FIT.0, spread) * ramp(ROUGH.1, ROUGH.0, rough) * ramp(SHARE.0, SHARE.1, share);
    if strength <= 0.0 || inliers < LEAST {
        log::info!(
            "remove: the fill not made from the surface round it: the surround fits one to {spread:.4}, {rough:.4} block to block in blocks of {b}, {:.0}% of it",
            100.0 * share
        );
        return (fill.clone(), None);
    }

    // The plane fitted to the same inliers by the same weights: what
    // the surface is carried on as past the band's reach.
    let mut m = [0.0f64; 9];
    let mut r = [[0.0f64; 3]; 3];
    for ((t, l), &wt) in at.iter().zip(&logs).zip(&weights) {
        if wt > 0.0 {
            for a in 0..3 {
                for c in 0..3 {
                    m[a * 3 + c] += wt * t[a] * t[c];
                }
                for k in 0..3 {
                    r[k][a] += wt * t[a] * l[k];
                }
            }
        }
    }
    let mut plane = [[0.0f64; 3]; 3];
    for k in 0..3 {
        let Some(c) = solve(m.to_vec(), r[k].to_vec(), 3) else {
            return (fill.clone(), None);
        };
        plane[k].copy_from_slice(&c);
    }
    let flat = |k: usize, t: &[f64; TERMS]| plane[k][0] + plane[k][1] * t[1] + plane[k][2] * t[2];
    // The cubic's departure from the plane, split into its luma (the
    // channels' mean) and each channel's chroma about that, and the
    // range each spans over the band's inliers: in the hole the luma's
    // may run [`RANGE`] past it, the chroma's not at all, so the cubic
    // cannot turn back on itself past what the band showed nor the
    // channels part into a cast.
    let departure = |t: &[f64; TERMS]| -> (f64, [f64; 3]) {
        let d: [f64; 3] = std::array::from_fn(|k| dot(&surface[k], t) - flat(k, t));
        let l = (d[0] + d[1] + d[2]) / 3.0;
        (l, d.map(|d| d - l))
    };
    let (mut luma_lo, mut luma_hi) = (f64::MAX, f64::MIN);
    let (mut chroma_lo, mut chroma_hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for (t, &wt) in at.iter().zip(&weights) {
        if wt > 0.0 {
            let (l, c) = departure(t);
            (luma_lo, luma_hi) = (luma_lo.min(l), luma_hi.max(l));
            for k in 0..3 {
                chroma_lo[k] = chroma_lo[k].min(c[k]);
                chroma_hi[k] = chroma_hi[k].max(c[k]);
            }
        }
    }
    // Each block's distance from the known, and the band's thickness,
    // in blocks: the cubic is taken as far in as the band was thick,
    // fading to the plane past it, so a band too thin to tell a
    // curvature gives the plane.
    let known = chamfer(&full, bw, bh);
    let thick = FADE * far.max(1.0);

    // The band's own departure from the surface, at its inliers, to be
    // carried a short way in: the mean of the residuals within a few
    // blocks, faded by the distance from the band.
    let residual_at: Vec<Option<[f64; 3]>> = {
        let mut v = vec![None; nb];
        for ((&j, r), &wt) in band.iter().zip(&residuals).zip(&weights) {
            if wt > 0.0 {
                v[j] = Some(*r);
            }
        }
        // The ring next to the hole the band skips is read too: it is
        // where the edge meets the fill.
        for j in (0..nb).filter(|&j| full[j] && dist[j] <= rim) {
            let t = terms((j % bw) as f64, (j / bw) as f64);
            let r: [f64; 3] =
                std::array::from_fn(|k| mean[j][k].max(1e-6).ln() - dot(&surface[k], &t));
            if r.iter().all(|r| r.abs() < SCREEN / 3.0) {
                v[j] = Some(r);
            }
        }
        v
    };
    let carry = CARRY.ceil() as isize;
    let carried: Vec<[f64; 3]> = (0..nb)
        .into_par_iter()
        .map(|j| {
            if !holed[j] {
                return [0.0; 3];
            }
            let (bx, by) = ((j % bw) as isize, (j / bw) as isize);
            let (mut s, mut n) = ([0.0f64; 3], 0.0f64);
            for dy in -carry..=carry {
                for dx in -carry..=carry {
                    let (x, y) = (bx + dx, by + dy);
                    if x < 0 || y < 0 || x >= bw as isize || y >= bh as isize {
                        continue;
                    }
                    if let Some(r) = residual_at[y as usize * bw + x as usize] {
                        for k in 0..3 {
                            s[k] += r[k];
                        }
                        n += 1.0;
                    }
                }
            }
            if n == 0.0 {
                return [0.0; 3];
            }
            let fade = (-dist_to_known(j, &full, bw, bh, carry) / CARRY).exp();
            s.map(|s| s / n * fade)
        })
        .collect();

    // The surface at a block's middle (or any point, in blocks), in
    // logs, by a cubic's coefficients: the plane, the departure held to
    // the band's range and faded, and the carried residual.
    let made_at = |cubic: &[[f64; TERMS]; 3], x: f64, y: f64| -> [f64; 3] {
        let t = terms(x, y);
        let c = bilinear(&carried, bw, bh, x, y);
        let fade = (-(bilinear_one(&known, bw, bh, x, y) / thick).powi(2)).exp();
        let d: [f64; 3] = std::array::from_fn(|k| dot(&cubic[k], &t) - flat(k, &t));
        let l = (d[0] + d[1] + d[2]) / 3.0;
        let lc = l.clamp(luma_lo - RANGE, luma_hi + RANGE);
        std::array::from_fn(|k| {
            let ck = (d[k] - l).clamp(chroma_lo[k], chroma_hi[k]);
            flat(k, &t) + fade * (lc + ck) + c[k]
        })
    };

    // How well the band decides the surface in the hole: the band's
    // inliers in four runs round the hole, and the fit made again
    // without each. Where leaving a run out moves the surface, the band
    // does not decide it there (a ripple in the paper the cubic follows
    // and then runs on with), and the model's fill is kept where it is
    // within that much of the surface; where the model departs by more
    // (a sliver carried across, a ghost), the surface replaces it.
    let (mut hx, mut hy, mut hn) = (0.0f64, 0.0f64, 0.0f64);
    for j in (0..nb).filter(|&j| holed[j]) {
        hx += (j % bw) as f64;
        hy += (j / bw) as f64;
        hn += 1.0;
    }
    let (hx, hy) = (hx / hn.max(1.0), hy / hn.max(1.0));
    let mut round: Vec<(f64, usize)> = band
        .iter()
        .enumerate()
        .filter(|(p, _)| weights[*p] > 0.0)
        .map(|(p, &j)| (((j / bw) as f64 - hy).atan2((j % bw) as f64 - hx), p))
        .collect();
    round.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Start the runs past the widest gap in the angles, so one run is
    // not split across the turn.
    let start = (0..round.len())
        .max_by(|&a, &b| {
            let gap = |i: usize| {
                let next = round[(i + 1) % round.len()].0;
                (next - round[i].0).rem_euclid(std::f64::consts::TAU)
            };
            gap(a).total_cmp(&gap(b))
        })
        .map_or(0, |i| (i + 1) % round.len());
    let mut run = vec![usize::MAX; band.len()];
    for i in 0..round.len() {
        run[round[(start + i) % round.len()].1] = i * RUNS / round.len();
    }
    let mut refits: Vec<[[f64; TERMS]; 3]> = Vec::with_capacity(RUNS);
    for left in 0..RUNS {
        let mut m = vec![0.0f64; TERMS * TERMS];
        let mut r = [
            vec![0.0f64; TERMS],
            vec![0.0f64; TERMS],
            vec![0.0f64; TERMS],
        ];
        for (p, ((t, l), &wt)) in at.iter().zip(&logs).zip(&weights).enumerate() {
            if wt <= 0.0 || run[p] == left {
                continue;
            }
            for a in 0..TERMS {
                for c in 0..TERMS {
                    m[a * TERMS + c] += wt * t[a] * t[c];
                }
                for k in 0..3 {
                    r[k][a] += wt * t[a] * l[k];
                }
            }
        }
        let mut cubic = [[0.0f64; TERMS]; 3];
        let mut solved = true;
        for k in 0..3 {
            match solve(m.clone(), r[k].clone(), TERMS) {
                Some(c) => cubic[k].copy_from_slice(&c),
                None => solved = false,
            }
        }
        if solved {
            refits.push(cubic);
        }
    }
    // The model's fill over each block's holed pixels, in logs.
    let fill_rows: Vec<(Vec<[f64; 3]>, Vec<usize>)> = (0..bh)
        .into_par_iter()
        .map(|by| {
            let mut sum = vec![[0.0f64; 3]; bw];
            let mut count = vec![0usize; bw];
            for y in by * b..((by + 1) * b).min(h) {
                for x in 0..w {
                    let i = y * w + x;
                    if hole[i] > 0.0 {
                        for k in 0..3 {
                            sum[x / b][k] += f64::from(to_linear(fill.data[i * 3 + k]));
                        }
                        count[x / b] += 1;
                    }
                }
            }
            (sum, count)
        })
        .collect();
    let (mut model_sum, mut model_count) = (vec![[0.0f64; 3]; nb], vec![0usize; nb]);
    for (by, (sum, count)) in fill_rows.into_iter().enumerate() {
        model_sum[by * bw..(by + 1) * bw].copy_from_slice(&sum);
        model_count[by * bw..(by + 1) * bw].copy_from_slice(&count);
    }
    // Each holed block: how far leaving a run out moves the surface
    // there (its doubt), and how much of the fill there is the surface.
    let luma = |v: [f64; 3]| (v[0] + v[1] + v[2]) / 3.0;
    let judged: Vec<(f64, f64)> = (0..nb)
        .into_par_iter()
        .map(|j| {
            if !holed[j] {
                return (0.0, 0.0);
            }
            let (bx, by) = ((j % bw) as isize, (j / bw) as isize);
            let (x, y) = (bx as f64, by as f64);
            let here = made_at(&surface, x, y);
            let doubt = refits
                .iter()
                .map(|c| (luma(made_at(c, x, y)) - luma(here)).abs())
                .fold(0.0, f64::max);
            // The model's mean over this block and its neighbors' holed
            // pixels: a block's own few at the hole's edge are not read
            // alone.
            let (mut s, mut n) = ([0.0f64; 3], 0usize);
            for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))) {
                let (x, y) = (bx + dx, by + dy);
                if x < 0 || y < 0 || x >= bw as isize || y >= bh as isize {
                    continue;
                }
                let o = y as usize * bw + x as usize;
                for k in 0..3 {
                    s[k] += model_sum[o][k];
                }
                n += model_count[o];
            }
            let model = s.map(|s| (s / n.max(1) as f64 + f64::from(PEDESTAL)).max(1e-6).ln());
            let gap = (0..3)
                .map(|k| (model[k] - here[k]).abs())
                .fold(0.0, f64::max);
            (doubt, ramp(1.0, 2.0, gap / (DOUBTS * doubt).max(AGREE)))
        })
        .collect();
    let holes: Vec<usize> = (0..nb).filter(|&j| holed[j]).collect();
    let doubt = median(holes.iter().map(|&j| judged[j].0).collect());
    let strength = strength * ramp(DOUBT.1, DOUBT.0, doubt);
    if strength <= 0.0 {
        log::info!(
            "remove: the fill not made from the surface round it: leaving a part of the surround out moves it by {doubt:.4} in the hole"
        );
        return (fill.clone(), None);
    }
    let mut replace: Vec<f64> = judged.iter().map(|j| j.1).collect();
    log::info!(
        "remove: the fill made from the surface round it over {:.0}% of the hole, the model's elsewhere; leaving a part of the surround out moves it by {doubt:.4}",
        100.0 * holes.iter().map(|&j| replace[j]).sum::<f64>() / holes.len().max(1) as f64
    );
    // Next to the hole, the blocks take their holed neighbors' most, so
    // the hole's edge pixels between blocks are not held to the model.
    let inner = replace.clone();
    for j in (0..nb).filter(|&j| !holed[j]) {
        let (bx, by) = ((j % bw) as isize, (j / bw) as isize);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (x, y) = (bx + dx, by + dy);
                if x < 0 || y < 0 || x >= bw as isize || y >= bh as isize {
                    continue;
                }
                let o = y as usize * bw + x as usize;
                if holed[o] {
                    replace[j] = replace[j].max(inner[o]);
                }
            }
        }
    }

    // The fill: the surface at each pixel, held to the band's range,
    // the carried departure bilinear between blocks, blended over the
    // model's by the trust and by how much of it is the surface there.
    let mut out = fill.clone();
    out.data
        .par_chunks_mut(w * 3)
        .enumerate()
        .for_each(|(y, row)| {
            let fy = (y as f64 + 0.5) / b as f64 - 0.5;
            for x in 0..w {
                let i = y * w + x;
                if hole[i] <= 0.0 {
                    continue;
                }
                let fx = (x as f64 + 0.5) / b as f64 - 0.5;
                let t = terms(fx, fy);
                let c = bilinear(&carried, bw, bh, fx, fy);
                let d = bilinear_one(&known, bw, bh, fx, fy);
                let fade = (-(d / thick).powi(2)).exp();
                let trust = bilinear_one(&replace, bw, bh, fx, fy);
                let (l, chroma) = departure(&t);
                let l = l.clamp(luma_lo - RANGE, luma_hi + RANGE);
                for k in 0..3 {
                    let ck = chroma[k].clamp(chroma_lo[k], chroma_hi[k]);
                    let s = flat(k, &t) + fade * (l + ck) + c[k];
                    let v = (s.exp() - f64::from(PEDESTAL)) as f32;
                    let made = to_srgb(v);
                    let was = row[x * 3 + k];
                    row[x * 3 + k] = was + (made - was) * (strength * trust) as f32;
                }
            }
        });
    let surface = Surface {
        spread: spread as f32,
        rough: rough as f32,
        share: share as f32,
        strength: strength as f32,
        block: b,
    };
    (out, Some(surface))
}

/// The distance in blocks from block `j` to the nearest fully known
/// one, up to `limit` (and `limit + 1` past it).
fn dist_to_known(j: usize, full: &[bool], bw: usize, bh: usize, limit: isize) -> f64 {
    let (bx, by) = ((j % bw) as isize, (j / bw) as isize);
    let mut best = (limit + 1) as f64;
    for dy in -limit..=limit {
        for dx in -limit..=limit {
            let (x, y) = (bx + dx, by + dy);
            if x < 0 || y < 0 || x >= bw as isize || y >= bh as isize {
                continue;
            }
            if full[y as usize * bw + x as usize] {
                best = best.min(((dx * dx + dy * dy) as f64).sqrt());
            }
        }
    }
    best
}

/// `v` (a grid `bw` × `bh` of block values) at `(x, y)` in blocks,
/// bilinear, held at the grid's edges.
fn bilinear(v: &[[f64; 3]], bw: usize, bh: usize, x: f64, y: f64) -> [f64; 3] {
    let x = x.clamp(0.0, (bw - 1) as f64);
    let y = y.clamp(0.0, (bh - 1) as f64);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(bw - 1), (y0 + 1).min(bh - 1));
    let (ax, ay) = (x - x0 as f64, y - y0 as f64);
    std::array::from_fn(|k| {
        let top = v[y0 * bw + x0][k] * (1.0 - ax) + v[y0 * bw + x1][k] * ax;
        let bottom = v[y1 * bw + x0][k] * (1.0 - ax) + v[y1 * bw + x1][k] * ax;
        top * (1.0 - ay) + bottom * ay
    })
}

/// `v` (a grid `bw` × `bh`) at `(x, y)` in blocks, bilinear, held at
/// the grid's edges.
fn bilinear_one(v: &[f64], bw: usize, bh: usize, x: f64, y: f64) -> f64 {
    let x = x.clamp(0.0, (bw - 1) as f64);
    let y = y.clamp(0.0, (bh - 1) as f64);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(bw - 1), (y0 + 1).min(bh - 1));
    let (ax, ay) = (x - x0 as f64, y - y0 as f64);
    let top = v[y0 * bw + x0] * (1.0 - ax) + v[y0 * bw + x1] * ax;
    let bottom = v[y1 * bw + x0] * (1.0 - ax) + v[y1 * bw + x1] * ax;
    top * (1.0 - ay) + bottom * ay
}

/// Each block's distance from the nearest `seed` block, by a two-pass
/// chamfer (1 straight, 1.4 diagonal); far where there is none.
fn chamfer(seed: &[bool], w: usize, h: usize) -> Vec<f64> {
    let far = (w + h) as f64 * 2.0;
    let mut d: Vec<f64> = seed.iter().map(|&s| if s { 0.0 } else { far }).collect();
    let at = |d: &[f64], x: isize, y: isize| {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            far
        } else {
            d[y as usize * w + x as usize]
        }
    };
    for y in 0..h as isize {
        for x in 0..w as isize {
            let i = y as usize * w + x as usize;
            let best = (at(&d, x - 1, y) + 1.0)
                .min(at(&d, x, y - 1) + 1.0)
                .min(at(&d, x - 1, y - 1) + 1.4)
                .min(at(&d, x + 1, y - 1) + 1.4);
            d[i] = d[i].min(best);
        }
    }
    for y in (0..h as isize).rev() {
        for x in (0..w as isize).rev() {
            let i = y as usize * w + x as usize;
            let best = (at(&d, x + 1, y) + 1.0)
                .min(at(&d, x, y + 1) + 1.0)
                .min(at(&d, x + 1, y + 1) + 1.4)
                .min(at(&d, x - 1, y + 1) + 1.4);
            d[i] = d[i].min(best);
        }
    }
    d
}

/// 0 at `from`, 1 at `to`, linear between and held past either end.
fn ramp(from: f64, to: f64, x: f64) -> f64 {
    ((x - from) / (to - from)).clamp(0.0, 1.0)
}

fn dot(a: &[f64; TERMS], b: &[f64; TERMS]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mid = v.len() / 2;
    *v.select_nth_unstable_by(mid, |a, b| a.total_cmp(b)).1
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: usize = 768;

    /// A seeded standard normal from a pixel's place and a channel.
    fn normal(i: usize, c: usize) -> f64 {
        let hash = |s: u64| {
            let mut z = (i as u64)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(s.wrapping_mul(0xBF58_476D_1CE4_E5B9));
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
        };
        let (u, v) = (hash(c as u64 + 1).max(1e-12), hash(c as u64 + 7));
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }

    /// Seamless paper lit from beyond the far corner: a lamp's falloff,
    /// no quadratic or cubic in logs, a stop darker into the frame's
    /// corner, warmer to the right and cooler down. Linear.
    fn paper(x: f64, y: f64) -> [f64; 3] {
        let (dx, dy) = (x - 0.75, y - 0.7);
        let l = 0.24 / (1.0 + (dx * dx + dy * dy) / 1.2).powf(1.2) * (1.0 - 0.04 * x * y);
        [l * (1.0 + 0.05 * x), l, l * (0.96 - 0.04 * y)]
    }

    /// What lies round the hole.
    #[derive(Clone, Copy, PartialEq)]
    enum Ground {
        Paper,
        /// A plaster wall: the paper under a texture at every scale.
        Wall,
        /// A floor's edge across the hole and its band.
        Floor,
    }

    struct Scene {
        image: Rgbf,
        hole: Vec<f32>,
        truth: Vec<[f64; 3]>,
        set: Vec<bool>,
    }

    /// The window: the hole the top left corner cut off by a diagonal,
    /// `leg` of the side along each border, over a dark textured set
    /// with a hard straight edge; with `sliver`, the set's edge runs
    /// out past the hole along the top border. Under a low ISO's grain,
    /// sRGB-encoded.
    fn scene(leg: f64, sliver: bool, ground: Ground) -> Scene {
        let s = SIDE as f64;
        let n = SIDE * SIDE;
        let (mut data, mut hole, mut truth, mut set) = (
            Vec::with_capacity(n * 3),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
        );
        for i in 0..n {
            let (x, y) = ((i % SIDE) as f64 / s, (i / SIDE) as f64 / s);
            let mut p = paper(x, y);
            match ground {
                Ground::Paper => {}
                Ground::Wall => {
                    let t = 1.0
                        + 0.04 * (x * 61.0 + 1.3 * (y * 17.0).sin()).sin()
                        + 0.03 * (y * 43.0 + 0.7 * (x * 29.0).cos()).cos()
                        + 0.02 * (x * 173.0).sin() * (y * 151.0).sin();
                    p = p.map(|v| v * t);
                }
                Ground::Floor => {
                    if y > 0.3 + 0.1 * x {
                        p = [p[0] * 0.55, p[1] * 0.5, p[2] * 0.42];
                    }
                }
            }
            let on_set = if sliver {
                x / (1.12 * leg) + y / (0.6 * leg) < 1.0
            } else {
                x / (0.8 * leg) + y / (0.8 * leg) < 1.0
            };
            let v = if on_set {
                let t = 1.0 + 0.25 * (x * 90.0).sin() * (y * 70.0).cos();
                [0.045 * t, 0.038 * t, 0.03 * t]
            } else {
                p
            };
            for (c, &v) in v.iter().enumerate() {
                let sigma = (0.000_08 * v + 2e-7).sqrt();
                data.push(to_srgb((v + sigma * normal(i, c)) as f32));
            }
            hole.push(f32::from(u8::from(x / leg + y / leg < 1.0)));
            truth.push(p);
            set.push(on_set);
        }
        Scene {
            image: Rgbf::new(SIDE, SIDE, data),
            hole,
            truth,
            set,
        }
    }

    /// A model's fill at a fraction of the window's pixels: the set's
    /// edge carried on across the hole from where it meets the hole's
    /// border, the set dark behind it, the paper beyond it 4% light.
    fn continued(sc: &Scene) -> Rgbf {
        let mut out = sc.image.clone();
        for i in (0..sc.hole.len()).filter(|&i| sc.hole[i] > 0.0) {
            let v = if sc.set[i] {
                [0.045, 0.038, 0.03]
            } else {
                sc.truth[i].map(|v| v * 1.04)
            };
            for c in 0..3 {
                out.data[i * 3 + c] = to_srgb(v[c] as f32);
            }
        }
        out
    }

    /// How `out` departs from the paper under the hole, in logs of the
    /// luma through blocks of 16 (the grain out of it): the worst
    /// block, the RMS of them, and the mean of those along the hole's
    /// edge (a step).
    fn departure(sc: &Scene, out: &Rgbf) -> (f64, f64, f64) {
        const B: usize = 16;
        let nb = SIDE / B;
        let luma = |v: [f64; 3]| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
        let mut blocks = vec![(0.0f64, 0.0f64, 0usize, false); nb * nb];
        for i in 0..SIDE * SIDE {
            let b = &mut blocks[(i / SIDE / B) * nb + (i % SIDE) / B];
            if sc.hole[i] > 0.0 {
                let v: [f64; 3] =
                    std::array::from_fn(|c| f64::from(to_linear(out.data[i * 3 + c])));
                b.0 += luma(v);
                b.1 += luma(sc.truth[i]);
                b.2 += 1;
            } else {
                b.3 = true;
            }
        }
        let (mut worst, mut sq, mut n, mut edge, mut edges) = (0.0f64, 0.0, 0, 0.0, 0);
        for b in blocks.iter().filter(|b| b.2 * 2 >= B * B) {
            let e = (b.0 / b.1).ln();
            worst = worst.max(e.abs());
            sq += e * e;
            n += 1;
            if b.3 {
                edge += e;
                edges += 1;
            }
        }
        (worst, (sq / n as f64).sqrt(), edge / edges.max(1) as f64)
    }

    /// A corner of a frame cut off over a lit backdrop, the set behind
    /// it continued into the hole by the model: made from the surface,
    /// the fill is the paper to within 1.5% RMS and 6% at the worst
    /// block (the corner's tip, as far from the band as the hole is
    /// deep), with no step at the edge, where the model's was off by
    /// the set's whole darkness. A sliver of the set left outside the
    /// hole on the top border does not move it.
    #[test]
    fn a_corner_over_paper_is_the_paper_carried_on() {
        for sliver in [false, true] {
            let sc = scene(0.56, sliver, Ground::Paper);
            let fill = continued(&sc);
            let (worst, rms, _) = departure(&sc, &fill);
            assert!(worst > 1.0 && rms > 0.3, "the model's: {worst} {rms}");
            let (out, s) = surfaced(&sc.image, &sc.hole, &fill);
            let s = s.expect("made from the surface");
            assert_eq!(s.strength, 1.0, "{s:?}");
            let (worst, rms, edge) = departure(&sc, &out);
            assert!(rms < 0.015, "sliver {sliver}: RMS {rms}");
            assert!(worst < 0.06, "sliver {sliver}: worst {worst}");
            assert!(edge.abs() < 0.004, "sliver {sliver}: step {edge}");
            // Outside the hole, the picture to the bit.
            for i in (0..sc.hole.len()).filter(|&i| sc.hole[i] <= 0.0) {
                assert_eq!(out.data[i * 3..i * 3 + 3], fill.data[i * 3..i * 3 + 3]);
            }
        }
    }

    /// A wall's texture round the hole, or a floor's edge across it and
    /// its band, is not one smooth surface: the model's fill stands.
    #[test]
    fn a_textured_or_divided_surround_is_left_to_the_model() {
        for ground in [Ground::Wall, Ground::Floor] {
            let sc = scene(0.56, false, ground);
            let fill = continued(&sc);
            let (out, s) = surfaced(&sc.image, &sc.hole, &fill);
            assert!(s.is_none(), "{s:?}");
            assert_eq!(out.data, fill.data);
        }
    }

    /// A hole no deeper than LaMa fills at its own pixels is the
    /// model's, with the middle's correction over it.
    #[test]
    fn a_shallow_hole_is_left_to_the_model() {
        // Legs of 80 pixels: under 64 deep.
        let sc = scene(80.0 / SIDE as f64, false, Ground::Paper);
        assert!(crate::fill::depth(&sc.hole, SIDE, SIDE) <= DEPTH);
        let fill = continued(&sc);
        let (out, s) = surfaced(&sc.image, &sc.hole, &fill);
        assert!(s.is_none());
        assert_eq!(out.data, fill.data);
    }

    /// A window of `truth` (linear) under the same grain, the hole where
    /// `hole` says, no set.
    fn plain(truth: impl Fn(f64, f64) -> [f64; 3], hole: impl Fn(f64, f64) -> bool) -> Scene {
        grainy(1.0, truth, hole)
    }

    /// [`plain`] under `grain` times the grain.
    fn grainy(
        grain: f64,
        truth: impl Fn(f64, f64) -> [f64; 3],
        hole: impl Fn(f64, f64) -> bool,
    ) -> Scene {
        let s = SIDE as f64;
        let n = SIDE * SIDE;
        let (mut data, mut holes, mut truths) = (
            Vec::with_capacity(n * 3),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
        );
        for i in 0..n {
            let (x, y) = ((i % SIDE) as f64 / s, (i / SIDE) as f64 / s);
            let t = truth(x, y);
            for (c, &v) in t.iter().enumerate() {
                let sigma = grain * (0.000_08 * v + 2e-7).sqrt();
                data.push(to_srgb((v + sigma * normal(i, c)) as f32));
            }
            holes.push(f32::from(u8::from(hole(x, y))));
            truths.push(t);
        }
        Scene {
            image: Rgbf::new(SIDE, SIDE, data),
            hole: holes,
            truth: truths,
            set: vec![false; n],
        }
    }

    /// A blue sky, brighter up and a little to the left.
    fn sky(x: f64, y: f64) -> [f64; 3] {
        let l = 0.3 * (-0.9 * y).exp() * (1.0 - 0.15 * x);
        [l * 0.75, l * 0.9, l * 1.15]
    }

    /// Ground along the bottom border, the hole in the bottom left
    /// corner reaching it: the ground runs on past the hole through all
    /// that is read round it, so it is another surface, not a sliver,
    /// and is not painted over with sky.
    #[test]
    fn a_surface_running_on_past_the_hole_is_left_to_the_model() {
        let sc = plain(
            |x, y| {
                let s = sky(x, y);
                if 1.0 - y < 0.06 + 0.05 * x {
                    [s[0] * 0.66, s[1] * 0.6, s[2] * 0.48]
                } else {
                    s
                }
            },
            |x, y| x + (1.0 - y) < 0.5,
        );
        let fill = continued(&sc);
        let (out, s) = surfaced(&sc.image, &sc.hole, &fill);
        assert!(s.is_none(), "{s:?}");
        assert_eq!(out.data, fill.data);
    }

    /// The top of the frame taken out across its width, a band of sky
    /// a seventh as deep as the hole left under it: too thin to tell a
    /// curvature, the sky's plane is carried up, brightening as the sky
    /// does, within 2% RMS and 6% at the worst, and the channels do not
    /// part into a cast.
    #[test]
    fn a_thin_band_carries_its_plane_on() {
        let sc = plain(sky, |_, y| y < 0.85);
        let fill = continued(&sc);
        let (out, s) = surfaced(&sc.image, &sc.hole, &fill);
        assert!(s.is_some());
        let (worst, rms, edge) = departure(&sc, &out);
        assert!(rms < 0.02 && worst < 0.06, "{worst} {rms}");
        assert!(edge.abs() < 0.004, "{edge}");
        // The blue over the red, against the sky's, at the top.
        let ratio = |img: &dyn Fn(usize, usize) -> f64| {
            let (mut sum, mut n) = (0.0, 0.0);
            for y in 0..SIDE / 10 {
                for x in 0..SIDE {
                    sum += img(x, y);
                    n += 1.0;
                }
            }
            sum / n
        };
        let cast = ratio(&|x, y| {
            let i = (y * SIDE + x) * 3;
            (f64::from(to_linear(out.data[i + 2])) / f64::from(to_linear(out.data[i]))).ln()
        }) - (1.15f64 / 0.75).ln();
        assert!(cast.abs() < 0.01, "{cast}");
    }

    /// A model's fill that is the truth: what LaMa gives where it reads
    /// the surround right.
    fn right(sc: &Scene) -> Rgbf {
        let mut out = sc.image.clone();
        for i in (0..sc.hole.len()).filter(|&i| sc.hole[i] > 0.0) {
            for c in 0..3 {
                out.data[i * 3 + c] = to_srgb(sc.truth[i][c] as f32);
            }
        }
        out
    }

    /// The frame's corner over paper with a ripple a hundredth deep: the
    /// band fits a cubic closely, but the cubic follows the ripple and
    /// runs on with it, so leaving a part of the band out moves it by
    /// several hundredths in the hole. The model's fill, right here,
    /// stands, where the surface carried on was off by a fifth.
    #[test]
    fn a_rippled_paper_is_left_to_the_model() {
        let sc = plain(
            |x, y| {
                let t = 1.0 + 0.01 * ((x * 0.8 + y * 0.6) * std::f64::consts::TAU / 0.2).sin();
                paper(x, y).map(|v| v * t)
            },
            |x, y| x + y < 0.56,
        );
        let fill = right(&sc);
        let (out, _) = surfaced(&sc.image, &sc.hole, &fill);
        let (worst, rms, _) = departure(&sc, &out);
        assert!(worst < 0.02 && rms < 0.01, "{worst} {rms}");
    }

    /// A shelf from the frame's left border across the hole, stopping
    /// in the band: off the surface, it runs from the hole half the way
    /// out through the band, so it is the picture's own, not a sliver of
    /// the removed thing, and the model, which carries it on, stands.
    #[test]
    fn a_shelf_leaving_the_hole_is_left_to_the_model() {
        let sc = plain(
            |x, y| {
                let p = paper(x, y);
                if y > 0.3 && y < 0.38 && x < 0.5 {
                    p.map(|v| v * 0.6)
                } else {
                    p
                }
            },
            |x, y| x + y < 0.56,
        );
        let fill = right(&sc);
        let (out, s) = surfaced(&sc.image, &sc.hole, &fill);
        assert!(s.is_none(), "{s:?}");
        assert_eq!(out.data, fill.data);
    }

    /// Six times the grain (a high ISO): the blocks' grain is not taken
    /// for an edge running past the hole, nor for the surface's misfit,
    /// and the corner over paper is still made from it.
    #[test]
    fn a_high_isos_grain_still_gives_the_surface() {
        let sc = grainy(6.0, paper, |x, y| x + y < 0.56);
        let fill = continued(&sc);
        let (out, s) = surfaced(&sc.image, &sc.hole, &fill);
        let s = s.expect("made from the surface");
        let (worst, rms, _) = departure(&sc, &out);
        assert!(rms < 0.03 && worst < 0.08, "{s:?}: {worst} {rms}");
    }
}
