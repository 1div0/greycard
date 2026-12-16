//! The denoiser's tiling and phase handling, against a fixed network
//! (`fixtures/replicate.onnx`, made by `tools/denoise/export.py
//! --fixture`) whose answer is known: every pixel of a 2x2 RGGB block
//! becomes that block's R, first G and B.

use greycard_ai::denoise::{Denoiser, Tiling};
use greycard_ai::runtime::Provider;
use greycard_core::develop::noise::NoiseModel;
use greycard_core::raw::CfaPattern;

/// The fixture on the CPU, or nothing where ONNX Runtime cannot be
/// had (a fresh clone before `scripts/ort-dylib.sh`), said on stderr.
fn fixture() -> Option<Denoiser> {
    if let Err(why) = greycard_ai::runtime::status() {
        greycard_ai::runtime::absent_in_test(why);
        return None;
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/replicate.onnx");
    Some(
        Denoiser::load(std::path::Path::new(path), &[Provider::Cpu]).expect("fixture loads on CPU"),
    )
}

/// A smooth scene, mosaicked with `pattern`.
fn scene(width: usize, height: usize, pattern: &CfaPattern) -> (Vec<f32>, Vec<f32>) {
    let rgb: Vec<f32> = (0..height)
        .flat_map(|y| {
            (0..width).flat_map(move |x| {
                let u = x as f32 / width as f32;
                let v = y as f32 / height as f32;
                [0.1 + 0.6 * u, 0.2 + 0.5 * v, 0.3 + 0.3 * u * v]
            })
        })
        .collect();
    let cfa: Vec<f32> = (0..height)
        .flat_map(|y| {
            let rgb = &rgb;
            (0..width).map(move |x| {
                let c = pattern.color_at(y, x).rgb_index().unwrap();
                rgb[(y * width + x) * 3 + c]
            })
        })
        .collect();
    (rgb, cfa)
}

fn fold(i: isize, n: usize) -> usize {
    let period = 2 * (n as isize - 1);
    let mut i = i.rem_euclid(period);
    if i >= n as isize {
        i = period - i;
    }
    i as usize
}

/// What the replicate net must give: for the sample at (x, y), the R,
/// first G and B of the RGGB block it sits in, read back off the
/// mosaic with the same mirroring the denoiser uses.
fn expected(cfa: &[f32], width: usize, height: usize, dx: usize, dy: usize) -> Vec<f32> {
    let mut out = vec![0.0; width * height * 3];
    for y in 0..height {
        for x in 0..width {
            let by = ((y as isize - dy as isize) & !1) + dy as isize;
            let bx = ((x as isize - dx as isize) & !1) + dx as isize;
            let at = |yy: isize, xx: isize| cfa[fold(yy, height) * width + fold(xx, width)];
            let o = (y * width + x) * 3;
            out[o] = at(by, bx);
            out[o + 1] = at(by, bx + 1);
            out[o + 2] = at(by + 1, bx + 1);
        }
    }
    out
}

fn max_abs_diff(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

#[test]
fn every_phase_and_an_odd_size_come_back_as_the_block_samples() {
    let Some(mut net) = fixture() else {
        return;
    };
    let model = NoiseModel {
        a: [3e-4, 2.9e-4, 3.1e-4],
        b: [6e-8, 7e-8, 8e-8],
    };
    let rggb = CfaPattern::rggb();
    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let pattern = rggb.shifted(dx, dy);
        let (width, height) = (37, 29);
        let (_, cfa) = scene(width, height, &pattern);
        let want = expected(&cfa, width, height, dx, dy);
        let got = net
            .run(&cfa, width, height, &pattern, &model, Tiling::default())
            .unwrap();
        let err = max_abs_diff(&got, &want);
        assert!(err < 1e-5, "phase ({dx}, {dy}): max error {err}");
    }
}

/// A run on the card is held as under way while it runs and let go
/// when it ends with its answer: a loss after it blames nothing.
#[test]
fn a_run_on_the_card_is_held_while_it_runs_and_let_go_after() {
    let Some(mut net) = fixture() else {
        return;
    };
    let root = std::env::temp_dir().join(format!("greycard-held-run-{}", std::process::id()));
    let on = greycard_ai::runtime::OnCard::new(
        &root,
        "held-run-test",
        "held-run-hash",
        "Test GPU|Vulkan|1.2.3",
        "WebGPU,CPU greycard 0.1.0",
    );
    net.hold_on_card(on);
    let held = greycard_ai::runtime::runs_held();
    let model = NoiseModel {
        a: [3e-4, 2.9e-4, 3.1e-4],
        b: [6e-8, 7e-8, 8e-8],
    };
    let pattern = CfaPattern::rggb();
    let (_, cfa) = scene(37, 29, &pattern);
    net.run(&cfa, 37, 29, &pattern, &model, Tiling::default())
        .unwrap();
    assert!(greycard_ai::runtime::runs_held() > held, "the run was held");
    assert!(
        !greycard_ai::runtime::on_card_now()
            .iter()
            .any(|r| r.model() == "held-run-test"),
        "let go when it ended"
    );
    assert!(!root.exists(), "nothing put on record");
}

#[test]
fn small_tiles_give_the_same_answer_as_one() {
    let Some(mut net) = fixture() else {
        return;
    };
    let model = NoiseModel {
        a: [1e-3; 3],
        b: [1e-5; 3],
    };
    let pattern = CfaPattern::rggb().shifted(1, 1);
    let (width, height) = (70, 45);
    let (_, cfa) = scene(width, height, &pattern);
    let whole = net
        .run(&cfa, width, height, &pattern, &model, Tiling::default())
        .unwrap();
    let tiled = net
        .run(
            &cfa,
            width,
            height,
            &pattern,
            &model,
            Tiling {
                tile: 32,
                margin: 4,
            },
        )
        .unwrap();
    assert!(max_abs_diff(&whole, &tiled) < 1e-6);
    assert!(max_abs_diff(&whole, &expected(&cfa, width, height, 1, 1)) < 1e-5);
}

#[test]
fn a_silent_model_still_gives_a_finite_answer() {
    let Some(mut net) = fixture() else {
        return;
    };
    let pattern = CfaPattern::rggb();
    let (width, height) = (24, 20);
    let (_, cfa) = scene(width, height, &pattern);
    let got = net
        .run(
            &cfa,
            width,
            height,
            &pattern,
            &NoiseModel::default(),
            Tiling::default(),
        )
        .unwrap();
    assert!(got.iter().all(|v| v.is_finite()));
    assert!(max_abs_diff(&got, &expected(&cfa, width, height, 0, 0)) < 1e-4);
}

#[test]
fn the_fixture_declares_its_version() {
    let Some(net) = fixture() else {
        return;
    };
    assert_eq!(net.version(), "fixture");
}

/// A noisy RGGB mosaic `w` by `h` of a textured scene, about ISO 3200
/// on a recent body: edges and fine detail for the network to reach
/// across a tile's seam.
fn noisy_bayer(w: usize, h: usize, model: &NoiseModel) -> Vec<f32> {
    let pattern = CfaPattern::rggb();
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut normal = move || {
        let mut uniform = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((state >> 11) as f64 + 0.5) / (1u64 << 53) as f64
        };
        let (u, v) = (uniform(), uniform());
        ((-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()) as f32
    };
    let mut noisy = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let texture = 0.5 + 0.5 * ((x as f32 * 0.05).sin() * (y as f32 * 0.04).cos());
            let edge = if (x / 37 + y / 53) % 2 == 0 { 0.1 } else { 0.0 };
            let rgb = [
                0.05 + 0.3 * u * texture + edge,
                0.08 + 0.25 * v + edge,
                0.04 + 0.2 * (1.0 - u) * texture + edge,
            ];
            let c = pattern.color_at(y, x).rgb_index().unwrap();
            let sigma = (model.a[c] * rgb[c] + model.b[c]).sqrt();
            noisy.push((rgb[c] + sigma * normal()).max(0.0));
        }
    }
    noisy
}

