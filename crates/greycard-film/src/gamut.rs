//! Gamut compression at both ends of the model: the input's, which
//! pulls chromaticities outside the spectral locus back in along rays
//! from the film's white before the spectral upsampling reads them,
//! and the output's, which pulls the scan into the output space's RGB
//! cube by a knee on perceptual chroma and a one-sided knee on
//! lightness.
//!
//! Ported from spektrafilm (https://github.com/andreavolpato/spektrafilm),
//! `src/spektrafilm/utils/gamut_compression.py` (`reinhard_knee`,
//! `spectral_locus_xy`, `_ray_polygon_distance`, `compress_xy_radial`,
//! `_compress_lightness`, `_build_polar_perceptual_c_max_table`,
//! `_c_max_lookup`, `compress_rgb_oklch_chroma`,
//! `compress_rgb_cam16ucs_chroma`, and their defaults), copyright 2026
//! Andrea Volpato, GPL-3.0-or-later as the project's CITATION.cff
//! states it.

use crate::cie;
use crate::color::{self, Cam16Ucs, M3, RgbSpace};

/// The Reinhard knee on a normalized distance: identity up to
/// `threshold`, rising to `limit` asymptotically past it.
pub fn reinhard_knee(d: f64, threshold: f64, limit: f64, power: f64) -> f64 {
    if d > threshold {
        let s = limit - threshold;
        let x = (d - threshold) / s;
        threshold + s * x / (1.0 + x.powf(power)).powf(1.0 / power)
    } else {
        d
    }
}

/// A knee's threshold, limit, and power.
pub type Knee = (f64, f64, f64);

/// Upstream's input knee: a soft roll-off over the whole range.
pub const INPUT_KNEE: Knee = (0.0, 1.0, 6.0);

/// The CIE 1931 spectral locus at 5 nm from 380 to 700 nm, closed: its
/// first point repeated at the end.
pub fn spectral_locus() -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = (0..=64)
        .map(|i| {
            let [x, y, z] = cie::CMF_1931_2[i];
            let s = (x + y + z).max(1e-12);
            [x / s, y / s]
        })
        .collect();
    out.push(out[0]);
    out
}

/// How far along a unit `direction` from `origin` the ray first meets
/// the closed polygon; infinite when it misses.
pub(crate) fn ray_polygon_distance(
    origin: [f64; 2],
    direction: [f64; 2],
    polygon: &[[f64; 2]],
) -> f64 {
    let mut t_min = f64::INFINITY;
    let [dx, dy] = direction;
    for w in polygon.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let denom = dx * ey - dy * ex;
        if denom.abs() <= 1e-12 {
            continue;
        }
        let ox = origin[0] - a[0];
        let oy = origin[1] - a[1];
        let t = (-ox * ey + oy * ex) / denom;
        let s = (-ox * dy + oy * dx) / denom;
        if t > 1e-9 && (0.0..=1.0).contains(&s) && t < t_min {
            t_min = t;
        }
    }
    t_min
}

/// A chromaticity compressed toward the locus along its ray from
/// `white`: its distance over the boundary's passes through the knee.
/// Hue, as dominant wavelength, is kept.
pub fn compress_xy_radial(
    xy: [f64; 2],
    white: [f64; 2],
    knee: Knee,
    locus: &[[f64; 2]],
) -> [f64; 2] {
    let delta = [xy[0] - white[0], xy[1] - white[1]];
    let dist = delta[0].hypot(delta[1]);
    if dist < 1e-9 {
        return xy;
    }
    let safe = dist.max(1e-12);
    let dir = [delta[0] / safe, delta[1] / safe];
    let boundary = ray_polygon_distance(white, dir, locus);
    let d = dist / boundary.max(1e-12);
    let dc = reinhard_knee(d, knee.0, knee.1, knee.2);
    [
        white[0] + dir[0] * dc * boundary,
        white[1] + dir[1] * dc * boundary,
    ]
}

