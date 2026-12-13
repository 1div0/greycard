//! The model against reference renders made once by upstream's own
//! pipeline (spektrafilm 0.3.4) with every spatial and random effect
//! off and auto exposure off: four cases (Portra 400 on Endura, Gold
//! 200 on Crystal Archive, Velvia 100 scanned, each ProPhoto in and
//! sRGB out; and Portra 400 on Endura in linear Rec.2020 both ends),
//! each with the CAM16-UCS and the OkLCh output compression, at every
//! tap, of a 17³ cube over [0, 1] and a 64-step grey ramp from 8 stops
//! under mid grey to 4 over.
//!
//! The pack comes from `GREYCARD_FILM_DATA`, as in `real_pack.rs`; the
//! renders from the directory `GREYCARD_FILM_REFS` names, one
//! little-endian f64 `.npy` a case, input, and tap:
//! `CASE__INPUT__TAP.npy` for the taps before the scan,
//! `CASE__COMPRESSION__INPUT__TAP.npy` for the output, linear and
//! encoded. Neither is in this repository. Ignored, and skipped with a
//! note when `GREYCARD_FILM_REFS` is unset.
//!
//! What is left on the exact path is float-level: the film's log
//! exposure is off by a constant a channel (up to 3e-7 on the ramp, the
//! same in both color spaces and at every exposure), so it enters
//! before the input matrix, in the film's sensitivity; and the
//! saturated corners carry up to 3.3e-6 in density.

use std::path::{Path as FsPath, PathBuf};

use greycard_film::color::{self, RgbSpace};
use greycard_film::gamut::{OutputCompress, OutputSpace};
use greycard_film::{DATA_ENV, Model, Pack, Params, Path, Taps};

/// The environment variable naming the reference renders' directory.
const REFS_ENV: &str = "GREYCARD_FILM_REFS";

/// The largest reference file we read: a 17³ cube of three f64 is
/// 118 KB.
const MAX_FILE: u64 = 1 << 20;

const CUBE_N: usize = 17;
const RAMP_N: usize = 64;

fn refs_dir() -> Option<PathBuf> {
    let d = std::env::var_os(REFS_ENV).map(PathBuf::from);
    if d.is_none() {
        eprintln!("{REFS_ENV} is not set: skipped");
    }
    d
}

fn pack() -> Pack {
    match std::env::var_os(DATA_ENV) {
        Some(d) => Pack::open(&PathBuf::from(d)).unwrap(),
        None => panic!(
            "{DATA_ENV} names no pack directory; set it to spektrafilm's src/spektrafilm/data"
        ),
    }
}

