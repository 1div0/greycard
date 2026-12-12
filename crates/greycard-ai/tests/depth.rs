//! Depth against the real model: set `GREYCARD_MODELS` to a store root
//! that holds it (`da3-metric-large-1/da3-metric-large.onnx`) and run
//! with `--ignored`.
//! Without the variable each test returns at once and passes, as the
//! other model tests do.
//!
//! `GREYCARD_DEPTH_REFERENCE` names a directory holding, a frame each,
//! `<stem>.in.f32` (the input, 1 × 3 × H × W little endian),
//! `<stem>.depth.f32` and `<stem>.sky.f32` (torch's answer for it, H ×
//! W), and `<stem>.shape` ("H W"): the trial's frames, written by the
//! export's comparison script. Beside them, `<stem>.jpg` is the
//! picture, run through this crate's own input for the second
//! comparison; at least one must be there. Without the variable those
//! comparisons are skipped.

use greycard_ai::depth::{self, Input, Raw};
use greycard_ai::{Depth, Provider, Rgb8, Store};

fn store() -> Option<Store> {
    let store = std::env::var_os("GREYCARD_MODELS").map(Store::at);
    if store.is_none() {
        eprintln!("GREYCARD_MODELS is not set: the Depth model was not run");
    }
    store
}

fn read_f32(path: &std::path::Path) -> Vec<f32> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

fn mean_diff(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32
}

/// Spearman's rank correlation of two planes.
fn spearman(a: &[f32], b: &[f32]) -> f64 {
    let ranks = |v: &[f32]| {
        let mut order: Vec<usize> = (0..v.len()).collect();
        order.sort_by(|&i, &j| v[i].total_cmp(&v[j]));
        let mut r = vec![0.0f64; v.len()];
        let mut k = 0;
        while k < order.len() {
            let mut e = k;
            while e + 1 < order.len() && v[order[e + 1]] == v[order[k]] {
                e += 1;
            }
            let mid = (k + e) as f64 / 2.0;
            for &i in &order[k..=e] {
                r[i] = mid;
            }
            k = e + 1;
        }
        r
    };
    let (ra, rb) = (ranks(a), ranks(b));
    let n = ra.len() as f64;
    let mean = (n - 1.0) / 2.0;
    let (mut cov, mut va, mut vb) = (0.0, 0.0, 0.0);
    for (x, y) in ra.iter().zip(&rb) {
        cov += (x - mean) * (y - mean);
        va += (x - mean) * (x - mean);
        vb += (y - mean) * (y - mean);
    }
    cov / (va * vb).sqrt()
}

/// A blue sky over a ground that darkens toward the bottom, with a
/// grey box standing on it.
fn made_up() -> Rgb8 {
    let (w, h) = (1024usize, 683usize);
    let mut data = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let t = y as f32 / h as f32;
            let px = if (420..600).contains(&x) && (380..640).contains(&y) {
                [120, 120, 125]
            } else if t < 0.4 {
                [(110.0 + 90.0 * t) as u8, (160.0 + 60.0 * t) as u8, 235]
            } else {
                let n = ((x * 7 + y * 13) % 23) as u8;
                [
                    90 - (40.0 * t) as u8 + n,
                    110 - (40.0 * t) as u8 + n,
                    50 + n,
                ]
            };
            data.extend(px);
        }
    }
    Rgb8::new(w, h, data)
}

fn load(store: &Store, provider: Provider, size: (usize, usize)) -> Depth {
    let t = std::time::Instant::now();
    let depth = Depth::load(store, &[provider], size).expect("load the Depth model");
    assert_eq!(depth.provider(), provider);
    println!(
        "depth loaded on {} in {:.2}s",
        depth.provider().name(),
        t.elapsed().as_secs_f64()
    );
    depth
}

#[test]
#[ignore]
fn the_depth_model_sees_a_made_up_scene() {
    let Some(store) = store() else { return };
    let image = made_up();
    let size = depth::input_size(image.width, image.height);
    let mut model = load(&store, Provider::Cpu, size);
    let t = std::time::Instant::now();
    let raw = model.raw(&image).expect("run");
    println!("ran at {size:?} in {:.2}s", t.elapsed().as_secs_f64());
    assert_eq!((raw.width, raw.height), size);
    let map = raw.normalized();
    assert!(map.data.iter().all(|v| (0.0..=1.0).contains(v)));
    let mean = |x0: usize, x1: usize, y0: usize, y1: usize| {
        let (mut s, mut n) = (0.0, 0);
        for y in y0..y1 {
            for x in x0..x1 {
                s += map.at(x * map.width / 1024, y * map.height / 683);
                n += 1;
            }
        }
        s / n as f32
    };
    let (sky, ground, near) = (
        mean(0, 1024, 0, 200),
        mean(0, 300, 420, 683),
        mean(0, 1024, 650, 683),
    );
    println!("sky {sky:.3}, ground {ground:.3}, the ground's nearest rows {near:.3}");
    assert!(sky > 0.95, "the sky is the farthest");
    assert!(near < ground && ground < sky);
    // The disparity of the answer kept in half floats: the sky at 0,
    // the nearest ground nearest 1, the box in front of the ground
    // behind it; and the bits read back the answer kept.
    let kept = raw.through_f16();
    let bits = kept.to_f16_bits().expect("whole planes");
    assert_eq!(
        Raw::from_f16_bits(kept.width, 2 * kept.height, &bits).as_ref(),
        Some(&kept)
    );
    let q = kept.disparity();
    let at = |x0: usize, x1: usize, y0: usize, y1: usize| {
        let (mut s, mut n) = (0.0, 0);
        for y in y0..y1 {
            for x in x0..x1 {
                s += q.at(x * q.width / 1024, y * q.height / 683);
                n += 1;
            }
        }
        s / n as f32
    };
    let (sky, ground, near, behind) = (
        at(0, 1024, 0, 200),
        at(0, 300, 420, 683),
        at(0, 1024, 650, 683),
        at(0, 300, 400, 450),
    );
    let boxed = at(450, 570, 420, 600);
    println!(
        "disparity: sky {sky:.3}, ground {ground:.3}, nearest rows {near:.3}, the box {boxed:.3}"
    );
    assert!(sky < 0.05, "the sky at infinity");
    assert!(near > ground && ground > sky);
    assert!(boxed > behind, "the box before the ground behind it");
}

