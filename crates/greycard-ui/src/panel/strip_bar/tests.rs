use std::rc::Rc;

use greycard_edit::meta::{Flag, Label};
use i_slint_backend_testing::ElementHandle;
use slint::platform::{PointerEventButton, WindowEvent};

use super::*;
use crate::filter::Stars;
use crate::panel::browser::show_set;
use crate::testing::{folder, state_for, window};

/// The pill's icons for `filter`, by kind and value, and the groups.
fn said(filter: &Filter) -> (Vec<(String, i32)>, i32) {
    let (marks, criteria) = summary(filter);
    (
        marks
            .into_iter()
            .map(|m| (m.kind.to_string(), m.value))
            .collect(),
        criteria,
    )
}

fn marks(kinds: &[(&str, i32)]) -> Vec<(String, i32)> {
    kinds.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

/// No filter, nothing to say.
#[test]
fn no_filter_says_nothing() {
    assert_eq!(said(&Filter::default()), (vec![], 0));
}

/// Pick and Unflagged ticked show both icons. The rejects held out
/// let the same two through and read the same, never "No rejects".
#[test]
fn pick_and_unflagged_show_both_flags() {
    let ticked = Filter {
        flags: vec![Flag::Pick, Flag::None],
        ..Filter::default()
    };
    let want = (marks(&[("pick", 0), ("unflagged", 0)]), 1);
    assert_eq!(said(&ticked), want);
    let held_out = Filter {
        not_flags: vec![Flag::Reject],
        ..Filter::default()
    };
    assert_eq!(said(&held_out), want);
}

/// The rejects alone: the x, in the pill's one color like the rest.
#[test]
fn reject_only_is_its_x() {
    let filter = Filter {
        flags: vec![Flag::Reject],
        ..Filter::default()
    };
    assert_eq!(said(&filter), (marks(&[("reject", 0)]), 1));
}

/// No label is its empty box. With green, the box comes first, then
/// the swatch.
#[test]
fn no_label_comes_before_the_swatches() {
    let none = Filter {
        labels: vec![Label::None],
        ..Filter::default()
    };
    assert_eq!(said(&none), (marks(&[("no-label", 0)]), 1));
    let and_green = Filter {
        labels: vec![Label::Green, Label::None],
        ..Filter::default()
    };
    assert_eq!(
        said(&and_green),
        (marks(&[("no-label", 0), ("label", Label::Green.code())]), 1)
    );
}

/// A rating reads N+ at least and N exactly. Five or more is five.
#[test]
fn a_rating_is_its_stars() {
    let at_least = Filter {
        stars: Stars::AtLeast(3),
        ..Filter::default()
    };
    assert_eq!(said(&at_least), (marks(&[("stars", 3)]), 1));
    let exactly = Filter {
        stars: Stars::Exactly(2),
        ..Filter::default()
    };
    assert_eq!(said(&exactly), (marks(&[("stars-exact", 2)]), 1));
    let five = Filter {
        stars: Stars::AtLeast(5),
        ..Filter::default()
    };
    assert_eq!(said(&five), (marks(&[("stars-exact", 5)]), 1));
}

/// Groups have a dot between them. Past three the pill is cut short,
/// and the count is of every group.
#[test]
fn groups_are_dotted_and_cut_short_past_three() {
    let three = Filter {
        flags: vec![Flag::Pick],
        stars: Stars::AtLeast(4),
        labels: vec![Label::Red],
        ..Filter::default()
    };
    assert_eq!(
        said(&three),
        (
            marks(&[
                ("pick", 0),
                ("dot", 0),
                ("stars", 4),
                ("dot", 0),
                ("label", Label::Red.code()),
            ]),
            3
        )
    );
    let five = Filter {
        text: "harbour".into(),
        facets: std::array::from_fn(|i| if i == 0 { vec!["x".into()] } else { vec![] }),
        ..three
    };
    let (got, criteria) = said(&five);
    assert_eq!(criteria, 5);
    assert_eq!(got.last(), Some(&("more".to_string(), 0)));
    assert!(!got.iter().any(|(k, _)| k == "text" || k == "facets"));
}

/// The pill on a wide bar shows its icons. On a bar under 640 px it
/// shows how many groups the filter asks of, and still its ×.
#[test]
fn a_narrow_bar_shows_the_count_of_criteria() {
    let app = window(6);
    let (_state, _worker) = state_for(&app, folder(6));
    let filter = app.global::<FilterState>();
    // Pick, then 3 stars or more: two groups.
    filter.invoke_flag_toggled(1, false);
    filter.invoke_star_picked(3);
    assert!(filter.get_on());
    assert_eq!(filter.get_criteria(), 2);
    let shown =
        |id: &str| ElementHandle::find_by_element_id(&app, id).any(|e| e.size().width > 0.0);
    app.window()
        .set_size(slint::LogicalSize::new(1500.0, 950.0));
    crate::testing::settle(&app);
    assert!(shown("StripFilter::pill-marks"), "the icons on a wide bar");
    assert!(!shown("StripFilter::pill-count"));
    assert!(shown("StripFilter::clear-box"));
    app.window().set_size(slint::LogicalSize::new(620.0, 950.0));
    crate::testing::settle(&app);
    let count = ElementHandle::find_by_element_id(&app, "StripFilter::pill-count")
        .find(|e| e.size().width > 0.0)
        .expect("the count on a narrow bar");
    assert_eq!(count.accessible_label().unwrap_or_default(), "2");
    assert!(!shown("StripFilter::pill-marks"));
    assert!(shown("StripFilter::clear-box"), "the × stays");
}

/// Ratings, flags, and labels of every frame, by frame.
fn metas(state: &Rc<Shared>) -> Vec<(u8, Flag, Label)> {
    state
        .borrow()
        .sidecars
        .iter()
        .map(|s| (s.meta.rating, s.meta.flag, s.meta.label))
        .collect()
}

/// The center group shows what the selection shares and sets a mark on
/// every photo selected, as the keys do: two photos with different
/// marks read unset, a rating sets both, a flag both, and a label both,
/// a second press of it taking it off both, as the label keys do.
#[test]
fn a_mark_from_the_center_group_goes_on_the_whole_selection() {
    let app = window(6);
    app.window()
        .set_size(slint::LogicalSize::new(1500.0, 950.0));
    let (state, _worker) = state_for(&app, folder(6));
    let marks = app.global::<StripMarks>();
    // Each of two photos marked alone: they differ.
    app.invoke_select(1);
    marks.invoke_set("rating".into(), 2);
    assert_eq!((marks.get_rating(), marks.get_count()), (2, 1));
    app.invoke_select(3);
    marks.invoke_set("rating".into(), 4);
    marks.invoke_set("flag".into(), Flag::Pick.code());
    assert_eq!(marks.get_flag(), Flag::Pick.code());
    // Both chosen: what they share, and only that.
    {
        let mut st = state.borrow_mut();
        st.views.picked = vec![1, 3];
        show_set(&mut st, &app);
    }
    assert_eq!(marks.get_count(), 2);
    assert_eq!((marks.get_rating(), marks.get_flag()), (-1, -1), "mixed");
    assert_eq!(marks.get_label(), Label::None.code(), "neither has one");
    marks.invoke_set("rating".into(), 3);
    marks.invoke_set("flag".into(), Flag::Reject.code());
    marks.invoke_set("label".into(), Label::Green.code());
    let got = metas(&state);
    assert_eq!(got[1], (3, Flag::Reject, Label::Green));
    assert_eq!(got[3], (3, Flag::Reject, Label::Green));
    assert_eq!(got[0], (0, Flag::None, Label::None), "not selected");
    assert_eq!(
        (marks.get_rating(), marks.get_flag(), marks.get_label()),
        (3, Flag::Reject.code(), Label::Green.code())
    );
    // The label they share, again: off both, as its key takes it off.
    marks.invoke_set("label".into(), Label::Green.code());
    let got = metas(&state);
    assert_eq!((got[1].2, got[3].2), (Label::None, Label::None));
    assert_eq!(marks.get_label(), Label::None.code());
}

/// A click on the drawn stars: shown, the third rates the selection
/// three, and the third again, the rating it has, takes it off, as a
/// cell's stars do. Faded out, a click does nothing.
#[test]
fn the_center_groups_stars_rate_and_clear_and_take_no_click_hidden() {
    let app = window(6);
    app.window()
        .set_size(slint::LogicalSize::new(1500.0, 950.0));
    let (state, _worker) = state_for(&app, folder(6));
    app.invoke_select(2);
    let marks = app.global::<StripMarks>();
    let click_third = || {
        let star = ElementHandle::find_by_element_id(&app, "MarkStars::mark-star")
            .nth(2)
            .expect("the group's third star");
        let (at, size) = (star.absolute_position(), star.size());
        let position =
            slint::LogicalPosition::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
        let button = PointerEventButton::Left;
        app.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        app.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        app.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        slint::platform::update_timers_and_animations();
    };
    marks.set_pointer_in(false);
    click_third();
    assert_eq!(state.borrow().sidecars[2].meta.rating, 0, "hidden");
    marks.set_pointer_in(true);
    click_third();
    assert_eq!(state.borrow().sidecars[2].meta.rating, 3);
    click_third();
    assert_eq!(state.borrow().sidecars[2].meta.rating, 0, "its own again");
}

/// The strip bar's states for a pull request, drawn by the software
/// renderer into `GREYCARD_STRIP_CAPTURES`: the filter off, on, its
/// popover open, a narrow bar, and a selection of two photos whose
/// marks differ with the center group up.
#[test]
#[ignore]
fn capture_the_strip_bar() {
    let Some(dir) = std::env::var_os("GREYCARD_STRIP_CAPTURES") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::testing::drawing_backend();
    let app = window(6);
    let size = |w: f32| {
        app.window().set_size(slint::LogicalSize::new(w, 945.0));
    };
    size(1512.0);
    let (state, _worker) = state_for(&app, folder(6));
    let marks = app.global::<StripMarks>();
    let filter = app.global::<FilterState>();
    app.invoke_select(1);
    marks.invoke_set("rating".into(), 2);
    marks.invoke_set("label".into(), Label::Red.code());
    app.invoke_select(3);
    marks.invoke_set("rating".into(), 4);
    marks.invoke_set("flag".into(), Flag::Pick.code());
    marks.invoke_set("label".into(), Label::Red.code());
    app.invoke_select(0);
    let shot = |name: &str, foot: u32| {
        crate::testing::settle(&app);
        for _ in 0..15 {
            i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(20));
            slint::platform::update_timers_and_animations();
        }
        let s = app.window().take_snapshot().expect("a drawing backend");
        let img = image::RgbaImage::from_raw(s.width(), s.height(), s.as_bytes().to_vec()).unwrap();
        let h = img.height();
        let top = h.saturating_sub(foot);
        image::imageops::crop_imm(&img, 0, top, img.width(), h - top)
            .to_image()
            .save(dir.join(format!("{name}.png")))
            .unwrap();
    };
    marks.set_pointer_in(false);
    shot("off", 260);
    // Pick, 3 stars or more, green or no label.
    filter.invoke_flag_toggled(1, false);
    filter.invoke_star_picked(3);
    filter.invoke_label_toggled(0, false);
    filter.invoke_label_toggled(3, false);
    shot("filter-on", 260);
    filter.set_popover_shown(true);
    shot("popover", 440);
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::Escape.into(),
    });
    filter.invoke_cleared();
    // Two photos whose ratings and flags differ, a label they share.
    app.invoke_select(1);
    {
        let mut st = state.borrow_mut();
        st.views.picked = vec![1, 3];
        show_set(&mut st, &app);
    }
    marks.set_pointer_in(true);
    shot("marks-mixed", 260);
    filter.invoke_flag_toggled(1, false);
    filter.invoke_star_picked(3);
    size(700.0);
    shot("narrow", 260);
    // The marks button's popover, over the selection of two.
    filter.invoke_cleared();
    {
        let mut st = state.borrow_mut();
        st.views.picked = vec![1, 3];
        show_set(&mut st, &app);
    }
    let button = ElementHandle::find_by_element_id(&app, "StripBar::marks-button")
        .find(|e| e.size().width > 0.0)
        .expect("the marks button");
    let (at, extent) = (button.absolute_position(), button.size());
    let position =
        slint::LogicalPosition::new(at.x + extent.width / 2.0, at.y + extent.height / 2.0);
    let left = PointerEventButton::Left;
    app.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: left,
    });
    app.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: left,
    });
    shot("marks-popover", 300);
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::Escape.into(),
    });
    // A saved filter in force: its name on the pill.
    size(1512.0);
    filter.invoke_flag_toggled(1, false);
    {
        use crate::filter::SavedBar;
        let mut st = state.borrow_mut();
        let saved = crate::filter::Saved::of(&st.views.filter);
        st.views.filter_saved.add("Keepers", saved);
        crate::panel::filter_presets::show(&st, &app);
    }
    shot("filter-saved", 260);
}

