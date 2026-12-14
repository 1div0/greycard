//! The film simulation as the develop's last stage (`greycard-film`,
//! notes §878, §886, §897, §905): the scene-linear picture, at the
//! exposure the finish would give it, exposes a negative that is
//! printed on a paper; the print, display-referred linear Rec.2020,
//! goes to the finish as a picture already rendered
//! ([`greycard_render::finish::Source::Film`]), which takes no curve
//! and no look table over it.
//!
//! On the CPU for now, over the whole frame at the develop's own size,
//! so a viewport at any zoom and an export at any size see the one
//! print: the spatial passes are sized in microns on a 35 mm frame
//! ([`FORMAT_MM`]), so a binned picture (the edit's pictures) is the
//! same print at a coarser pitch. The GPU twin plugs in at [`apply`]:
//! the stage's settings are all a device version needs.
//!
//! The pack is the user's cache's (`greycard_film::Store::user`),
//! read once, and again after a download ([`reload`]); without it, or for a stock it lacks, the develop leaves
//! the film out and says why in its skips, and the edit keeps the names.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use greycard_core::image::WorkingImage;
use greycard_film::exposure::{self, GreyMatch};
use greycard_film::frame::pixel_um;
use greycard_film::pack::Polarity;
use greycard_film::spatial::Rect;
use greycard_film::{
    Film, Image, ModelCache, Pack, Params, Path, SPEKTRAFILM, SpatialParams, Store,
};

/// The format the passes' microns are laid on: a 35 mm frame's long
/// edge, millimeters.
pub const FORMAT_MM: f64 = 35.0;
/// The grain's and the glare's seed: one for every edit, so a frame's
/// grain is the same at every develop of it.
pub const SEED: u64 = 0x6772_6579_6361_7264;
/// How the print and the scan are computed: the folded table, one
/// lookup from density to output (§886).
pub const PATH: Path = Path::Folded;
/// The negative a first switch-on picks.
pub const DEFAULT_NEGATIVE: &str = "kodak_portra_400";
/// The paper a negative without its own target in the pack prints on,
/// and Pro 400H's (decided 2026-12-13, §905: its blacks print cyan on
/// Crystal Archive, its target).
pub const DEFAULT_PAPER: &str = "kodak_portra_endura";
const PRO_400H: &str = "fujifilm_pro_400h";

/// A stock in a menu: its id and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stock {
    pub id: String,
    pub name: String,
}

/// The pack as last read: none before the first read, then what it
/// found, until [`reload`] reads it again after a download.
static PACK: std::sync::RwLock<Option<Option<Arc<Pack>>>> = std::sync::RwLock::new(None);
/// Held by a read, so two never read at once.
static READING: Mutex<()> = Mutex::new(());

/// The pack in the user's cache, read and checked at the first call;
/// none when it is not there or does not check. Later calls answer
/// what that read found, without a look at the disk, until [`reload`].
/// The first takes a moment: the window asks [`pack_if_loaded`].
pub fn pack() -> Option<Arc<Pack>> {
    if let Some(read) = PACK.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return read;
    }
    let _reading = READING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(read) = PACK.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return read;
    }
    let read = read_pack();
    *PACK.write().unwrap_or_else(|e| e.into_inner()) = Some(read.clone());
    read
}

/// Read the pack again, as a download that just landed calls it (off
/// the window's thread), so [`pack`] and [`pack_if_loaded`] answer it
/// from here on.
pub fn reload() -> Option<Arc<Pack>> {
    let _reading = READING.lock().unwrap_or_else(|e| e.into_inner());
    let read = read_pack();
    *PACK.write().unwrap_or_else(|e| e.into_inner()) = Some(read.clone());
    read
}

fn read_pack() -> Option<Arc<Pack>> {
    let store = match Store::user() {
        Ok(s) => s,
        Err(e) => {
            log::info!("film: no store: {e}");
            return None;
        }
    };
    if !store.have(&SPEKTRAFILM) {
        log::info!("film: no pack in {}", store.root().display());
        return None;
    }
    match store.load(&SPEKTRAFILM) {
        Ok(p) => Some(Arc::new(p)),
        Err(e) => {
            log::warn!("film: the pack does not read: {e}");
            None
        }
    }
}

/// The pack once [`pack`] has read it; none before, never waiting.
pub fn pack_if_loaded() -> Option<Arc<Pack>> {
    PACK.read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .flatten()
}

