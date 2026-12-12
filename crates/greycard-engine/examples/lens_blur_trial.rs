//! A trial of the depth a lens blur would read (the lens blur plan's
//! "try on real frames first"): for each frame named, the Depth model's
//! disparity ([`greycard_ai::depth::Raw::disparity`]) at its 504 px,
//! that disparity brought to the models' picture bilinearly and by a
//! quick joint bilateral upsample against the picture, how far each
//! sits from the picture's own edge, and a crude layered disc blur at
//! two Amounts focused on the nearest subject. A trial, not the
//! product: the upsample and the blur here are not stage S2 or L2.
//!
//! ```text
//! GREYCARD_MODELS=~/.cache/greycard/models cargo run -p greycard-engine \
//!     --example lens_blur_trial -- OUT_DIR FRAME...
//! ```
//!
//! Without the Depth model in the store it says so and makes nothing;
//! it fetches nothing. The model runs on the CPU. Written to `OUT_DIR`
//! per frame: `<stem>-picture.png` (the models' picture),
//! `<stem>-disparity.png` (504 px), `<stem>-disparity-bilinear.png`,
//! `<stem>-disparity-jbu.png`, `<stem>-blur-50.png`, `<stem>-blur-100.png`;
//! and `summary.txt`, the edge distances in full-resolution pixels.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use greycard_ai::depth as da3;
use greycard_ai::{Mask, Provider, Rgb8, Store};
use greycard_edit::Edit;
use greycard_engine::stages::Purpose;
use rayon::prelude::*;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, frames) = args
        .split_first()
        .ok_or_else(|| anyhow!("usage: lens_blur_trial OUT_DIR FRAME..."))?;
    let models = std::env::var_os("GREYCARD_MODELS")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("GREYCARD_MODELS names no store"))?;
    let store = Store::at(&models);
    if !store.have(&greycard_ai::DEPTH) {
        println!("the Depth model is not in {}: no trial", models.display());
        return Ok(());
    }
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out)?;
    let mut summary = String::new();
    let mut session: Option<greycard_ai::Depth> = None;
    for frame in frames {
        let line =
            trial(Path::new(frame), &out, &store, &mut session).with_context(|| frame.clone())?;
        println!("{line}");
        writeln!(summary, "{line}")?;
    }
    std::fs::write(out.join("summary.txt"), summary)?;
    Ok(())
}

/// One frame's trial; its summary line.
fn trial(
    path: &Path,
    out: &Path,
    store: &Store,
    session: &mut Option<greycard_ai::Depth>,
) -> Result<String> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let edit = Edit::default();
    let developed = greycard_engine::reduced::develop_as(path, &edit, 0, None, &Purpose::ModelsSee)
        .map_err(|e| anyhow!("{e}"))?;
    let picture = greycard_engine::ai::preview(&developed.image, &edit, developed.kind);
    let (w, h) = (picture.width, picture.height);
    // Picture pixels to full-resolution pixels.
    let to_full = developed.full.0.max(developed.full.1) as f32 / w.max(h) as f32;
    let size = da3::input_size(w, h);
    if session.as_ref().is_none_or(|s| !s.takes(size)) {
        *session = Some(greycard_ai::Depth::load(store, &[Provider::Cpu], size)?);
    }
    let started = Instant::now();
    let raw = session
        .as_mut()
        .expect("loaded")
        .raw(&picture)?
        .through_f16();
    let ran = started.elapsed().as_secs_f64();
    let q = raw.disparity();
    save_rgb(&out.join(format!("{stem}-picture.png")), &picture)?;
    save_grey(&out.join(format!("{stem}-disparity.png")), &q)?;
    let guide = Guide::of(&picture);
    let bilinear = q.resampled(w, h);
    let started = Instant::now();
    let jbu = joint_bilateral(&q, &guide);
    let upsampled = started.elapsed().as_secs_f64();
    save_grey(
        &out.join(format!("{stem}-disparity-bilinear.png")),
        &bilinear,
    )?;
    save_grey(&out.join(format!("{stem}-disparity-jbu.png")), &jbu)?;
    let before = edge_offsets(&q, &bilinear, &guide);
    let after = edge_offsets(&q, &jbu, &guide);
    let focus = focus_of(&jbu);
    for amount in [50.0f32, 100.0] {
        let blurred = layered_blur(&picture, &jbu, focus, amount);
        save_rgb(
            &out.join(format!("{stem}-blur-{}.png", amount as u32)),
            &blurred,
        )?;
    }
    let said = |o: &Offsets| {
        format!(
            "median {:.1}, p75 {:.1}, p90 {:.1} px ({} edges)",
            o.quantile(0.5) * to_full,
            o.quantile(0.75) * to_full,
            o.quantile(0.9) * to_full,
            o.0.len()
        )
    };
    Ok(format!(
        "{stem}: full {}x{}, picture {w}x{h}, model {}x{} in {ran:.2} s on the CPU, upsample {upsampled:.1} s; \
         focus q {focus:.2}; depth edge to picture edge, full-res px: bilinear {}; joint bilateral {}",
        developed.full.0,
        developed.full.1,
        q.width,
        q.height,
        said(&before),
        said(&after)
    ))
}

