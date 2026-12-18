//! A large fill in a frame's corner over a smooth backdrop: the set
//! seen past a seamless paper's edge, painted out. The window is made
//! here (a lit paper's soft falloff and slight color gradient under a
//! low ISO's grain, a darker textured set with a hard straight edge in
//! the corner), the hole is the corner, and a fill is judged against
//! the paper's own surface: its level everywhere in the hole, any
//! ghost of the set, and its step at the hole's edge.
//!
//! The ignored `corner_fill_explore` prints the table for stand-in
//! fills through the after-passes, and LaMa's own when
//! `GREYCARD_MODELS` names a store holding it (`GREYCARD_ORT_DYLIB`
//! the runtime); `CORNER_FILL_OUT` names a folder for small pictures.

use greycard_ai::Rgbf;
use greycard_ai::fill;
use greycard_ai::remove::{evened, matched, prefilled, surfaced};

fn to_srgb(v: f64) -> f32 {
    let v = v.clamp(0.0, 1.0);
    (if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }) as f32
}

fn to_linear(v: f32) -> f64 {
    let v = f64::from(v.clamp(0.0, 1.0));
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// A seeded uniform in 0 to 1 from a pixel's place.
fn hash(i: u64, seed: u64) -> f64 {
    let mut z = i
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(seed.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// A standard normal, seeded.
fn normal(i: u64, seed: u64) -> f64 {
    let (u, v) = (hash(i, seed).max(1e-12), hash(i, seed ^ 0x5555));
    (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
}

/// The shapes the corner is tried in.
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// The corner cut off by a diagonal, its legs this share of the
    /// window's side.
    Triangle(f64),
    /// A band along the top border from the left one, this share of the
    /// side wide and the second share deep.
    Strip(f64, f64),
}

struct Scene {
    side: usize,
    /// The window, sRGB-encoded, as the engine gives it.
    image: Rgbf,
    hole: Vec<f32>,
    /// The paper's own surface, linear, no grain.
    truth: Vec<[f64; 3]>,
    /// Where the set is.
    set: Vec<bool>,
}

/// The paper: lit from beyond the far corner, falling off toward the
/// frame's corner, warmer to the right and cooler down.
fn paper(x: f64, y: f64) -> [f64; 3] {
    // A lamp's falloff, not a quadratic in logs, so no fit is exact.
    let (dx, dy) = (x - 0.75, y - 0.7);
    let l = 0.24 / (1.0 + (dx * dx + dy * dy) / 1.2).powf(1.2) * (1.0 - 0.04 * x * y);
    [l * (1.0 + 0.05 * x), l, l * (0.96 - 0.04 * y)]
}

/// What surrounds the hole, for the cases the surface must not take.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ground {
    Paper,
    /// A plaster wall: the paper under a texture at every scale.
    Wall,
    /// A floor's edge across the hole: the paper above a line, a
    /// darker floor below it.
    Floor,
}

thread_local! {
    static GROUND: std::cell::Cell<Ground> = const { std::cell::Cell::new(Ground::Paper) };
}

fn backdrop(x: f64, y: f64) -> [f64; 3] {
    let p = paper(x, y);
    match GROUND.with(|g| g.get()) {
        Ground::Paper => p,
        Ground::Wall => {
            let t = 1.0
                + 0.04 * (x * 61.0 + 1.3 * (y * 17.0).sin()).sin()
                + 0.03 * (y * 43.0 + 0.7 * (x * 29.0).cos()).cos()
                + 0.02 * (x * 173.0).sin() * (y * 151.0).sin();
            p.map(|v| v * t)
        }
        Ground::Floor => {
            if y > 0.3 + 0.1 * x {
                [p[0] * 0.55, p[1] * 0.5, p[2] * 0.42]
            } else {
                p
            }
        }
    }
}

/// The grain's multiplier, `CORNER_FILL_NOISE` (3 is about ISO 1600).
fn grains() -> f64 {
    std::env::var("CORNER_FILL_NOISE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0)
}

/// LaMa's fill of `sc`, kept under `CORNER_FILL_CACHE` by case, side, and
/// grain, so a rerun after a change to the passes skips the model.
fn lama_fill(m: &mut greycard_ai::Fill, sc: &Scene, depth: f32, tag: &str) -> Rgbf {
    let path = std::env::var_os("CORNER_FILL_CACHE").map(|d| {
        let name = format!("{tag}-{}-n{}", sc.side, grains()).replace(['+', '.'], "_");
        std::path::PathBuf::from(d).join(format!("{name}.f32"))
    });
    if let Some(bytes) = path.as_ref().and_then(|p| std::fs::read(p).ok())
        && bytes.len() == sc.side * sc.side * 12
    {
        let data = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        return Rgbf::new(sc.side, sc.side, data);
    }
    let f = m
        .fill_window(&sc.image, &sc.hole, depth)
        .expect("fill")
        .image;
    if let Some(p) = &path {
        let bytes: Vec<u8> = f.data.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(p, bytes).expect("cache");
    }
    f
}

/// `side` square, the hole in the top left corner, the set under it;
/// with `sliver`, the set's edge runs out past the hole along the top
/// border.
fn scene(side: usize, shape: Shape, sliver: bool) -> Scene {
    let s = side as f64;
    let n = side * side;
    let in_hole = |x: f64, y: f64| match shape {
        Shape::Triangle(leg) => x / leg + y / leg < 1.0,
        Shape::Strip(wide, deep) => x < wide && y < deep,
    };
    // The set: a corner wedge under the hole, its straight edge set in
    // from the hole's; or, with a sliver, a wedge whose edge leaves the
    // hole near the top border.
    let in_set = |x: f64, y: f64| match (shape, sliver) {
        (Shape::Triangle(leg), false) => x / (0.8 * leg) + y / (0.8 * leg) < 1.0,
        (Shape::Triangle(leg), true) => x / (1.12 * leg) + y / (0.6 * leg) < 1.0,
        (Shape::Strip(wide, deep), false) => x / (0.9 * wide) + y / (0.85 * deep) < 1.0,
        (Shape::Strip(wide, deep), true) => x / (0.85 * wide) + y / (1.25 * deep) < 1.0,
    };
    let mut data = Vec::with_capacity(n * 3);
    let mut hole = Vec::with_capacity(n);
    let mut truth = Vec::with_capacity(n);
    let mut set = Vec::with_capacity(n);
    for i in 0..n {
        let (x, y) = ((i % side) as f64 / s, (i / side) as f64 / s);
        let p = backdrop(x, y);
        let on_set = in_set(x, y);
        let v: [f64; 3] = if on_set {
            // A dark, textured set: stands and cloth.
            let t = 1.0
                + 0.25 * (x * 90.0).sin() * (y * 70.0).cos()
                + 0.2 * (hash((i / 37) as u64, 9) - 0.5);
            [0.045 * t, 0.038 * t, 0.03 * t]
        } else {
            p
        };
        for (c, &v) in v.iter().enumerate() {
            // A low ISO's grain: shot noise and a little read noise.
            let sigma = grains() * (0.000_08 * v + 2e-7).sqrt();
            data.push(to_srgb(v + sigma * normal(i as u64, c as u64 + 1)));
        }
        hole.push(f32::from(u8::from(in_hole(x, y))));
        truth.push(p);
        set.push(on_set);
    }
    Scene {
        side,
        image: Rgbf::new(side, side, data),
        hole,
        truth,
        set,
    }
}

/// `scene`'s window with the hole made `inside(i)` (linear), the rest
/// its own.
fn made(scene: &Scene, inside: impl Fn(usize) -> [f64; 3]) -> Rgbf {
    let mut out = scene.image.clone();
    for i in (0..scene.hole.len()).filter(|&i| scene.hole[i] > 0.0) {
        let v = inside(i);
        for c in 0..3 {
            out.data[i * 3 + c] = to_srgb(v[c]);
        }
    }
    out
}

/// A box blur of the window's linear values, radius `r`, by summed
/// areas.
fn blurred(image: &Rgbf, r: usize) -> Vec<[f64; 3]> {
    let (w, h) = (image.width, image.height);
    let mut sat = vec![[0.0f64; 3]; (w + 1) * (h + 1)];
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                sat[(y + 1) * (w + 1) + x + 1][c] = to_linear(image.data[(y * w + x) * 3 + c])
                    + sat[y * (w + 1) + x + 1][c]
                    + sat[(y + 1) * (w + 1) + x][c]
                    - sat[y * (w + 1) + x][c];
            }
        }
    }
    (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
            let a = ((x1 - x0) * (y1 - y0)) as f64;
            std::array::from_fn(|c| {
                (sat[y1 * (w + 1) + x1][c] - sat[y0 * (w + 1) + x1][c] - sat[y1 * (w + 1) + x0][c]
                    + sat[y0 * (w + 1) + x0][c])
                    / a
            })
        })
        .collect()
}

