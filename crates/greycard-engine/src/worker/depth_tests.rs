//! How the frame's depth reaches a develop stage that reads it, proved
//! with the test's probe ([`crate::stages::DepthProbe`]): the window's
//! two rounds, a slider moved after, another frame, an export, the
//! reduced develop, and no model.

use super::*;
use crate::stages::{
    DEPTH_PROBE, DepthRef, Keep, Purpose, Stage, Step, Tap, needs, stages, wants_depth,
};
use crate::walk::{DepthRead, NoHold};
use greycard_ai::depth as da3;

/// A stand-in for the depth model: an answer at the model's size whose
/// depth grows down the frame and with the luma.
fn stand_in(rgb: &greycard_ai::Rgb8) -> da3::Raw {
    let (w, h) = da3::input_size(rgb.width, rgb.height);
    let luma = rgb.luma();
    da3::Raw {
        width: w,
        height: h,
        depth: (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let l = luma[(y * rgb.height / h) * rgb.width + x * rgb.width / w];
                1.0 + 4.0 * y as f32 / h as f32 + l
            })
            .collect(),
        sky: vec![0.0; w * h],
    }
}

/// An edit whose develop runs past the patched picture (the Detail
/// section on), with the probe in it or not.
fn edit(probe: bool) -> Edit {
    let mut edit = Edit::default();
    edit.detail.enabled = true;
    edit.detail.clarity = 0.3;
    if probe {
        edit.adjustments.push(greycard_edit::Adjustment {
            id: 9,
            name: DEPTH_PROBE.into(),
            ..Default::default()
        });
    }
    edit
}

/// Frames of our own writing, `width` by `height`, in a scratch folder.
fn dngs(what: &str, names: &[&str], width: usize, height: usize) -> (PathBuf, Vec<PathBuf>) {
    let dir = crate::testing::scratch_dir(what);
    let paths = names
        .iter()
        .map(|n| {
            let path = dir.join(n);
            crate::testing::linear_dng(&path, width, height, "Test", "Cam");
            path
        })
        .collect();
    (dir, paths)
}

fn ai_on(dir: &std::path::Path, model: bool) -> Ai {
    let mut ai = Ai::for_test_on_disk(greycard_ai::Store::at(dir.join("models")));
    if model {
        ai.depth_by_test = Some(stand_in);
    }
    ai
}

