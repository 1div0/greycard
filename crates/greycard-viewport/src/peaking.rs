//! Focus peaking: the sharpest parts of the picture as displayed,
//! painted over it in one color. The CPU reference the viewport's
//! peaking passes (`peaking.wgsl`) are held to.
//!
//! The map is core's ([`greycard_core::sharpness`]): the energy of the
//! Laplacian of the log luminance, smoothed. It is taken on the
//! viewport's own pixels, at the view's scale, so a picture at Fit,
//! which the downsampling hides a missed focus in, paints less than
//! the same picture at 1:1, as it looks.
//!
//! The threshold is the frame's own, never a fixed number, since the
//! Laplacian grows with the ISO and the sharpening: a pixel paints
//! when its energy is within [`BELOW`] of the map's [`QUANTILE`] over
//! the picture. A frame sharp in one place has its top there and
//! little near it; a frame sharp everywhere has most of itself near
//! its top. Both are counted in bins of the log of the energy, so
//! the GPU's comparison is the CPU's, bin for bin.
//!
//! Under that relative threshold lies an absolute floor ([`FLOOR`]),
//! so a frame whose sharpest detail is soft, a missed focus, paints
//! little or nothing rather than its least soft part. It sits below
//! the relative threshold of every frame with real focus measured, so
//! there the relative rule governs as before. It is a level of the
//! measure per display pixel while the view shows a frame pixel on one
//! display pixel or fewer, where a sharp frame's detail is a display
//! pixel wide whatever the zoom; past 1:1 each frame pixel is spread
//! over `zoom` display pixels, which softens every edge alike, so the
//! floor falls by [`FLOOR_FALL`] octaves an octave of zoom, down to
//! the level of the display's own eight-bit steps ([`floor_bin`]).

use greycard_core::sharpness;

/// The smoothing's radius, display pixels: a 5 by 5 window, small
/// enough that the paint follows an eyelash.
pub const RADIUS: usize = 2;

/// The bins of the energy's log2: from [`LOW`], [`STEPS`] an octave.
/// Zero energy, a flat patch, is the first bin.
pub const BINS: usize = 768;
pub const LOW: f32 = -32.0;
pub const STEPS: f32 = 16.0;

/// The share of the picture's pixels at or under the reference level.
pub const QUANTILE: f32 = 0.995;

/// How far under the reference level a pixel still paints, in
/// octaves of energy.
pub const BELOW: f32 = 3.0;

/// The floor under the relative threshold: the log2 energy of the map
/// a pixel must reach to paint at any frame, at a view of 1:1 or less.
/// Picked from developed frames of seven bodies, at 1:1 and at a 2560
/// px Fit: the relative threshold of every frame with real focus was
/// -4.9 or over (a night frame, mostly black sky, -8.4, which the floor
/// keeps to its moon and lights), the top of the same frames blurred by
/// a Gaussian of 2 px at full size -6.0 or under at 1:1 (4 px: -8.9;
/// at Fit, where 4 px is about one, a missed focus of 8 px reaches
/// -6.3). The grain of a developed ISO 1000 frame's dark sky is under
/// it (-7.6 at its 90th percentile), but grain independent at each
/// pixel is not: one eight-bit code of it reaches -5.4, two -3.5, so a
/// very noisy frame's grain still paints by the relative rule.
pub const FLOOR: f32 = -6.0;

/// How many octaves of energy the floor falls an octave of zoom past
/// 1:1: the bilinear spreads a frame pixel over `zoom` display pixels,
/// and the Laplacian of detail smooth at the frame's scale falls with
/// the square of that, its energy with the fourth power (3.8 to 4.1
/// octaves measured on the same frames at 2x).
pub const FLOOR_FALL: f32 = 4.0;

/// The lowest the floor falls, log2 energy: the level the target's own
/// eight-bit steps reach on a smooth gradient (-9.8 to -10.5 at the
/// 99.5th percentile on the frames blurred), under which nothing can be
/// told from the display's rounding. Reached past 1.8x.
pub const FLOOR_LOWEST: f32 = -9.5;

