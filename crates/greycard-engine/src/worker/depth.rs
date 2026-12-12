//! The frame's depth for a develop stage that reads it
//! ([`crate::stages::DepthRef`]): had before the walk and given to the
//! list, as the learned highlight fill's rounds and an export's masks
//! are had (notes §719).
//!
//! - **The window**: its develop reads the map from the cache alone. Not
//!   there, the picture goes without what reads it ([`DepthReport::Pending`]),
//!   and the worker's next round of the same generation makes the map
//!   ([`round`]) and walks again, from the patched picture,
//!   the stage given it. A slider moved after reads the map kept: the
//!   model runs once for the frame.
//! - **An export**, the command line's among them: the map made before
//!   the walk; not to be had, the file goes out without what reads it,
//!   and says so in what was left out.
//! - **The reduced develop**: the cache alone (`crate::reduced`).
//!
//! The map without the model: never fetched; the develop says why, in
//! the Depth mask's words.

use super::*;
use crate::stages::Steps;

/// The window's develop of `edit` at `turn`: the map given to `steps`
/// from the cache when a stage reads it, and how it stood.
pub(super) fn for_window(steps: &mut Steps, ai: &mut Ai, edit: &Edit, turn: u8) -> DepthReport {
    if !steps.reads_depth() {
        return DepthReport::Off;
    }
    let Some(file) = ai.open_file().map(std::path::Path::to_path_buf) else {
        steps.given_depth(None);
        return DepthReport::Missing("no file open".into());
    };
    let given = ai.develop_depth_cached(&file, edit, turn);
    steps.given_depth(given.as_ref());
    if given.is_some() {
        return DepthReport::Given;
    }
    match ai.develop_depth_missing(&file, edit, turn) {
        Some(why) => {
            tracing::info!("the depth map: {why}; the picture without what reads it");
            DepthReport::Missing(why)
        }
        None => DepthReport::Pending,
    }
}

/// The window's round after a develop whose depth was pending: the map
/// of the open frame under `edit` at `turn` made, for the round's walk
/// to read from the cache. A failure that would come again is kept by
/// the key ([`Ai::develop_depth_missing`]), so the round after says it
/// and the rounds end. A run the card was short of is asked again once
/// `give_back` has given the card back across the worker's models, as a
/// fill's is; short again, it is kept as failed until the card is freed
/// ([`Ai::depth_stayed_short`]). The shorts are the round's, taken
/// here, not the develop's after it.
pub(super) fn round(ai: &mut Ai, edit: &Edit, turn: u8, give_back: &mut dyn FnMut(&mut Ai)) {
    let Some(file) = ai.open_file().map(std::path::Path::to_path_buf) else {
        return;
    };
    let short = make_for_window(ai, &file, edit, turn);
    ai.take_short();
    let card = ai.take_mask_short();
    let Some(_) = short else {
        if card {
            give_back(ai);
        }
        return;
    };
    give_back(ai);
    let again = make_for_window(ai, &file, edit, turn);
    ai.take_short();
    ai.take_mask_short();
    if let Some(why) = again {
        tracing::info!("the depth map: the card stayed short of it; asked again once it is freed");
        ai.depth_stayed_short(&file, edit, turn, why);
    }
}

/// [`round`]'s run: why the card was short of it, if it was.
fn make_for_window(ai: &mut Ai, file: &std::path::Path, edit: &Edit, turn: u8) -> Option<String> {
    let started = Instant::now();
    match ai.develop_depth(file, edit, turn) {
        Ok(d) => {
            tracing::info!(
                "the depth map for the develop: {}x{} in {:.2} s",
                d.map.width,
                d.map.height,
                started.elapsed().as_secs_f64()
            );
            None
        }
        Err(why) => {
            tracing::info!("the depth map for the develop: {why}");
            ai.develop_depth_missing(file, edit, turn)
                .is_none()
                .then_some(why)
        }
    }
}

/// An export's walk of `steps` for the frame `ai` has open under `edit`
/// at `turn`: the map made and given
/// before the walk when a stage reads it; what was left out, in the
/// export's words, when it is not to be had.
pub(super) fn for_export(steps: &mut Steps, ai: &mut Ai, edit: &Edit, turn: u8) -> Option<String> {
    if !steps.reads_depth() {
        return None;
    }
    let made = match ai.open_file().map(std::path::Path::to_path_buf) {
        Some(file) => ai.develop_depth(&file, edit, turn),
        None => Err("no file to read the frame's picture from".into()),
    };
    match made {
        Ok(d) => {
            steps.given_depth(Some(&d));
            None
        }
        Err(why) => {
            steps.given_depth(None);
            Some(format!(
                "the {}: the depth map: {why}; written without it",
                steps.depth_readers().join(", the ")
            ))
        }
    }
}