/// Where the probe sits in each list: past the patched picture and the
/// refined masks' picture, before the Detail section, in the window's,
/// an export's, and the reduced develop's, and in none of what the
/// models see or a prefetch's base; `needs` says so before the decode.
#[test]
fn the_probe_reads_the_depth_past_the_patched_picture() {
    let (dir, paths) = dngs("depth-stages", &["a.dng"], 96, 64);
    let (input, _) = open(&paths[0]).unwrap();
    let facts = input.walked().facts(0);
    let export = Purpose::Export(Box::default());
    for purpose in [Purpose::Viewport, export.clone(), Purpose::Reduced] {
        let steps = stages(&edit(true), &purpose, &facts, None);
        let at = |want: &dyn Fn(&Step) -> bool| steps.steps.iter().position(want);
        let probe = at(&|s| matches!(s, Step::Op(Stage::DepthProbe(None)))).expect("the probe");
        let patched = at(&|s| *s == Step::Keep(Keep::Patched)).unwrap();
        let detail = at(&|s| matches!(s, Step::Op(Stage::LocalContrast(_)))).unwrap();
        assert!(patched < probe && probe < detail, "{purpose:?}");
        assert!(steps.reads_depth() && needs(&edit(true), &purpose).depth);
        assert_eq!(steps.depth_readers(), ["depth probe"]);
        assert!(!stages(&edit(false), &purpose, &facts, None).reads_depth());
        assert!(!needs(&edit(false), &purpose).depth);
    }
    // After the refined masks' picture too, which is the patched one's.
    let mut refined = edit(true);
    refined.adjustments.push(greycard_edit::Adjustment {
        id: 1,
        mask: greycard_edit::mask::Mask {
            refine: 0.5,
            components: vec![greycard_edit::mask::Component::default()],
            ..Default::default()
        },
        ..Default::default()
    });
    assert!(greycard_render::refine::refines(&refined));
    let steps = stages(&refined, &Purpose::Viewport, &facts, None);
    let tap = steps
        .steps
        .iter()
        .position(|s| *s == Step::Tap(Tap::MaskPicture))
        .expect("the refined masks' picture");
    let probe = steps
        .steps
        .iter()
        .position(|s| matches!(s, Step::Op(Stage::DepthProbe(_))))
        .unwrap();
    assert!(tap < probe);
    for purpose in [Purpose::ModelsSee, Purpose::Prefetch] {
        assert!(!wants_depth(&edit(true), &purpose));
        assert!(!stages(&edit(true), &purpose, &facts, None).reads_depth());
    }
    // The map given makes the list another, by its key alone.
    let map = Arc::new(greycard_ai::Mask::new(2, 1, vec![1.0, 0.5]));
    let given = |key: u64| DepthRef {
        key,
        map: map.clone(),
    };
    let without = stages(&edit(true), &Purpose::Viewport, &facts, None);
    let mut with = without.clone();
    with.given_depth(Some(&given(7)));
    assert_ne!(with, without);
    let mut other = without.clone();
    other.given_depth(Some(&DepthRef {
        key: 7,
        map: Arc::new(greycard_ai::Mask::new(1, 1, vec![0.0])),
    }));
    assert_eq!(with, other, "by the key");
    other.given_depth(Some(&given(8)));
    assert_ne!(with, other);
    other.given_depth(None);
    assert_eq!(other, without);
    crate::testing::remove_dir_retry(&dir);
}

/// A walk without the map, then the same list given it: the second
/// walks again from the patched picture, the picture to the bit the
/// first's and the one without the probe (the probe changes nothing),
/// and what the probe read is carried with the picture, so a walk that
/// starts past it still says it.
#[test]
fn the_map_given_after_walks_again_from_the_patched_picture() {
    let (dir, paths) = dngs("depth-resume", &["a.dng"], 96, 64);
    let (input, _) = open(&paths[0]).unwrap();
    let facts = input.walked().facts(0);
    let walking = input.walked();
    let (mut steps, plan) = window_steps(&edit(true), &facts, None, false);
    let mut kept = crate::walk::Kept::new();
    let walk = |steps: &crate::stages::Steps, kept: &mut crate::walk::Kept| {
        crate::walk::walk(
            steps,
            &plan,
            &walking,
            kept,
            &mut crate::walk::NoModels,
            &mut None,
            &NoHold,
        )
        .unwrap()
    };
    let first = walk(&steps, &mut kept);
    assert_eq!(first.meta.depth, Some(DepthRead::Without));
    let given = DepthRef {
        key: 1,
        map: Arc::new(greycard_ai::Mask::new(4, 3, vec![0.5; 12])),
    };
    steps.given_depth(Some(&given));
    let second = walk(&steps, &mut kept);
    assert_eq!(second.from, Some(Keep::Patched));
    assert_eq!(second.meta.depth, Some(DepthRead::Given(given.clone())));
    let third = walk(&steps, &mut kept);
    assert_eq!(third.from, Some(Keep::Developed), "nothing to walk");
    assert_eq!(third.meta.depth, Some(DepthRead::Given(given)));
    let picture = |w: &crate::walk::Walked| match &w.buf {
        crate::walk::Buf::Working(image) => image.data.clone(),
        _ => panic!("on the CPU, in memory"),
    };
    let (plain_steps, plain_plan) = window_steps(&edit(false), &facts, None, false);
    let plain = crate::walk::walk(
        &plain_steps,
        &plain_plan,
        &walking,
        &mut crate::walk::Kept::new(),
        &mut crate::walk::NoModels,
        &mut None,
        &NoHold,
    )
    .unwrap();
    assert_eq!(plain.meta.depth, None);
    assert!(
        picture(&first) == picture(&plain),
        "the probe changes nothing"
    );
    assert!(picture(&second) == picture(&plain));
    crate::testing::remove_dir_retry(&dir);
}

