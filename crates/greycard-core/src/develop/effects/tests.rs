use super::*;

fn black(w: usize, h: usize) -> WorkingImage {
    WorkingImage::new(w, h)
}

fn fill(image: &mut WorkingImage, x0: usize, y0: usize, n: usize, v: [f32; 3]) {
    for y in y0..y0 + n {
        for x in x0..x0 + n {
            image.data[(y * image.width + x) * 3..][..3].copy_from_slice(&v);
        }
    }
}

fn sum(image: &WorkingImage) -> [f64; 3] {
    let mut s = [0f64; 3];
    for px in image.data.as_chunks::<3>().0 {
        for c in 0..3 {
            s[c] += f64::from(px[c]);
        }
    }
    s
}

fn luma(px: &[f32]) -> f32 {
    LUMA[0] * px[0] + LUMA[1] * px[1] + LUMA[2] * px[2]
}

fn at(image: &WorkingImage, x: usize, y: usize) -> [f32; 3] {
    let i = (y * image.width + x) * 3;
    [image.data[i], image.data[i + 1], image.data[i + 2]]
}

fn bloom(amount: f32, radius: f32, threshold: f32) -> EffectsOptions {
    EffectsOptions {
        bloom: Some(Bloom {
            amount,
            radius,
            threshold,
        }),
        halation: None,
        diffusion: None,
        gain: 1.0,
    }
}

fn halation(amount: f32, radius: f32, hue: f32) -> EffectsOptions {
    EffectsOptions {
        bloom: None,
        halation: Some(Halation {
            amount,
            radius,
            threshold: 1.0,
            tint: halation_tint(hue),
        }),
        diffusion: None,
        gain: 1.0,
    }
}

fn diffusion(amount: f32, radius: f32) -> EffectsOptions {
    EffectsOptions {
        bloom: None,
        halation: None,
        diffusion: Some(Diffusion { amount, radius }),
        gain: 1.0,
    }
}

fn all() -> EffectsOptions {
    EffectsOptions {
        bloom: bloom(0.6, 0.004, 1.0).bloom,
        halation: halation(0.5, 0.004, 39.0).halation,
        diffusion: diffusion(0.3, 0.01).diffusion,
        gain: 1.0,
    }
}

/// A scene with lights: a dim textured ground, a white wall, lamps
/// past the clip, a few glints.
fn scene(w: usize, h: usize) -> WorkingImage {
    let mut image = WorkingImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let t = 0.05 + 0.04 * ((x as f32 * 0.37).sin() * (y as f32 * 0.21).cos());
            image.data[(y * w + x) * 3..][..3].copy_from_slice(&[t, t * 0.9, t * 0.8]);
        }
    }
    let s = w / 64;
    fill(&mut image, w / 8, h / 2, 6 * s, [1.3, 1.25, 1.2]);
    fill(&mut image, w / 2, h / 4, 2 * s, [12.0, 9.0, 5.0]);
    fill(&mut image, 3 * w / 4, h / 2, 2 * s, [6.0, 6.0, 6.5]);
    fill(&mut image, w / 3, 3 * h / 4, s, [20.0, 20.0, 20.0]);
    image
}

/// At no amount, or with every effect off, the op leaves the picture
/// to the bit.
#[test]
fn no_amount_is_the_picture_to_the_bit() {
    let before = scene(256, 192);
    let mut off = all();
    off.bloom.as_mut().unwrap().amount = 0.0;
    off.halation.as_mut().unwrap().amount = 0.0;
    off.diffusion.as_mut().unwrap().amount = 0.0;
    assert!(off.is_identity());
    let none = EffectsOptions {
        bloom: None,
        halation: None,
        diffusion: None,
        gain: 1.0,
    };
    for options in [off, none] {
        let mut image = before.clone();
        effects(&mut image, &options);
        assert!(image.data == before.data);
    }
    // And a bloom whose threshold nothing reaches moves nothing.
    let mut image = before.clone();
    for v in &mut image.data {
        *v = v.min(0.3);
    }
    let dim = image.clone();
    effects(&mut image, &bloom(1.0, 0.01, 1.0));
    assert!(image.data == dim.data);
}