/// The width of the strip bar's element `id`, 0 for one standing aside.
fn width_of(app: &App, id: &str) -> f32 {
    ElementHandle::find_by_element_id(app, id)
        .map(|e| e.size().width)
        .fold(0.0, f32::max)
}

/// The window widened or narrowed until the strip bar is `bar` wide.
fn bar_at(app: &App, bar: f32) {
    let mut window = 1500.0;
    for _ in 0..8 {
        app.window()
            .set_size(slint::LogicalSize::new(window, 950.0));
        crate::testing::settle(app);
        let now = width_of(app, "App::strip-bar");
        if (now - bar).abs() < 0.5 {
            return;
        }
        window += bar - now;
    }
    panic!("no window puts the strip bar at {bar}");
}

/// The group stands whole while the bar holds it and the left text's
/// width on both sides, and gives way to one button below that: a long
/// folder and file name move the point out, up to the left text's cap,
/// and past the cap move it no further, the text being cut instead.
#[test]
fn the_group_gives_way_to_one_button_by_the_left_texts_width() {
    let app = window(6);
    let (_state, _worker) = state_for(&app, folder(6));
    app.invoke_select(0);
    bar_at(&app, 1100.0);
    let group = width_of(&app, "StripBar::marks");
    assert!(group > 0.0, "the group, whole on a wide bar");
    assert_eq!(width_of(&app, "StripBar::marks-button"), 0.0);
    // At the cap on both sides the group wants its width and twice
    // 360 px. A bar just over that holds it however long the names.
    let long = "a folder name long enough to pass the cap by itself alone";
    app.set_open_folder_name(long.repeat(3).into());
    app.set_file_name(format!("{}.CR3", long.repeat(4)).into());
    bar_at(&app, group + 2.0 * 360.0 + 4.0);
    assert!(
        width_of(&app, "StripBar::marks") > 0.0,
        "the cap holds the point"
    );
    // Long source names must elide before the center marks and never push
    // the right-side controls outside the bar.
    let (bar_at_pos, bar_size) = crate::testing::by_id(&app, "App::strip-bar");
    let (src_at, src_size) = crate::testing::by_id(&app, "StripBar::strip-source");
    let (marks_at, _) = crate::testing::by_id(&app, "StripBar::marks");
    let (collapse_at, collapse_size) = crate::testing::by_id(&app, "StripBar::strip-collapse");
    assert!(
        src_at.x + src_size.width <= marks_at.x + 0.5,
        "source overlaps center marks: {} > {}",
        src_at.x + src_size.width,
        marks_at.x
    );
    assert!(
        collapse_at.x + collapse_size.width <= bar_at_pos.x + bar_size.width + 0.5,
        "collapse button pushed out of bar: {} > {}",
        collapse_at.x + collapse_size.width,
        bar_at_pos.x + bar_size.width
    );
    bar_at(&app, group + 2.0 * 360.0 - 4.0);
    assert_eq!(
        width_of(&app, "StripBar::marks"),
        0.0,
        "under it, the button"
    );
    assert!(width_of(&app, "StripBar::marks-button") > 0.0);
    // Short names: the same bar holds the group again.
    app.set_open_folder_name("Shoot".into());
    app.set_file_name("A.CR3".into());
    crate::testing::settle(&app);
    assert!(
        width_of(&app, "StripBar::marks") > 0.0,
        "short names, the group"
    );
}

