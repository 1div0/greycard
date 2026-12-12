//! The depth model's disparity brought to the full resolution of the
//! picture an op works on, with its edges on the picture's (the lens
//! blur plan's stage S2): a joint bilateral upsample (Johannes Kopf,
//! Michael F. Cohen, Dani Lischinski, and Matt Uyttendaele, "Joint
//! Bilateral Upsampling", SIGGRAPH 2007) guided by the op's own input.
//!
//! Each output pixel is a weighted mean of the low-resolution texels
//! within [`EdgeParams::reach`] of it: the weight a Gaussian of the
//! distance in texels times a Gaussian of the difference between the
//! pixel's guide and the texel's guide averaged over the texel's
//! footprint. The guide is the log of the luma and two chroma ratios
//! ([`guide_pixel`]), so a red coat against green leaves of the same
//! lightness is an edge and a shadow across one surface is less of one
//! than its stops would say. Everything is measured in texels, so the
//! same scene at twice the resolution gives twice the result, and the
//! taps are a fixed square, so a shader can mirror the loop.
//!
//! Why not the Depth mask's guided filter (`greycard_ai::refine`, the
//! map made bilinear and then He, Sun, and Tang's filter against the
//! luma): a guided filter makes the map a local linear function of the
//! guide, so a step in depth across a soft step in the picture comes
//! out as a ramp, which is right for a mask's feathered edge and wrong
//! for a blur, whose layers want each pixel on one side or the other.
//! And the guided filter's window is wide at full resolution, where the
//! bilateral reads only the low-resolution texels. The two do not share
//! a kernel; [`upsample`] is generic over its channels so a relight's
//! shading and a mask's depth can share this one.
//!
//! Measured on six frames of the test set (§870): the depth's edge
//! upsampled so lies a median 2.5 to 5 px from the picture's edge where
//! the two differ in color, against 9 to 11 px bilinearly.

use rayon::prelude::*;

use crate::develop::local_contrast::LUMA;
use crate::image::WorkingImage;
use crate::raw::Rect;

/// Below this a luma is taken as this before its log: about 13 stops
/// under a white at 1.
pub const LUMA_FLOOR: f32 = 1e-4;

/// Added to the channel sum a chroma ratio is taken over, so the
/// chroma of a near-black pixel, all noise, counts for little.
pub const CHROMA_FLOOR: f32 = 0.03;

/// The upsample's settings, all in texels of the low-resolution plane
/// except the range, which is in the guide's units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeParams {
    /// Texels each way the taps reach: a square of `2 reach + 1` a side.
    pub reach: usize,
    /// The spatial Gaussian's sigma, in texels.
    pub sigma_space: f32,
    /// The range Gaussian's sigma, in the guide's units (a log-luma
    /// step of 0.12 is about 12% in luminance).
    pub sigma_range: f32,
}

impl Default for EdgeParams {
    /// The settings §870 measured: 7 by 7 taps, sigma 1.5 texels, and a
    /// range sigma of 0.12.
    fn default() -> Self {
        Self {
            reach: 3,
            sigma_space: 1.5,
            sigma_range: 0.12,
        }
    }
}

/// One pixel's guide from scene-linear Rec.2020: `[ln luma, u, v]`, the
/// chroma as `2 (r - g) / s` and `2 (b - g) / s` with `s` the channel
/// sum plus [`CHROMA_FLOOR`]. A channel that is not a number counts as
/// 0, a luma under [`LUMA_FLOOR`] as the floor.
#[inline]
pub fn guide_pixel(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 });
    let y = LUMA[0] * r + LUMA[1] * g + LUMA[2] * b;
    let s = r + g + b + CHROMA_FLOOR;
    [y.max(LUMA_FLOOR).ln(), 2.0 * (r - g) / s, 2.0 * (b - g) / s]
}

/// The texel of a plane `low` long that a pixel `x` of a plane `full`
/// long falls in: where the pixel's middle lands.
#[inline]
fn texel_of(x: usize, full: usize, low: usize) -> usize {
    (((x as f64 + 0.5) * low as f64 / full as f64) as usize).min(low - 1)
}