/// The radial profile of `image` from `(cx, cy)` along the row, in
/// luminance.
fn profile(image: &WorkingImage, cx: usize, cy: usize, n: usize) -> Vec<f32> {
    (0..n).map(|d| luma(&at(image, cx + d, cy))).collect()
}

/// A point light opens into a long-tailed falloff: monotone, the light
/// laid around it at most [`BLOOM_GLOW`] of what is over the threshold,
/// and its tail far over what one Gaussian of the core's width would
/// leave.
#[test]
fn a_bloomed_point_keeps_its_light_and_falls_off_with_a_long_tail() {
    let (w, h) = (640, 640);
    let mut image = black(w, h);
    fill(&mut image, 318, 318, 4, [40.0, 40.0, 40.0]);
    let before = sum(&image);
    let radius = 0.006; // 3.84 px
    effects(&mut image, &bloom(0.8, radius, 1.0));
    let after = sum(&image);
    // No more than the skirt's light, and most of what is left of it
    // past the roll-off (measured 0.548 of it).
    let laid = f64::from(0.8 * BLOOM_GLOW * 16.0 * excess(40.0, 1.0));
    for c in 0..3 {
        let moved = after[c] - before[c];
        assert!(
            moved <= laid * 1.001 && moved > 0.44 * laid,
            "channel {c}: {} before, {} after",
            before[c],
            after[c]
        );
    }
    let p = profile(&image, 320, 320, 300);
    for d in 3..299 {
        assert!(
            p[d + 1] <= p[d] * (1.0 + 1e-4) + 1e-9,
            "rises at {d}: {} {}",
            p[d],
            p[d + 1]
        );
    }
    // The glow at six core widths out, against one Gaussian's of the
    // core's width carrying the same light.
    let sigma = radius * w as f32;
    let d = (6.0 * sigma) as usize;
    let light = 0.8 * BLOOM_GLOW * 16.0 * (40.0 - 1.0);
    let one = light / (2.0 * std::f32::consts::PI * sigma * sigma)
        * (-((d * d) as f32) / (2.0 * sigma * sigma)).exp();
    assert!(p[d] > 1000.0 * one, "{} at {d}, one Gaussian {one}", p[d]);
    assert!(p[100] > 0.0);
}

/// A dim point, with the roll-off out of play and the skirt inside the
/// frame, lays all of the skirt's light: [`BLOOM_GLOW`] of what is over
/// the threshold, to 2% (measured 0.998).
#[test]
fn a_dim_bloomed_point_lays_all_its_skirt() {
    let w = 1024;
    let mut image = black(w, w);
    fill(&mut image, w / 2 - 2, w / 2 - 2, 4, [1.6, 1.6, 1.6]);
    let before = sum(&image);
    effects(&mut image, &bloom(1.0, 0.01, 1.0));
    let after = sum(&image);
    let laid = f64::from(BLOOM_GLOW * 16.0 * excess(1.6, 1.0));
    for c in 0..3 {
        let moved = after[c] - before[c];
        assert!(
            (moved / laid - 1.0).abs() < 0.02,
            "channel {c}: {moved} laid of {laid}"
        );
    }
}

/// A lamp blooms more than a white wall the same size barely over the
/// threshold: the source is the light over it, past the clip too.
#[test]
fn a_lamp_blooms_more_than_a_white_wall() {
    let (w, h) = (800, 400);
    let mut image = black(w, h);
    fill(&mut image, 190, 190, 20, [1.6, 1.6, 1.6]);
    fill(&mut image, 590, 190, 20, [8.0, 8.0, 8.0]);
    let before = image.clone();
    effects(&mut image, &bloom(0.5, 0.005, 1.0));
    let glow = |x| luma(&at(&image, x, 200)) - luma(&at(&before, x, 200));
    let (wall, lamp) = (glow(200 + 30), glow(600 + 30));
    assert!(wall > 0.0);
    // Measured 3.48.
    assert!(lamp > 3.3 * wall, "lamp {lamp}, wall {wall}");
}

