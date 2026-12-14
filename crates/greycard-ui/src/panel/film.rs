//! The FILM section: the film simulation's switch, its two stocks, its
//! Exposure, and its two switches, between the panel and the edit
//! (`greycard_edit::Film`, the engine's `film`).
//!
//! The section shows only where the film data is on this machine,
//! read on a thread at start ([`install`]). An edit records its stocks
//! and the grey match of the pair at its first change ([`read`]), so a
//! later change of the defaults never moves it. A stock the data lacks
//! (a sidecar from elsewhere) is kept, named by its id, and the picture
//! renders without the film; the display curve and the look then act
//! as ever (`film-known`).

use greycard_edit::Film;
use greycard_engine::film;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::{App, MenuOption};

/// Read the film data on a thread nothing waits for, then offer the
/// section and its menus, and name the open frame's stocks.
pub(crate) fn install(app: &App) {
    let app = app.as_weak();
    std::thread::spawn(move || {
        let Some(pack) = film::pack() else {
            return;
        };
        let menu = |stocks: Vec<film::Stock>| -> Vec<(String, String)> {
            stocks.into_iter().map(|s| (s.id, s.name)).collect()
        };
        let (negatives, papers) = (menu(film::negatives(&pack)), menu(film::papers(&pack)));
        let _ = slint::invoke_from_event_loop(move || {
            let Some(app) = app.upgrade() else {
                return;
            };
            let options = |list: &[(String, String)]| {
                ModelRc::new(VecModel::from(
                    list.iter()
                        .map(|(id, name)| MenuOption {
                            key: id.into(),
                            label: name.into(),
                        })
                        .collect::<Vec<_>>(),
                ))
            };
            app.set_film_negatives(options(&negatives));
            app.set_film_papers(options(&papers));
            app.set_film_available(true);
            show_stocks(&app, &current(&app));
        });
    });
}

/// The stocks as the panel holds them now.
fn current(app: &App) -> Film {
    Film {
        negative: app.get_film_negative().into(),
        paper: app.get_film_paper().into(),
        ..Film::default()
    }
}

/// `film` on the panel.
pub(crate) fn show(app: &App, film: &Film) {
    app.set_film_enabled(film.enabled);
    app.set_film_exposure(film.exposure);
    app.set_film_halation(film.halation);
    app.set_film_grain(film.grain);
    show_stocks(app, film);
}

/// The stocks of `film` on the panel, by their names, and whether the
/// data has them. A stock not chosen yet shows what a switch-on picks.
pub(crate) fn show_stocks(app: &App, film: &Film) {
    app.set_film_negative(SharedString::from(film.negative.as_str()));
    app.set_film_paper(SharedString::from(film.paper.as_str()));
    let Some(pack) = film::pack_if_loaded() else {
        return;
    };
    let negative = if film.negative.is_empty() {
        film::default_negative(&pack).unwrap_or_default()
    } else {
        film.negative.clone()
    };
    let paper = if film.paper.is_empty() {
        film::default_paper(&pack, &negative).unwrap_or_default()
    } else {
        film.paper.clone()
    };
    app.set_film_negative_name(film::name_of(&pack, &negative).into());
    app.set_film_paper_name(film::name_of(&pack, &paper).into());
    app.set_film_known(film::offers(&pack, &negative) && film::offers(&pack, &paper));
}

/// The film as the panel holds it, over `base`'s: `base` itself where
/// nothing moved, so opening a frame records nothing. The first change
/// names the stocks a switch-on picks where none is named yet; a pair
/// newly chosen, or one with no base, records the grey match's stops
/// for it (`film::base_for`). The menus offer only the data's stocks.
pub(crate) fn read(app: &App, base: &Film) -> Film {
    let mut f = Film {
        enabled: app.get_film_enabled(),
        negative: app.get_film_negative().into(),
        paper: app.get_film_paper().into(),
        base: base.base,
        exposure: crate::panel::edit::read_at(app.get_film_exposure(), base.exposure, 100.0),
        halation: app.get_film_halation(),
        grain: app.get_film_grain(),
    };
    if f == *base {
        return f;
    }
    let Some(pack) = film::pack_if_loaded() else {
        return f;
    };
    if f.negative.is_empty() {
        f.negative = film::default_negative(&pack).unwrap_or_default();
    }
    if f.paper.is_empty() {
        f.paper = film::default_paper(&pack, &f.negative).unwrap_or_default();
    }
    let moved = f.negative != base.negative || f.paper != base.paper;
    if !f.negative.is_empty() && !f.paper.is_empty() && (moved || f.base.is_none()) {
        f.base = match film::base_for(&pack, &f.negative, &f.paper) {
            Ok(b) => Some(b),
            Err(e) => {
                tracing::warn!("film: no grey match for {} on {}: {e}", f.negative, f.paper);
                None
            }
        };
    }
    f
}

#[cfg(test)]
mod tests;
