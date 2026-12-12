//! Fast multi-level foreground estimation: given a picture `I` and an
//! alpha `a`, the foreground `F` and background `B` colors with
//! `I = a F + (1 - a) B` that vary least where the alpha varies least.
//!
//! The method is Thomas Germer, Tobias Uelwer, Stefan Conrad, and
//! Stefan Harmeling, "Fast Multi-Level Foreground Estimation", ICPR
//! 2020. Ported from its authors' implementation in PyMatting,
//! `pymatting/foreground/estimate_foreground_ml.py` at
//! <https://github.com/pymatting/pymatting>, MIT License, Copyright (c)
//! 2020 PyMatting. The level schedule (each level `w0^(i/n)` wide), the
//! nearest-neighbor resizes, the 4-neighbor normal equations with their
//! regularization and gradient weight, the iteration counts (10 at a
//! level no bigger than 32 each way, 2 above), and the coarsest level's
//! start (the mean color where the alpha is over 0.9 for `F`, under 0.1
//! for `B`) are theirs. Ours, and only these:
//!
//! - Red-black Gauss-Seidel updates in place, where PyMatting updates in
//!   place in serial scan order: every pixel of one color of a
//!   checkerboard reads only the other's, so the result does not depend
//!   on the order rows run in, a shader can do the same, and no second
//!   pair of buffers is held.
//! - The clamp after each solve to `[0, peak]`, the picture's largest
//!   value, where PyMatting clamps to `[0, 1]`: a scene-linear picture
//!   runs past 1.
//! - A channel or an alpha that is negative or not a number is taken as
//!   0 (an alpha over 1 as 1), and a channel over [`CEILING`] as that,
//!   where PyMatting assumes valid input.
//! - Where no pixel's alpha is over 0.9 (or under 0.1), that color
//!   starts from the whole picture's mean, so it is defined; a frame of
//!   one pixel is one level.
//! - Level sizes round half away from zero (Rust's `round`), where
//!   Python's `round` takes half to even: a level can be one pixel
//!   larger than PyMatting's.

use rayon::prelude::*;

use crate::image::WorkingImage;

/// The largest channel the estimate takes; a larger one is taken as
/// this, so no sum of a few of them overflows a float.
pub const CEILING: f32 = 65000.0;

/// PyMatting's defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Added to every neighbor's weight, so a flat alpha still ties a
    /// pixel's colors to its neighbors'.
    pub regularization: f32,
    /// Iterations at a level no bigger than `small_size` each way.
    pub small_iterations: usize,
    /// Iterations at a bigger level.
    pub big_iterations: usize,
    pub small_size: usize,
    /// How much an alpha step between neighbors ties their colors.
    pub gradient_weight: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            regularization: 1e-5,
            small_iterations: 10,
            big_iterations: 2,
            small_size: 32,
            gradient_weight: 1.0,
        }
    }
}

/// `F` and `B`, held as the two colors of a checkerboard: a pixel
/// `(x, y)` is in plane `(x + y) % 2` at `y * half + x / 2`.
#[derive(Debug, Clone, PartialEq)]
pub struct Estimate {
    width: usize,
    height: usize,
    half: usize,
    f: [Vec<[f32; 3]>; 2],
    b: [Vec<[f32; 3]>; 2],
}

impl Estimate {
    fn new(width: usize, height: usize, f: [f32; 3], b: [f32; 3]) -> Self {
        let half = width.div_ceil(2);
        let n = half * height;
        Self {
            width,
            height,
            half,
            f: [vec![f; n], vec![f; n]],
            b: [vec![b; n], vec![b; n]],
        }
    }

    #[inline]
    fn at(&self, x: usize, y: usize) -> (usize, usize) {
        ((x + y) % 2, y * self.half + x / 2)
    }

    /// `F` at pixel `i` of the frame.
    pub fn fg(&self, i: usize) -> [f32; 3] {
        let (c, j) = self.at(i % self.width, i / self.width);
        self.f[c][j]
    }