/// The threshold is read at the exposure the finish puts on the
/// picture: the same pixels bloom at a stop up and not at none.
#[test]
fn the_threshold_follows_the_exposure() {
    let mut image = black(400, 400);
    fill(&mut image, 190, 190, 20, [0.45, 0.45, 0.45]);
    let before = image.clone();
    let mut options = bloom(0.5, 0.005, 1.0);
    effects(&mut image, &options);
    assert!(image.data == before.data, "under the threshold at no gain");
    options.gain = 2.0;
    let mut image = before.clone();
    effects(&mut image, &options);
    assert!(luma(&at(&image, 230, 200)) > 0.0, "over it a stop up");
}

/// The diffusion keeps the light, spreads the highlights widest, and
/// eases the contrast across an edge.
#[test]
fn diffusion_keeps_the_light_and_eases_the_contrast() {
    let (w, h) = (600, 400);
    let mut image = black(w, h);
    for y in 0..h {
        for x in 0..w {
            let v = if x < w / 2 { 0.02 } else { 2.0 };
            image.data[(y * w + x) * 3..][..3].copy_from_slice(&[v, v, v]);
        }
    }
    let before = image.clone();
    effects(&mut image, &diffusion(0.4, 0.01));
    let (a, b) = (sum(&before), sum(&image));
    assert!(((b[1] - a[1]) / a[1]).abs() < 2e-3, "{} {}", a[1], b[1]);
    // The dark side near the edge lifted by many times its own level,
    // the bright side lowered, so the edge's ratio eases.
    let dark = luma(&at(&image, w / 2 - 10, h / 2));
    let bright = luma(&at(&image, w / 2 + 10, h / 2));
    assert!(dark > 5.0 * 0.02, "{dark}");
    assert!(bright < 2.0);
    assert!(bright / dark < 0.5 * (2.0 / 0.02));
}

/// The halation adds light in its tint alone, a red-orange by default,
/// around a bright shape and hardly over it, and no more red-weighted
/// light in all than its strength says of the light over its threshold.
#[test]
fn halation_adds_its_tint() {
    let (w, h) = (500, 500);
    let mut image = black(w, h);
    fill(&mut image, 245, 245, 10, [10.0, 10.0, 10.0]);
    let before = image.clone();
    let amount = 0.5;
    effects(&mut image, &halation(amount, 0.006, 39.0));
    let tint = halation_tint(39.0);
    for c in 0..3 {
        assert!((tint[c] - HALATION_COLOR[c]).abs() < 2e-3, "{tint:?}");
    }
    // Away from the source, what was added is the tint.
    let added: Vec<f32> = (0..3)
        .map(|c| at(&image, 270, 250)[c] - at(&before, 270, 250)[c])
        .collect();
    assert!(added[0] > 0.0);
    for c in 0..3 {
        assert!(
            (added[c] / added[0] - tint[c] / tint[0]).abs() < 1e-4,
            "{added:?} {tint:?}"
        );
    }
    // Over the middle of a wide bright patch, next to nothing.
    let mut wide = black(w, h);
    fill(&mut wide, 150, 150, 200, [10.0, 10.0, 10.0]);
    let plain = wide.clone();
    effects(&mut wide, &halation(amount, 0.006, 39.0));
    assert!(at(&wide, 250, 250)[0] - at(&plain, 250, 250)[0] < 0.02 * 10.0);
    assert!(at(&wide, 140, 250)[0] > at(&plain, 140, 250)[0]);
    // Nowhere more than the roll-off's ceiling, however close to the
    // source.
    let most = (0..w * h)
        .map(|i| image.data[i * 3] - before.data[i * 3])
        .fold(0f32, f32::max);
    assert!(most <= amount * HALATION_CAP * tint[0] * 1.0001, "{most}");
    // The red-weighted light added on black ground: no more than the
    // light over the threshold at the strength, less what the ground,
    // the area gather, and the roll-off keep back (measured 0.0242 of
    // it).
    let (a, b) = (sum(&before), sum(&image));
    let weighted = |s: [f64; 3]| {
        (0..3)
            .map(|c| f64::from(HALATION_WEIGHTS[c]) * s[c])
            .sum::<f64>()
    };
    let excess = 100.0 * f64::from(excess(10.0, 1.0));
    let got = weighted(b) - weighted(a);
    let tint_weighted: f32 = (0..3).map(|c| HALATION_WEIGHTS[c] * tint[c]).sum();
    let want = f64::from(amount * HALATION_GAIN * tint_weighted) * excess;
    assert!(got <= want * 1.002 && got > 0.017 * want, "{got} {want}");
}