/// The output compression's perceptual space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputSpace {
    /// None: the scan as it comes, which may leave the cube.
    Off,
    /// OkLCh: darktable's port and upstream before CAM16-UCS.
    Oklch,
    /// CAM16-UCS under display viewing, upstream's default.
    Cam16Ucs,
}

/// How the scan is pulled into the output cube.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputCompress {
    pub space: OutputSpace,
    /// The knee on chroma over the cube's chroma at that lightness and
    /// hue.
    pub knee: Knee,
    /// The one-sided knee on lightness over white's, or None.
    pub lightness: Option<Knee>,
    /// The knee mirrored about mid lightness as well, lifting the
    /// darks toward a floor: upstream's earlier form, which its
    /// regression baselines were made with. Off in upstream now.
    pub lightness_two_sided: bool,
}

impl Default for OutputCompress {
    /// Upstream's `OutputGamutCompressSpec`.
    fn default() -> Self {
        Self {
            space: OutputSpace::Cam16Ucs,
            knee: (0.0, 1.0, 6.0),
            lightness: Some((0.7, 1.0, 2.2)),
            lightness_two_sided: false,
        }
    }
}

impl OutputCompress {
    /// The compression upstream's regression baselines were made with:
    /// OkLCh, the lightness knee two-sided.
    pub fn baselines() -> Self {
        Self {
            space: OutputSpace::Oklch,
            lightness_two_sided: true,
            ..Self::default()
        }
    }
}

/// CAM16-UCS's viewing conditions here: display review.
const CAM16_L_A: f64 = 64.0;
const CAM16_Y_B: f64 = 20.0;
const CMAX_N_L: usize = 64;
const CMAX_N_H: usize = 720;
const CMAX_BISECT: usize = 18;

/// The perceptual space's forward and inverse at Y = 1 for white.
#[derive(Debug, Clone)]
enum Perceptual {
    Oklab,
    Cam16(Box<Cam16Ucs>),
}

impl Perceptual {
    fn forward(&self, xyz: [f64; 3]) -> [f64; 3] {
        match self {
            Self::Oklab => color::xyz_to_oklab(xyz),
            Self::Cam16(c) => c.forward(xyz),
        }
    }

    fn inverse(&self, lab: [f64; 3]) -> [f64; 3] {
        match self {
            Self::Oklab => color::oklab_to_xyz(lab),
            Self::Cam16(c) => c.inverse(lab),
        }
    }
}

/// The output compressor for one output space, its cube's chroma
/// table built.
#[derive(Debug, Clone)]
pub struct OutputCompressor {
    spec: OutputCompress,
    to_xyz: M3,
    from_xyz: M3,
    space: Option<Perceptual>,
    l_white: f64,
    l_grid: (f64, f64),
    c_max: Vec<f64>,
}

impl OutputCompressor {
    /// Build the table: for each of 64 lightnesses and 720 hues, the
    /// largest chroma whose color is in the cube, by 18 bisections.
    pub fn new(spec: OutputCompress, output: RgbSpace) -> Self {
        let white = color::xy_to_xyz(output.white());
        let (space, l_grid, upper) = match spec.space {
            OutputSpace::Off => (None, (0.0, 1.0), 0.0),
            OutputSpace::Oklch => (Some(Perceptual::Oklab), (0.02, 1.0), 0.5),
            OutputSpace::Cam16Ucs => (
                Some(Perceptual::Cam16(Box::new(Cam16Ucs::new(
                    white, CAM16_L_A, CAM16_Y_B,
                )))),
                (1.0, 110.0),
                150.0,
            ),
        };
        let l_white = match &space {
            Some(Perceptual::Cam16(c)) => c.forward(white)[0],
            _ => 1.0,
        };
        let to_xyz = output.to_xyz();
        let from_xyz = output.from_xyz();
        let mut c_max = Vec::new();
        if let Some(p) = &space {
            c_max = vec![0.0; CMAX_N_L * CMAX_N_H];
            for li in 0..CMAX_N_L {
                let l = l_grid.0 + (l_grid.1 - l_grid.0) * li as f64 / (CMAX_N_L - 1) as f64;
                for hi in 0..CMAX_N_H {
                    let h = -std::f64::consts::PI
                        + 2.0 * std::f64::consts::PI * hi as f64 / CMAX_N_H as f64;
                    let (sin, cos) = h.sin_cos();
                    let (mut lo, mut up) = (0.0, upper);
                    for _ in 0..CMAX_BISECT {
                        let mid = (lo + up) * 0.5;
                        let rgb = color::mulv(&from_xyz, p.inverse([l, mid * cos, mid * sin]));
                        let inside = rgb.iter().all(|v| (-1e-6..=1.0 + 1e-6).contains(v));
                        if inside {
                            lo = mid;
                        } else {
                            up = mid;
                        }
                    }
                    c_max[li * CMAX_N_H + hi] = lo;
                }
            }
        }
        Self {
            spec,
            to_xyz,
            from_xyz,
            space,
            l_white,
            l_grid,
            c_max,
        }
    }