/// On a narrow bar the button's popover sets marks on every photo
/// selected, as the group does, and stays open for the next.
#[test]
fn the_marks_popover_sets_the_selection_and_stays_open() {
    let app = window(6);
    let (state, _worker) = state_for(&app, folder(6));
    app.invoke_select(1);
    {
        let mut st = state.borrow_mut();
        st.views.picked = vec![1, 3];
        show_set(&mut st, &app);
    }
    let marks = app.global::<StripMarks>();
    marks.set_pointer_in(true);
    app.set_open_folder_name("a long folder name for a narrow bar, cut short".into());
    bar_at(&app, 700.0);
    assert_eq!(
        width_of(&app, "StripBar::marks"),
        0.0,
        "the button, on a narrow bar"
    );
    // A click at the middle of `e`, whose place is `from` the window's
    // origin plus its own (a popup's controls report theirs from the
    // popup's corner).
    let click = |e: &ElementHandle, from: (f32, f32)| {
        let (at, size) = (e.absolute_position(), e.size());
        let position = slint::LogicalPosition::new(
            from.0 + at.x + size.width / 2.0,
            from.1 + at.y + size.height / 2.0,
        );
        let button = PointerEventButton::Left;
        app.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        app.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        app.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        crate::testing::settle(&app);
    };
    let button = ElementHandle::find_by_element_id(&app, "StripBar::marks-button")
        .find(|e| e.size().width > 0.0)
        .expect("the marks button");
    click(&button, (0.0, 0.0));
    // The popover is 260x140, centered on the button, 4 px above the bar.
    let bar_top = ElementHandle::find_by_element_id(&app, "App::strip-bar")
        .next()
        .expect("the strip bar")
        .absolute_position()
        .y;
    let (at, size) = (button.absolute_position(), button.size());
    let pop = (at.x + size.width / 2.0 - 130.0, bar_top - 140.0 - 4.0);
    let star = |n: usize| {
        ElementHandle::find_by_element_id(&app, "MarkStars::mark-star")
            .nth(n)
            .expect("the popover's stars")
    };
    click(&star(3), pop);
    let got = metas(&state);
    assert_eq!((got[1].0, got[3].0), (4, 4));
    // Still open: a flag next, from the same popover.
    let pick = ElementHandle::find_by_element_id(&app, "MarkFlags::pick")
        .next()
        .expect("the popover still open");
    click(&pick, pop);
    let got = metas(&state);
    assert_eq!((got[1].1, got[3].1), (Flag::Pick, Flag::Pick));
    assert_eq!(
        (marks.get_rating(), marks.get_flag()),
        (4, Flag::Pick.code())
    );
}

