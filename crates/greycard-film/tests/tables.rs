//! The baked tables against the exact sums, the grey axis, and the
//! cost per megapixel, on the real pack (`GREYCARD_FILM_DATA`, as in
//! `real_pack.rs`). Ignored, and failing when run without it. The
//! timing wants a release build:
//!
//!     cargo test --release -p greycard-film --test tables -- --ignored --nocapture
//!
//! The build time of each part is timed inside the crate, which alone
//! reaches the parts (`parts::tests::build_time_per_part`).

use std::path::PathBuf;
use std::time::Instant;

use greycard_film::color::{self, RgbSpace};
use greycard_film::gamut::{OutputCompress, OutputSpace};
use greycard_film::pack::Polarity;
use greycard_film::{DATA_ENV, Error, Model, Pack, Params, Path};
use rayon::prelude::*;

fn pack() -> Pack {
    match std::env::var_os(DATA_ENV) {
        Some(d) => Pack::open(&PathBuf::from(d)).unwrap(),
        None => panic!(
            "{DATA_ENV} names no pack directory; set it to spektrafilm's src/spektrafilm/data"
        ),
    }
}

/// Every film the pack can render: on its own print when that print's
/// light is in the pack, else on Portra Endura; a slide scanned. Films
/// whose own light is missing are named, not rendered.
fn models(pack: &Pack, table_size: usize) -> (Vec<(String, Model)>, Vec<String>) {
    models_with(
        pack,
        &Params {
            table_size,
            ..Params::new()
        },
    )
}

fn models_with(pack: &Pack, params: &Params) -> (Vec<(String, Model)>, Vec<String>) {
    let mut out = Vec::new();
    let mut missing = Vec::new();
    for film in pack.films() {
        let slide = film.polarity == Polarity::Positive;
        let base = Params {
            scan_film: slide,
            ..params.clone()
        };
        let own = film.target_print.clone().unwrap_or_default();
        let built = Model::new(pack, &film.id, &own, &base).map(|m| (own.clone(), m));
        let built = match built {
            Err(Error::IlluminantData(_)) if !slide => {
                Model::new(pack, &film.id, "kodak_portra_endura", &base)
                    .map(|m| ("kodak_portra_endura".to_string(), m))
            }
            other => other,
        };
        match built {
            Ok((print, m)) => {
                let name = if slide {
                    format!("{} scanned", film.id)
                } else {
                    format!("{} on {print}", film.id)
                };
                out.push((name, m));
            }
            Err(e) => missing.push(format!("{}: {e}", film.id)),
        }
    }
    (out, missing)
}

/// A 17-point cube over linear Rec.2020 in [0, 1].
fn cube() -> Vec<[f64; 3]> {
    let n = 17;
    let mut v = Vec::new();
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                let f = |t: usize| t as f64 / (n - 1) as f64;
                v.push([f(i), f(j), f(k)]);
            }
        }
    }
    v
}

/// Saturated colors: 24 hues on the Rec.2020 gamut's edge (one channel
/// zero, one full, one stepping), each from deep shadow to two stops
/// over.
fn saturated() -> Vec<[f64; 3]> {
    let mut v = Vec::new();
    for edge in 0..6 {
        for step in 0..4 {
            let t = step as f64 / 4.0;
            let rgb = match edge {
                0 => [1.0, t, 0.0],
                1 => [1.0 - t, 1.0, 0.0],
                2 => [0.0, 1.0, t],
                3 => [0.0, 1.0 - t, 1.0],
                4 => [t, 0.0, 1.0],
                _ => [1.0, 0.0, 1.0 - t],
            };
            for s in [0.02, 0.05, 0.1, 0.2, 0.4, 0.8, 1.6, 3.2] {
                v.push(rgb.map(|c| c * s));
            }
        }
    }
    v
}

/// CIELAB of a linear output in `space`, or of one in its own curve,
/// against the space's white.
fn lab(rgb: [f64; 3], space: RgbSpace, encoded: bool) -> [f64; 3] {
    let rgb = if encoded {
        rgb.map(|v| space.decode(v))
    } else {
        rgb
    };
    let xyz = color::mulv(&space.to_xyz(), rgb);
    color::xyz_to_lab(xyz, color::xy_to_xyz(space.white()))
}