/// A little light added under the log, in stops: black is then a level
/// and not minus infinity, and the shadows, where a step of eight bits
/// is a stop, ease into a plain measure rather than meeting a hard
/// floor, whose knee would paint a dark ground's grain.
pub const SHADOW: f32 = -5.0;

/// A rectangle of the target the picture covers, pixels, the far
/// edges outside it: `[x0, y0, x1, y1]`.
pub type Rect = [u32; 4];

/// An encoded value, eight bits, to linear light, by the sRGB curve.
fn linear(v: u8) -> f32 {
    let c = v as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The log2 luminance of a displayed pixel, eased in the shadows.
pub fn log_luminance(px: [u8; 4]) -> f32 {
    let y = 0.2126 * linear(px[0]) + 0.7152 * linear(px[1]) + 0.0722 * linear(px[2]);
    (y + SHADOW.exp2()).log2()
}

/// The bin an energy lands in.
pub fn bin(energy: f32) -> u32 {
    // Zero, and the NaN a broken pixel would give: no log.
    if energy.is_nan() || energy <= 0.0 {
        return 0;
    }
    let b = ((energy.log2() - LOW) * STEPS).floor();
    b.clamp(0.0, (BINS - 1) as f32) as u32
}

/// The floor's bin for a view at `zoom` target pixels a frame pixel
/// ([`FLOOR`], [`FLOOR_FALL`], [`FLOOR_LOWEST`]).
pub fn floor_bin(zoom: f32) -> u32 {
    let past = if zoom.is_finite() && zoom > 1.0 {
        zoom.log2()
    } else {
        0.0
    };
    let level = (FLOOR - FLOOR_FALL * past).max(FLOOR_LOWEST);
    ((level - LOW) * STEPS)
        .floor()
        .clamp(1.0, (BINS - 1) as f32) as u32
}

/// The first bin that paints, from the picture's counts: the bin
/// [`QUANTILE`] of them reach, less [`BELOW`] octaves, never under
/// `floor` ([`floor_bin`]), and never the first (a flat picture paints
/// nothing).
pub fn threshold(counts: &[u32], floor: u32) -> u32 {
    let total: u64 = counts.iter().map(|&c| c as u64).sum();
    // Less a thousandth, so the f32 quantile's rounding up cannot ask
    // for one count more than the share.
    let want = (total as f64 * QUANTILE as f64 - 1e-3).ceil() as u64;
    let mut seen = 0u64;
    let mut at = counts.len() as u32 - 1;
    for (k, &c) in counts.iter().enumerate() {
        seen += c as u64;
        if seen >= want.max(1) {
            at = k as u32;
            break;
        }
    }
    at.saturating_sub((BELOW * STEPS) as u32).max(1).max(floor)
}

/// The sharpness map of a `width` wide target inside each of `rects`,
/// each rectangle a plane of its own, so neither the canvas nor
/// another tile's edge is taken for detail; zero outside them.
pub fn map(rgba: &[[u8; 4]], width: u32, height: u32, rects: &[Rect]) -> Vec<f32> {
    let (w, h) = (width as usize, height as usize);
    let mut out = vec![0.0f32; w * h];
    for &[x0, y0, x1, y1] in rects {
        let (x0, y0) = (x0 as usize, y0 as usize);
        let (x1, y1) = ((x1 as usize).min(w), (y1 as usize).min(h));
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let (rw, rh) = (x1 - x0, y1 - y0);
        let mut plane = Vec::with_capacity(rw * rh);
        for y in y0..y1 {
            plane.extend(
                rgba[y * w + x0..y * w + x1]
                    .iter()
                    .map(|&p| log_luminance(p)),
            );
        }
        let m = sharpness::of_plane(&plane, rw, rh, RADIUS);
        for (y, row) in m.chunks(rw).enumerate() {
            out[(y0 + y) * w + x0..(y0 + y) * w + x1].copy_from_slice(row);
        }
    }
    out
}

/// The first of `rects` holding a pixel, as the shader looks.
fn rect_of(rects: &[Rect], x: u32, y: u32) -> Option<usize> {
    rects
        .iter()
        .position(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3])
}

