//! The model against upstream's own regression baselines: the arrays
//! spektrafilm's `tests/regression_baselines.py` writes for Portra 400
//! on Endura (a grey ramp at three taps, and a green patch) and Pro
//! 400H on Crystal Archive (a grey ramp), with `make_fast_test_params`:
//! spatial and random effects off, the enlarger and scanner exact, auto
//! exposure off. What they leave unchecked is listed in the crate's
//! docs, under "What checks the port".
//!
//! The pack comes from `GREYCARD_FILM_DATA`, as in `real_pack.rs`. The
//! baselines come from the directory `GREYCARD_FILM_BASELINES` names:
//! upstream's `tests/baselines`, each `<case>.npz` unpacked to
//! `<case>.npy` (an `.npz` is a zip of one `output.npy`). Neither is in
//! this repository. Ignored, and failing when run without them.

use std::path::PathBuf;

use greycard_film::color;
use greycard_film::{DATA_ENV, Model, Pack, Params, Path};

/// The environment variable naming the unpacked baselines.
const BASELINES_ENV: &str = "GREYCARD_FILM_BASELINES";

fn dir(var: &str, what: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(d) => PathBuf::from(d),
        None => panic!("{var} names no directory; set it to {what}"),
    }
}

fn pack() -> Pack {
    Pack::open(&dir(DATA_ENV, "spektrafilm's src/spektrafilm/data")).unwrap()
}

