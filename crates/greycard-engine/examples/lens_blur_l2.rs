//! The lens blur's CPU reference (`greycard_core::develop::lens_blur`,
//! stage L2) on real frames at full resolution: for each frame named,
//! the Depth model's disparity at its 504 px (as in `lens_blur_trial`),
//! brought to the full-resolution develop by the edge-aware upsample
//! (`greycard_core::develop::depth_edge`, stage S2), and the blur at
//! Amount 50 and 100, without Boost and at Boost 25, focused on what
//! fills the middle of the frame ([`focus_of`]), Focus range 0.1.
//!
//! ```text
//! GREYCARD_MODELS=~/.cache/greycard/models cargo run --release -p greycard-engine \
//!     --example lens_blur_l2 -- OUT_DIR FRAME...
//! ```
//!
//! The develop is the default edit's on the CPU, up to the patched
//! picture (the plan's place for the blur), without the lens database;
//! the finish is the export's, without its sharpen. Without the Depth
//! model in the store it says so and makes nothing; it fetches nothing.
//! Written to `OUT_DIR` per frame: `<stem>-picture.jpg` (no blur),
//! `<stem>-disparity.png` (S2, full resolution), `<stem>-alpha.png`
//! (the in-focus alpha), `<stem>-a<amount>-b<boost>.jpg`; and
//! `summary.txt`, the timings.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use greycard_ai::depth as da3;
use greycard_ai::{Provider, Store};
use greycard_core::develop::{depth_edge, lens_blur};
use greycard_core::image::WorkingImage;
use greycard_edit::Edit;
use greycard_engine::stages::{Keep, Purpose, Step, stages};
use greycard_engine::walk::{Buf, Input, Kept, NoHold, NoModels, plan, walk};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, frames) = args
        .split_first()
        .ok_or_else(|| anyhow!("usage: lens_blur_l2 OUT_DIR FRAME..."))?;
    let models = std::env::var_os("GREYCARD_MODELS")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("GREYCARD_MODELS names no store"))?;
    let store = Store::at(&models);
    if !store.have(&greycard_ai::DEPTH) {
        println!("the Depth model is not in {}: no trial", models.display());
        return Ok(());
    }
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out)?;
    let mut summary = format!(
        "lens blur L2, CPU, {} threads; times in seconds at full resolution\n",
        rayon::current_num_threads()
    );
    let mut session: Option<greycard_ai::Depth> = None;
    for frame in frames {
        let line =
            trial(Path::new(frame), &out, &store, &mut session).with_context(|| frame.clone())?;
        println!("{line}");
        writeln!(summary, "{line}")?;
    }
    std::fs::write(out.join("summary.txt"), summary)?;
    Ok(())
}