/// The largest and mean CIEDE2000 between the exact path and the
/// tables over colors.
fn errors(m: &Model, colors: &[[f64; 3]]) -> (f64, f64) {
    let (max, mean, _) = errors_between(
        m,
        colors,
        Path::Exact,
        Path::Table,
        RgbSpace::Rec2020,
        false,
    );
    (max, mean)
}

/// The largest and mean CIEDE2000 between two paths over colors, and
/// the largest difference in the output's own values.
fn errors_between(
    m: &Model,
    colors: &[[f64; 3]],
    reference: Path,
    path: Path,
    space: RgbSpace,
    encoded: bool,
) -> (f64, f64, f64) {
    let de: Vec<(f64, f64)> = colors
        .par_iter()
        .map(|c| {
            let a = m.render(*c, reference);
            let b = m.render(*c, path);
            let diff = (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f64::max);
            (
                color::delta_e_2000(lab(a, space, encoded), lab(b, space, encoded)),
                diff,
            )
        })
        .collect();
    let max = de.iter().map(|d| d.0).fold(0.0, f64::max);
    let mean = de.iter().map(|d| d.0).sum::<f64>() / de.len() as f64;
    let diff = de.iter().map(|d| d.1).fold(0.0, f64::max);
    (max, mean, diff)
}

#[test]
#[ignore = "needs GREYCARD_FILM_DATA"]
fn the_tables_meet_the_exact_sums() {
    let pack = pack();
    let cube = cube();
    let sat = saturated();
    for size in [17, 33, 49] {
        let (models, missing) = models(&pack, size);
        let mut worst = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for (name, m) in &models {
            let (cmax, cmean) = errors(m, &cube);
            let (smax, smean) = errors(m, &sat);
            eprintln!(
                "{size}³ {name:48} cube max {cmax:.3} mean {cmean:.4}  saturated max {smax:.3} mean {smean:.4}"
            );
            worst = (
                worst.0.max(cmax),
                worst.1.max(cmean),
                worst.2.max(smax),
                worst.3.max(smean),
            );
        }
        eprintln!(
            "{size}³ worst of {} films: cube max {:.3} mean {:.4}, saturated max {:.3} mean {:.4}",
            models.len(),
            worst.0,
            worst.1,
            worst.2,
            worst.3
        );
        for m in &missing {
            eprintln!("  not rendered: {m}");
        }
        if size == 33 {
            // What the tables reach (max 0.015, mean 0.003), with a
            // margin: max under 0.05, mean under 0.01.
            assert!(worst.0 < 0.05 && worst.2 < 0.05, "{worst:?}");
            assert!(worst.1 < 0.01 && worst.3 < 0.01, "{worst:?}");
        }
    }
}