/// How a fill compares with the paper under the hole, in logs of the
/// luma, read through blocks of `block` pixels (so the grain is out of
/// it): the worst block's departure, the RMS of them, the mean over
/// the set's place less the mean elsewhere (its ghost), and the step at
/// the hole's edge (the mean of the blocks touching it).
#[derive(Debug, Clone, Copy)]
struct Score {
    worst: f64,
    rms: f64,
    ghost: f64,
    edge: f64,
}

fn score(scene: &Scene, out: &Rgbf) -> Score {
    let side = scene.side;
    let block = (side / 64).max(8);
    let nb = side.div_ceil(block);
    let mut sum = vec![(0.0f64, 0.0f64, 0usize, 0usize, false); nb * nb];
    let luma = |v: [f64; 3]| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
    for i in 0..side * side {
        let (bx, by) = ((i % side) / block, (i / side) / block);
        let b = &mut sum[by * nb + bx];
        if scene.hole[i] > 0.0 {
            let v: [f64; 3] = std::array::from_fn(|c| to_linear(out.data[i * 3 + c]));
            b.0 += luma(v);
            b.1 += luma(scene.truth[i]);
            b.2 += 1;
            b.3 += usize::from(scene.set[i]);
        } else {
            b.4 = true;
        }
    }
    let (mut worst, mut sq, mut n) = (0.0f64, 0.0f64, 0usize);
    let (mut on_set, mut off_set, mut edge) = ((0.0, 0usize), (0.0, 0usize), (0.0, 0usize));
    for b in sum.iter().filter(|b| b.2 * 2 >= block * block) {
        let e = (b.0 / b.1).ln();
        if e.abs() > worst.abs() {
            worst = e;
        }
        sq += e * e;
        n += 1;
        if b.3 * 2 > b.2 {
            on_set = (on_set.0 + e, on_set.1 + 1);
        } else {
            off_set = (off_set.0 + e, off_set.1 + 1);
        }
        if b.4 {
            edge = (edge.0 + e, edge.1 + 1);
        }
    }
    let mean = |s: (f64, usize)| if s.1 > 0 { s.0 / s.1 as f64 } else { 0.0 };
    Score {
        worst,
        rms: (sq / n.max(1) as f64).sqrt(),
        ghost: mean(on_set) - mean(off_set),
        edge: mean(edge),
    }
}