/// The depth report of a develop's outcome.
fn depth_of(outcome: &Outcome) -> DepthReport {
    match outcome {
        Outcome::Developed { fills, .. } => fills.depth.clone(),
        Outcome::Failed { message, .. } => panic!("{message}"),
        _ => panic!("developed"),
    }
}

/// One round of the window's develop of `edit` on `input`.
fn round(
    input: &Input,
    edit: &Edit,
    generation: u64,
    held: &mut Option<FrameKept>,
    ai: &mut Ai,
    round: &mut Round,
) -> (Outcome, Arc<WorkingImage>) {
    let deliver: Deliver = Arc::new(|_| {});
    let (outcome, picture) = develop_round(
        input,
        edit,
        0,
        generation,
        held,
        ai,
        (None, None),
        &mut None,
        &deliver,
        round,
        &NoHold,
    );
    (outcome, picture.expect("a picture on the CPU"))
}

/// The window's rounds: the first picture without the map, said
/// pending, and the worker's round after it makes the map and walks
/// again, the base kept; a slider moved after reads the map kept, the
/// model not run again; another frame has none of the first's; and
/// the picture is the edit's without the probe throughout.
#[test]
fn the_windows_rounds_give_the_map_once() {
    let (dir, paths) = dngs("depth-window", &["a.dng", "b.dng"], 96, 64);
    let mut ai = ai_on(&dir, true);
    ai.forget(Some(paths[0].clone()));
    let (input, _) = open(&paths[0]).unwrap();
    let mut held = None;
    let (first, p1) = round(
        &input,
        &edit(true),
        1,
        &mut held,
        &mut ai,
        &mut Round::first(),
    );
    assert_eq!(depth_of(&first), DepthReport::Pending);
    assert_eq!(ai.depth_runs(), 0, "the first picture runs no model");
    let h = held.as_ref().unwrap();
    assert_eq!(h.meta.depth, Some(DepthRead::Without));
    let stamp = h.stamp;
    let mut first = first;
    assert!(
        super::engine::FillsDue::after(&mut first, &edit(true), 0, Round::first(), None, None)
            .is_some(),
        "a round is due"
    );
    // The worker's round: the map made, then the walk.
    super::depth::round(&mut ai, &edit(true), 0, &mut |_| {});
    assert_eq!(ai.depth_runs(), 1);
    let (second, p2) = round(
        &input,
        &edit(true),
        1,
        &mut held,
        &mut ai,
        &mut Round::next((0, 0)),
    );
    assert_eq!(depth_of(&second), DepthReport::Given);
    let want = ai.develop_depth_cached(&paths[0], &edit(true), 0).unwrap();
    let h = held.as_ref().unwrap();
    assert_eq!(h.meta.depth, Some(DepthRead::Given(want.clone())));
    assert_eq!(h.stamp, stamp, "the base kept");
    let mut second = second;
    assert!(
        super::engine::FillsDue::after(
            &mut second,
            &edit(true),
            0,
            Round::next((0, 0)),
            Some(0),
            None
        )
        .is_none(),
        "the rounds end"
    );
    assert!(p1.data == p2.data, "the probe changes nothing");
    let (_, plain) = round(
        &input,
        &edit(false),
        1,
        &mut None,
        &mut ai_on(&dir, false),
        &mut Round::first(),
    );
    assert!(plain.data == p1.data);
    // A slider moved: the map kept, no run.
    for (i, exposure) in [0.2, 0.4, 0.6].into_iter().enumerate() {
        let mut moved = edit(true);
        moved.light.exposure = exposure;
        let (o, _) = round(
            &input,
            &moved,
            2 + i as u64,
            &mut held,
            &mut ai,
            &mut Round::first(),
        );
        assert_eq!(depth_of(&o), DepthReport::Given);
    }
    assert_eq!(ai.depth_runs(), 1, "a drag never runs the model");
    // Another frame: not the first's map.
    ai.forget(Some(paths[1].clone()));
    let (other, _) = open(&paths[1]).unwrap();
    let mut held_b = None;
    let (o, _) = round(
        &other,
        &edit(true),
        9,
        &mut held_b,
        &mut ai,
        &mut Round::first(),
    );
    assert_eq!(depth_of(&o), DepthReport::Pending);
    assert_eq!(
        held_b.as_ref().unwrap().meta.depth,
        Some(DepthRead::Without)
    );
    super::depth::round(&mut ai, &edit(true), 0, &mut |_| {});
    let given_b = ai.develop_depth_cached(&paths[1], &edit(true), 0).unwrap();
    assert_ne!(given_b, want);
    crate::testing::remove_dir_retry(&dir);
}

