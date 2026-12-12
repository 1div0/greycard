//! Film simulation: a port of spektrafilm's model of color film, its
//! print, and its scan (https://github.com/andreavolpato/spektrafilm,
//! copyright 2026 Andrea Volpato, GPL-3.0-or-later).
//!
//! This much is the data side: the pack of film and paper profiles
//! read and checked ([`pack`]), where a pack is kept and what it must
//! hold ([`store`]), and the spectra the model works in ([`spectra`],
//! on the CIE's tables in [`cie`]). The profiles are CC BY-SA 4.0 and
//! fetched, never shipped: nothing of them is in this repository.
//!
//! A tone-mapping choice, so not in `greycard-core`, which never
//! depends on this crate.

use std::path::PathBuf;

pub mod cie;
mod npy;
pub mod pack;
pub mod spectra;
pub mod store;

pub use pack::{NeutralFilters, Pack, Profile, SpectraTable};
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
}
