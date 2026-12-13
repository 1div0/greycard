//! Film simulation: a port of spektrafilm's model of color film, its
//! print, and its scan (https://github.com/andreavolpato/spektrafilm,
//! copyright 2026 Andrea Volpato, GPL-3.0-or-later).
//!
//! The data side: the pack of film and paper profiles read and checked
//! ([`pack`]), where a pack is kept and what it must hold ([`store`]),
//! and the spectra the model works in ([`spectra`], on the CIE's
//! tables in [`cie`]). The profiles are CC BY-SA 4.0 and fetched,
//! never shipped: nothing of them is in this repository.
//!
//! The model per pixel ([`pixel`]), without its spatial and random
//! parts: exposing ([`upsample`]), developing ([`curves`]), printing
//! and scanning, exact or from baked tables ([`lut3`]), and the color
//! science at both ends ([`color`], [`gamut`]); the parts of it that
//! cost the build, cached by what each reads ([`parts`]).
//!
//! A tone-mapping choice, so not in `greycard-core`, which never
//! depends on this crate.
//!
//! # What checks the port
//!
//! Upstream's shipped regression baselines (`tests/baselines.rs`) are
//! five arrays: Portra 400 on Endura and Pro 400H on Crystal Archive,
//! a 16-step grey ramp and a mid-saturation green patch, at the film's
//! log exposure, its density, and the encoded output. They were made
//! with upstream's earlier output compression, so they match only
//! with [`gamut::OutputCompress::baselines`] (OkLCh, the two-sided
//! lightness knee), ProPhoto in, sRGB out, encoded, the print exposure
//! compensated ([`Params::upstream`]), on the exact path. There we meet
//! them to 3e-7 in log exposure and density and 3.6e-5 in the linear
//! output.
//!
//! They do not check, and until reference renders exist only our own
//! tests do: the CAM16-UCS compression that is upstream's default now
//! (and ours, [`gamut::OutputCompress::default`]); Rec.2020 linear in
//! and out, greycard's own ends; saturated inputs; positive films and
//! scanned films; other print stocks and the filter shifts; and the
//! table paths, never against upstream's own LUT path. At 33³, over
//! the tests' colors, ours against our exact path ([`Path::Table`])
//! measures ΔE 0.015 at most, asserted under 0.05; the fold against
//! the tables ([`Path::Folded`]) 0.19, asserted under 0.25, and for
//! OkLCh into sRGB, whose compression creases the sharpest, 0.55,
//! asserted under 0.8. Between those colors, on one such crease, the
//! fold reaches 1.7 at 33³ and 0.27 at 65³.

use std::path::PathBuf;

pub mod cie;
pub mod color;
pub mod curves;
pub mod gamut;
pub mod lut3;
mod npy;
pub mod pack;
pub mod parts;
pub mod pixel;
pub mod spectra;
pub mod store;
pub mod upsample;

pub use pack::{NeutralFilters, Pack, Profile, SpectraTable};
pub use parts::ModelCache;
pub use pixel::{Model, Params, Path, Taps};
pub use spectra::{BANDS, Illuminant, Spectrum};
pub use store::{FileLicense, PACKS, PackEntry, SPEKTRAFILM, Store};

/// The environment variable that names a pack directory, laid out as
/// upstream's `src/spektrafilm/data`, for the tests that read real
/// data. Those tests are ignored, and fail when run without it.
pub const DATA_ENV: &str = "GREYCARD_FILM_DATA";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no cache directory: XDG_CACHE_HOME is not set and the platform names none")]
    NoCacheDir,
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{}: {bytes} bytes, over the {limit} we read", path.display())]
    TooLarge {
        path: PathBuf,
        bytes: u64,
        limit: u64,
    },
    #[error("film pack, {file}: {message}")]
    Json { file: String, message: String },
    #[error("film pack, {file}: {why}")]
    Invalid { file: String, why: String },
    #[error("film pack, {file}: {why}")]
    Mismatch { file: String, why: String },
    #[error("illuminant {0:?} is not one we know")]
    Illuminant(String),
    #[error("illuminant {0:?} needs data we do not have")]
    IlluminantData(String),
    #[error("film stock {id:?}: {why}")]
    Stock { id: String, why: String },
    #[error("film model settings: {0}")]
    Params(String),
}
