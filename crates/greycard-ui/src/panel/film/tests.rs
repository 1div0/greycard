use super::*;
use crate::panel::edit::{read_edit, show_edit};
use crate::testing::window;

/// A film shown on the panel reads back as itself, to the bit: opening
/// a frame records nothing, the default writes nothing, and a stock the
/// data lacks is kept as its id.
#[test]
fn a_film_shown_reads_back_as_itself() {
    let app = window(1);
    let (state, _worker) = crate::testing::state_for(&app, crate::testing::folder(1));
    app.invoke_select(0);
    let plain = state.borrow().develop.edit.clone();
    assert!(plain.film.is_default());
    show_edit(&state.borrow(), &plain, &app, None);
    assert_eq!(read_edit(&app, &plain, None).film, plain.film);
    let mut edit = plain.clone();
    edit.film = Film {
        enabled: true,
        negative: "agfa_vista_200".into(),
        paper: "kodak_portra_endura".into(),
        base: Some(-0.31),
        exposure: 0.45,
        halation: false,
        grain: true,
    };
    show_edit(&state.borrow(), &edit, &app, None);
    assert!(app.get_film_enabled() && !app.get_film_halation());
    assert_eq!(app.get_film_negative(), "agfa_vista_200");
    assert_eq!(read_edit(&app, &edit, None).film, edit.film);
    // A drag of the Exposure back to the step its value shows.
    app.set_film_exposure(0.4504);
    assert_eq!(read_edit(&app, &edit, None).film.exposure, 0.45);
    app.set_film_exposure(0.7);
    let moved = read_edit(&app, &edit, None).film;
    assert_eq!(moved.exposure, 0.7);
    // The recorded base stays through a move that is not the pair's.
    assert_eq!(moved.base, Some(-0.31));
}

/// The first change names the stocks a switch-on picks and records the
/// grey match of the pair; a move of the Exposure keeps that base; a
/// paper picked records the new pair's. Skipped without film data.
#[test]
fn the_first_change_records_the_stocks_and_the_base() {
    let Some(pack) = film::pack() else {
        eprintln!("skipped: no film data in the store");
        return;
    };
    let app = window(1);
    let (state, _worker) = crate::testing::state_for(&app, crate::testing::folder(1));
    app.invoke_select(0);
    let plain = state.borrow().develop.edit.clone();
    show_edit(&state.borrow(), &plain, &app, None);
    app.set_film_enabled(true);
    let on = read_edit(&app, &plain, None).film;
    let negative = film::default_negative(&pack).unwrap();
    let paper = film::default_paper(&pack, &negative).unwrap();
    assert_eq!(
        (on.negative.as_str(), on.paper.as_str()),
        (negative.as_str(), paper.as_str())
    );
    let matched = film::base_for(&pack, &negative, &paper).unwrap();
    assert_eq!(on.base, Some(matched));
    let mut edit = plain.clone();
    edit.film = on.clone();
    // A base recorded under other defaults is kept through a move of
    // the Exposure.
    edit.film.base = Some(matched + 1.0);
    show_edit(&state.borrow(), &edit, &app, None);
    app.set_film_exposure(-0.5);
    assert_eq!(read_edit(&app, &edit, None).film.base, Some(matched + 1.0));
    // Another paper is another pair, matched now.
    let other = film::papers(&pack)
        .into_iter()
        .find(|s| s.id != paper)
        .unwrap();
    show_edit(&state.borrow(), &edit, &app, None);
    app.set_film_paper(other.id.as_str().into());
    let read = read_edit(&app, &edit, None).film;
    assert_eq!(read.paper, other.id);
    assert_eq!(
        read.base,
        Some(film::base_for(&pack, &negative, &other.id).unwrap())
    );
}

/// The section is drawn on Develop only where the film data is, after
/// LIGHT, its controls in order, found by their element ids.
#[test]
fn the_section_shows_only_with_the_film_data() {
    use i_slint_backend_testing::ElementHandle;
    let app = window(1);
    app.window()
        .set_size(slint::LogicalSize::new(1500.0, 4000.0));
    let (_state, _worker) = crate::testing::state_for(&app, crate::testing::folder(1));
    app.invoke_select(0);
    app.set_panel_tab("Develop".into());
    app.set_raw_input(true);
    app.set_collapsed_film(false);
    crate::testing::settle(&app);
    let find = |id: &str| {
        crate::testing::settle(&app);
        ElementHandle::find_by_element_id(&app, &format!("FilmSection::{id}")).next()
    };
    assert!(
        find("film-exposure-slider").is_none(),
        "no data, no section"
    );
    app.set_film_available(true);
    let mut last = f32::MIN;
    for id in [
        "film-negative-menu",
        "film-paper-menu",
        "film-exposure-slider",
        "film-halation-toggle",
        "film-grain-toggle",
    ] {
        let e = find(id).unwrap_or_else(|| panic!("{id} is drawn"));
        let y = e.absolute_position().y;
        assert!(y > last, "{id} under the one before");
        last = y;
    }
}