/// A saved filter in force, exactly, is named on the pill in place of
/// its icons.
#[test]
fn a_saved_filter_in_force_is_named_on_the_pill() {
    let app = window(6);
    app.window()
        .set_size(slint::LogicalSize::new(1500.0, 950.0));
    let (state, _worker) = state_for(&app, folder(6));
    let filter = app.global::<FilterState>();
    filter.invoke_flag_toggled(1, false);
    {
        let mut st = state.borrow_mut();
        use crate::filter::SavedBar;
        let saved = crate::filter::Saved::of(&st.views.filter);
        st.views.filter_saved.add("Keepers", saved);
        crate::panel::filter_presets::show(&st, &app);
    }
    crate::testing::settle(&app);
    let name = ElementHandle::find_by_element_id(&app, "StripFilter::pill-name")
        .find(|e| e.size().width > 0.0)
        .expect("the saved filter's name on the pill");
    assert_eq!(name.accessible_label().unwrap_or_default(), "Keepers");
    assert_eq!(width_of(&app, "StripFilter::pill-marks"), 0.0);
    // One more criterion: no longer that filter, the icons again.
    filter.invoke_star_picked(2);
    crate::testing::settle(&app);
    assert_eq!(width_of(&app, "StripFilter::pill-name"), 0.0);
    assert!(width_of(&app, "StripFilter::pill-marks") > 0.0);
}