/// Whether [`pack`] has read the store yet, there being a pack or not;
/// never waiting.
pub fn pack_read() -> bool {
    PACK.read().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Whether `id` is a stock the pack offers in a menu.
pub fn offers(pack: &Pack, id: &str) -> bool {
    lit(pack, id)
}

/// The name the pack gives stock `id`, or the id itself for one it
/// lacks.
pub fn name_of(pack: &Pack, id: &str) -> String {
    pack.profile(id)
        .map_or_else(|| id.to_string(), |p| p.name.clone())
}

/// Whether a film's light is one the pack carries: a stock whose
/// isn't cannot be built, and is offered nowhere.
fn lit(pack: &Pack, id: &str) -> bool {
    pack.profile(id).is_some_and(|p| {
        pack.illuminant(p.reference_illuminant).is_ok()
            && pack.illuminant(p.viewing_illuminant).is_ok()
    })
}

/// The negatives the pack offers, by name: color negatives whose light
/// it carries. The slides, which are scanned rather than printed, wait.
pub fn negatives(pack: &Pack) -> Vec<Stock> {
    let mut out: Vec<Stock> = pack
        .films()
        .filter(|p| p.polarity == Polarity::Negative && lit(pack, &p.id))
        .map(|p| Stock {
            id: p.id.clone(),
            name: p.name.clone(),
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The papers (and print films) the pack offers, by name.
pub fn papers(pack: &Pack) -> Vec<Stock> {
    let mut out: Vec<Stock> = pack
        .prints()
        .filter(|p| lit(pack, &p.id))
        .map(|p| Stock {
            id: p.id.clone(),
            name: p.name.clone(),
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The negative a first switch-on picks: [`DEFAULT_NEGATIVE`], or the
/// first the pack offers.
pub fn default_negative(pack: &Pack) -> Option<String> {
    let all = negatives(pack);
    all.iter()
        .find(|s| s.id == DEFAULT_NEGATIVE)
        .or(all.first())
        .map(|s| s.id.clone())
}

/// The paper `negative` prints on by default: its target in the pack,
/// but Pro 400H's, which is [`DEFAULT_PAPER`]; that one where the
/// target is not a paper the pack offers.
pub fn default_paper(pack: &Pack, negative: &str) -> Option<String> {
    let all = papers(pack);
    let offered = |id: &str| all.iter().any(|s| s.id == id);
    let target = pack
        .profile(negative)
        .and_then(|p| p.target_print.clone())
        .filter(|_| negative != PRO_400H)
        .filter(|t| offered(t));
    target
        .or_else(|| offered(DEFAULT_PAPER).then(|| DEFAULT_PAPER.to_string()))
        .or_else(|| all.first().map(|s| s.id.clone()))
}

/// The model's settings for a print: greycard's (linear Rec.2020 both
/// ends, the folded table), the scene's stops as the film's exposure,
/// and the print exposure two to `print_stops`.
fn params(scene_stops: f32, print_stops: f32) -> Params {
    Params {
        exposure_ev: scene_stops as f64,
        print_exposure: 2f64.powf(print_stops as f64),
        ..Params::new()
    }
}

/// The models of one pack, their parts kept between builds, and the
/// grey match of each pairing found so far.
struct Models {
    pack_id: String,
    cache: ModelCache,
    bases: HashMap<(String, String), f32>,
}

fn with_models<R>(pack: &Arc<Pack>, f: impl FnOnce(&mut Models) -> R) -> R {
    static MODELS: Mutex<Option<Models>> = Mutex::new(None);
    let mut slot = MODELS.lock().unwrap_or_else(|e| e.into_inner());
    let id = pack.id();
    if slot.as_ref().is_none_or(|m| m.pack_id != id) {
        *slot = Some(Models {
            pack_id: id,
            cache: ModelCache::new(pack.clone()),
            bases: HashMap::new(),
        });
    }
    f(slot.as_mut().expect("made above"))
}

/// The grey match's stops for `negative` on `paper` from `pack`: the
/// print exposure, in stops, that lands a scene grey of 0.18 where our
/// display curve puts it. Found on a model from the kept parts, which
/// the render then reuses, and kept by pairing. What an edit records
/// at its first change ([`greycard_edit::Film::base`]).
pub fn base_for(pack: &Arc<Pack>, negative: &str, paper: &str) -> Result<f32, String> {
    with_models(pack, |m| {
        let key = (negative.to_string(), paper.to_string());
        if let Some(b) = m.bases.get(&key) {
            return Ok(*b);
        }
        let probe = m
            .cache
            .model(negative, paper, &exposure::probe_params(&params(0.0, 0.0)))
            .map_err(|e| e.to_string())?;
        let fit = exposure::match_grey_on(
            &probe,
            Params::new().output,
            PATH,
            GreyMatch {
                scene: 0.18,
                display: exposure::GREYCARD_GREY_DISPLAY,
            },
        )
        .map_err(|e| e.to_string())?;
        if !fit.reached {
            log::info!("film: {negative} on {paper} reaches mid grey only at the limit");
        }
        let stops = fit.stops as f32;
        m.bases.insert(key, stops);
        Ok(stops)
    })
}

/// The film stage of a develop: what it renders with, resolved from
/// the edit and the pack. Compared by `==` as every stage is.
#[derive(Debug, Clone, PartialEq)]
pub struct FilmStage {
    pub negative: String,
    pub paper: String,
    /// The stops the finish would put on the scene (the baseline and
    /// the Exposure), spent as the film's exposure.
    pub scene_stops: f32,
    /// The print exposure in stops: the edit's base less its Exposure.
    pub print_stops: f32,
    pub halation: bool,
    pub grain: bool,
}

/// The stage for `film` with the scene at `scene_stops`, or why there
/// is none: no pack, a stock the pack lacks, or a pairing it cannot
/// build. None at all while the film does not act.
pub fn stage(film: &greycard_edit::Film, scene_stops: f32) -> Option<Result<FilmStage, String>> {
    if !film.acts() {
        return None;
    }
    let Some(pack) = pack() else {
        return Some(Err("no film data".into()));
    };
    Some(stage_with(&pack, film, scene_stops))
}

/// [`stage`] with the pack given.
pub fn stage_with(
    pack: &Arc<Pack>,
    film: &greycard_edit::Film,
    scene_stops: f32,
) -> Result<FilmStage, String> {
    for (what, id) in [("negative", &film.negative), ("paper", &film.paper)] {
        if !lit(pack, id) {
            return Err(format!(
                "the {what} {id:?} is not in this build's film data"
            ));
        }
    }
    // A base recorded wins; one not (a file written by hand, a preset)
    // is matched now, and not written back.
    let base = match film.base_held() {
        Some(b) => b,
        None => base_for(pack, &film.negative, &film.paper)?,
    };
    Ok(FilmStage {
        negative: film.negative.clone(),
        paper: film.paper.clone(),
        scene_stops,
        print_stops: base - film.exposure_held(),
        halation: film.halation,
        grain: film.grain,
    })
}

/// The film with its passes for a frame `w` by `h` under `stage`.
fn film_for(pack: &Arc<Pack>, stage: &FilmStage, w: usize, h: usize) -> Result<Film, String> {
    let p = params(stage.scene_stops, stage.print_stops);
    let model = with_models(pack, |m| m.cache.model(&stage.negative, &stage.paper, &p))
        .map_err(|e| e.to_string())?;
    let profile = pack
        .profile(&stage.negative)
        .ok_or_else(|| format!("no stock {}", stage.negative))?;
    let mut sp = SpatialParams::for_film(profile, pixel_um(FORMAT_MM, w, h), SEED);
    if !stage.halation {
        sp.halation = None;
    }
    if !stage.grain {
        sp.grain = None;
    }
    Film::with_model(model, profile, &p, &sp).map_err(|e| e.to_string())
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// What [`apply`] hands back: the print, or the walk's give-way.
pub enum Applied {
    Printed(WorkingImage),
    GaveWay,
}

/// The print of `image` under `stage`, on the CPU, the whole frame in
/// one pass, after asking `give_way` once whether to start. Not in
/// bands: the passes reach a fifth of the long edge at any size (the
/// couplers' 200 µm tail on a 35 mm frame), so a band would read most
/// of the frame again. The seam a GPU version plugs in at: same stage,
/// same picture.
pub fn apply(
    image: WorkingImage,
    stage: &FilmStage,
    give_way: &dyn Fn() -> bool,
) -> Result<Applied, String> {
    let pack = pack().ok_or("no film data")?;
    apply_with(&pack, image, stage, give_way)
}

/// [`apply`] with the pack given.
pub fn apply_with(
    pack: &Arc<Pack>,
    image: WorkingImage,
    stage: &FilmStage,
    give_way: &dyn Fn() -> bool,
) -> Result<Applied, String> {
    let (w, h) = (image.width, image.height);
    let film = film_for(pack, stage, w, h)?;
    let frame = Image {
        w,
        h,
        data: image.data,
    };
    if give_way() {
        return Ok(Applied::GaveWay);
    }
    let started = std::time::Instant::now();
    let print = film.render_rect(&frame, Rect::new(0, 0, w, h), PATH, threads());
    let out = WorkingImage {
        width: w,
        height: h,
        data: print.data,
    };
    log::info!(
        "film: {} on {}, {w}x{h} in {:.2} s",
        stage.negative,
        stage.paper,
        started.elapsed().as_secs_f64()
    );
    Ok(Applied::Printed(out))
}

#[cfg(test)]
mod tests;