/// A little-endian f64 `.npy`, C order: its shape and values.
fn npy_f64(name: &str) -> (Vec<usize>, Vec<f64>) {
    let path = dir(
        BASELINES_ENV,
        "spektrafilm's tests/baselines, each .npz unpacked to <case>.npy",
    )
    .join(format!("{name}.npy"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(&bytes[..6], b"\x93NUMPY");
    let (len, start) = match bytes[6] {
        1 => (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10),
        _ => (
            u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize,
            12,
        ),
    };
    let header = std::str::from_utf8(&bytes[start..start + len]).unwrap();
    assert!(
        header.contains("'<f8'") && header.contains("False"),
        "{header}"
    );
    let shape: Vec<usize> = header
        .split("'shape': (")
        .nth(1)
        .unwrap()
        .split(')')
        .next()
        .unwrap()
        .split(',')
        .filter_map(|d| d.trim().parse().ok())
        .collect();
    let data: Vec<f64> = bytes[start + len..]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| f64::from_le_bytes(*b))
        .collect();
    assert_eq!(data.len(), shape.iter().product::<usize>());
    (shape, data)
}

/// The test images: upstream's `build_case_image`.
fn image(recipe: &str) -> Vec<[f64; 3]> {
    match recipe {
        "gray_ramp_16" => (0..16 * 16)
            .map(|k| [0.01 + (1.0 - 0.01) * (k % 16) as f64 / 15.0; 3])
            .collect(),
        "green_patch_8" => vec![[0.05, 0.40, 0.05]; 64],
        _ => unreachable!(),
    }
}

#[derive(Clone, Copy, Debug)]
enum Tap {
    LogEFilm,
    CmyFilm,
    RgbOut,
}

struct Case {
    id: &'static str,
    film: &'static str,
    print: &'static str,
    recipe: &'static str,
    tap: Tap,
}

const CASES: &[Case] = &[
    Case {
        id: "print_rgb_portra_endura_gray_ramp16",
        film: "kodak_portra_400",
        print: "kodak_portra_endura",
        recipe: "gray_ramp_16",
        tap: Tap::RgbOut,
    },
    Case {
        id: "negative_density_portra_endura_gray_ramp16",
        film: "kodak_portra_400",
        print: "kodak_portra_endura",
        recipe: "gray_ramp_16",
        tap: Tap::CmyFilm,
    },
    Case {
        id: "film_raw_portra_endura_gray_ramp16",
        film: "kodak_portra_400",
        print: "kodak_portra_endura",
        recipe: "gray_ramp_16",
        tap: Tap::LogEFilm,
    },
    Case {
        id: "print_rgb_fuji_crystal_gray_ramp16",
        film: "fujifilm_pro_400h",
        print: "fujifilm_crystal_archive_typeii",
        recipe: "gray_ramp_16",
        tap: Tap::RgbOut,
    },
    Case {
        id: "print_rgb_portra_endura_green_patch8",
        film: "kodak_portra_400",
        print: "kodak_portra_endura",
        recipe: "green_patch_8",
        tap: Tap::RgbOut,
    },
];

/// The worst difference from the baseline of each case, at its tap:
/// for the output, as written (sRGB encoded) and decoded to linear.
fn worst(pack: &Pack, case: &Case, params: &Params) -> (f64, f64) {
    let model = Model::new(pack, case.film, case.print, params).unwrap();
    let (shape, want) = npy_f64(case.id);
    let img = image(case.recipe);
    assert_eq!(
        shape.iter().product::<usize>(),
        img.len() * 3,
        "{}",
        case.id
    );
    let (mut as_written, mut linear) = (0.0f64, 0.0f64);
    for (k, rgb) in img.iter().enumerate() {
        let t = model.taps(*rgb, Path::Exact);
        let got = match case.tap {
            Tap::LogEFilm => t.log_e_film,
            Tap::CmyFilm => t.cmy_film,
            Tap::RgbOut => t.rgb_out,
        };
        for c in 0..3 {
            let w = want[k * 3 + c];
            as_written = as_written.max((got[c] - w).abs());
            if matches!(case.tap, Tap::RgbOut) {
                linear = linear.max((color::srgb_decode(got[c]) - color::srgb_decode(w)).abs());
            }
        }
    }
    (as_written, linear)
}

#[test]
#[ignore = "needs GREYCARD_FILM_DATA and GREYCARD_FILM_BASELINES"]
fn the_exact_model_meets_upstreams_baselines() {
    let pack = pack();
    let params = Params {
        output_compress: greycard_film::gamut::OutputCompress::baselines(),
        ..Params::upstream()
    };
    let mut failed = Vec::new();
    for case in CASES {
        let (d, lin) = worst(&pack, case, &params);
        // What the port reaches (3.1e-7 in log exposure and density,
        // 1.5e-7 in the output as written and 1.9e-7 linear), with a
        // margin.
        let (bound, what) = match case.tap {
            Tap::RgbOut => (1e-6, lin.max(d)),
            _ => (1e-6, d),
        };
        eprintln!(
            "{:46} {:?}: worst {d:.3e} as written, {lin:.3e} linear (bound {bound:e})",
            case.id, case.tap
        );
        if what > bound {
            failed.push(case.id);
        }
    }
    assert!(failed.is_empty(), "over the bound: {failed:?}");
}

/// Each baseline's first row, ours beside it, for reading.
#[test]
#[ignore = "needs GREYCARD_FILM_DATA and GREYCARD_FILM_BASELINES"]
fn show_the_baselines_beside_the_model() {
    let pack = pack();
    for case in CASES {
        let params = Params {
            output_compress: greycard_film::gamut::OutputCompress::baselines(),
            ..Params::upstream()
        };
        let model = Model::new(&pack, case.film, case.print, &params).unwrap();
        let (_, want) = npy_f64(case.id);
        let img = image(case.recipe);
        eprintln!("{}", case.id);
        let n = if case.recipe == "gray_ramp_16" { 16 } else { 1 };
        for (k, rgb) in img.iter().take(n).enumerate() {
            let t = model.taps(*rgb, Path::Exact);
            let got = match case.tap {
                Tap::LogEFilm => t.log_e_film,
                Tap::CmyFilm => t.cmy_film,
                Tap::RgbOut => t.rgb_out,
            };
            eprintln!(
                "  {:.4} want {:+.6} {:+.6} {:+.6}  got {:+.6} {:+.6} {:+.6}  diff {:+.1e} {:+.1e} {:+.1e}",
                rgb[0],
                want[k * 3],
                want[k * 3 + 1],
                want[k * 3 + 2],
                got[0],
                got[1],
                got[2],
                got[0] - want[k * 3],
                got[1] - want[k * 3 + 1],
                got[2] - want[k * 3 + 2]
            );
        }
    }
}