/// The bar's Hide filmstrip button collapses the strip and bar, and the bottom
/// edge strip restores both.
#[test]
fn the_bars_button_shuts_the_filmstrip() {
    let app = window(3);
    let (_state, _worker) = state_for(&app, folder(3));
    app.invoke_select(0);
    crate::testing::settle(&app);
    assert!(!app.get_strip_hidden());
    assert!(app.get_strip_head_h() > 0.0, "the bar over the strip");
    crate::testing::click_id(&app, "StripBar::strip-collapse");
    assert!(app.get_strip_hidden());
    assert_eq!(app.get_strip_room(), 0.0, "the strip and its bar gone");
    assert_eq!(
        crate::testing::count_id(&app, "StripBar::strip-collapse"),
        0
    );
    crate::testing::click_id(&app, "App::bottom-strip");
    assert!(!app.get_strip_hidden());
    assert_eq!(
        crate::testing::count_id(&app, "StripBar::strip-collapse"),
        1
    );
}

/// The strip put away over the grid stays showing under one picture,
/// and the reverse; the settings keep each, and a new window opens
/// each where it was left.
#[test]
fn the_grid_and_one_picture_keep_their_own_strip() {
    let app = window(3);
    let (_state, _worker) = state_for(&app, folder(3));
    app.invoke_select(0);
    crate::testing::settle(&app);
    let open_grid = |open: bool| {
        app.set_grid_open(open);
        crate::testing::settle(&app);
    };
    open_grid(true);
    crate::testing::click_id(&app, "StripBar::strip-collapse");
    assert!(app.get_strip_hidden());
    open_grid(false);
    assert!(!app.get_strip_hidden(), "the Loupe's own, showing");
    let kept = crate::panel::startup::remember(&app);
    assert!(kept.hide_grid_strip && !kept.hide_strip);
    open_grid(true);
    assert!(app.get_strip_hidden(), "the grid's, still away");

    // The other way: away under the picture, showing over the grid.
    crate::testing::click_id(&app, "App::bottom-strip");
    open_grid(false);
    crate::testing::click_id(&app, "StripBar::strip-collapse");
    open_grid(true);
    assert!(!app.get_strip_hidden(), "the grid's, showing");
    let kept = crate::panel::startup::remember(&app);
    assert!(!kept.hide_grid_strip && kept.hide_strip);

    // A window opened from those settings, on either view.
    for grid in [false, true] {
        let next = window(3);
        next.set_grid_open(grid);
        crate::testing::settle(&next);
        crate::panes::show_strips(&next, &kept, false);
        assert_eq!(next.get_strip_hidden(), !grid, "grid open: {grid}");
        next.set_grid_open(!grid);
        crate::testing::settle(&next);
        assert_eq!(next.get_strip_hidden(), grid, "the other, {grid}");
    }
}