    /// The cube's chroma at a lightness and hue, bilinear in the table.
    fn c_max_at(&self, l: f64, h: f64) -> f64 {
        let (l0, l1) = self.l_grid;
        let l = l.clamp(l0, l1);
        let step = 2.0 * std::f64::consts::PI / CMAX_N_H as f64;
        let h_idx = (h + std::f64::consts::PI) / step;
        let hf = h_idx.floor();
        let h_lo = (hf as i64).rem_euclid(CMAX_N_H as i64) as usize;
        let h_hi = (h_lo + 1) % CMAX_N_H;
        let h_frac = h_idx - hf;
        let l_idx = (l - l0) / (l1 - l0) * (CMAX_N_L - 1) as f64;
        let l_lo = (l_idx.floor() as i64).clamp(0, CMAX_N_L as i64 - 2) as usize;
        let l_frac = l_idx - l_lo as f64;
        let t = |li: usize, hi: usize| self.c_max[li * CMAX_N_H + hi];
        t(l_lo, h_lo) * (1.0 - l_frac) * (1.0 - h_frac)
            + t(l_lo, h_hi) * (1.0 - l_frac) * h_frac
            + t(l_lo + 1, h_lo) * l_frac * (1.0 - h_frac)
            + t(l_lo + 1, h_hi) * l_frac * h_frac
    }