/// The pass's own log lines, printed with the table.
struct Say;
impl log::Log for Say {
    fn enabled(&self, _: &log::Metadata) -> bool {
        std::env::var_os("CORNER_FILL_SAY").is_some()
    }
    fn log(&self, r: &log::Record) {
        let m = format!("{}", r.args());
        if self.enabled(r.metadata()) && m.contains("surface") {
            println!("|   {m} | | | | |");
        }
    }
    fn flush(&self) {}
}
static SAY: Say = Say;

/// The after-passes the engine runs on LaMa's fill, at the window's
/// pixels: the level across the edge, then the middle.
fn after(scene: &Scene, fill: &Rgbf) -> Rgbf {
    let (s, surface) = surfaced(&scene.image, &scene.hole, fill);
    let (m, _) = matched(&scene.image, &scene.hole, &s);
    let (e, _) = evened(&scene.image, &scene.hole, &m);
    if std::env::var_os("CORNER_FILL_SAY").is_some() {
        println!("|   surface {surface:?} | | | | |");
    }
    e
}

/// The after-passes as they were, without the surface.
fn before(scene: &Scene, fill: &Rgbf) -> Rgbf {
    let (m, _) = matched(&scene.image, &scene.hole, fill);
    evened(&scene.image, &scene.hole, &m).0
}

fn save(dir: &std::path::Path, name: &str, img: &Rgbf) {
    let side = 512.min(img.width);
    let small = img.resampled(side, side * img.height / img.width);
    let data: Vec<u8> = small
        .data
        .iter()
        .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect();
    image::save_buffer(
        dir.join(name),
        &data,
        small.width as u32,
        small.height as u32,
        image::ExtendedColorType::Rgb8,
    )
    .expect("write");
}