/// A point light's halation falls off from it smoothly with no edge:
/// the red it adds beside the source drops with every pixel out, and
/// never by a step, until it is too faint to matter.
#[test]
fn halation_falls_off_from_a_point_with_no_edge() {
    let (w, h) = (800, 800);
    let mut image = black(w, h);
    fill(&mut image, 385, 385, 30, [16.0, 16.0, 16.0]);
    let before = image.clone();
    effects(&mut image, &halation(0.6, 0.008, 39.0));
    let red = |d: usize| at(&image, 415 + d, 400)[0] - at(&before, 415 + d, 400)[0];
    let first = red(0);
    assert!(first > 0.0);
    let mut worst = 1f32;
    for d in 0..300 {
        let (a, b) = (red(d), red(d + 1));
        if a < 1e-4 * first {
            break;
        }
        assert!(b <= a * (1.0 + 1e-4), "rises at {d}: {a} {b}");
        worst = worst.min(b / a);
    }
    // No pixel out loses more than 30% of the one before: a core 6.4
    // pixels wide alone would lose more three of its widths out, an
    // outline far more at its rim.
    assert!(worst > 0.7, "a step: {worst} of the last pixel's");
    // Still there far out: a long tail, not one Gaussian's disc.
    assert!(red(100) > 1e-3 * first, "{} of {first}", red(100));
}

/// Over a source well over its threshold, the halation changes it by
/// little: the second exposure is lost in the first. At 3.5 the
/// shoulder does it, not the roll-off's ceiling, which alone would let
/// the red move by a tenth at an Amount of one half; the bounds sit
/// just over what is measured (0.023 at 8, 0.065 at 3.5, and 0.130 at
/// 3.5 at an Amount of one).
#[test]
fn halation_over_a_source_changes_it_little() {
    let (w, h) = (600, 600);
    for (v, amount, bound) in [
        (8.0f32, 0.5f32, 0.03f32),
        (3.5, 0.5, 0.07),
        (3.5, 1.0, 0.14),
    ] {
        let ceiling = amount * HALATION_CAP * halation_tint(39.0)[0] / v;
        assert!(
            v > 5.0 || bound < 0.75 * ceiling,
            "{v}: the ceiling alone holds {ceiling}"
        );
        let mut image = black(w, h);
        fill(&mut image, 260, 260, 80, [v, v * 0.7, v * 0.4]);
        let before = image.clone();
        effects(&mut image, &halation(amount, 0.004, 39.0));
        for (x, y) in [(300, 300), (262, 300), (300, 338)] {
            let (a, b) = (at(&before, x, y), at(&image, x, y));
            for c in 0..3 {
                assert!(
                    (b[c] - a[c]).abs() < bound * a[c],
                    "{v} at {amount}, ({x}, {y}) channel {c}: {} to {}",
                    a[c],
                    b[c]
                );
            }
        }
    }
}