/// The picture's guide: log luma and two chroma planes, linear light.
struct Guide {
    width: usize,
    height: usize,
    /// `[ln luma, u, v]` a pixel.
    data: Vec<[f32; 3]>,
    /// Linear RGB a pixel, for the blur.
    linear: Vec<[f32; 3]>,
}

fn decode(v: u8) -> f32 {
    let c = v as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn encode(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let e = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (e * 255.0).round() as u8
}

impl Guide {
    fn of(p: &Rgb8) -> Self {
        let linear: Vec<[f32; 3]> = p
            .data
            .chunks(3)
            .map(|c| [decode(c[0]), decode(c[1]), decode(c[2])])
            .collect();
        let data = linear
            .iter()
            .map(|[r, g, b]| {
                let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let s = r + g + b + 0.03;
                [(y + 0.005).ln(), 2.0 * (r - g) / s, 2.0 * (b - g) / s]
            })
            .collect();
        Self {
            width: p.width,
            height: p.height,
            data,
            linear,
        }
    }

    /// Log luma at a point, bilinearly.
    fn luma_at(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0.0, (self.width - 1) as f32);
        let y = y.clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.data[y * self.width + x][0];
        let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
        let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
        top * (1.0 - fy) + bottom * fy
    }
}

/// `q` brought to the guide's size by a joint bilateral upsample (Kopf
/// et al. 2007): each output pixel a weighted mean of the low-res
/// texels within 3 of it, the weight a Gaussian of the distance in
/// texels (sigma 1.5) times one of the guide's difference between the
/// pixel and the texel's footprint averaged (sigma 0.12).
fn joint_bilateral(q: &Mask, g: &Guide) -> Mask {
    let (w, h) = (g.width, g.height);
    let (sx, sy) = (q.width as f32 / w as f32, q.height as f32 / h as f32);
    // The guide averaged over each texel's footprint.
    let mut low = vec![[0.0f32; 3]; q.width * q.height];
    let mut count = vec![0.0f32; q.width * q.height];
    for y in 0..h {
        let ty = ((y as f32 + 0.5) * sy) as usize;
        for x in 0..w {
            let tx = ((x as f32 + 0.5) * sx) as usize;
            let t = ty.min(q.height - 1) * q.width + tx.min(q.width - 1);
            for c in 0..3 {
                low[t][c] += g.data[y * w + x][c];
            }
            count[t] += 1.0;
        }
    }
    for (l, n) in low.iter_mut().zip(&count) {
        for v in l.iter_mut() {
            *v /= n.max(1.0);
        }
    }
    const R: i32 = 3;
    let (ss, sr) = (1.5f32, 0.12f32);
    let mut data = vec![0.0f32; w * h];
    data.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let v = (y as f32 + 0.5) * sy - 0.5;
        for (x, out) in row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) * sx - 0.5;
            let me = g.data[y * w + x];
            let (cu, cv) = (u.round() as i32, v.round() as i32);
            let (mut sum, mut weight) = (0.0f32, 0.0f32);
            for ty in (cv - R).max(0)..=(cv + R).min(q.height as i32 - 1) {
                for tx in (cu - R).max(0)..=(cu + R).min(q.width as i32 - 1) {
                    let t = ty as usize * q.width + tx as usize;
                    let d2 = (tx as f32 - u).powi(2) + (ty as f32 - v).powi(2);
                    let o = low[t];
                    let r2 =
                        (me[0] - o[0]).powi(2) + (me[1] - o[1]).powi(2) + (me[2] - o[2]).powi(2);
                    let wt = (-d2 / (2.0 * ss * ss) - r2 / (2.0 * sr * sr)).exp();
                    sum += wt * q.data[t];
                    weight += wt;
                }
            }
            *out = if weight > 1e-12 {
                sum / weight
            } else {
                q.at(
                    (cu.clamp(0, q.width as i32 - 1)) as usize,
                    (cv.clamp(0, q.height as i32 - 1)) as usize,
                )
            };
        }
    });
    Mask::new(w, h, data)
}