/// Each Bayer tier on the CPU gives one picture at the default tile and
/// at the tiles an integrated GPU runs (512 and 384): the margin of 96
/// holds the network's reach, so the seams move and the answer does
/// not. Set `GREYCARD_MODELS` to a store root that holds the tiers and
/// run with `--ignored`; without it this says so and passes.
#[test]
#[ignore = "needs GREYCARD_MODELS, and a minute or so on the CPU"]
fn every_tier_gives_one_picture_at_the_integrated_tiles() {
    let Some(root) = std::env::var_os("GREYCARD_MODELS") else {
        eprintln!("GREYCARD_MODELS is not set: no tier was run");
        return;
    };
    if let Err(why) = greycard_ai::runtime::status() {
        greycard_ai::runtime::absent_in_test(why);
        return;
    }
    let store = greycard_ai::Store::at(root);
    let noise = NoiseModel {
        a: [4e-4, 3e-4, 5e-4],
        b: [4e-7, 3e-7, 5e-7],
    };
    let pattern = CfaPattern::rggb();
    // Two default tiles across and one down; four and three at 384.
    let (w, h) = (1300, 900);
    let noisy = noisy_bayer(w, h, &noise);
    for tier in ["fast", "balanced", "best"] {
        let model = greycard_ai::denoiser(tier).unwrap();
        assert!(store.have(model), "{} is not in the store", model.name);
        // By path, so nothing is written to the store's record.
        let path = store.path(model, &model.files[0]);
        let mut net = Denoiser::load(&path, &[Provider::Cpu]).expect("loads on the CPU");
        let at = |net: &mut Denoiser, tile| {
            let t = std::time::Instant::now();
            let tiling = Tiling {
                tile,
                ..Tiling::default()
            };
            let rgb = net.run(&noisy, w, h, &pattern, &noise, tiling).unwrap();
            println!("{tier} at {tile}: {:.1} s", t.elapsed().as_secs_f64());
            rgb
        };
        let whole = at(&mut net, 1024);
        let peak = whole.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        for tile in [512, 384] {
            let got = at(&mut net, tile);
            let err = max_abs_diff(&whole, &got);
            println!("  {tile} against 1024: max difference {err:.2e} of {peak:.3}");
            assert!(err <= 1e-5 * peak.max(1.0), "{tier} at {tile}: {err}");
        }
    }
}