/// Without the model the window's develop draws without what reads the
/// depth, says why in the Depth mask's words, and asks no round: no
/// model is run or fetched. A run that failed is said so too, and the
/// rounds end on it.
#[test]
fn without_the_model_the_window_draws_without_and_asks_no_round() {
    let (dir, paths) = dngs("depth-window-missing", &["a.dng"], 96, 64);
    let mut ai = ai_on(&dir, false);
    ai.forget(Some(paths[0].clone()));
    let (input, _) = open(&paths[0]).unwrap();
    let mut held = None;
    let (mut o, picture) = round(
        &input,
        &edit(true),
        1,
        &mut held,
        &mut ai,
        &mut Round::first(),
    );
    let DepthReport::Missing(why) = depth_of(&o) else {
        panic!("missing: {:?}", depth_of(&o));
    };
    assert!(
        why.contains("not downloaded") || greycard_ai::runtime::status().is_err(),
        "{why}"
    );
    assert_eq!(held.as_ref().unwrap().meta.depth, Some(DepthRead::Without));
    assert!(
        super::engine::FillsDue::after(&mut o, &edit(true), 0, Round::first(), None, None)
            .is_none()
    );
    // The worker's round, were one asked, fails and says so after.
    super::depth::round(&mut ai, &edit(true), 0, &mut |_| {});
    let (o, again) = round(
        &input,
        &edit(true),
        1,
        &mut held,
        &mut ai,
        &mut Round::next((0, 0)),
    );
    assert!(matches!(depth_of(&o), DepthReport::Missing(_)));
    assert!(picture.data == again.data);
    assert!(!dir.join("models").exists(), "nothing fetched");
    crate::testing::remove_dir_retry(&dir);
}

/// The worker's own loop: an open's first picture says the depth
/// pending, the round after it under the same generation has it; a
/// slider moved after has it at once with no round after; another
/// frame opened runs its own round. One answer kept for each frame.
#[test]
fn the_worker_makes_the_depth_after_the_first_picture() {
    let (dir, paths) = dngs("depth-worker", &["a.dng", "b.dng"], 96, 64);
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = Mutex::new(tx);
    let worker = Worker::new(move |o| match o {
        Outcome::Developed {
            generation, fills, ..
        } => tx.lock().unwrap().send((generation, fills.depth)).unwrap(),
        Outcome::Failed { message, .. } => panic!("{message}"),
        _ => {}
    });
    worker.models_by_test(greycard_ai::Store::at(dir.join("models")));
    worker.depth_by_test(stand_in);
    let open_of = |path: &std::path::Path, generation: u64| Job::Open {
        path: path.to_path_buf(),
        version: None,
        edit: edit(true),
        generation,
        seed_blend: false,
        turn: 0,
        stance_known: false,
        learned: Vec::new(),
    };
    let wait = std::time::Duration::from_secs(120);
    let next = || rx.recv_timeout(wait).expect("the worker says");
    worker.send(open_of(&paths[0], 1));
    assert_eq!(next(), (1, DepthReport::Pending));
    assert_eq!(next(), (1, DepthReport::Given));
    let mut moved = edit(true);
    moved.light.exposure = 0.5;
    worker.send(Job::Develop {
        edit: moved,
        generation: 2,
        turn: 0,
        of: None,
    });
    assert_eq!(next(), (2, DepthReport::Given));
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(800))
            .is_err(),
        "no round after a develop that had the map"
    );
    worker.send(open_of(&paths[1], 3));
    assert_eq!(next(), (3, DepthReport::Pending));
    assert_eq!(next(), (3, DepthReport::Given));
    worker.stop();
    let answers = std::fs::read_dir(dir.join("masks"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".answer.png"))
        .count();
    assert_eq!(answers, 2, "one answer a frame");
    crate::testing::remove_dir_retry(&dir);
}