    /// A linear RGB in the output space, compressed.
    pub fn apply(&self, rgb: [f64; 3]) -> [f64; 3] {
        let Some(space) = &self.space else {
            return rgb;
        };
        let xyz = color::mulv(&self.to_xyz, rgb);
        let [mut l, a, b] = space.forward(xyz);
        if let Some((t, lim, p)) = self.spec.lightness {
            let mut n = l / self.l_white;
            n = reinhard_knee(n, t, lim, p);
            if self.spec.lightness_two_sided {
                n = 1.0 - reinhard_knee(1.0 - n, t, lim, p);
            }
            l = n * self.l_white;
        }
        let c = a.hypot(b);
        let h = b.atan2(a);
        let c_max = self.c_max_at(l, h).max(1e-9);
        let (t, lim, p) = self.spec.knee;
        let c_new = reinhard_knee(c / c_max, t, lim, p) * c_max;
        let xyz = space.inverse([l, c_new * h.cos(), c_new * h.sin()]);
        color::mulv(&self.from_xyz, xyz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_knee_is_identity_below_and_bounded_above() {
        assert_eq!(reinhard_knee(0.5, 0.7, 1.0, 2.2), 0.5);
        let mut last = 0.7;
        for i in 1..200 {
            let d = 0.7 + i as f64 * 0.05;
            let k = reinhard_knee(d, 0.7, 1.0, 2.2);
            assert!(k > last && k < 1.0, "{d}: {k}");
            last = k;
        }
        // From zero with power 6: x / (1 + x^6)^(1/6).
        let k = reinhard_knee(1.0, 0.0, 1.0, 6.0);
        assert!((k - 2f64.powf(-1.0 / 6.0)).abs() < 1e-15);
    }

    #[test]
    fn the_radial_compression_keeps_the_ray_and_stays_inside() {
        let locus = spectral_locus();
        let white = [0.3324, 0.3474];
        // A point outside the locus (beyond 700 nm's red) comes inside,
        // on its ray from white.
        let out = [0.80, 0.25];
        let got = compress_xy_radial(out, white, INPUT_KNEE, &locus);
        let cross =
            (out[0] - white[0]) * (got[1] - white[1]) - (out[1] - white[1]) * (got[0] - white[0]);
        assert!(cross.abs() < 1e-12);
        let dir = [out[0] - white[0], out[1] - white[1]];
        let n = dir[0].hypot(dir[1]);
        let boundary = ray_polygon_distance(white, [dir[0] / n, dir[1] / n], &locus);
        let d_got = (got[0] - white[0]).hypot(got[1] - white[1]);
        assert!(d_got < boundary);
        // White stays.
        assert_eq!(compress_xy_radial(white, white, INPUT_KNEE, &locus), white);
        // A ray to the right meets the locus's long-wave arm near 605
        // nm, where y is white's 0.347: x about 0.64.
        let t = ray_polygon_distance(white, [1.0, 0.0], &locus);
        assert!((white[0] + t - 0.645).abs() < 0.02, "{}", white[0] + t);
    }

    #[test]
    fn output_compression_brings_the_cube_in_and_keeps_grey() {
        for space in [OutputSpace::Oklch, OutputSpace::Cam16Ucs] {
            let spec = OutputCompress {
                space,
                ..OutputCompress::default()
            };
            for out in [RgbSpace::Srgb, RgbSpace::Rec2020] {
                let c = OutputCompressor::new(spec, out);
                // Greys stay grey, and dark greys stay put.
                for g in [0.0, 0.01, 0.18] {
                    let r = c.apply([g; 3]);
                    for v in r {
                        assert!(
                            (v - g).abs() < 2e-4 * g.max(1e-3) + 1e-9,
                            "{space:?} {out:?} {g}: {r:?}"
                        );
                    }
                }
                // A color far outside the cube, and one far too bright,
                // land inside it.
                for rgb in [
                    [1.4, -0.2, 0.1],
                    [0.05, 0.9, -0.3],
                    [3.0, 3.0, 3.0],
                    [2.0, 0.1, 0.1],
                ] {
                    let r = c.apply(rgb);
                    for v in r {
                        assert!(
                            (-2e-3..=1.0 + 2e-3).contains(&v),
                            "{space:?} {out:?} {rgb:?}: {r:?}"
                        );
                    }
                }
            }
        }
        // The baselines' two-sided knee lifts black to a floor, about
        // OkLab L 0.08 (1 - (0.7 + 0.3 * 2^(-1/2.2))), to the rounding
        // of sRGB's matrix pair, and leaves mid lightness alone.
        let two = OutputCompressor::new(OutputCompress::baselines(), RgbSpace::Srgb);
        let one = OutputCompressor::new(
            OutputCompress {
                lightness_two_sided: false,
                ..OutputCompress::baselines()
            },
            RgbSpace::Srgb,
        );
        let l_of =
            |rgb: [f64; 3]| color::xyz_to_oklab(color::mulv(&RgbSpace::Srgb.to_xyz(), rgb))[0];
        let floor = 1.0 - (0.7 + 0.3 * 2f64.powf(-1.0 / 2.2));
        assert!((l_of(two.apply([0.0; 3])) - floor).abs() < 5e-4);
        assert!(l_of(one.apply([0.0; 3])).abs() < 1e-6);
        let mid = [0.2; 3];
        assert!((l_of(two.apply(mid)) - l_of(one.apply(mid))).abs() < 1e-9);
        // Off is identity.
        let off = OutputCompressor::new(
            OutputCompress {
                space: OutputSpace::Off,
                ..OutputCompress::default()
            },
            RgbSpace::Srgb,
        );
        assert_eq!(off.apply([1.4, -0.2, 0.1]), [1.4, -0.2, 0.1]);
    }
}