#[test]
#[ignore = "needs GREYCARD_FILM_DATA"]
fn the_folded_tables_meet_the_unfolded() {
    // The scanner's table with the output folded in, against the
    // unfolded table and the compression per pixel, its reference:
    // both compressions; Rec.2020 linear and encoded, which the fold
    // keeps through the same curve, sRGB and ProPhoto encoded, which it
    // keeps through their own, and sRGB linear, to tell the curve from
    // the space.
    //
    // The reference has creases, no jumps: the compression scales by
    // the cube's chroma at the color's lightness and hue, bilinear in
    // a 64 by 720 table (upstream's), and the cube's own surface folds
    // where its faces meet. Across a crease a cubic's error shrinks
    // with the cell, but where a node falls beside one decides the
    // worst of a few colors, so that is held to a bound at each size,
    // and the mean, which the creases cannot hide, must fall by half
    // from 33³ to 49³ (it falls to about a third).
    let pack = pack();
    let cube = cube();
    let sat = saturated();
    let outputs = [
        (RgbSpace::Rec2020, false),
        (RgbSpace::Rec2020, true),
        (RgbSpace::Srgb, true),
        (RgbSpace::Srgb, false),
        (RgbSpace::ProPhoto, true),
    ];
    let mut means_33 = Vec::new();
    for size in [33, 49] {
        let mut case = 0;
        for space in [OutputSpace::Cam16Ucs, OutputSpace::Oklch] {
            for (output, encoded) in outputs {
                let params = Params {
                    table_size: size,
                    output,
                    output_encode: encoded,
                    output_compress: OutputCompress {
                        space,
                        ..OutputCompress::default()
                    },
                    ..Params::new()
                };
                let (models, _) = models_with(&pack, &params);
                let mut worst = (0.0f64, 0.0f64, 0.0f64, String::new());
                for (name, m) in &models {
                    let (cmax, cmean, cdiff) =
                        errors_between(m, &cube, Path::Table, Path::Folded, output, encoded);
                    let (smax, smean, sdiff) =
                        errors_between(m, &sat, Path::Table, Path::Folded, output, encoded);
                    if cmax.max(smax) > worst.0 {
                        worst.3 = name.clone();
                    }
                    worst = (
                        worst.0.max(cmax).max(smax),
                        worst.1.max(cmean).max(smean),
                        worst.2.max(cdiff).max(sdiff),
                        worst.3,
                    );
                }
                eprintln!(
                    "{size}³ {space:?} {output:?} {}: worst of {} films: max {:.3} mean {:.4}, values within {:.2e} (worst {})",
                    if encoded { "encoded" } else { "linear" },
                    models.len(),
                    worst.0,
                    worst.1,
                    worst.2,
                    worst.3
                );
                // Measured, the worst over the films and colors, at 33³
                // (49³): ΔE max 0.19 (0.10), mean 0.036 (0.010), values
                // within 3.2e-3 (2.4e-3); OkLCh into sRGB's small gamut
                // creases the sharpest, linear as much as encoded, so
                // not the curve: ΔE max 0.55 (0.67), mean 0.028
                // (0.009), values within 1.2e-2 (1.0e-2). Asserted: the
                // bounds below.
                let (de, diff) = if space == OutputSpace::Oklch && output == RgbSpace::Srgb {
                    (0.8, 1.5e-2)
                } else {
                    (0.25, 5e-3)
                };
                assert!(worst.0 < de, "{size} {output:?} {encoded} {worst:?}");
                assert!(worst.1 < 0.05, "{size} {output:?} {encoded} {worst:?}");
                assert!(worst.2 < diff, "{size} {output:?} {encoded} {worst:?}");
                if size == 33 {
                    means_33.push(worst.1);
                } else {
                    assert!(
                        worst.1 < 0.5 * means_33[case],
                        "{space:?} {output:?} {encoded}: mean {} at 49³, {} at 33³",
                        worst.1,
                        means_33[case]
                    );
                }
                case += 1;
            }
        }
    }
}

#[test]
#[ignore = "needs GREYCARD_FILM_DATA"]
fn greys_print_grey() {
    // A grey ramp through each film on its print: OkLab's a and b of
    // the output, under the plan's 0.005 at mid grey and 0.02 through
    // nine stops, and its lightness rising. A slide scanned has no
    // enlarger to balance it, and keeps its film's cast: reported, not
    // held to the bound.
    let pack = pack();
    let (models, _) = models(&pack, 33);
    let mut worst_mid = 0.0f64;
    let mut worst_ramp = 0.0f64;
    for (name, m) in &models {
        let mut last = -1.0;
        let mut ramp = 0.0f64;
        let mut mid = 0.0;
        for i in 0..64 {
            let g = 0.184 * 2f64.powf(-6.0 + 9.0 * i as f64 / 63.0);
            let rgb = m.render([g; 3], Path::Exact);
            let ok = color::xyz_to_oklab(color::mulv(&RgbSpace::Rec2020.to_xyz(), rgb));
            assert!(ok[0] > last, "{name}: {g} {ok:?}");
            last = ok[0];
            ramp = ramp.max(ok[1].abs().max(ok[2].abs()));
        }
        let rgb = m.render([0.184; 3], Path::Exact);
        let ok = color::xyz_to_oklab(color::mulv(&RgbSpace::Rec2020.to_xyz(), rgb));
        mid += ok[1].abs().max(ok[2].abs());
        eprintln!("{name:48} mid grey |a|, |b| up to {mid:.4}, through the ramp {ramp:.4}");
        if m.is_printed() {
            worst_mid = worst_mid.max(mid);
            worst_ramp = worst_ramp.max(ramp);
        }
    }
    eprintln!("worst printed: mid grey {worst_mid:.4}, ramp {worst_ramp:.4}");
    assert!(worst_mid < 0.005 && worst_ramp < 0.02);
}