/// Which pixels of the target peaking paints: true where the map is
/// at or over its rectangle's threshold. Each rectangle (a compare
/// tile) has its own, so a noisy frame cannot set its neighbor's, and
/// its own zoom, target pixels a frame pixel, in `zooms` (the floor's,
/// [`floor_bin`]; 1 for one not given).
pub fn reference(
    rgba: &[[u8; 4]],
    width: u32,
    height: u32,
    rects: &[Rect],
    zooms: &[f32],
) -> Vec<bool> {
    let floors: Vec<u32> = (0..rects.len())
        .map(|k| floor_bin(zooms.get(k).copied().unwrap_or(1.0)))
        .collect();
    marks(rgba, width, height, rects, &floors)
}

/// [`reference`] with each rectangle's floor given as a bin: 1 for the
/// relative rule alone.
pub(crate) fn marks(
    rgba: &[[u8; 4]],
    width: u32,
    height: u32,
    rects: &[Rect],
    floors: &[u32],
) -> Vec<bool> {
    let m = map(rgba, width, height, rects);
    let w = width as usize;
    let at = |i: usize| rect_of(rects, (i % w) as u32, (i / w) as u32);
    let mut counts = vec![vec![0u32; BINS]; rects.len()];
    for (i, &e) in m.iter().enumerate() {
        if let Some(k) = at(i) {
            counts[k][bin(e) as usize] += 1;
        }
    }
    let from: Vec<u32> = counts
        .iter()
        .zip(floors)
        .map(|(c, &f)| threshold(c, f))
        .collect();
    m.iter()
        .enumerate()
        .map(|(i, &e)| at(i).is_some_and(|k| bin(e) >= from[k]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture whose left half is a fine checker and whose right half
    /// is the same checker smoothed out, grey on grey.
    fn halves(w: u32, h: u32) -> Vec<[u8; 4]> {
        (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let v = if x < w / 2 {
                    if (x / 2 + y / 2) % 2 == 0 { 60 } else { 190 }
                } else {
                    125
                };
                [v, v, v, 255]
            })
            .collect()
    }

    #[test]
    fn the_sharp_half_paints_and_the_flat_half_does_not() {
        let (w, h) = (96, 64);
        let marks = reference(&halves(w, h), w, h, &[[0, 0, w, h]], &[]);
        let left = (0..h)
            .flat_map(|y| (4..w / 2 - 4).map(move |x| (y * w + x) as usize))
            .filter(|&i| marks[i])
            .count();
        let right = (0..h)
            .flat_map(|y| (w / 2 + 4..w).map(move |x| (y * w + x) as usize))
            .filter(|&i| marks[i])
            .count();
        assert!(left > (h * (w / 2 - 8)) as usize / 2, "{left}");
        assert_eq!(right, 0);
    }

    #[test]
    fn a_flat_picture_paints_nothing() {
        let (w, h) = (32, 32);
        let flat = vec![[100, 100, 100, 255]; (w * h) as usize];
        assert!(
            !reference(&flat, w, h, &[[0, 0, w, h]], &[])
                .iter()
                .any(|&m| m)
        );
    }

    #[test]
    fn outside_the_rectangles_nothing_paints() {
        let (w, h) = (96, 64);
        let marks = reference(&halves(w, h), w, h, &[[10, 10, 40, 50]], &[]);
        for (i, &m) in marks.iter().enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            if m {
                assert!((10..40).contains(&x) && (10..50).contains(&y));
            }
        }
        assert!(marks.iter().any(|&m| m));
    }

    /// Two tiles, one the checker and one a soft ramp: each paints by
    /// its own top, so the soft one still paints its strongest part,
    /// which one count over both would leave bare.
    #[test]
    fn each_rectangle_has_its_own_threshold() {
        let (w, h) = (96u32, 64u32);
        let px: Vec<[u8; 4]> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let v = if x < w / 2 {
                    if (x / 2 + y / 2) % 2 == 0 { 60 } else { 190 }
                } else {
                    // A wave: detail, far softer than the checker, clear of the
                    // floor.
                    (125.0 + 25.0 * ((x as f32) * 0.7).sin()) as u8
                };
                [v, v, v, 255]
            })
            .collect();
        let soft = |rects: &[Rect]| {
            let marks = reference(&px, w, h, rects, &[]);
            (0..h)
                .flat_map(|y| (w / 2 + 4..w).map(move |x| (y * w + x) as usize))
                .filter(|&i| marks[i])
                .count()
        };
        assert!(soft(&[[0, 0, w / 2, h], [w / 2, 0, w, h]]) > 0);
        assert_eq!(soft(&[[0, 0, w, h]]), 0, "one count over both");
    }

    /// A random texture of strong contrast, linear light, `w` by `h`,
    /// smoothed by a Gaussian of `sigma` pixels: a lens's sharpest at
    /// under a pixel, a missed focus at a few.
    fn texture(w: usize, h: usize, sigma: f32, seed: u64) -> Vec<f32> {
        let mut s = seed;
        let plane: Vec<f32> = (0..w * h)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                0.03 + 0.5 * ((s >> 11) as f64 / (1u64 << 53) as f64) as f32
            })
            .collect();
        gaussian(&plane, w, h, sigma)
    }

    /// A grey plane in linear light, eight bits.
    fn grey(plane: &[f32]) -> Vec<[u8; 4]> {
        encoded(&[plane.to_vec(), plane.to_vec(), plane.to_vec()])
    }

    /// The share of `marks` set over the columns `x0..x1` of a `w` wide
    /// picture.
    fn share(marks: &[bool], w: usize, x0: usize, x1: usize) -> f64 {
        let h = marks.len() / w;
        let n = (0..h)
            .flat_map(|y| (x0..x1).map(move |x| y * w + x))
            .filter(|&i| marks[i])
            .count();
        n as f64 / ((x1 - x0) * h) as f64
    }

    /// A frame with real focus paints as the relative rule alone has
    /// it: the floor sits under its threshold.
    #[test]
    fn a_sharp_frame_paints_as_the_relative_rule_has_it() {
        let (w, h) = (192usize, 128usize);
        // The texture's left half sharp, its right half a missed focus.
        let sharp = texture(w, h, 0.7, 7);
        let soft = texture(w, h, 4.0, 7);
        let plane: Vec<f32> = (0..w * h)
            .map(|i| if i % w < w / 2 { sharp[i] } else { soft[i] })
            .collect();
        let px = grey(&plane);
        let rect = [[0, 0, w as u32, h as u32]];
        let floored = reference(&px, w as u32, h as u32, &rect, &[1.0]);
        let relative = marks(&px, w as u32, h as u32, &rect, &[1]);
        assert_eq!(floored, relative);
        assert!(share(&floored, w, 4, w / 2 - 4) > 0.2);
    }

    /// The same texture, every part of it a missed focus: the relative
    /// rule alone paints its least soft parts, the floor nothing.
    #[test]
    fn a_frame_with_nothing_in_focus_is_not_painted() {
        let (w, h) = (192u32, 128u32);
        for sigma in [3.0f32, 4.0] {
            let px = grey(&texture(w as usize, h as usize, sigma, 11));
            let rect = [[0, 0, w, h]];
            let relative = marks(&px, w, h, &rect, &[1]);
            assert!(relative.iter().any(|&m| m), "sigma {sigma}: today's paint");
            let floored = reference(&px, w, h, &rect, &[1.0]);
            assert!(!floored.iter().any(|&m| m), "sigma {sigma}: painted");
        }
    }

    /// A flat grey under noise, a high ISO's grain at a few codes,
    /// mid-grey and dark: nothing paints. The grain is smoothed by a
    /// Gaussian of under a pixel first, as the demosaic correlates a
    /// developed frame's neighbors: grain independent at every pixel
    /// measures far louder than a developed frame's, and one code of it
    /// already reaches the floor (`measure_a_folder`).
    #[test]
    fn flat_noise_is_not_painted() {
        let (w, h) = (256usize, 256usize);
        let mut s = 3u64;
        let mut u = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f64 / (1u64 << 53) as f64
        };
        for level in [118.0f32, 50.0] {
            let grain: Vec<f32> = (0..w * h)
                .map(|_| {
                    let (a, b) = (u().max(1e-12), u());
                    ((-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()) as f32
                })
                .collect();
            let grain = gaussian(&grain, w, h, NOISE_SMOOTHING);
            let px: Vec<[u8; 4]> = grain
                .iter()
                .map(|n| {
                    let v = (level + NOISE_CODES * n).round().clamp(0.0, 255.0) as u8;
                    [v, v, v, 255]
                })
                .collect();
            let rect = [[0, 0, w as u32, h as u32]];
            assert!(
                marks(&px, w as u32, h as u32, &rect, &[1])
                    .iter()
                    .any(|&m| m),
                "{level}: today's paint"
            );
            let floored = reference(&px, w as u32, h as u32, &rect, &[1.0]);
            assert!(
                !floored.iter().any(|&m| m),
                "{level}: painted, the grain's top at {}",
                top(&px, w, h)
            );
        }
    }

    /// The log2 energy at a picture's [`QUANTILE`].
    fn top(px: &[[u8; 4]], w: usize, h: usize) -> f32 {
        let m = map(px, w as u32, h as u32, &[[0, 0, w as u32, h as u32]]);
        let mut logs: Vec<f32> = m.iter().map(|&e| e.max(1e-30).log2()).collect();
        logs.sort_by(f32::total_cmp);
        logs[((logs.len() - 1) as f64 * QUANTILE as f64) as usize]
    }

    /// The grain of [`flat_noise_is_not_painted`]: its spread in
    /// eight-bit codes before the smoothing, and the smoothing's sigma.
    /// Its map's top, -7.7 at mid-grey and -7.1 at code 50, is about a
    /// developed ISO 1000 frame's dark sky's (-7.6 at its 90th
    /// percentile); twice the grain reaches the floor, -6.0 at mid-grey.
    const NOISE_CODES: f32 = 3.0;
    const NOISE_SMOOTHING: f32 = 0.8;

    /// One scene, a sharp texture, a missed focus of it, and a flat
    /// grey, shown at 1:1 and magnified twice by the bilinear, as the
    /// view draws past 1:1: each part paints at both or at neither.
    #[test]
    fn the_floor_paints_the_same_parts_at_two_zooms() {
        let (w, h) = (120usize, 64usize);
        let sharp = texture(w, h, 0.7, 5);
        let soft = texture(w, h, 4.0, 5);
        let third = w / 3;
        let scene: Vec<f32> = (0..w * h)
            .map(|i| match i % w / third {
                0 => sharp[i],
                1 => soft[i],
                _ => 0.18,
            })
            .collect();
        let parts = |z: usize| {
            let (vw, vh) = (w * z, h * z);
            let shown: Vec<f32> = (0..vw * vh)
                .map(|i| {
                    let (x, y) = (i % vw, i / vw);
                    let fx = ((x as f32 + 0.5) / z as f32 - 0.5).max(0.0);
                    let fy = ((y as f32 + 0.5) / z as f32 - 0.5).max(0.0);
                    let (ix, iy) = (fx as usize, fy as usize);
                    let (tx, ty) = (fx - ix as f32, fy - iy as f32);
                    let at = |dx: usize, dy: usize| {
                        scene[(iy + dy).min(h - 1) * w + (ix + dx).min(w - 1)]
                    };
                    (at(0, 0) * (1.0 - tx) + at(1, 0) * tx) * (1.0 - ty)
                        + (at(0, 1) * (1.0 - tx) + at(1, 1) * tx) * ty
                })
                .collect();
            let m = reference(
                &grey(&shown),
                vw as u32,
                vh as u32,
                &[[0, 0, vw as u32, vh as u32]],
                &[z as f32],
            );
            // Each part clear of the seams by the smoothing's reach.
            let edge = (RADIUS + 2) * z;
            (0..3)
                .map(|k| share(&m, vw, k * third * z + edge, (k + 1) * third * z - edge))
                .collect::<Vec<_>>()
        };
        let (one, two) = (parts(1), parts(2));
        assert!(one[0] > 0.2 && two[0] > 0.2, "{one:?} {two:?}");
        assert_eq!((one[1], one[2]), (0.0, 0.0), "{one:?}");
        assert_eq!((two[1], two[2]), (0.0, 0.0), "{two:?}");
    }

    /// The floor's bin: [`FLOOR`] to 1:1 and below, falling past it
    /// to [`FLOOR_LOWEST`].
    #[test]
    fn the_floor_falls_past_1_to_1() {
        let at = |level: f32| ((level - LOW) * STEPS) as u32;
        assert_eq!(floor_bin(0.25), at(FLOOR));
        assert_eq!(floor_bin(1.0), at(FLOOR));
        // An octave of energy at 2^(1/4).
        assert_eq!(floor_bin(2f32.powf(0.25)), at(FLOOR - FLOOR_FALL / 4.0));
        assert!(floor_bin(1.5) < at(FLOOR) && floor_bin(1.5) > at(FLOOR_LOWEST));
        assert_eq!(floor_bin(2.0), at(FLOOR_LOWEST));
        assert_eq!(floor_bin(8.0), at(FLOOR_LOWEST));
        assert_eq!(floor_bin(f32::NAN), at(FLOOR));
    }

    #[test]
    fn the_threshold_follows_the_frames_top() {
        // With no floor (bin 1), the relative rule alone.
        let mut counts = vec![0u32; BINS];
        counts[0] = 500;
        counts[400] = 495;
        counts[500] = 5;
        assert_eq!(threshold(&counts, 1), 400 - (BELOW * STEPS) as u32);
        // Ten times the energy everywhere, the same picture brighter
        // in its noise: the threshold moves with it.
        let mut louder = vec![0u32; BINS];
        louder[0] = 500;
        louder[453] = 495;
        louder[553] = 5;
        assert_eq!(threshold(&louder, 1) - threshold(&counts, 1), 53);
        assert_eq!(
            threshold(&vec![0u32; BINS], 1),
            BINS as u32 - 1 - (BELOW * STEPS) as u32
        );
    }

    /// Paints the PNGs of `GREYCARD_PEAKING_DIR` into `painted/` under
    /// it, for tuning [`QUANTILE`] and [`BELOW`] by eye.
    #[test]
    #[ignore = "a tuning aid over pictures on disk, not a test"]
    fn paint_a_folder() {
        let Some(dir) = std::env::var_os("GREYCARD_PEAKING_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let out = dir.join("painted");
        std::fs::create_dir_all(&out).unwrap();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "png") {
                continue;
            }
            let mut img = image::open(&path).unwrap().to_rgba8();
            let (w, h) = img.dimensions();
            let px: Vec<[u8; 4]> = img.pixels().map(|p| p.0).collect();
            let t = std::time::Instant::now();
            let marks = reference(&px, w, h, &[[1, 1, w - 1, h - 1]], &[]);
            let spent = t.elapsed();
            let share = marks.iter().filter(|&&m| m).count() as f64 / marks.len() as f64;
            println!(
                "{}: {w}x{h}, {:.1}% painted, {:.0} ms",
                path.display(),
                share * 100.0,
                spent.as_secs_f64() * 1000.0
            );
            for (p, &m) in img.pixels_mut().zip(&marks) {
                if m {
                    p.0 = [
                        PAINT_FOR_TUNING[0],
                        PAINT_FOR_TUNING[1],
                        PAINT_FOR_TUNING[2],
                        255,
                    ];
                }
            }
            img.save(out.join(path.file_name().unwrap())).unwrap();
        }
    }

    const PAINT_FOR_TUNING: [u8; 3] = [60, 255, 40];

    /// Linear light of an sRGB PNG's pixels, a plane a channel.
    fn linear_planes(px: &[[u8; 4]]) -> [Vec<f32>; 3] {
        std::array::from_fn(|c| px.iter().map(|p| linear(p[c])).collect())
    }

    /// Eight-bit sRGB of linear planes.
    fn encoded(planes: &[Vec<f32>; 3]) -> Vec<[u8; 4]> {
        let enc = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            let e = if v <= 0.003_130_8 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
            (e * 255.0).round() as u8
        };
        (0..planes[0].len())
            .map(|i| [enc(planes[0][i]), enc(planes[1][i]), enc(planes[2][i]), 255])
            .collect()
    }

    /// A Gaussian blur of `sigma` pixels, separable, clamped at the
    /// border.
    fn gaussian(plane: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
        use rayon::prelude::*;
        let r = (3.0 * sigma).ceil() as isize;
        let k: Vec<f32> = (-r..=r)
            .map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp())
            .collect();
        let sum: f32 = k.iter().sum();
        let k: Vec<f32> = k.iter().map(|v| v / sum).collect();
        let mut rows = vec![0.0f32; w * h];
        rows.par_chunks_mut(w).enumerate().for_each(|(y, out)| {
            for (x, o) in out.iter_mut().enumerate() {
                *o = (-r..=r)
                    .map(|i| {
                        let xx = (x as isize + i).clamp(0, w as isize - 1) as usize;
                        plane[y * w + xx] * k[(i + r) as usize]
                    })
                    .sum();
            }
        });
        let mut out = vec![0.0f32; w * h];
        out.par_chunks_mut(w).enumerate().for_each(|(y, o)| {
            for (x, v) in o.iter_mut().enumerate() {
                *v = (-r..=r)
                    .map(|i| {
                        let yy = (y as isize + i).clamp(0, h as isize - 1) as usize;
                        rows[yy * w + x] * k[(i + r) as usize]
                    })
                    .sum();
            }
        });
        out
    }

    /// A box downscale by a whole factor, in linear light.
    fn shrink(plane: &[f32], w: usize, h: usize, f: usize) -> Vec<f32> {
        let (sw, sh) = (w / f, h / f);
        let mut out = vec![0.0f32; sw * sh];
        for y in 0..sh {
            for x in 0..sw {
                let mut s = 0.0;
                for dy in 0..f {
                    for dx in 0..f {
                        s += plane[(y * f + dy) * w + x * f + dx];
                    }
                }
                out[y * sw + x] = s / (f * f) as f32;
            }
        }
        out
    }

    /// The log2 energy at the quantiles of a picture's map, and the
    /// share of it at or over `floors` (log2 energies), over the whole
    /// picture.
    fn spread(px: &[[u8; 4]], w: usize, h: usize, floors: &[f32]) -> String {
        let m = map(px, w as u32, h as u32, &[[0, 0, w as u32, h as u32]]);
        let mut logs: Vec<f32> = m.iter().map(|&e| e.max(1e-30).log2()).collect();
        logs.sort_by(f32::total_cmp);
        let q = |f: f64| logs[((logs.len() - 1) as f64 * f) as usize];
        let shares: Vec<String> = floors
            .iter()
            .map(|&f| {
                let n = logs.len() - logs.partition_point(|&v| v < f);
                format!("{:.2}%", n as f64 * 100.0 / logs.len() as f64)
            })
            .collect();
        format!(
            "q50 {:6.2} q90 {:6.2} q99 {:6.2} q99.5 {:6.2} q99.9 {:6.2} | over {floors:?}: {}",
            q(0.5),
            q(0.9),
            q(0.99),
            q(0.995),
            q(0.999),
            shares.join(" ")
        )
    }

    /// Prints the distribution of the map of the PNGs of
    /// `GREYCARD_PEAKING_DIR`, at their own size and shrunk to a
    /// window's Fit, sharp and blurred by a Gaussian at their own size,
    /// and of a flat grey under noise: what [`FLOOR`] was picked from.
    #[test]
    #[ignore = "a tuning aid over pictures on disk, not a test"]
    fn measure_a_folder() {
        let Some(dir) = std::env::var_os("GREYCARD_PEAKING_DIR") else {
            return;
        };
        let floors = [-6.0f32, -5.0, -4.0, -3.0, -2.0];
        let mut paths: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "png"))
            .collect();
        paths.sort();
        for path in paths {
            let img = image::open(&path).unwrap().to_rgba8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            let px: Vec<[u8; 4]> = img.pixels().map(|p| p.0).collect();
            let lin = linear_planes(&px);
            let fit = w.max(h).div_ceil(2560);
            println!("{} {w}x{h}", path.file_name().unwrap().to_string_lossy());
            for sigma in [0.0f32, 1.0, 2.0, 4.0, 8.0] {
                let planes: [Vec<f32>; 3] = if sigma == 0.0 {
                    lin.clone()
                } else {
                    std::array::from_fn(|c| gaussian(&lin[c], w, h, sigma))
                };
                let full = encoded(&planes);
                println!("  blur {sigma:3} 1:1  {}", spread(&full, w, h, &floors));
                let small: [Vec<f32>; 3] = std::array::from_fn(|c| shrink(&planes[c], w, h, fit));
                let (sw, sh) = (w / fit, h / fit);
                println!(
                    "  blur {sigma:3} fit  {}",
                    spread(&encoded(&small), sw, sh, &floors)
                );
                // The middle magnified, bilinear, as the view past 1:1.
                for z in [2usize, 4] {
                    let (cw, ch) = (1280 / z, 800 / z);
                    let (x0, y0) = ((w - cw) / 2, (h - ch) / 2);
                    let big: [Vec<f32>; 3] = std::array::from_fn(|c| {
                        let mut out = vec![0.0f32; cw * z * ch * z];
                        for y in 0..ch * z {
                            for x in 0..cw * z {
                                let fx = ((x as f32 + 0.5) / z as f32 - 0.5).max(0.0);
                                let fy = ((y as f32 + 0.5) / z as f32 - 0.5).max(0.0);
                                let (ix, iy) = (fx as usize, fy as usize);
                                let (tx, ty) = (fx - ix as f32, fy - iy as f32);
                                let at = |dx: usize, dy: usize| {
                                    let xx = (x0 + ix + dx).min(w - 1);
                                    let yy = (y0 + iy + dy).min(h - 1);
                                    planes[c][yy * w + xx]
                                };
                                out[y * cw * z + x] = (at(0, 0) * (1.0 - tx) + at(1, 0) * tx)
                                    * (1.0 - ty)
                                    + (at(0, 1) * (1.0 - tx) + at(1, 1) * tx) * ty;
                            }
                        }
                        out
                    });
                    let mid: [Vec<f32>; 3] = std::array::from_fn(|c| {
                        (0..ch)
                            .flat_map(|y| planes[c][(y0 + y) * w + x0..][..cw].to_vec())
                            .collect()
                    });
                    println!(
                        "  blur {sigma:3} mid  {}",
                        spread(&encoded(&mid), cw, ch, &floors)
                    );
                    println!(
                        "  blur {sigma:3} x{z}   {}",
                        spread(&encoded(&big), cw * z, ch * z, &floors)
                    );
                }
            }
        }
        // A flat grey, mid and dark, under Gaussian noise of a few
        // eight-bit codes, as a high ISO's grain shows after the
        // develop's own noise reduction or without it.
        let (w, h) = (1024usize, 1024usize);
        let mut seed = 1u64;
        let mut normal = move || {
            // Box-Muller from a xorshift.
            let mut u = || {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed >> 11) as f64 / (1u64 << 53) as f64
            };
            let (a, b) = (u().max(1e-12), u());
            ((-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()) as f32
        };
        for level in [118u8, 60, 30] {
            for codes in [1.0f32, 2.0, 4.0, 8.0] {
                let px: Vec<[u8; 4]> = (0..w * h)
                    .map(|_| {
                        let v = (level as f32 + codes * normal()).round().clamp(0.0, 255.0) as u8;
                        [v, v, v, 255]
                    })
                    .collect();
                println!(
                    "noise {codes} codes at {level}: {}",
                    spread(&px, w, h, &floors)
                );
            }
        }
    }
}