/// The guide of `image` averaged over each texel's footprint on a
/// `lw` by `lh` plane over the same frame: what each low-resolution
/// texel is compared with. An empty plane or image gives an empty one.
pub fn footprint_means(image: &WorkingImage, lw: usize, lh: usize) -> Vec<[f32; 3]> {
    let (w, h) = (image.width, image.height);
    if lw == 0 || lh == 0 || w == 0 || h == 0 {
        return Vec::new();
    }
    let cols: Vec<usize> = (0..w).map(|x| texel_of(x, w, lw)).collect();
    // The full-resolution rows of each texel row: monotone, so a start
    // per texel row.
    let mut first = vec![h; lh + 1];
    for y in (0..h).rev() {
        first[texel_of(y, h, lh)] = y;
    }
    for t in (0..lh).rev() {
        first[t] = first[t].min(first[t + 1]);
    }
    let mut out = vec![[0.0f32; 3]; lw * lh];
    out.par_chunks_mut(lw).enumerate().for_each(|(ty, row)| {
        let mut sum = vec![[0.0f64; 3]; lw];
        let mut count = vec![0u32; lw];
        for y in first[ty]..first[ty + 1] {
            for (x, &tx) in cols.iter().enumerate() {
                let i = (y * w + x) * 3;
                let g = guide_pixel([image.data[i], image.data[i + 1], image.data[i + 2]]);
                for c in 0..3 {
                    sum[tx][c] += g[c] as f64;
                }
                count[tx] += 1;
            }
        }
        for ((o, s), n) in row.iter_mut().zip(&sum).zip(&count) {
            let n = (*n).max(1) as f64;
            *o = [(s[0] / n) as f32, (s[1] / n) as f32, (s[2] / n) as f32];
        }
    });
    out
}

/// A low-resolution plane of `N` channels, `lw` by `lh` over the frame
/// `frame`, brought to the pixels of `window` (a rectangle of that
/// frame) by the joint bilateral upsample against `image`, which holds
/// the window's pixels. `low_guide` is [`footprint_means`] of the whole
/// frame at `lw` by `lh`. Each output pixel reads only its own guide
/// and the low planes, so a window gives exactly the pixels the whole
/// frame would there.
///
/// A texel that is not a number counts as 0. Taps past the plane's
/// edge read its edge texel. Where every range weight underflows (a
/// pixel unlike any texel near it, a glint), the spatial weights alone
/// are used, so the result is a smooth interpolation there rather than
/// nothing.
///
/// # Panics
///
/// If the planes or the image are not the sizes given, or the window is
/// not inside the frame.
pub fn upsample<const N: usize>(
    low: &[[f32; N]],
    (lw, lh): (usize, usize),
    low_guide: &[[f32; 3]],
    image: &WorkingImage,
    window: Rect,
    frame: (usize, usize),
    params: &EdgeParams,
) -> Vec<[f32; N]> {
    assert_eq!(low.len(), lw * lh, "the low plane is {lw} by {lh}");
    assert_eq!(low_guide.len(), lw * lh, "the low guide is {lw} by {lh}");
    assert_eq!(
        (image.width, image.height),
        (window.width, window.height),
        "the image is the window's"
    );
    assert!(
        window.x + window.width <= frame.0 && window.y + window.height <= frame.1,
        "the window is inside the frame"
    );
    let n = window.width * window.height;
    if n == 0 {
        return Vec::new();
    }
    if lw == 0 || lh == 0 {
        return vec![[0.0; N]; n];
    }
    let (fw, fh) = frame;
    let (sx, sy) = (lw as f32 / fw as f32, lh as f32 / fh as f32);
    let reach = params.reach as i32;
    let taps = 2 * params.reach + 1;
    let ks = 1.0 / (2.0 * params.sigma_space * params.sigma_space);
    let kr = 1.0 / (2.0 * params.sigma_range * params.sigma_range);
    let clean = |v: f32| if v.is_finite() { v } else { 0.0 };
    let mut out = vec![[0.0f32; N]; n];
    out.par_chunks_mut(window.width)
        .enumerate()
        .for_each(|(wy, row)| {
            let y = window.y + wy;
            let v = (y as f32 + 0.5) * sy - 0.5;
            let cv = v.round() as i32;
            let mut wy_ = vec![0.0f32; taps];
            let mut ty_ = vec![0usize; taps];
            for j in 0..taps {
                let t = cv - reach + j as i32;
                wy_[j] = (-(t as f32 - v).powi(2) * ks).exp();
                ty_[j] = t.clamp(0, lh as i32 - 1) as usize;
            }
            let mut wx_ = vec![0.0f32; taps];
            let mut tx_ = vec![0usize; taps];
            for (wx, o) in row.iter_mut().enumerate() {
                let x = window.x + wx;
                let u = (x as f32 + 0.5) * sx - 0.5;
                let cu = u.round() as i32;
                for i in 0..taps {
                    let t = cu - reach + i as i32;
                    wx_[i] = (-(t as f32 - u).powi(2) * ks).exp();
                    tx_[i] = t.clamp(0, lw as i32 - 1) as usize;
                }
                let p = (wy * window.width + wx) * 3;
                let me = guide_pixel([image.data[p], image.data[p + 1], image.data[p + 2]]);
                let (mut sum, mut weight) = ([0.0f32; N], 0.0f32);
                let (mut plain, mut plain_weight) = ([0.0f32; N], 0.0f32);
                for j in 0..taps {
                    for i in 0..taps {
                        let t = ty_[j] * lw + tx_[i];
                        let g = low_guide[t];
                        let r2 = (me[0] - g[0]).powi(2)
                            + (me[1] - g[1]).powi(2)
                            + (me[2] - g[2]).powi(2);
                        let spatial = wy_[j] * wx_[i];
                        let wt = spatial * (-r2 * kr).exp();
                        for c in 0..N {
                            let q = clean(low[t][c]);
                            sum[c] += wt * q;
                            plain[c] += spatial * q;
                        }
                        weight += wt;
                        plain_weight += spatial;
                    }
                }
                *o = if weight > 1e-30 {
                    sum.map(|s| s / weight)
                } else {
                    plain.map(|s| s / plain_weight)
                };
            }
        });
    out
}

