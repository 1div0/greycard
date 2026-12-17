//! The grey check's trial: how far a camera's own greys drift, and
//! what each rule would make of the fit, on `--match-compare` records.
//!
//!     cargo run -p greycard-match --example grey_trial -- RECORDS CURVE [NAMES]
//!
//! RECORDS is a folder of records (`OUT/frames`, or one group's folder
//! from the engine's `trial_records`); CURVE is `channels` or `agx`;
//! NAMES, a file of record names, one a line, takes those alone. Prints
//! one line a variant of the set: as it is; a split tone added to the
//! camera's side; the set with no bright grey; and that fitted without
//! the hold. Nothing names a file.

use greycard_match::Model;
use greycard_match::color::{decode3, encode3, from_oklab, oklab};
use greycard_match::fit::LutParams;
use greycard_match::grey::{STEPS, seen};

/// The near-grey pairs' cast against lightness, as the grey check reads
/// a fitted ramp: per lightness bin with weight enough, the camera's a
/// and b; the one cast in proportion to lightness taken off; the larger
/// range left. The camera's own drift, measured on its JPEG.
fn data_drift(x: &[[f32; 3]], y: &[[f32; 3]]) -> (f32, usize) {
    const BINS: usize = 16;
    let mut s = [[0.0f64; 4]; BINS];
    for (x, y) in x.iter().zip(y) {
        let (i, o) = (oklab(decode3(*x)), oklab(decode3(*y)));
        if i[1].hypot(i[2]) > 0.02 || i[0] < 0.1 || i[0] > 0.97 {
            continue;
        }
        let k = ((i[0] * BINS as f32) as usize).min(BINS - 1);
        s[k][0] += 1.0;
        s[k][1] += o[0] as f64;
        s[k][2] += (o[1] - i[1]) as f64;
        s[k][3] += (o[2] - i[2]) as f64;
    }
    let pts: Vec<[f32; 3]> = s
        .iter()
        .filter(|b| b[0] >= 32.0)
        .map(|b| [b[1], b[2], b[3]].map(|v| (v / b[0]) as f32))
        .collect();
    if pts.len() < 2 {
        return (0.0, pts.len());
    }
    let ll: f32 = pts.iter().map(|p| p[0] * p[0]).sum();
    let drift = [1, 2]
        .map(|c| {
            let cast = pts.iter().map(|p| p[0] * p[c]).sum::<f32>() / ll;
            let left = pts.iter().map(|p| p[c] - cast * p[0]);
            let (lo, hi) = left.fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
            hi - lo
        })
        .into_iter()
        .fold(0.0f32, f32::max);
    (drift, pts.len())
}

/// Pairs, encoded, with each pair's frame.
#[derive(Clone, Default)]
struct Set {
    x: Vec<[f32; 3]>,
    y: Vec<[f32; 3]>,
    f: Vec<usize>,
}

impl Set {
    fn keep(&self, keep: impl Fn([f32; 3], usize) -> bool) -> Set {
        let mut out = Set::default();
        for i in 0..self.x.len() {
            if keep(self.x[i], self.f[i]) {
                out.x.push(self.x[i]);
                out.y.push(self.y[i]);
                out.f.push(self.f[i]);
            }
        }
        out
    }
}

fn line(what: &str, s: &Set, params: LutParams) {
    let model = Model::fit(&s.x, &s.y, params);
    let axis = model.grey_axis_on(&s.x, &s.y, &s.f);
    let (truth, bins) = data_drift(&s.x, &s.y);
    let seen = seen(&s.x, &s.y, &s.f, |v| model.apply(v));
    let inner = seen[1..STEPS - 1].iter().filter(|v| **v).count();
    println!(
        "{what:<28} pairs {:>6} jpeg-drift {truth:.4} ({bins:>2} bins) seen {inner:>2}/31 \
         drift {:.4} unseen {:.4} fall {:.4} dE {:.4} today {} C {}",
        s.x.len(),
        axis.drift,
        axis.unseen,
        axis.fall,
        model.mean_delta_e(&s.x, &s.y),
        if axis.drift <= 0.015 && axis.fall <= 0.005 {
            "pass"
        } else {
            "REFUSE"
        },
        if axis.holds() { "pass" } else { "REFUSE" },
    );
}