/// Out of the lightbox's loupe straight to Develop: the grid opens
/// and shuts in one handler, and the strip is still handed over, so
/// Develop shows its own and the settings keep each where it was.
#[test]
fn develop_from_the_lightboxs_loupe_has_its_own_strip() {
    use slint::platform::Key;
    let app = window(3);
    let (_state, _worker) = state_for(&app, folder(3));
    app.invoke_select(0);
    app.set_grid_open(true);
    crate::testing::settle(&app);
    // Library's Loupe once, so the lightbox's loupe is Library's.
    crate::testing::press(&app, "g");
    crate::testing::press(&app, "g");
    crate::testing::settle(&app);
    assert!(app.get_cull_mode() && app.get_grid_open());
    crate::testing::press(&app, Key::F6);
    assert!(app.get_strip_hidden(), "the grid's, away");
    crate::testing::press(&app, "l");
    crate::testing::press(&app, Key::Return);
    assert!(app.get_lightbox_loupe(), "the lightbox's loupe");
    crate::testing::press(&app, "d");
    crate::testing::settle(&app);
    assert_eq!(app.get_workspace(), "develop");
    assert!(!app.get_lightbox() && !app.get_grid_open(), "in Develop");
    assert!(!app.get_strip_hidden(), "Develop's own, showing");
    let kept = crate::panel::startup::remember(&app);
    assert!(kept.hide_grid_strip && !kept.hide_strip);
    crate::testing::press(&app, Key::F6);
    let kept = crate::panel::startup::remember(&app);
    assert!(
        kept.hide_grid_strip && kept.hide_strip,
        "F6 put Develop's away"
    );
}

/// What Tab put away of the strip goes with the strip: the grid's,
/// put away by Tab, comes back by Tab after a visit to the Loupe and
/// its own Tabs there.
#[test]
fn tab_brings_back_the_grids_strip_after_the_loupe() {
    use slint::platform::Key;
    let app = window(3);
    let (_state, _worker) = state_for(&app, folder(3));
    app.invoke_select(0);
    app.set_grid_open(true);
    crate::testing::settle(&app);
    assert!(!app.get_strip_hidden());
    crate::testing::press(&app, Key::Tab);
    assert!(app.get_strip_hidden(), "Tab puts the grid's away");
    crate::testing::press(&app, "g");
    crate::testing::settle(&app);
    assert!(!app.get_grid_open());
    assert!(!app.get_strip_hidden(), "the Loupe's own, showing");
    crate::testing::press(&app, Key::Tab);
    crate::testing::press(&app, Key::Tab);
    assert!(!app.get_strip_hidden(), "the Loupe's Tab, out and back");
    crate::testing::press(&app, "g");
    crate::testing::settle(&app);
    assert!(app.get_grid_open());
    assert!(app.get_strip_hidden(), "the grid's, as its Tab left it");
    crate::testing::press(&app, Key::Tab);
    crate::testing::press(&app, Key::Tab);
    assert!(!app.get_strip_hidden(), "Tab brings the grid's back");
}