/// How far each strong depth edge sits from the picture's edge, in
/// picture pixels.
struct Offsets(Vec<f32>);

impl Offsets {
    fn quantile(&self, at: f32) -> f32 {
        if self.0.is_empty() {
            return f32::NAN;
        }
        let mut v = self.0.clone();
        v.sort_by(f32::total_cmp);
        v[((v.len() - 1) as f32 * at).round() as usize]
    }
}

/// For each texel of `q` where the disparity jumps (a step over 0.15
/// to a neighbor and at least a fifth of the larger side), the line
/// through it along the depth's gradient, 16 picture pixels each way:
/// where `up` (the disparity at the picture's size) crosses its middle
/// nearest the texel, against where the picture's log luma changes
/// most along the line. Lines where the picture shows no edge (a log
/// step under 0.25 between neighbors) are left out: no edge to meet.
fn edge_offsets(q: &Mask, up: &Mask, g: &Guide) -> Offsets {
    let (sx, sy) = (
        g.width as f32 / q.width as f32,
        g.height as f32 / q.height as f32,
    );
    let at_up = |x: f32, y: f32| {
        let x = x.round().clamp(0.0, (up.width - 1) as f32) as usize;
        let y = y.round().clamp(0.0, (up.height - 1) as f32) as usize;
        up.at(x, y)
    };
    let mut out = Vec::new();
    for ty in 1..q.height - 1 {
        for tx in 1..q.width - 1 {
            let gx = q.at(tx + 1, ty) - q.at(tx - 1, ty);
            let gy = q.at(tx, ty + 1) - q.at(tx, ty - 1);
            let jump = gx.abs().max(gy.abs());
            let big = q.at(tx, ty).max(q.at(tx + 1, ty)).max(q.at(tx, ty + 1));
            if jump < 0.15 || jump < 0.2 * big {
                continue;
            }
            // Only the texel at the middle of its jump, once an edge.
            let n = (gx * gx + gy * gy).sqrt();
            let (nx, ny) = (gx / n, gy / n);
            let (cx, cy) = ((tx as f32 + 0.5) * sx, (ty as f32 + 0.5) * sy);
            const S: f32 = 16.0;
            let line: Vec<f32> = (0..=64).map(|i| -S + i as f32 * 0.5).collect();
            let lo = at_up(cx - S * nx, cy - S * ny);
            let hi = at_up(cx + S * nx, cy + S * ny);
            if (hi - lo).abs() < 0.1 {
                continue;
            }
            let mid = (lo + hi) / 2.0;
            let mut depth_at = None;
            for p in line.windows(2) {
                let a = at_up(cx + p[0] * nx, cy + p[0] * ny) - mid;
                let b = at_up(cx + p[1] * nx, cy + p[1] * ny) - mid;
                if a.signum() != b.signum() {
                    let t = (p[0] + p[1]) / 2.0;
                    if depth_at.is_none_or(|d: f32| t.abs() < d.abs()) {
                        depth_at = Some(t);
                    }
                }
            }
            let Some(depth_at) = depth_at else {
                continue;
            };
            let (mut best, mut most) = (0.0f32, 0.0f32);
            for &t in &line {
                let a = g.luma_at(cx + (t - 0.5) * nx, cy + (t - 0.5) * ny);
                let b = g.luma_at(cx + (t + 0.5) * nx, cy + (t + 0.5) * ny);
                if (b - a).abs() > most {
                    most = (b - a).abs();
                    best = t;
                }
            }
            if most < 0.25 {
                continue;
            }
            out.push((depth_at - best).abs());
        }
    }
    Offsets(out)
}