/// A bloomed lamp keeps its detail: a pattern on it keeps its contrast
/// to within a tenth at a strong Amount.
#[test]
fn bloom_keeps_a_sources_local_contrast() {
    let (w, h) = (600, 600);
    let mut image = black(w, h);
    for y in 260..340 {
        for x in 260..340 {
            let v = if (x / 8 + y / 8) % 2 == 0 { 6.0 } else { 3.0 };
            image.data[(y * w + x) * 3..][..3].copy_from_slice(&[v, v * 0.6, v * 0.2]);
        }
    }
    effects(&mut image, &bloom(0.6, 0.005, 1.0));
    let (lit, dim) = (luma(&at(&image, 300, 300)), luma(&at(&image, 308, 300)));
    let ratio = lit / dim;
    assert!(ratio > 0.9 * 2.0, "{lit} over {dim}: {ratio}");
}

/// The bloom's glow is the source's own color: an orange lamp glows
/// orange, a blue one blue.
#[test]
fn the_glow_is_the_sources_color() {
    for color in [[8.0f32, 4.0, 1.0], [1.5, 3.0, 9.0]] {
        let (w, h) = (500, 500);
        let mut image = black(w, h);
        fill(&mut image, 240, 240, 20, color);
        let before = image.clone();
        effects(&mut image, &bloom(0.6, 0.005, 1.0));
        for x in [265, 290, 320] {
            let added: Vec<f32> = (0..3)
                .map(|c| at(&image, x, 250)[c] - at(&before, x, 250)[c])
                .collect();
            for c in 0..3 {
                assert!(
                    (added[c] / added[0] - color[c] / color[0]).abs() < 1e-3,
                    "{color:?} at {x}: {added:?}"
                );
            }
        }
    }
}

/// The extended box's three passes are a Gaussian of the variance
/// asked for, not the nearest an integer box makes.
#[test]
fn three_extended_boxes_have_the_variance_asked_for() {
    let n = 801;
    for sigma in [1.3f32, 2.0, 4.7, 9.25, 30.0] {
        let mut plane = vec![0f32; n];
        plane[n / 2] = 1.0;
        let g = gaussian(&plane, n, 1, sigma);
        let total: f64 = g.iter().map(|&v| f64::from(v)).sum();
        let var: f64 = g
            .iter()
            .enumerate()
            .map(|(i, &v)| f64::from(v) * (i as f64 - (n / 2) as f64).powi(2))
            .sum::<f64>()
            / total;
        assert!((total - 1.0).abs() < 1e-5, "{total}");
        let want = f64::from(sigma * sigma);
        assert!(
            ((var - want) / want).abs() < 1e-3,
            "sigma {sigma}: {var} for {want}"
        );
    }
}

/// Half the size, the same picture: the effects at half size are the
/// full size's taken down to it, to a few percent of the light they
/// add or move.
#[test]
fn half_the_size_makes_the_same_picture() {
    let (w, h) = (1024, 768);
    let full = scene(w, h);
    let half = down(&full);
    let options = all();
    let mut a = full.clone();
    effects(&mut a, &options);
    let mut b = half.clone();
    effects(&mut b, &options);
    let a = down(&a);
    // The light each added in all: on a source's hard edge the two
    // differ pixel by pixel (the halation's rim starts where a source
    // ends, which the half-size block averages), not in sum.
    let (mut added_a, mut added_b) = (0f64, 0f64);
    for i in 0..b.data.len() {
        added_a += f64::from(a.data[i] - half.data[i]);
        added_b += f64::from(b.data[i] - half.data[i]);
    }
    // Away from the sources themselves, where the half-size block
    // averages a hard edge, the glow agrees closely.
    let (mut worst_glow, mut most_glow) = (0f32, 0f32);
    let (hw, hh) = (w / 2, h / 2);
    for y in 0..hh {
        for x in 0..hw {
            let i = (y * hw + x) * 3 + 1;
            if half.data[i] > 0.2 {
                continue;
            }
            let da = a.data[i] - half.data[i];
            let db = b.data[i] - half.data[i];
            most_glow = most_glow.max(da.abs());
            worst_glow = worst_glow.max((da - db).abs());
        }
    }
    assert!(
        ((added_a - added_b) / added_a).abs() < 0.03,
        "{added_a} against {added_b}"
    );
    assert!(worst_glow < 0.03 * most_glow, "{worst_glow} of {most_glow}");
}