/// The disparity `q` (`qw` by `qh`, 1 near and 0 at infinity, over the
/// same frame as `image`) at `image`'s full resolution, its edges on
/// the picture's: [`upsample`] of the whole frame. An empty `q` or
/// image gives an empty plane; `q` of the wrong length is refused.
pub fn disparity(
    q: &[f32],
    (qw, qh): (usize, usize),
    image: &WorkingImage,
    params: &EdgeParams,
) -> Option<Vec<f32>> {
    if q.len() != qw * qh {
        return None;
    }
    let (w, h) = (image.width, image.height);
    if w == 0 || h == 0 || q.is_empty() {
        return Some(Vec::new());
    }
    let low: Vec<[f32; 1]> = q.iter().map(|&v| [v]).collect();
    let low_guide = footprint_means(image, qw, qh);
    let window = Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    };
    Some(
        upsample(&low, (qw, qh), &low_guide, image, window, (w, h), params)
            .into_iter()
            .map(|[v]| v)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: usize, h: usize, f: impl Fn(usize, usize) -> [f32; 3]) -> WorkingImage {
        let mut data = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&f(x, y));
            }
        }
        WorkingImage::from_data(w, h, data).unwrap()
    }

    /// The low plane a model would see of a vertical depth step at
    /// `edge` (full-resolution pixels): each texel takes the side its
    /// middle is on.
    fn step_q(qw: usize, qh: usize, w: usize, edge: f32) -> Vec<f32> {
        (0..qw * qh)
            .map(|i| {
                let middle = ((i % qw) as f32 + 0.5) * w as f32 / qw as f32;
                if middle < edge { 1.0 } else { 0.2 }
            })
            .collect()
    }

    /// Where a row of `up` crosses half way between its ends, by linear
    /// interpolation.
    fn crossing(row: &[f32]) -> f32 {
        let (lo, hi) = (row[row.len() - 1], row[0]);
        let mid = (lo + hi) / 2.0;
        for x in 0..row.len() - 1 {
            if (row[x] - mid) * (row[x + 1] - mid) <= 0.0 && row[x] != row[x + 1] {
                return x as f32 + (row[x] - mid) / (row[x] - row[x + 1]) + 0.5;
            }
        }
        f32::NAN
    }

    /// A step in the picture between two colors at a place no texel
    /// boundary lies on, the depth's step on the texel the model would
    /// put it: the upsampled depth crosses half way within a pixel of
    /// the picture's step, where bilinear would put it at the texels'
    /// middles, several pixels off. At 12 pixels a texel, as 504 texels
    /// over a 6000 px frame.
    #[test]
    fn a_step_in_the_guide_snaps_the_depth_edge_within_a_pixel() {
        let (qw, qh, scale) = (16usize, 4usize, 12usize);
        let (w, h) = (qw * scale, qh * scale);
        for edge in [77.0f32, 81.3, 89.0, 95.6] {
            let pic = image(w, h, |x, _| {
                if (x as f32 + 0.5) < edge {
                    [0.40, 0.25, 0.20]
                } else {
                    [0.10, 0.18, 0.30]
                }
            });
            let q = step_q(qw, qh, w, edge);
            let up = disparity(&q, (qw, qh), &pic, &EdgeParams::default()).unwrap();
            for y in [0, h / 2, h - 1] {
                let at = crossing(&up[y * w..(y + 1) * w]);
                assert!(
                    (at - edge).abs() <= 1.0,
                    "edge at {edge}, depth crosses at {at} on row {y}"
                );
            }
        }
    }

    /// A flat disparity stays flat whatever the picture, and a flat
    /// picture makes the upsample a smooth interpolation: a ramp in
    /// depth stays a ramp, rising everywhere, its ends kept.
    #[test]
    fn a_flat_field_stays_flat() {
        let (qw, qh, w, h) = (12usize, 9usize, 120usize, 90usize);
        let noisy = image(w, h, |x, y| {
            let n = ((x * 7919 + y * 104_729) % 97) as f32 / 97.0;
            [0.05 + n, 0.3 * n + 0.01, 0.9 - 0.8 * n]
        });
        let flat = vec![0.37f32; qw * qh];
        let up = disparity(&flat, (qw, qh), &noisy, &EdgeParams::default()).unwrap();
        assert!(up.iter().all(|v| (v - 0.37).abs() < 1e-6));

        let grey = image(w, h, |_, _| [0.18; 3]);
        let ramp: Vec<f32> = (0..qw * qh).map(|i| (i % qw) as f32 / 11.0).collect();
        let up = disparity(&ramp, (qw, qh), &grey, &EdgeParams::default()).unwrap();
        for y in 0..h {
            let row = &up[y * w..(y + 1) * w];
            assert!(row.windows(2).all(|p| p[1] >= p[0] - 1e-6));
            // The middle texels are met where their middles fall.
            let x = 55; // texel 5's middle is at pixel 55
            assert!((row[x] - 5.0 / 11.0).abs() < 0.01, "{}", row[x]);
        }
    }

    /// The same scene at twice the resolution (the same low plane)
    /// gives twice the result: the 2x result averaged down meets the 1x
    /// one closely on the mean, and everywhere the picture's edge does
    /// not run through the pixel.
    #[test]
    fn the_upsample_is_blind_to_scale() {
        let (qw, qh) = (20usize, 12usize);
        let (w, h) = (qw * 8, qh * 8);
        let scene = |x: f32, y: f32| {
            let inside = (x - 70.0).powi(2) + (y - 50.0).powi(2) < 30.0f32.powi(2);
            if inside {
                [0.6, 0.35, 0.2]
            } else {
                [0.08 + 0.001 * x, 0.12, 0.25]
            }
        };
        let q: Vec<f32> = (0..qw * qh)
            .map(|i| {
                let (x, y) = ((i % qw) as f32 * 8.0 + 4.0, (i / qw) as f32 * 8.0 + 4.0);
                if (x - 70.0).powi(2) + (y - 50.0).powi(2) < 900.0 {
                    0.9
                } else {
                    0.1 + 0.002 * y
                }
            })
            .collect();
        let one = image(w, h, |x, y| scene(x as f32 + 0.5, y as f32 + 0.5));
        let two = image(2 * w, 2 * h, |x, y| {
            scene(x as f32 / 2.0 + 0.25, y as f32 / 2.0 + 0.25)
        });
        let p = EdgeParams::default();
        let a = disparity(&q, (qw, qh), &one, &p).unwrap();
        let b = disparity(&q, (qw, qh), &two, &p).unwrap();
        let (mut worst, mut total) = (0.0f32, 0.0f64);
        for y in 0..h {
            for x in 0..w {
                let down = (b[2 * y * 2 * w + 2 * x]
                    + b[2 * y * 2 * w + 2 * x + 1]
                    + b[(2 * y + 1) * 2 * w + 2 * x]
                    + b[(2 * y + 1) * 2 * w + 2 * x + 1])
                    / 4.0;
                let d = (down - a[y * w + x]).abs();
                total += d as f64;
                // A pixel the picture's edge runs through is one color
                // at 1x and two at 2x: only the mean speaks for it.
                let at = |xx: usize, yy: usize| two.data[(yy * 2 * w + xx) * 3];
                let one_side = [(1, 0), (0, 1), (1, 1)]
                    .iter()
                    .all(|&(dx, dy)| at(2 * x + dx, 2 * y + dy) == at(2 * x, 2 * y));
                if one_side {
                    worst = worst.max(d);
                }
            }
        }
        let mean = total / (w * h) as f64;
        assert!(mean < 2e-3, "mean difference {mean}");
        assert!(worst < 1e-3, "worst difference {worst}");
    }

    /// A window of the frame gives exactly the frame's pixels there.
    #[test]
    fn a_window_is_the_frames_pixels() {
        let (qw, qh, w, h) = (10usize, 7usize, 83usize, 61usize);
        let pic = image(w, h, |x, y| {
            [(x % 13) as f32 / 13.0, 0.2, (y % 5) as f32 / 5.0]
        });
        let q: Vec<[f32; 1]> = (0..qw * qh).map(|i| [(i % 7) as f32 / 7.0]).collect();
        let lg = footprint_means(&pic, qw, qh);
        let full = Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        let p = EdgeParams::default();
        let all = upsample(&q, (qw, qh), &lg, &pic, full, (w, h), &p);
        let win = Rect {
            x: 17,
            y: 9,
            width: 30,
            height: 40,
        };
        let mut data = Vec::new();
        for y in win.y..win.y + win.height {
            data.extend_from_slice(&pic.data[(y * w + win.x) * 3..(y * w + win.x + win.width) * 3]);
        }
        let part = WorkingImage::from_data(win.width, win.height, data).unwrap();
        let some = upsample(&q, (qw, qh), &lg, &part, win, (w, h), &p);
        for y in 0..win.height {
            for x in 0..win.width {
                assert_eq!(
                    some[y * win.width + x][0].to_bits(),
                    all[(y + win.y) * w + x + win.x][0].to_bits()
                );
            }
        }
    }

    /// Values that are not numbers, an empty plane or picture, and one
    /// pixel each way are all answered, and the answer is a number.
    #[test]
    fn nan_empty_and_single_pixel_inputs_are_answered() {
        let p = EdgeParams::default();
        let pic = image(9, 7, |x, _| {
            if x == 3 {
                [f32::NAN, f32::INFINITY, -1.0]
            } else {
                [0.2, 0.3, 0.4]
            }
        });
        let mut q = vec![0.5f32; 3 * 2];
        q[1] = f32::NAN;
        let up = disparity(&q, (3, 2), &pic, &p).unwrap();
        assert_eq!(up.len(), 63);
        assert!(up.iter().all(|v| v.is_finite() && (0.0..=0.5).contains(v)));

        assert_eq!(disparity(&[], (0, 0), &pic, &p), Some(Vec::new()));
        assert_eq!(disparity(&q, (4, 2), &pic, &p), None);
        let empty = WorkingImage::new(0, 0);
        assert_eq!(disparity(&q, (3, 2), &empty, &p), Some(Vec::new()));

        let one = image(1, 1, |_, _| [0.5; 3]);
        assert_eq!(disparity(&q, (3, 2), &one, &p).unwrap().len(), 1);
        let up = disparity(&[0.7], (1, 1), &pic, &p).unwrap();
        assert!(up.iter().all(|v| (v - 0.7).abs() < 1e-6));
        let up = disparity(&[0.7], (1, 1), &one, &p).unwrap();
        assert!((up[0] - 0.7).abs() < 1e-6);
    }
}