/// An export makes the map before its walk and gives it to the stage;
/// without the model it is written without it and says so in what was
/// left out, nothing fetched.
#[test]
fn an_export_makes_the_depth_before_its_walk() {
    let (dir, paths) = dngs("depth-export", &["a.dng"], 96, 64);
    let (input, _) = open(&paths[0]).unwrap();
    let facts = input.walked().facts(0);
    let deliver: Deliver = Arc::new(|_| {});
    let settings = greycard_render::export::Settings::default();
    let export = |ai: &mut Ai| {
        ai.forget(Some(paths[0].clone()));
        super::export::walk_for_export(
            input.walked(),
            &edit(true),
            0,
            &mut WorkerModels::new(ai, None, &deliver, 0),
            None,
            &settings,
            &mut crate::walk::Kept::new(),
            &mut None,
        )
        .expect("the export's walk")
    };
    let mut ai = ai_on(&dir, true);
    let (image, _, left_out) = export(&mut ai);
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(ai.depth_runs(), 1, "made before the walk");
    let want = ai.develop_depth_cached(&paths[0], &edit(true), 0).unwrap();
    // The list the export walked had it: the same models' answer given.
    let purpose = Purpose::Export(Box::new(settings.clone()));
    let mut steps = stages(&edit(true), &purpose, &facts, None);
    let mut models = WorkerModels::new(&mut ai, None, &deliver, 0);
    models.edit = edit(true);
    assert_eq!(models.depth_for_export(&mut steps), None);
    assert!(
        steps
            .ops()
            .any(|s| matches!(s, Stage::DepthProbe(Some(d)) if *d == want))
    );
    drop(models);
    assert_eq!(ai.depth_runs(), 1, "read from then on");
    // No model: out without it, said.
    let mut bare = ai_on(&dir.join("bare"), false);
    let (without, _, left_out) = export(&mut bare);
    assert_eq!(left_out.len(), 1, "{left_out:?}");
    assert!(
        left_out[0].starts_with("the depth probe: the depth map: ")
            && left_out[0].ends_with("; written without it"),
        "{}",
        left_out[0]
    );
    assert!(image.data == without.data, "the probe changes nothing");
    assert!(!dir.join("bare").join("models").exists(), "nothing fetched");
    crate::testing::remove_dir_retry(&dir);
}