/// The known gap: a lamp smaller than a reduced develop's pixel blooms
/// less there, since the bloom's threshold is read per pixel at the
/// size developed. Two single-pixel lamps at 3 bloom at full size; at
/// half each is averaged to 0.75, under the threshold, and lays
/// measured 6% of the full size's glow (0.34 against 5.37). Accepted
/// for now; this passes when the bloom's source reads the same at any
/// size.
#[test]
#[ignore]
fn half_the_size_blooms_a_sub_pixel_lamp_alike() {
    let (w, h) = (1024, 768);
    let mut full = black(w, h);
    fill(&mut full, 400, 300, 1, [3.0, 3.0, 3.0]);
    fill(&mut full, 700, 500, 1, [3.0, 3.0, 3.0]);
    let half = down(&full);
    let options = bloom(0.6, 0.004, 1.0);
    let mut a = full.clone();
    effects(&mut a, &options);
    let mut b = half.clone();
    effects(&mut b, &options);
    let a = down(&a);
    let (mut added_a, mut added_b) = (0f64, 0f64);
    for i in 0..b.data.len() {
        added_a += f64::from(a.data[i] - half.data[i]);
        added_b += f64::from(b.data[i] - half.data[i]);
    }
    assert!(
        ((added_a - added_b) / added_a).abs() < 0.03,
        "{added_a} at full size, {added_b} at half"
    );
}

fn down(image: &WorkingImage) -> WorkingImage {
    let (w, h) = (image.width / 2, image.height / 2);
    let mut out = WorkingImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let s = at(image, 2 * x, 2 * y)[c]
                    + at(image, 2 * x + 1, 2 * y)[c]
                    + at(image, 2 * x, 2 * y + 1)[c]
                    + at(image, 2 * x + 1, 2 * y + 1)[c];
                out.data[(y * w + x) * 3 + c] = s / 4.0;
            }
        }
    }
    out
}

/// A tile with the plan's reach around it comes out inside as the
/// whole frame does.
#[test]
fn a_tile_with_its_margin_is_the_whole_frame() {
    let (w, h) = (900, 600);
    let frame = scene(w, h);
    let options = all();
    let mut whole = frame.clone();
    effects(&mut whole, &options);
    let plan = Plan::new(&options, (w, h), w);
    let lcm = plan.parts.iter().fold(1, |l, p| num_lcm(l, p.factor));
    let reach = plan.reach();
    // The tile's inside, and its origin on every grid's blocks.
    let (ix, iy, iw, ih) = (420, 260, 60, 50);
    let x0 = (ix - reach.min(ix)) / lcm * lcm;
    let y0 = (iy - reach.min(iy)) / lcm * lcm;
    let x1 = (ix + iw + reach).min(w);
    let y1 = (iy + ih + reach).min(h);
    let mut tile = WorkingImage::new(x1 - x0, y1 - y0);
    for y in y0..y1 {
        for x in x0..x1 {
            let px = at(&frame, x, y);
            tile.data[((y - y0) * tile.width + x - x0) * 3..][..3].copy_from_slice(&px);
        }
    }
    effects_at(&mut tile, &options, w);
    for y in iy..iy + ih {
        for x in ix..ix + iw {
            let a = at(&whole, x, y);
            let b = at(&tile, x - x0, y - y0);
            for c in 0..3 {
                assert!(
                    (a[c] - b[c]).abs() <= 1e-5 * a[c].abs().max(1.0),
                    "({x}, {y}) channel {c}: {} whole, {} tiled",
                    a[c],
                    b[c]
                );
            }
        }
    }
}