#[test]
fn excluding_all_flags_or_labels_emits_no_empty_group_or_stray_dot() {
    let filter = Filter {
        not_flags: Flag::ALL.to_vec(),
        stars: Stars::AtLeast(3),
        ..Filter::default()
    };
    let (marks, criteria) = summary(&filter);
    assert_eq!(criteria, 1);
    assert_eq!(
        marks
            .iter()
            .map(|m| (m.kind.as_str(), m.value))
            .collect::<Vec<_>>(),
        vec![("stars", 3)]
    );

    let labels_out = Filter {
        not_labels: Label::ALL.to_vec(),
        ..Filter::default()
    };
    let (marks, criteria) = summary(&labels_out);
    assert_eq!(criteria, 0);
    assert!(marks.is_empty());
}

#[test]
fn queue_view_hides_strip_bar_marks_source_and_filter() {
    let app = window(3);
    app.window()
        .set_size(slint::LogicalSize::new(1500.0, 950.0));
    let (_state, _worker) = state_for(&app, folder(3));
    app.invoke_select(0);
    app.global::<StripMarks>().set_pointer_in(true);
    crate::testing::settle(&app);
    assert_eq!(crate::testing::count_id(&app, "StripBar::strip-source"), 1);
    assert!(width_of(&app, "StripBar::marks") > 0.0);

    app.set_frozen(true);
    crate::testing::settle(&app);
    assert_eq!(width_of(&app, "StripBar::strip-source"), 0.0);
    assert_eq!(crate::testing::count_id(&app, "StripBar::strip-filter"), 0);
    assert_eq!(width_of(&app, "StripBar::marks"), 0.0);
    assert_eq!(
        crate::testing::count_id(&app, "StripBar::strip-collapse"),
        1
    );
}

/// Library keeps the filmstrip and its bar under the grid: the grid
/// stops at the bar's top, the pointer over the strip still shows the
/// marks, and F6 and Tab put the strip away there as in the Loupe.
#[test]
fn the_filmstrip_and_its_bar_stay_under_librarys_grid() {
    use slint::platform::Key;
    let app = window(3);
    let (_state, _worker) = state_for(&app, folder(3));
    app.invoke_select(0);
    crate::testing::settle(&app);
    let (top, high) = (app.get_strip_area_top(), app.get_strip_area_high());
    assert!(high > 0.0);

    app.set_grid_open(true);
    crate::testing::settle(&app);
    assert_eq!(
        (app.get_strip_area_top(), app.get_strip_area_high()),
        (top, high),
        "the same strip and bar under the grid"
    );
    let (at, size) = crate::testing::by_id(&app, "App::strip-bar");
    assert!(size.height > 0.0, "the bar is drawn");
    let (sheet_at, sheet) = crate::testing::by_id(&app, "GridSheet::grid-sheet");
    let bottom = sheet_at.y + sheet.height;
    assert!(
        bottom <= at.y + 0.5,
        "the grid ends at the bar: {bottom} over {}",
        at.y
    );

    // Info beside the grid stops at the bar too.
    app.set_right_hidden(false);
    crate::testing::settle(&app);
    assert!(app.get_library_right());
    let (panel_at, panel) = crate::testing::by_id(&app, "App::library-right-view");
    assert!(
        panel_at.y + panel.height <= at.y + 0.5,
        "Info ends at the bar: {} over {}",
        panel_at.y + panel.height,
        at.y
    );

    crate::testing::press(&app, Key::F6);
    assert!(
        app.get_strip_hidden(),
        "F6 hides the filmstrip over the grid"
    );
    assert!(app.get_edge_b() > 0.0, "F6 leaves the bottom expand strip");
    assert_eq!(app.get_strip_area_high(), 0.0);
    crate::testing::press(&app, Key::F6);
    assert!(!app.get_strip_hidden());
    crate::testing::press(&app, Key::Tab);
    assert!(
        app.get_strip_hidden(),
        "Tab hides the filmstrip with the sidebars"
    );
    assert!(app.get_edge_b() > 0.0, "Tab leaves the bottom expand strip");
    crate::testing::press(&app, Key::Tab);
    assert!(!app.get_strip_hidden());

    app.set_grid_open(false);
    app.set_settings_open(true);
    crate::testing::settle(&app);
    assert_eq!(app.get_strip_area_high(), 0.0, "no marks under a sheet");
}