/// A little-endian f64 `.npy`, C order, of exactly `shape`: its values.
/// The header is parsed strictly and every length checked.
fn npy_f64(path: &FsPath, shape: &[usize]) -> Vec<f64> {
    let len = std::fs::metadata(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .len();
    assert!(len <= MAX_FILE, "{}: {len} bytes", path.display());
    let bytes = std::fs::read(path).unwrap();
    let rest = bytes.strip_prefix(b"\x93NUMPY").expect("no .npy magic");
    let (hlen, start) = match rest.first() {
        Some(1) => (u16::from_le_bytes([rest[2], rest[3]]) as usize, 4),
        Some(2 | 3) => (
            u32::from_le_bytes([rest[2], rest[3], rest[4], rest[5]]) as usize,
            6,
        ),
        v => panic!("{}: .npy version {v:?}", path.display()),
    };
    assert!(hlen <= 4096 && start + hlen <= rest.len(), "header length");
    let header = std::str::from_utf8(&rest[start..start + hlen]).unwrap();
    let dims: Vec<String> = shape.iter().map(|d| d.to_string()).collect();
    let want_shape = format!(
        "'shape': ({}{})",
        dims.join(", "),
        if shape.len() == 1 { "," } else { "" }
    );
    assert!(
        header.contains("'descr': '<f8'")
            && header.contains("'fortran_order': False")
            && header.contains(&want_shape),
        "{}: {header}",
        path.display()
    );
    let data = &rest[start + hlen..];
    let count: usize = shape.iter().product();
    assert_eq!(data.len(), count * 8, "{}", path.display());
    data.as_chunks::<8>()
        .0
        .iter()
        .map(|b| f64::from_le_bytes(*b))
        .collect()
}

/// The driver's inputs: the cube, r slowest, b fastest, and the ramp.
fn inputs(name: &str) -> (Vec<usize>, Vec<[f64; 3]>) {
    match name {
        "cube" => {
            let f = |t: usize| t as f64 / (CUBE_N - 1) as f64;
            let mut v = Vec::new();
            for i in 0..CUBE_N {
                for j in 0..CUBE_N {
                    for k in 0..CUBE_N {
                        v.push([f(i), f(j), f(k)]);
                    }
                }
            }
            (vec![CUBE_N, CUBE_N, CUBE_N, 3], v)
        }
        _ => {
            let v = (0..RAMP_N)
                .map(|s| {
                    let ev = -8.0 + 12.0 * s as f64 / (RAMP_N - 1) as f64;
                    [0.184 * 2f64.powf(ev); 3]
                })
                .collect();
            (vec![RAMP_N, 3], v)
        }
    }
}

struct Case {
    id: &'static str,
    film: &'static str,
    print: &'static str,
    scan_film: bool,
    input: RgbSpace,
    output: RgbSpace,
}

const CASES: &[Case] = &[
    Case {
        id: "portra400-endura",
        film: "kodak_portra_400",
        print: "kodak_portra_endura",
        scan_film: false,
        input: RgbSpace::ProPhoto,
        output: RgbSpace::Srgb,
    },
    Case {
        id: "gold200-crystal",
        film: "kodak_gold_200",
        print: "fujifilm_crystal_archive_typeii",
        scan_film: false,
        input: RgbSpace::ProPhoto,
        output: RgbSpace::Srgb,
    },
    Case {
        id: "velvia100-scanned",
        film: "fujifilm_velvia_100",
        print: "kodak_portra_endura",
        scan_film: true,
        input: RgbSpace::ProPhoto,
        output: RgbSpace::Srgb,
    },
    Case {
        id: "portra400-endura-rec2020",
        film: "kodak_portra_400",
        print: "kodak_portra_endura",
        scan_film: false,
        input: RgbSpace::Rec2020,
        output: RgbSpace::Rec2020,
    },
];

const COMPRESSIONS: &[(&str, OutputSpace)] = &[
    ("cam16ucs", OutputSpace::Cam16Ucs),
    ("oklch", OutputSpace::Oklch),
];

/// The driver's settings: upstream's defaults, the case's ends, and the
/// compression's space in upstream's default spec.
fn params(case: &Case, space: OutputSpace, encode: bool) -> Params {
    Params {
        input: case.input,
        output: case.output,
        output_encode: encode,
        scan_film: case.scan_film,
        output_compress: OutputCompress {
            space,
            ..OutputCompress::default()
        },
        ..Params::upstream()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tap {
    LogEFilm,
    CmyFilm,
    LogEPrint,
    CmyPrint,
    RgbOutLinear,
    RgbOutEncoded,
}

impl Tap {
    fn name(self) -> &'static str {
        match self {
            Tap::LogEFilm => "log_e_film",
            Tap::CmyFilm => "cmy_film",
            Tap::LogEPrint => "log_e_print",
            Tap::CmyPrint => "cmy_print",
            Tap::RgbOutLinear => "rgb_out_linear",
            Tap::RgbOutEncoded => "rgb_out_encoded",
        }
    }

    fn of(self, t: &Taps) -> [f64; 3] {
        match self {
            Tap::LogEFilm => t.log_e_film,
            Tap::CmyFilm => t.cmy_film,
            Tap::LogEPrint => t.log_e_print,
            Tap::CmyPrint => t.cmy_print,
            Tap::RgbOutLinear | Tap::RgbOutEncoded => t.rgb_out,
        }
    }
}

/// The differences at one tap: the largest and mean absolute, and for
/// an output the largest and mean CIEDE2000.
#[derive(Clone, Copy, Debug, Default)]
struct Diff {
    max: f64,
    mean: f64,
    de_max: f64,
    de_mean: f64,
    /// The pixel of the largest absolute difference.
    worst: usize,
}

/// CIELAB of an output in `space`, linear or in its own curve, against
/// the space's white.
fn lab(rgb: [f64; 3], space: RgbSpace, encoded: bool) -> [f64; 3] {
    let rgb = if encoded {
        rgb.map(|v| space.decode(v))
    } else {
        rgb
    };
    let xyz = color::mulv(&space.to_xyz(), rgb);
    color::xyz_to_lab(xyz, color::xy_to_xyz(space.white()))
}

fn diff(got: &[[f64; 3]], want: &[f64], tap: Tap, space: RgbSpace) -> Diff {
    let mut d = Diff::default();
    for (k, g) in got.iter().enumerate() {
        let w = [want[k * 3], want[k * 3 + 1], want[k * 3 + 2]];
        for c in 0..3 {
            let a = (g[c] - w[c]).abs();
            assert!(a.is_finite(), "{tap:?} pixel {k}: got {g:?}, want {w:?}");
            if a > d.max {
                d.max = a;
                d.worst = k;
            }
            d.mean += a;
        }
        if matches!(tap, Tap::RgbOutLinear | Tap::RgbOutEncoded) {
            let enc = tap == Tap::RgbOutEncoded;
            let de = color::delta_e_2000(lab(*g, space, enc), lab(w, space, enc));
            d.de_max = d.de_max.max(de);
            d.de_mean += de;
        }
    }
    d.mean /= (got.len() * 3) as f64;
    d.de_mean /= got.len() as f64;
    d
}

/// One row of the measurements.
struct Row {
    case: &'static str,
    compression: &'static str,
    input: &'static str,
    tap: Tap,
    path: Path,
    d: Diff,
}

/// Every case, input, tap, and path against the references.
fn measure(dir: &FsPath) -> Vec<Row> {
    let pack = pack();
    let mut rows = Vec::new();
    for case in CASES {
        for (k, &(cname, space)) in COMPRESSIONS.iter().enumerate() {
            let linear =
                Model::new(&pack, case.film, case.print, &params(case, space, false)).unwrap();
            let encoded =
                Model::new(&pack, case.film, case.print, &params(case, space, true)).unwrap();
            for input in ["cube", "ramp"] {
                let (shape, colors) = inputs(input);
                // The taps before the scan, once a case: they do not
                // read the compression.
                if k == 0 {
                    let taps: Vec<Taps> = colors
                        .iter()
                        .map(|c| linear.taps(*c, Path::Exact))
                        .collect();
                    let mut before = vec![Tap::LogEFilm, Tap::CmyFilm];
                    if !case.scan_film {
                        before.extend([Tap::LogEPrint, Tap::CmyPrint]);
                    }
                    for tap in before {
                        let file = dir.join(format!("{}__{input}__{}.npy", case.id, tap.name()));
                        let want = npy_f64(&file, &shape);
                        let got: Vec<[f64; 3]> = taps.iter().map(|t| tap.of(t)).collect();
                        rows.push(Row {
                            case: case.id,
                            compression: "-",
                            input,
                            tap,
                            path: Path::Exact,
                            d: diff(&got, &want, tap, case.output),
                        });
                    }
                }
                for (tap, model) in [(Tap::RgbOutLinear, &linear), (Tap::RgbOutEncoded, &encoded)] {
                    let file =
                        dir.join(format!("{}__{cname}__{input}__{}.npy", case.id, tap.name()));
                    let want = npy_f64(&file, &shape);
                    for path in [Path::Exact, Path::Table, Path::Folded] {
                        let got: Vec<[f64; 3]> =
                            colors.iter().map(|c| model.render(*c, path)).collect();
                        rows.push(Row {
                            case: case.id,
                            compression: cname,
                            input,
                            tap,
                            path,
                            d: diff(&got, &want, tap, case.output),
                        });
                    }
                }
            }
        }
    }
    for r in &rows {
        let de = if matches!(r.tap, Tap::RgbOutLinear | Tap::RgbOutEncoded) {
            format!("  ΔE max {:.4} mean {:.5}", r.d.de_max, r.d.de_mean)
        } else {
            String::new()
        };
        eprintln!(
            "{:25} {:8} {:4} {:15} {:6} max {:.3e} (at {:4}) mean {:.3e}{de}",
            r.case,
            r.compression,
            r.input,
            r.tap.name(),
            format!("{:?}", r.path),
            r.d.max,
            r.d.worst,
            r.d.mean
        );
    }
    rows
}

/// The bounds of a row: the largest and mean absolute difference, and
/// for an output the largest and mean CIEDE2000. Each is what the
/// worst row of its kind measures over all four cases and both inputs
/// (in the comment), with headroom.
fn bounds(r: &Row) -> (f64, f64, f64, f64) {
    let output = matches!(r.tap, Tap::RgbOutLinear | Tap::RgbOutEncoded);
    match (output, r.path) {
        // Log exposure and density, exact: measured 3.3e-6 at most
        // (Gold 200's print density, a saturated cyan), 2.6e-7 mean.
        (false, _) => (1e-5, 1e-6, 0.0, 0.0),
        // The output, exact: measured 1.2e-6 at most, 8.7e-8 mean;
        // ΔE 1e-4 at most, 2e-5 mean.
        (true, Path::Exact) => (5e-6, 5e-7, 1e-3, 1e-4),
        // The tables (33³): measured 2.1e-4 at most, 1.6e-5 mean;
        // ΔE 0.017 at most, 0.0035 mean (Velvia, scanned, the ramp's
        // top).
        (true, Path::Table) => (1e-3, 5e-5, 0.05, 0.01),
        // The fold, CAM16-UCS: measured 3.1e-3 at most, 2.8e-4 mean;
        // ΔE 0.19 at most, 0.034 mean (Velvia, scanned).
        (true, Path::Folded) if r.compression == "cam16ucs" => (6e-3, 5e-4, 0.3, 0.05),
        // The fold, OkLCh, whose compression creases the sharpest:
        // measured 2.6e-2 at most, 2.2e-4 mean; ΔE 1.6 at most (Velvia,
        // scanned, one cube color on a crease), 0.028 mean.
        (true, Path::Folded) => (4e-2, 5e-4, 2.0, 0.05),
    }
}

#[test]
#[ignore = "needs GREYCARD_FILM_DATA and GREYCARD_FILM_REFS"]
fn the_model_meets_upstreams_reference_renders() {
    let Some(dir) = refs_dir() else { return };
    let rows = measure(&dir);
    // 4 cases: 3 printed with 4 taps before the scan, 1 scanned with
    // 2; 2 inputs; 2 outputs each through 2 compressions and 3 paths.
    assert_eq!(rows.len(), (3 * 4 + 2) * 2 + 4 * 2 * 2 * 2 * 3);
    let mut failed = Vec::new();
    for r in &rows {
        let (max, mean, de_max, de_mean) = bounds(r);
        let d = r.d;
        if d.max > max || d.mean > mean || d.de_max > de_max || d.de_mean > de_mean {
            failed.push(format!(
                "{} {} {} {} {:?}",
                r.case,
                r.compression,
                r.input,
                r.tap.name(),
                r.path
            ));
        }
    }
    assert!(failed.is_empty(), "over the bound: {failed:#?}");
}

/// The first case's ramp at every tap, ours beside upstream's, for
/// reading.
#[test]
#[ignore = "needs GREYCARD_FILM_DATA and GREYCARD_FILM_REFS"]
fn show_the_ramp_beside_the_model() {
    let Some(dir) = refs_dir() else { return };
    let pack = pack();
    let case = &CASES[0];
    let (shape, colors) = inputs("ramp");
    let model = Model::new(
        &pack,
        case.film,
        case.print,
        &params(case, OutputSpace::Cam16Ucs, true),
    )
    .unwrap();
    for tap in [Tap::LogEFilm, Tap::CmyFilm, Tap::LogEPrint, Tap::CmyPrint] {
        let want = npy_f64(
            &dir.join(format!("{}__ramp__{}.npy", case.id, tap.name())),
            &shape,
        );
        eprintln!("{}", tap.name());
        for (k, c) in colors.iter().enumerate().step_by(7) {
            let g = tap.of(&model.taps(*c, Path::Exact));
            eprintln!(
                "  {:.5} want {:+.7} {:+.7} {:+.7}  diff {:+.1e} {:+.1e} {:+.1e}",
                c[0],
                want[k * 3],
                want[k * 3 + 1],
                want[k * 3 + 2],
                g[0] - want[k * 3],
                g[1] - want[k * 3 + 1],
                g[2] - want[k * 3 + 2]
            );
        }
    }
    let want = npy_f64(
        &dir.join(format!("{}__cam16ucs__ramp__rgb_out_encoded.npy", case.id)),
        &shape,
    );
    eprintln!("rgb_out_encoded");
    for (k, c) in colors.iter().enumerate().step_by(7) {
        let g = model.render(*c, Path::Exact);
        eprintln!(
            "  {:.5} want {:+.7} {:+.7} {:+.7}  diff {:+.1e} {:+.1e} {:+.1e}",
            c[0],
            want[k * 3],
            want[k * 3 + 1],
            want[k * 3 + 2],
            g[0] - want[k * 3],
            g[1] - want[k * 3 + 1],
            g[2] - want[k * 3 + 2]
        );
    }
}
