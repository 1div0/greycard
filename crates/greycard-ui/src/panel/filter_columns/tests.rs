use super::*;

/// The columns kept are read by field, an unknown one passed over, at
/// most six, and none known is the first four.
#[test]
fn kept_columns_are_read_by_field() {
    let read = columns_from(&["iso".into(), "nonsense".into(), "camera".into()]);
    assert_eq!(read, [Facet::Iso, Facet::Camera]);
    assert_eq!(columns_from(&[]), FIRST);
    assert_eq!(columns_from(&["nonsense".into()]), FIRST);
    let many: Vec<String> = Facet::ALL.iter().map(|f| f.field().to_string()).collect();
    assert_eq!(columns_from(&many).len(), MOST);
}

#[test]
fn kept_filter_tabs_default_closed_and_ignore_unknown_names() {
    assert_eq!(tabs_from(&[]), (false, false, false));
    assert_eq!(tabs_from(&["nonsense".into()]), (false, false, false));
    assert_eq!(
        tabs_from(&["metadata".into(), "nonsense".into(), "text".into()]),
        (true, false, true)
    );
    assert_eq!(
        tabs_from(&["text".into(), "attribute".into(), "metadata".into()]),
        (true, true, true)
    );
}

#[test]
fn fresh_window_starts_with_all_filter_sections_closed() {
    crate::testing::backend();
    let app = crate::App::new().expect("app");
    assert!(!app.get_filter_text_open());
    assert!(!app.get_filter_attribute_open());
    assert!(!app.get_filter_metadata_open());
}

/// The grid's sections and the one-picture views' are kept apart
/// through the settings file and back on a new window; a file from
/// before the split gives the grid its sections and the Loupe none.
#[test]
fn both_sets_of_sections_round_trip_and_an_older_file_shuts_the_loupes() {
    crate::testing::backend();
    let app = crate::App::new().expect("app");
    app.set_filter_attribute_open(true);
    app.set_filter_metadata_open(true);
    app.set_loupe_text_open(true);
    let (grid, loupe) = tabs_open(&app);
    let settings = crate::settings::Settings {
        filter_tabs: grid,
        filter_tabs_loupe: loupe,
        ..Default::default()
    };
    let text = serde_json::to_string(&settings).unwrap();
    let read: crate::settings::Settings = serde_json::from_str(&text).unwrap();
    let again = crate::App::new().expect("app");
    show_tabs(&again, &read);
    let open = |app: &crate::App| {
        [
            app.get_filter_text_open(),
            app.get_filter_attribute_open(),
            app.get_filter_metadata_open(),
            app.get_loupe_text_open(),
            app.get_loupe_attribute_open(),
            app.get_loupe_metadata_open(),
        ]
    };
    assert_eq!(open(&again), open(&app), "both sets back as they were");
    assert_eq!(open(&again), [false, true, true, true, false, false]);
    let old: crate::settings::Settings =
        serde_json::from_str(r#"{"filter_tabs": ["text", "metadata"]}"#).unwrap();
    let fresh = crate::App::new().expect("app");
    fresh.set_loupe_metadata_open(true);
    show_tabs(&fresh, &old);
    assert_eq!(
        open(&fresh),
        [true, false, true, false, false, false],
        "the grid's from the file, the Loupe's shut"
    );
}