/// One frame's run; its summary line.
fn trial(
    path: &Path,
    out: &Path,
    store: &Store,
    session: &mut Option<greycard_ai::Depth>,
) -> Result<String> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let edit = Edit::default();

    // The depth, as the trial makes it.
    let developed = greycard_engine::reduced::develop_as(path, &edit, 0, None, &Purpose::ModelsSee)
        .map_err(|e| anyhow!("{e}"))?;
    let picture = greycard_engine::ai::preview(&developed.image, &edit, developed.kind);
    let size = da3::input_size(picture.width, picture.height);
    if session.as_ref().is_none_or(|s| !s.takes(size)) {
        *session = Some(greycard_ai::Depth::load(store, &[Provider::Cpu], size)?);
    }
    let q = session
        .as_mut()
        .expect("loaded")
        .raw(&picture)?
        .through_f16()
        .disparity();

    // The full-resolution develop to the patched picture.
    let started = Instant::now();
    let input = Input::Raw(std::sync::Arc::new(
        greycard_core::decode::decode_path_unmapped(path)?,
    ));
    let facts = input.facts(0);
    let purpose = Purpose::Export(Box::default());
    let mut steps = stages(&edit, &purpose, &facts, None);
    let cut = steps
        .steps
        .iter()
        .position(|s| matches!(s, Step::Keep(Keep::Patched)))
        .ok_or_else(|| anyhow!("no patched point in the list"))?;
    steps.steps.truncate(cut);
    steps.steps.retain(|s| !matches!(s, Step::Keep(_)));
    let places = plan(&steps, &purpose, false);
    let walked = walk(
        &steps,
        &places,
        &input,
        &mut Kept::new(),
        &mut NoModels,
        &mut None,
        &NoHold,
    )
    .map_err(|e| anyhow!("{e}"))?;
    let (clip, kind) = (walked.meta.clip_level, walked.meta.source);
    let Buf::Working(image) = walked.buf else {
        return Err(anyhow!("the walk ended off the CPU"));
    };
    let image: WorkingImage = (*image).clone();
    let developed_in = started.elapsed().as_secs_f64();
    let (w, h) = (image.width, image.height);

    let started = Instant::now();
    let full_q = depth_edge::disparity(
        &q.data,
        (q.width, q.height),
        &image,
        &depth_edge::EdgeParams::default(),
    )
    .ok_or_else(|| anyhow!("a misshapen disparity"))?;
    let upsampled = started.elapsed().as_secs_f64();

    let focus = lens_blur::Focus {
        disparity: focus_of(&q),
        range: RANGE,
    };
    let started = Instant::now();
    let prepared = lens_blur::prepare(&image, &full_q, None, &focus);
    let prepared_in = started.elapsed().as_secs_f64();

    save_grey(&out.join(format!("{stem}-disparity.png")), w, h, &full_q)?;
    save_grey(
        &out.join(format!("{stem}-alpha.png")),
        w,
        h,
        &(0..w * h).map(|i| prepared.alpha(i)).collect::<Vec<_>>(),
    )?;
    save_finished(
        &out.join(format!("{stem}-picture.jpg")),
        &image,
        &edit,
        clip,
        kind,
    )?;

    let mut blurs = String::new();
    for amount in [50.0f32, 100.0] {
        for boost in [0.0f32, 25.0] {
            let params = lens_blur::Blur {
                radius: lens_blur::radius(amount, w, h),
                boost: boost / 100.0,
                clip,
            };
            let started = Instant::now();
            let blurred = lens_blur::blur(&image, &prepared, &params, prepared.rect());
            let took = started.elapsed().as_secs_f64();
            write!(blurs, ", blur a{amount} b{boost} {took:.2}")?;
            save_finished(
                &out.join(format!("{stem}-a{amount}-b{boost}.jpg")),
                &blurred,
                &edit,
                clip,
                kind,
            )?;
        }
    }
    Ok(format!(
        "{stem}: {w}x{h} ({:.1} MP), depth {}x{}, focus q {:.2}, clip {clip:.3}; develop {developed_in:.2}, \
         S2 upsample {upsampled:.2}, prepare {prepared_in:.2}{blurs}",
        (w * h) as f64 / 1e6,
        q.width,
        q.height,
        focus.disparity,
    ))
}

/// The focus range: the plan's default Focus range of 10, read as a
/// relative defocus of 0.1.
const RANGE: f32 = 0.1;

/// This example's own focus rule, not the plan's (the AF point, then the
/// Subject's median depth, then the nearest tenth), which is L3's: the
/// subject taken as what fills the middle of the frame,
/// the disparity's median over its middle ninth. (The trial took the
/// 90th percentile of the middle third, the nearest thing there; with
/// a narrow range that put the focus on a foreground and left faces
/// out of it.)
fn focus_of(q: &greycard_ai::Mask) -> f32 {
    let mut middle: Vec<f32> = (q.height / 3..2 * q.height / 3)
        .flat_map(|y| (q.width / 3..2 * q.width / 3).map(move |x| (x, y)))
        .map(|(x, y)| q.at(x, y))
        .collect();
    middle.sort_by(f32::total_cmp);
    middle[(middle.len() - 1) / 2].max(1e-3)
}

/// `image` finished as an export finishes it (sRGB, no sharpen, no
/// dither) and written as a JPEG.
fn save_finished(
    path: &Path,
    image: &WorkingImage,
    edit: &Edit,
    clip: f32,
    kind: greycard_render::finish::Source,
) -> Result<()> {
    let settings = greycard_render::export::Settings {
        format: greycard_render::export::Format::Jpeg,
        long_edge: None,
        space: greycard_render::export::Space::Srgb.into(),
        sharpen: greycard_render::export::Sharpen::Off,
        dither: false,
        ..Default::default()
    };
    let rendered = greycard_render::export::render(
        image,
        edit,
        &greycard_edit_io::Stores::user(),
        (image.width as u32, image.height as u32),
        &settings,
        &greycard_render::finish::Learned::new(),
        clip,
        None,
        kind,
        None,
        None,
    );
    let greycard_render::export::Pixels::Eight(data) = rendered.pixels else {
        return Err(anyhow!("a JPEG render is eight bit"));
    };
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    image::codecs::jpeg::JpegEncoder::new_with_quality(file, 92).encode(
        &data,
        rendered.width,
        rendered.height,
        image::ExtendedColorType::Rgb8,
    )?;
    Ok(())
}

fn save_grey(path: &Path, w: usize, h: usize, v: &[f32]) -> Result<()> {
    let data = v
        .iter()
        .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect();
    image::GrayImage::from_raw(w as u32, h as u32, data)
        .ok_or_else(|| anyhow!("not whole rows"))?
        .save(path)?;
    Ok(())
}