fn num_lcm(a: usize, b: usize) -> usize {
    fn gcd(a: usize, b: usize) -> usize {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    a / gcd(a, b) * b
}

/// Each effect's grid holds its narrowest Gaussian to at least
/// [`CELLS_PER_SIGMA`] cells at the narrowest radius the panel gives
/// (or reads it at every pixel, on a small picture), and no grid passes
/// [`GRID_EDGE`].
#[test]
fn the_grids_are_fine_enough_and_never_too_large() {
    for (w, h) in [(6000, 4000), (12288, 8192), (2048, 1365), (640, 480)] {
        let options = EffectsOptions {
            bloom: bloom(1.0, 0.002, 1.0).bloom,
            halation: halation(1.0, 0.002, 39.0).halation,
            diffusion: diffusion(1.0, 0.005).diffusion,
            gain: 1.0,
        };
        let plan = Plan::new(&options, (w, h), w.max(h));
        for part in &plan.parts {
            assert!(
                part.grid.0.max(part.grid.1) <= GRID_EDGE,
                "{w}x{h} {part:?}"
            );
            assert!(
                part.sigmas[0].0 >= CELLS_PER_SIGMA || part.factor == 1,
                "{w}x{h} {part:?}"
            );
        }
    }
}

/// The op's time at 24 and 100 MP at the panel's defaults with every
/// Amount up, and each effect alone; run by hand, in release:
/// `cargo test --release -p greycard-core --lib effects::tests::timing
/// -- --ignored --nocapture`.
#[test]
#[ignore]
fn timing() {
    let defaults = EffectsOptions {
        bloom: bloom(0.5, 0.005, 1.0).bloom,
        halation: halation(0.5, 0.0015, 39.0).halation,
        diffusion: diffusion(0.25, 0.015).diffusion,
        gain: 1.0,
    };
    let each = [
        ("all three", defaults),
        (
            "bloom",
            EffectsOptions {
                halation: None,
                diffusion: None,
                ..defaults
            },
        ),
        (
            "halation",
            EffectsOptions {
                bloom: None,
                diffusion: None,
                ..defaults
            },
        ),
        (
            "diffusion",
            EffectsOptions {
                bloom: None,
                halation: None,
                ..defaults
            },
        ),
    ];
    for (w, h) in [(6000, 4000), (8192, 5464), (12288, 8192)] {
        let image = scene(w, h);
        for (name, options) in &each {
            let mut best = f64::INFINITY;
            for _ in 0..3 {
                let mut im = image.clone();
                let t = std::time::Instant::now();
                effects(&mut im, options);
                best = best.min(t.elapsed().as_secs_f64());
            }
            println!("{w}x{h} {name}: {:.0} ms", best * 1e3);
        }
    }
}

/// An infinite or overflowing sample spreads a bright light, never a
/// NaN, and a NaN sample spreads nothing: every other pixel stays
/// finite, at any gain.
#[test]
fn an_infinite_sample_spreads_light_not_nan() {
    for bad in [f32::INFINITY, f32::MAX, 3.0e38, 1.0e30, f32::NAN] {
        for gain in [1.0, 16.0] {
            let mut image = scene(200, 150);
            let i = (75 * 200 + 100) * 3;
            image.data[i..i + 3].copy_from_slice(&[bad, bad, bad]);
            let mut options = all();
            options.gain = gain;
            effects(&mut image, &options);
            for (k, v) in image.data.iter().enumerate() {
                if (i..i + 3).contains(&k) {
                    // A NaN stays where it was; an infinity spreads as
                    // light and is no NaN itself.
                    assert!(
                        bad.is_nan() || !v.is_nan(),
                        "{bad} at a gain of {gain}: the sample itself is NaN"
                    );
                } else {
                    assert!(
                        v.is_finite(),
                        "{bad} at a gain of {gain}: sample {k} is {v}"
                    );
                }
            }
        }
    }
}