#[test]
#[ignore = "needs GREYCARD_FILM_DATA; a timing, so run it in release"]
fn cost_per_megapixel() {
    let pack = pack();
    // A megapixel of varied colors: a hash of the index, so no two
    // neighbors are alike.
    let n = 1 << 20;
    let px: Vec<[f64; 3]> = (0..n as u64)
        .map(|i| {
            let h = i.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let f = |s: u32| ((h >> s) & 0xffff) as f64 / 65535.0;
            [f(0), f(16), f(32)]
        })
        .collect();
    let mp = n as f64 / 1e6;
    for space in [OutputSpace::Cam16Ucs, OutputSpace::Oklch, OutputSpace::Off] {
        let params = Params {
            output_compress: OutputCompress {
                space,
                ..OutputCompress::default()
            },
            ..Params::new()
        };
        let t0 = Instant::now();
        let m = Model::new(&pack, "kodak_portra_400", "kodak_portra_endura", &params).unwrap();
        eprintln!(
            "{space:?}: model built (tc table, 33³ tables, chroma table, folded table) in {:?}",
            t0.elapsed()
        );
        for path in [Path::Exact, Path::Table, Path::Folded] {
            let t = Instant::now();
            let mut acc = 0.0;
            for p in &px[..n / 8] {
                acc += m.render(*p, path)[1];
            }
            let one = t.elapsed().as_secs_f64() * 8.0 / mp;
            let t = Instant::now();
            let sum: f64 = px.par_iter().map(|p| m.render(*p, path)[1]).sum();
            let all = t.elapsed().as_secs_f64() / mp;
            eprintln!(
                "  {path:?}: {one:.3} s/MP on one thread, {all:.3} s/MP on {} threads ({acc:.1} {sum:.1})",
                rayon::current_num_threads()
            );
        }
    }
    // The stages alone, on one thread: exposing, developing, and the
    // two tables.
    let m = Model::new(
        &pack,
        "kodak_portra_400",
        "kodak_portra_endura",
        &Params::new(),
    )
    .unwrap();
    let k = n / 8;
    let t = Instant::now();
    let le: Vec<[f64; 3]> = px[..k].iter().map(|p| m.expose(*p)).collect();
    let expose = t.elapsed().as_secs_f64() * 8.0 / mp;
    let t = Instant::now();
    let d: Vec<[f64; 3]> = le.iter().map(|l| m.develop(*l)).collect();
    let develop = t.elapsed().as_secs_f64() * 8.0 / mp;
    let t = Instant::now();
    let pe: Vec<[f64; 3]> = d.iter().map(|c| m.enlarge(*c, Path::Table)).collect();
    let enlarge = t.elapsed().as_secs_f64() * 8.0 / mp;
    let t = Instant::now();
    let pd: Vec<[f64; 3]> = pe.iter().map(|l| m.develop_print(*l)).collect();
    let paper = t.elapsed().as_secs_f64() * 8.0 / mp;
    let t = Instant::now();
    let xyz: f64 = pd.iter().map(|c| m.scan_xyz(*c, Path::Table)[1]).sum();
    let scan = t.elapsed().as_secs_f64() * 8.0 / mp;
    eprintln!(
        "one thread, s/MP: expose {expose:.3}, develop {develop:.3}, enlarger table {enlarge:.3}, paper {paper:.3}, scanner table {scan:.3} ({xyz:.1})"
    );
}