/// The focus: the subject taken as the nearest thing in the middle of
/// the frame, the disparity's 90th percentile over its middle third.
fn focus_of(q: &Mask) -> f32 {
    let mut middle: Vec<f32> = (q.height / 3..2 * q.height / 3)
        .flat_map(|y| (q.width / 3..2 * q.width / 3).map(move |x| (x, y)))
        .map(|(x, y)| q.at(x, y))
        .collect();
    middle.sort_by(f32::total_cmp);
    middle[(middle.len() - 1) * 9 / 10].max(1e-3)
}

/// A crude layered disc blur of `picture` by `q` focused at `focus`:
/// the circle of confusion `R · Amount · |q − q_f| / q_f`, R 1.5% of
/// the long edge at Amount 100, nothing within 5% of the focus, the
/// front clamped at twice R; each pixel split between the two nearest
/// of eight layers (four behind, one in focus, three in front), each
/// layer's premultiplied color and alpha blurred by a disc of its
/// radius (on a picture taken down so the disc is at most 8 across),
/// composited back to front, and the result divided by its alpha, a
/// crude fill of what the front hid. In linear light from the 8-bit
/// picture: highlights clip.
fn layered_blur(picture: &Rgb8, q: &Mask, focus: f32, amount: f32) -> Rgb8 {
    let g = Guide::of(picture);
    let (w, h) = (picture.width, picture.height);
    let r = 0.015 * w.max(h) as f32 * amount / 100.0;
    let coc: Vec<f32> = q
        .data
        .iter()
        .map(|&v| {
            let d = (v - focus) / focus;
            let d = d.signum() * (d.abs() - 0.05).max(0.0);
            (r * d).clamp(-r, 2.0 * r)
        })
        .collect();
    // Signed layer radii, far to near.
    let layers: Vec<f32> = [-1.0, -0.6, -0.3, -0.12, 0.0, 0.3, 0.9, 2.0]
        .iter()
        .map(|f| f * r)
        .collect();
    let mut acc = vec![[0.0f32; 4]; w * h];
    for (k, &radius) in layers.iter().enumerate() {
        let weight = |c: f32| {
            let here = layers[k];
            let tent = |a: f32, b: f32| ((c - a) / (b - a)).clamp(0.0, 1.0);
            if k > 0 && c <= here && c >= layers[k - 1] {
                tent(layers[k - 1], here)
            } else if k + 1 < layers.len() && c >= here && c <= layers[k + 1] {
                1.0 - tent(here, layers[k + 1])
            } else if (k == 0 && c <= here) || (k + 1 == layers.len() && c >= here) {
                1.0
            } else {
                0.0
            }
        };
        let layer: Vec<[f32; 4]> = (0..w * h)
            .map(|i| {
                let a = weight(coc[i]);
                let [r, gg, b] = g.linear[i];
                [r * a, gg * a, b * a, a]
            })
            .collect();
        if layer.iter().all(|p| p[3] < 1e-4) {
            continue;
        }
        let blurred = disc_blur(&layer, w, h, radius.abs());
        for (o, p) in acc.iter_mut().zip(&blurred) {
            for c in 0..4 {
                o[c] = p[c] + (1.0 - p[3]) * o[c];
            }
        }
    }
    let data = acc
        .iter()
        .flat_map(|p| {
            let a = p[3].max(1e-4);
            [encode(p[0] / a), encode(p[1] / a), encode(p[2] / a)]
        })
        .collect();
    Rgb8::new(w, h, data)
}