    /// `B` at pixel `i` of the frame.
    pub fn bg(&self, i: usize) -> [f32; 3] {
        let (c, j) = self.at(i % self.width, i / self.width);
        self.b[c][j]
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// `F` and `B` of `image` under `alpha` (a value a pixel, 0 to 1, by
/// the pixel's index). An empty picture gives an empty estimate.
pub fn estimate(
    image: &WorkingImage,
    alpha: impl Fn(usize) -> f32 + Sync,
    options: &Options,
) -> Estimate {
    let (w0, h0) = (image.width, image.height);
    if w0 == 0 || h0 == 0 {
        return Estimate::new(0, 0, [0.0; 3], [0.0; 3]);
    }
    let clean = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, CEILING)
        } else {
            0.0
        }
    };
    let pixel = |i: usize| {
        [
            clean(image.data[3 * i]),
            clean(image.data[3 * i + 1]),
            clean(image.data[3 * i + 2]),
        ]
    };
    let alpha_at = |i: usize| {
        let a = alpha(i);
        if a.is_finite() {
            a.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let peak = (0..w0 * h0)
        .into_par_iter()
        .map(|i| {
            let p = pixel(i);
            p[0].max(p[1]).max(p[2])
        })
        .reduce(|| 0.0f32, f32::max)
        .max(1e-6);
    // The coarsest level's start: the mean color of the sure
    // foreground, of the sure background, and of the whole.
    let mut sums = [[0.0f64; 3]; 3];
    let mut counts = [0usize; 3];
    for i in 0..w0 * h0 {
        let (p, a) = (pixel(i), alpha_at(i));
        for (k, take) in [a > 0.9, a < 0.1, true].into_iter().enumerate() {
            if take {
                for c in 0..3 {
                    sums[k][c] += p[c] as f64;
                }
                counts[k] += 1;
            }
        }
    }
    let mean_of = |k: usize| {
        let k = if counts[k] > 0 { k } else { 2 };
        sums[k].map(|v| (v / counts[k] as f64) as f32)
    };

    let long = w0.max(h0);
    let levels = if long > 1 {
        (long as f64).log2().ceil() as usize
    } else {
        0
    };
    let mut prev = Estimate::new(1, 1, mean_of(0), mean_of(1));
    for level in 0..=levels {
        let (w, h) = if levels == 0 {
            (w0, h0)
        } else {
            let t = level as f64 / levels as f64;
            (
                ((w0 as f64).powf(t).round() as usize).max(1),
                ((h0 as f64).powf(t).round() as usize).max(1),
            )
        };
        // Nearest-neighbor maps from this level to the full picture and
        // to the level before.
        let xs: Vec<usize> = (0..w).map(|x| (x * w0 / w).min(w0 - 1)).collect();
        let ys: Vec<usize> = (0..h).map(|y| (y * h0 / h).min(h0 - 1)).collect();
        let level_alpha: Vec<f32> = (0..w * h)
            .into_par_iter()
            .map(|i| alpha_at(ys[i / w] * w0 + xs[i % w]))
            .collect();
        let mut cur = Estimate::new(w, h, [0.0; 3], [0.0; 3]);
        for y in 0..h {
            let sy = (y * prev.height / h).min(prev.height - 1);
            for x in 0..w {
                let sx = (x * prev.width / w).min(prev.width - 1);
                let (pc, pj) = prev.at(sx, sy);
                let (c, j) = cur.at(x, y);
                cur.f[c][j] = prev.f[pc][pj];
                cur.b[c][j] = prev.b[pc][pj];
            }
        }
        let iterations = if w <= options.small_size && h <= options.small_size {
            options.small_iterations
        } else {
            options.big_iterations
        };
        let half = cur.half;
        for _ in 0..iterations {
            for color in 0..2 {
                let [f0, f1] = &mut cur.f;
                let [b0, b1] = &mut cur.b;
                let (f_me, f_other, b_me, b_other) = if color == 0 {
                    (f0, &*f1, b0, &*b1)
                } else {
                    (f1, &*f0, b1, &*b0)
                };
                f_me.par_chunks_mut(half)
                    .zip(b_me.par_chunks_mut(half))
                    .enumerate()
                    .for_each(|(y, (f_row, b_row))| {
                        for x in ((color + y) % 2..w).step_by(2) {
                            let i = y * w + x;
                            let a0 = level_alpha[i];
                            let a1 = 1.0 - a0;
                            let (mut a00, a01, mut a11) = (a0 * a0, a0 * a1, a1 * a1);
                            let im = pixel(ys[y] * w0 + xs[x]);
                            let mut r0 = im.map(|v| a0 * v);
                            let mut r1 = im.map(|v| a1 * v);
                            let neighbors = [
                                (x.saturating_sub(1), y),
                                ((x + 1).min(w - 1), y),
                                (x, y.saturating_sub(1)),
                                (x, (y + 1).min(h - 1)),
                            ];
                            for (nx, ny) in neighbors {
                                let da = options.regularization
                                    + options.gradient_weight
                                        * (a0 - level_alpha[ny * w + nx]).abs();
                                // A neighbor clamped at the edge is the
                                // pixel itself, of this color.
                                let (fv, bv) = if (nx, ny) == (x, y) {
                                    (f_row[x / 2], b_row[x / 2])
                                } else {
                                    let j = ny * half + nx / 2;
                                    (f_other[j], b_other[j])
                                };
                                a00 += da;
                                a11 += da;
                                for c in 0..3 {
                                    r0[c] += da * fv[c];
                                    r1[c] += da * bv[c];
                                }
                            }
                            let inv = 1.0 / (a00 * a11 - a01 * a01);
                            let (m00, m01, m11) = (inv * a11, -inv * a01, inv * a00);
                            for c in 0..3 {
                                f_row[x / 2][c] = (m00 * r0[c] + m01 * r1[c]).clamp(0.0, peak);
                                b_row[x / 2][c] = (m01 * r0[c] + m11 * r1[c]).clamp(0.0, peak);
                            }
                        }
                    });
            }
        }
        prev = cur;
    }
    prev
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A composite of a known foreground over a known background under
    /// a soft alpha: the estimate meets both where the alpha is
    /// between, closely on the mean.
    #[test]
    fn a_known_composite_is_taken_apart() {
        let (w, h) = (96usize, 80usize);
        let alpha: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                let d = ((x - 48.0).powi(2) + (y - 40.0).powi(2)).sqrt();
                ((26.0 - d) / 8.0 + 0.5).clamp(0.0, 1.0)
            })
            .collect();
        let fg = |x: f32, y: f32| [0.7 + 0.002 * x, 0.3, 0.1 + 0.002 * y];
        let bg = |x: f32, _y: f32| [0.05, 0.2 + 0.003 * x, 0.6];
        let mut data = Vec::new();
        for (i, &a) in alpha.iter().enumerate() {
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            let (f, b) = (fg(x, y), bg(x, y));
            for c in 0..3 {
                data.push(a * f[c] + (1.0 - a) * b[c]);
            }
        }
        let image = WorkingImage::from_data(w, h, data).unwrap();
        let e = estimate(&image, |i| alpha[i], &Options::default());
        let (mut ef, mut eb, mut n) = (0.0f64, 0.0f64, 0usize);
        for (i, &a) in alpha.iter().enumerate() {
            if !(0.1..=0.9).contains(&a) {
                continue;
            }
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            for c in 0..3 {
                ef += (e.fg(i)[c] - fg(x, y)[c]).abs() as f64;
                eb += (e.bg(i)[c] - bg(x, y)[c]).abs() as f64;
            }
            n += 3;
        }
        let (ef, eb) = (ef / n as f64, eb / n as f64);
        assert!(ef < 0.03 && eb < 0.03, "foreground {ef}, background {eb}");
    }

    #[test]
    fn empty_one_pixel_and_nan_are_answered() {
        assert!(estimate(&WorkingImage::new(0, 0), |_| 0.0, &Options::default()).is_empty());
        let one = WorkingImage::from_data(1, 1, vec![0.2, f32::NAN, -0.4]).unwrap();
        let e = estimate(&one, |_| f32::NAN, &Options::default());
        assert!(
            e.fg(0)
                .iter()
                .chain(&e.bg(0))
                .all(|v| v.is_finite() && *v >= 0.0)
        );
        // Odd sizes: every pixel of both colors is solved.
        let odd = WorkingImage::from_data(3, 5, vec![0.3; 45]).unwrap();
        let e = estimate(&odd, |i| (i % 2) as f32, &Options::default());
        for i in 0..15 {
            assert!((e.fg(i)[0] - 0.3).abs() < 0.01 || (e.bg(i)[0] - 0.3).abs() < 0.01);
        }
    }
}