/// A split tone on the camera's side: shadows toward cyan-blue,
/// highlights toward amber, as Classic Neg. is said to, `amp` in Oklab
/// at either end, crossing at mid-grey, faded on saturated colors.
fn split(y: [f32; 3], amp: f32) -> [f32; 3] {
    let mut lab = oklab(decode3(y));
    let t = ((lab[0] - 0.6) / 0.3).clamp(-1.0, 1.0);
    let fade = (1.0 - lab[1].hypot(lab[2]) / 0.15).clamp(0.0, 1.0);
    lab[1] += amp * 0.3 * t * fade;
    lab[2] += amp * t * fade;
    encode3(from_oklab(lab)).map(|v| v.clamp(0.0, 1.0))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (dir, curve) = (&args[1], args[2].as_str());
    let only: Option<std::collections::HashSet<String>> = args.get(3).map(|f| {
        std::fs::read_to_string(f)
            .unwrap()
            .lines()
            .map(String::from)
            .collect()
    });
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort();
    let mut set = Set::default();
    let mut frames = 0;
    for p in paths {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        if let Some(only) = &only
            && !only.contains(v["name"].as_str().unwrap())
        {
            continue;
        }
        let Some(m) = v[curve].get("Ok") else {
            continue;
        };
        let blocks = m["pairs_iterated"].as_array().unwrap();
        if blocks.is_empty() {
            continue;
        }
        for b in blocks {
            let f = |k: &str| {
                let a = b[k].as_array().unwrap();
                [0, 1, 2].map(|i| a[i].as_f64().unwrap() as f32)
            };
            set.x.push(f("r"));
            set.y.push(f("j"));
            set.f.push(frames);
        }
        frames += 1;
    }
    println!("{frames} frames under {curve}");
    let p = LutParams::default();
    let no_hold = LutParams { hold: 0.0, ..p };
    line("as is", &set, p);
    if std::env::var_os("GREY_TRIAL_STEPS").is_some() {
        steps(&Model::fit(&set.x, &set.y, p), &set);
    }
    for amp in [0.01f32, 0.015, 0.02] {
        let mut split_set = set.clone();
        split_set.y.iter_mut().for_each(|v| *v = split(*v, amp));
        line(&format!("split tone {amp}"), &split_set, p);
        // The same with no bright grey: what the hold makes of a split
        // tone's unseen highlights.
        line(
            &format!("split {amp}, no bright grey"),
            &split_set.keep(|x, _| !bright_grey(x)),
            p,
        );
    }
    // The case the check is for: no grey from mid-grey up, and a few
    // frames, fitted without the hold and with it.
    let bright = set.keep(|x, _| !bright_grey(x));
    line("no bright grey, no hold", &bright, no_hold);
    line("no bright grey", &bright, p);
    let few = set.keep(|x, f| f < 3 && !bright_grey(x));
    line("3 frames no bright, no hold", &few, no_hold);
    line("3 frames no bright grey", &few, p);
    // No grey at all: only the colored pairs.
    let colored = set.keep(|x, _| {
        let l = oklab(decode3(x));
        l[1].hypot(l[2]) > 0.04
    });
    line("no grey, no hold", &colored, no_hold);
    line("no grey", &colored, p);
}

/// A near-grey input (chroma under 0.04) from Oklab lightness 0.6 up.
fn bright_grey(x: [f32; 3]) -> bool {
    let l = oklab(decode3(x));
    l[0] > 0.6 && l[1].hypot(l[2]) < 0.04
}

/// Each step of the fitted ramp: whether the data saw it, its a and b
/// in Oklab, and what the pairs show there.
fn steps(model: &Model, s: &Set) {
    let e = greycard_match::grey::evidence(&s.x, &s.y, &s.f, |v| model.apply(v));
    for (k, e) in e.iter().enumerate() {
        let g = k as f32 / (STEPS - 1) as f32;
        let lab = oklab(decode3(model.apply([g; 3])));
        println!(
            "step {k:>2} L {:.3} {} a {:+.4} b {:+.4} weight {:>7.0} frames {:>2} error a {:+.4} \
             b {:+.4} scatter a {:.4} b {:.4}",
            lab[0],
            if e.seen() { "seen  " } else { "unseen" },
            lab[1],
            lab[2],
            e.weight,
            e.frames,
            e.error[0],
            e.error[1],
            e.scatter[0],
            e.scatter[1]
        );
    }
}