/// `layer` blurred by a disc of `radius` pixels: taken down by `s` so
/// the disc is at most 8 there, the disc summed row by row from prefix
/// sums, and brought back up bilinearly.
fn disc_blur(layer: &[[f32; 4]], w: usize, h: usize, radius: f32) -> Vec<[f32; 4]> {
    if radius < 0.5 {
        return layer.to_vec();
    }
    let s = (radius / 8.0).ceil().max(1.0) as usize;
    let (lw, lh) = (w.div_ceil(s), h.div_ceil(s));
    let mut low = vec![[0.0f32; 4]; lw * lh];
    let mut n = vec![0.0f32; lw * lh];
    for y in 0..h {
        for x in 0..w {
            let t = (y / s) * lw + x / s;
            for c in 0..4 {
                low[t][c] += layer[y * w + x][c];
            }
            n[t] += 1.0;
        }
    }
    for (l, c) in low.iter_mut().zip(&n) {
        for v in l.iter_mut() {
            *v /= c.max(1.0);
        }
    }
    let r = radius / s as f32;
    let ri = r.ceil() as i32;
    // Prefix sums of each row.
    let prefix: Vec<Vec<[f32; 4]>> = (0..lh)
        .map(|y| {
            let mut row = vec![[0.0f32; 4]; lw + 1];
            for x in 0..lw {
                for c in 0..4 {
                    row[x + 1][c] = row[x][c] + low[y * lw + x][c];
                }
            }
            row
        })
        .collect();
    let mut out_low = vec![[0.0f32; 4]; lw * lh];
    out_low.par_chunks_mut(lw).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let mut sum = [0.0f32; 4];
            let mut count = 0.0f32;
            for dy in -ri..=ri {
                let yy = y as i32 + dy;
                if yy < 0 || yy >= lh as i32 {
                    continue;
                }
                let half = (r * r - (dy * dy) as f32).max(0.0).sqrt().round() as i32;
                let (a, b) = (
                    (x as i32 - half).max(0) as usize,
                    ((x as i32 + half + 1).min(lw as i32)) as usize,
                );
                let p = &prefix[yy as usize];
                for c in 0..4 {
                    sum[c] += p[b][c] - p[a][c];
                }
                count += (b - a) as f32;
            }
            for c in 0..4 {
                o[c] = sum[c] / count.max(1.0);
            }
        }
    });
    if s == 1 {
        return out_low;
    }
    let mut out = vec![[0.0f32; 4]; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let fy = ((y as f32 + 0.5) / s as f32 - 0.5).clamp(0.0, (lh - 1) as f32);
        let (y0, y1) = (fy as usize, (fy as usize + 1).min(lh - 1));
        let ty = fy - y0 as f32;
        for (x, o) in row.iter_mut().enumerate() {
            let fx = ((x as f32 + 0.5) / s as f32 - 0.5).clamp(0.0, (lw - 1) as f32);
            let (x0, x1) = (fx as usize, (fx as usize + 1).min(lw - 1));
            let tx = fx - x0 as f32;
            for c in 0..4 {
                let top = out_low[y0 * lw + x0][c] * (1.0 - tx) + out_low[y0 * lw + x1][c] * tx;
                let bot = out_low[y1 * lw + x0][c] * (1.0 - tx) + out_low[y1 * lw + x1][c] * tx;
                o[c] = top * (1.0 - ty) + bot * ty;
            }
        }
    });
    out
}

fn save_rgb(path: &Path, p: &Rgb8) -> Result<()> {
    image::RgbImage::from_raw(p.width as u32, p.height as u32, p.data.clone())
        .ok_or_else(|| anyhow!("not whole rows"))?
        .save(path)?;
    Ok(())
}

fn save_grey(path: &Path, m: &Mask) -> Result<()> {
    let data = m
        .data
        .iter()
        .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect();
    image::GrayImage::from_raw(m.width as u32, m.height as u32, data)
        .ok_or_else(|| anyhow!("not whole rows"))?
        .save(path)?;
    Ok(())
}