/// The reduced develop reads the map from the cache alone, before the
/// decode: none wanted without the probe; not cached, not kept (made
/// on the open, or once a model is fetched); cached, given, and the
/// picture as without the probe.
#[test]
fn the_reduced_develop_reads_the_depth_from_the_cache_alone() {
    let (dir, paths) = dngs("depth-reduced", &["a.dng"], 96, 64);
    let path = &paths[0];
    let mut bare = ai_on(&dir, false);
    assert!(matches!(
        crate::reduced::depth_ready(&mut bare, path, &edit(false), 0),
        Ok(None)
    ));
    assert!(matches!(
        crate::reduced::depth_ready(&mut bare, path, &edit(true), 0),
        Err(crate::reduced::Why::NoModel(_))
    ));
    let mut ai = ai_on(&dir, true);
    assert!(matches!(
        crate::reduced::depth_ready(&mut ai, path, &edit(true), 0),
        Err(crate::reduced::Why::OnOpen(_))
    ));
    assert_eq!(ai.depth_runs(), 0, "never run by the reduced develop");
    ai.develop_depth(path, &edit(true), 0).unwrap();
    let mut reader = ai_on(&dir, false);
    let depth = crate::reduced::depth_ready(&mut reader, path, &edit(true), 0)
        .unwrap()
        .expect("cached");
    let with =
        crate::reduced::develop_reading(path, &edit(true), 0, None, (None, Some(&depth)), &NoHold)
            .unwrap();
    let plain = crate::reduced::develop(path, &edit(false), 0, None).unwrap();
    assert!(with.image.data == plain.image.data);
    crate::testing::remove_dir_retry(&dir);
}

/// A round whose run the card is short of gives the card back and then
/// runs again; the second run, the card freed, makes the map.
#[test]
fn a_short_run_is_asked_again_after_the_give_back() {
    let (dir, paths) = dngs("depth-round-short", &["a.dng"], 96, 64);
    let mut ai = ai_on(&dir, true);
    ai.forget(Some(paths[0].clone()));
    ai.depth_short_by_test = 1;
    let mut said = Vec::new();
    let runs = std::cell::Cell::new(0);
    super::depth::round(&mut ai, &edit(true), 0, &mut |ai| {
        runs.set(ai.depth_runs());
        said.push("given back");
    });
    assert_eq!(said, ["given back"]);
    assert_eq!(runs.get(), 1, "the first run before the give-back");
    assert_eq!(ai.depth_runs(), 2, "and the second after it");
    assert!(ai.develop_depth_cached(&paths[0], &edit(true), 0).is_some());
    assert!(
        ai.take_short().is_none() && !ai.take_mask_short(),
        "the round's shorts taken"
    );
    crate::testing::remove_dir_retry(&dir);
}

/// A round short twice keeps the depth as failed: the next settle's
/// develop says it missing and asks no round, so the model is not
/// loaded twice again; a give-back that frees the card, or the frame
/// opened again, asks it again.
#[test]
fn a_twice_short_round_is_not_asked_again_on_the_next_settle() {
    let (dir, paths) = dngs("depth-round-twice", &["a.dng"], 96, 64);
    let mut ai = ai_on(&dir, true);
    ai.forget(Some(paths[0].clone()));
    let (input, _) = open(&paths[0]).unwrap();
    ai.depth_short_by_test = 2;
    let mut gave = 0;
    super::depth::round(&mut ai, &edit(true), 0, &mut |_| gave += 1);
    assert_eq!((gave, ai.depth_runs()), (1, 2));
    assert!(
        ai.develop_depth_missing(&paths[0], &edit(true), 0)
            .is_some()
    );
    let mut held = None;
    let mut moved = edit(true);
    moved.light.exposure = 0.3;
    let (mut o, _) = round(&input, &moved, 2, &mut held, &mut ai, &mut Round::first());
    assert!(matches!(depth_of(&o), DepthReport::Missing(_)));
    assert!(
        super::engine::FillsDue::after(&mut o, &moved, 0, Round::first(), None, None).is_none(),
        "no round on the settle"
    );
    assert_eq!(ai.depth_runs(), 2, "the model not loaded again");
    ai.depth_card_freed();
    assert_eq!(ai.develop_depth_missing(&paths[0], &edit(true), 0), None);
    ai.depth_stayed_short(&paths[0], &edit(true), 0, "short".into());
    ai.forget(Some(paths[0].clone()));
    assert_eq!(ai.develop_depth_missing(&paths[0], &edit(true), 0), None);
    crate::testing::remove_dir_retry(&dir);
}
