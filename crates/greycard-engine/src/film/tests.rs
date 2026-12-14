use super::*;

/// The pack the tests read: the directory `GREYCARD_FILM_DATA` names,
/// as greycard-film's own tests have it. None skips the test.
fn test_pack() -> Option<Arc<Pack>> {
    let Some(dir) = std::env::var_os(greycard_film::DATA_ENV) else {
        eprintln!("skipped: {} names no film pack", greycard_film::DATA_ENV);
        return None;
    };
    Some(Arc::new(
        Pack::open(std::path::Path::new(&dir)).expect("the film pack reads"),
    ))
}

/// A frame of every color the tests need: a ramp across, the hue
/// turning down, and a light in one corner, linear Rec.2020.
fn frame(w: usize, h: usize) -> WorkingImage {
    let mut img = WorkingImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let t = x as f32 / w as f32;
            let s = y as f32 / h as f32;
            let i = (y * w + x) * 3;
            img.data[i] = 0.02 + 0.5 * t * (1.0 - s);
            img.data[i + 1] = 0.02 + 0.4 * t;
            img.data[i + 2] = 0.02 + 0.5 * t * s;
            if x < 3 && y < 3 {
                img.data[i..i + 3].copy_from_slice(&[8.0, 7.0, 5.0]);
            }
        }
    }
    img
}

fn film(pack: &Pack) -> greycard_edit::Film {
    let negative = default_negative(pack).unwrap();
    greycard_edit::Film {
        enabled: true,
        paper: default_paper(pack, &negative).unwrap(),
        negative,
        ..Default::default()
    }
}

/// The stage's print is greycard-film's own render of the frame for
/// the same settings, to the bit: the CPU reference the stage is held
/// to.
#[test]
fn the_stage_prints_as_greycard_film_renders() {
    let Some(pack) = test_pack() else { return };
    let mut f = film(&pack);
    f.exposure = 0.5;
    let stage = stage_with(&pack, &f, 1.25).unwrap();
    // Tall enough for several bands at its coarse pitch.
    let img = frame(40, 700);
    let Applied::Printed(out) = apply_with(&pack, img.clone(), &stage, &|| false).unwrap() else {
        panic!("gave way unasked")
    };
    // Directly: the model built afresh with the same settings.
    let base = stage.print_stops + 0.5;
    let p = Params {
        exposure_ev: 1.25,
        print_exposure: 2f64.powf((base - 0.5) as f64),
        ..Params::new()
    };
    let profile = pack.profile(&stage.negative).unwrap();
    let sp = SpatialParams::for_film(profile, pixel_um(FORMAT_MM, 40, 700), SEED);
    let direct = Film::new(&pack, &stage.negative, &stage.paper, &p, &sp)
        .unwrap()
        .render(
            &Image {
                w: 40,
                h: 700,
                data: img.data.clone(),
            },
            PATH,
            3,
        );
    assert_eq!(out.data, direct.data);
    assert!(out.data.iter().all(|v| v.is_finite()));
    // And it printed: not the scene back.
    assert_ne!(out.data, img.data);
}

/// The grey match lands mid grey where our display curve puts it: a
/// flat 0.18 frame, at no exposure, prints at that luminance, the
/// grain and the halation off.
#[test]
fn a_grey_prints_at_our_display_grey() {
    let Some(pack) = test_pack() else { return };
    let mut f = film(&pack);
    f.grain = false;
    f.halation = false;
    let stage = stage_with(&pack, &f, 0.0).unwrap();
    let mut img = WorkingImage::new(16, 16);
    img.data.fill(0.18);
    let Applied::Printed(out) = apply_with(&pack, img, &stage, &|| false).unwrap() else {
        panic!()
    };
    let px = &out.data[(8 * 16 + 8) * 3..][..3];
    let y = 0.2627 * px[0] + 0.6780 * px[1] + 0.0593 * px[2];
    assert!(
        (y as f64 - exposure::GREYCARD_GREY_DISPLAY).abs() < 0.01,
        "{px:?}: {y}"
    );
}

/// A base recorded in the edit wins over the match this build would
/// make: an edit made under other defaults prints as it did. None
/// takes the match.
#[test]
fn a_recorded_base_wins_over_the_match() {
    let Some(pack) = test_pack() else { return };
    let mut f = film(&pack);
    let matched = base_for(&pack, &f.negative, &f.paper).unwrap();
    assert_eq!(stage_with(&pack, &f, 0.0).unwrap().print_stops, matched);
    f.base = Some(matched + 0.75);
    f.exposure = 0.25;
    let s = stage_with(&pack, &f, 0.0).unwrap();
    assert_eq!(s.print_stops, matched + 0.5);
    // The same base, found again, is the one kept.
    assert_eq!(base_for(&pack, &f.negative, &f.paper).unwrap(), matched);
}

/// A stock the pack lacks is no stage, with why; the edit keeps it.
#[test]
fn an_unknown_stock_is_no_stage() {
    let Some(pack) = test_pack() else { return };
    let mut f = film(&pack);
    f.paper = "agfa_signum".into();
    let why = stage_with(&pack, &f, 0.0).unwrap_err();
    assert!(why.contains("agfa_signum"), "{why}");
    f.paper = String::new();
    assert!(stage(&f, 0.0).is_none(), "not acting at all");
}

/// Asked to give way before it starts, the stage stops there.
#[test]
fn the_stage_gives_way_before_it_starts() {
    let Some(pack) = test_pack() else { return };
    let stage = stage_with(&pack, &film(&pack), 0.0).unwrap();
    let asked = std::cell::Cell::new(0);
    let give_way = || {
        asked.set(asked.get() + 1);
        true
    };
    let r = apply_with(&pack, frame(40, 70), &stage, &give_way).unwrap();
    assert!(matches!(r, Applied::GaveWay));
    assert_eq!(asked.get(), 1);
}

/// The menus: Pro 400H prints on Portra Endura, Portra 400 on its
/// target, and every negative offered is a negative.
#[test]
fn the_menus_and_their_defaults() {
    let Some(pack) = test_pack() else { return };
    let negs = negatives(&pack);
    assert!(negs.iter().any(|s| s.id == DEFAULT_NEGATIVE));
    assert!(negs.iter().all(|s| pack.profile(&s.id).unwrap().is_film()));
    assert!(
        papers(&pack)
            .iter()
            .all(|s| pack.profile(&s.id).unwrap().is_print())
    );
    assert_eq!(
        default_paper(&pack, PRO_400H).as_deref(),
        Some(DEFAULT_PAPER)
    );
    assert_eq!(
        default_paper(&pack, DEFAULT_NEGATIVE),
        pack.profile(DEFAULT_NEGATIVE).unwrap().target_print
    );
}