/// The model on the trial's own inputs, each at its shape on one
/// session, against torch's answers; then the picture through this
/// crate's input against the same answers, normalized.
fn answers_as_torch(provider: Provider) {
    let Some(store) = store() else { return };
    let Some(dir) = std::env::var_os("GREYCARD_DEPTH_REFERENCE") else {
        eprintln!("GREYCARD_DEPTH_REFERENCE is not set: nothing to compare");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let mut stems: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_suffix(".shape")
                .map(str::to_string)
        })
        .collect();
    stems.sort();
    assert!(!stems.is_empty(), "no references in {}", dir.display());
    let mut model: Option<Depth> = None;
    let (mut worst_depth, mut worst_map, mut worst_mean) = (0.0f32, 0.0f32, 0.0f32);
    let mut worst_rank = 1.0f64;
    let (mut pictures, mut compared) = (0, 0);
    let mut seconds = Vec::new();
    for stem in &stems {
        let shape = std::fs::read_to_string(dir.join(format!("{stem}.shape"))).unwrap();
        let hw: Vec<usize> = shape
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect();
        let (h, w) = (hw[0], hw[1]);
        let model = model.get_or_insert_with(|| load(&store, provider, (w, h)));
        let input = Input {
            planes: read_f32(&dir.join(format!("{stem}.in.f32"))),
            width: w,
            height: h,
        };
        let torch = Raw {
            width: w,
            height: h,
            depth: read_f32(&dir.join(format!("{stem}.depth.f32"))),
            sky: read_f32(&dir.join(format!("{stem}.sky.f32"))),
        };
        let t = std::time::Instant::now();
        let ours = model.run(input).expect("run");
        seconds.push(t.elapsed().as_secs_f64());
        let range = torch.depth.iter().fold(0.0f32, |a, &b| a.max(b));
        let depth_rel = max_diff(&ours.depth, &torch.depth) / range;
        let sky = max_diff(&ours.sky, &torch.sky);
        let (a, b) = (ours.normalized(), torch.normalized());
        let (map_max, map_mean) = (max_diff(&a.data, &b.data), mean_diff(&a.data, &b.data));
        print!(
            "{stem} {w}x{h} {:.2}s: depth within {depth_rel:.1e} of its range, sky {sky:.1e}, map {map_max:.4} at most, {map_mean:.1e} on average",
            seconds.last().unwrap()
        );
        worst_depth = worst_depth.max(depth_rel);
        worst_map = worst_map.max(map_max);
        worst_mean = worst_mean.max(map_mean);
        let jpg = dir.join(format!("{stem}.jpg"));
        if jpg.exists() {
            pictures += 1;
            let rgb = image::open(&jpg).unwrap().to_rgb8();
            let picture = Rgb8::new(rgb.width() as usize, rgb.height() as usize, rgb.into_raw());
            let prepared = depth::prepare(&picture);
            if (prepared.width, prepared.height) == (w, h) {
                compared += 1;
                let own = model.run(prepared).expect("run").normalized();
                let rank = spearman(&own.data, &b.data);
                worst_rank = worst_rank.min(rank);
                print!(
                    "; through our input, map {:.1e} on average, Spearman {rank:.4}",
                    mean_diff(&own.data, &b.data)
                );
            }
        }
        println!();
    }
    seconds.sort_by(f64::total_cmp);
    println!(
        "{} on {} frames: depth within {worst_depth:.1e}, map {worst_map:.4} at most and {worst_mean:.1e} on average at worst; {compared} through our input, Spearman {worst_rank:.4} at worst; {:.2}s a frame (median)",
        provider.name(),
        stems.len(),
        seconds[seconds.len() / 2]
    );
    // torch ran on CUDA in the trial: TF32 convolutions part it from
    // the CPU by a few 1e-3 of the range. The map moves less.
    assert!(worst_depth < 2e-2, "{worst_depth}");
    assert!(worst_mean < 1e-3, "{worst_mean}");
    // Every picture beside a reference is compared: one whose input is
    // sized otherwise than its reference is a fault in the input, not a
    // frame to skip.
    assert_eq!(compared, pictures, "pictures sized unlike their reference");
    assert!(compared > 0, "no <stem>.jpg beside the references");
    assert!(worst_rank > 0.98, "{worst_rank}");
}

#[test]
#[ignore]
fn the_depth_model_answers_as_torch_on_the_cpu() {
    answers_as_torch(Provider::Cpu);
}

/// The same on WebGPU, whose provider must run the free-shape graph:
/// on lavapipe for the tests (`VK_DRIVER_FILES`, `WGPU_BACKEND=vulkan`,
/// `GREYCARD_REQUIRE_GPU=1`).
#[test]
#[ignore]
fn the_depth_model_answers_as_torch_on_webgpu() {
    if !Provider::available().contains(&Provider::WebGpu) {
        assert!(
            std::env::var_os("GREYCARD_REQUIRE_GPU").is_none_or(|v| v != "1"),
            "GREYCARD_REQUIRE_GPU=1 and no WebGPU provider here"
        );
        eprintln!("no WebGPU here: the WebGPU comparison was not run");
        return;
    }
    answers_as_torch(Provider::WebGpu);
}