fn row(name: &str, s: Score) {
    println!(
        "| {name} | {:+.3} | {:.3} | {:+.3} | {:+.3} |",
        s.worst, s.rms, s.ghost, s.edge
    );
}

#[test]
#[ignore = "exploration: prints a table"]
fn corner_fill_explore() {
    let _ = log::set_logger(&SAY).map(|()| log::set_max_level(log::LevelFilter::Info));
    let out = std::env::var_os("CORNER_FILL_OUT").map(std::path::PathBuf::from);
    let side: usize = std::env::var("CORNER_FILL_SIDE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1024);
    let lama = std::env::var_os("GREYCARD_MODELS").map(|root| {
        greycard_ai::Fill::load(&greycard_ai::Store::at(root), &[greycard_ai::Provider::Cpu])
            .expect("LaMa")
    });
    let mut lama = lama;
    // The cases the surface must leave to the model.
    for ground in [Ground::Wall, Ground::Floor] {
        GROUND.with(|g| g.set(ground));
        let sc = scene(side, Shape::Triangle(0.56), false);
        let (_, s) = surfaced(&sc.image, &sc.hole, &sc.image);
        println!("{ground:?}: {s:?}");
    }
    GROUND.with(|g| g.set(Ground::Paper));
    println!("| case | worst block | rms | ghost | edge |");
    println!("|---|---|---|---|---|");
    for (label, shape) in [
        ("triangle", Shape::Triangle(0.56)),
        ("strip", Shape::Strip(0.6, 0.2)),
    ] {
        for sliver in [false, true] {
            let sc = scene(side, shape, sliver);
            let tag = format!("{label}{}", if sliver { "+sliver" } else { "" });
            let depth = fill::depth(&sc.hole, side, side);
            println!(
                "| {tag}: depth {depth:.0}, LaMa at {:.3} | | | | |",
                fill::scale_for(depth)
            );
            if std::env::var_os("CORNER_FILL_LAMA_ONLY").is_none() {
                let truth = made(&sc, |i| sc.truth[i]);
                row(&format!("{tag} truth"), score(&sc, &truth));
                // A smear: the window blurred wide, the set with it.
                let blur = blurred(&sc.image, side / 24);
                let smear = made(&sc, |i| blur[i]);
                row(&format!("{tag} smear"), score(&sc, &smear));
                row(
                    &format!("{tag} smear old after"),
                    score(&sc, &before(&sc, &smear)),
                );
                row(
                    &format!("{tag} smear after"),
                    score(&sc, &after(&sc, &smear)),
                );
                // A ghost: the paper with a tenth of the set's darkness
                // kept, and 3% light all over.
                let ghost = made(&sc, |i| {
                    let t = sc.truth[i];
                    let k = if sc.set[i] { 0.9 } else { 1.0 };
                    t.map(|v| v * k * 1.03)
                });
                row(&format!("{tag} ghost"), score(&sc, &ghost));
                row(
                    &format!("{tag} ghost old after"),
                    score(&sc, &before(&sc, &ghost)),
                );
                row(
                    &format!("{tag} ghost after"),
                    score(&sc, &after(&sc, &ghost)),
                );
                // The remove's start: push-pull from round the hole.
                let pp = prefilled(&sc.image, &sc.hole);
                row(&format!("{tag} push-pull"), score(&sc, &pp));
                row(
                    &format!("{tag} push-pull old after"),
                    score(&sc, &before(&sc, &pp)),
                );
                row(
                    &format!("{tag} push-pull after"),
                    score(&sc, &after(&sc, &pp)),
                );
            }
            if let Some(model) = lama.as_mut() {
                let f = lama_fill(model, &sc, depth, &tag);
                row(&format!("{tag} LaMa"), score(&sc, &f));
                row(
                    &format!("{tag} LaMa old after"),
                    score(&sc, &before(&sc, &f)),
                );
                let a = after(&sc, &f);
                row(&format!("{tag} LaMa after"), score(&sc, &a));
                if let Some(dir) = &out {
                    save(dir, &format!("{tag}-lama-before.png"), &before(&sc, &f));
                    save(dir, &format!("{tag}-lama-after.png"), &a);
                }
            }
            if let Some(dir) = &out {
                save(dir, &format!("{tag}-input.png"), &sc.image);
            }
        }
    }
}
