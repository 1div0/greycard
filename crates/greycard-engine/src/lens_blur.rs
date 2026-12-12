//! The lens blur's stage (the lens blur plan's L3): the frame's depth
//! (§870) brought to the picture's size by `depth_edge` and handed to
//! core's reference (`develop::lens_blur`, §873) with the edit's
//! settings, the focus found on the frame where the edit leaves it
//! Auto. On a device its GPU twin (`greycard_gpu::Context::lens_blur_of`)
//! does the same from the same map, the upsample included
//! ([`apply_on_device`]); short of room, the walk steps down to the
//! CPU's ([`apply`]) by the card's memory policy (§851).
//!
//! **Auto focus.** The camera's AF point, where the file says where it
//! focused: the median disparity over its area. Else the nearest tenth
//! of the frame: the disparity nine in ten of the frame's ground lie
//! behind, sky left out. A Subject matte's median would come between
//! the two where that model's matte is at hand; it is not read yet (the
//! seam is [`focus_of`]'s `matte`).

use greycard_core::develop::depth_edge::{self, EdgeParams};
use greycard_core::develop::lens_blur as op;
use greycard_core::image::WorkingImage;

use std::sync::Arc;

use crate::stages::{DepthRef, LensBlurStage};

/// Below this a disparity is sky or as far as makes no odds, and no
/// Auto focus is taken there.
const SKY: f32 = 1e-3;

/// The share of the frame's ground nearer than an Auto focus that has
/// no AF point to go by.
const NEAREST: f32 = 0.1;

/// The most pixels the blur's own working planes are held for at once
/// (about 50 bytes a pixel): a frame past it is blurred by strips of
/// its width this many pixels high ([`op::blur_strips`]), the same
/// picture to the bit. Measured on a synthetic frame at Amount 100 and
/// Boost 0.5, 16 threads: at 100 MP the stage's peak fell from 11.8 GB
/// to 5.7 GB (the planes [`op::prepare`] makes for the whole frame are
/// the peak now) and its time from 9.7 s to 9.2 s; at 24 MP, from 2.9
/// GB to 1.9 GB in the same 2.4 s, so no frame is better whole.
const STRIP_PIXELS: usize = 12_000_000;

/// Where `stage` focuses, on the disparity, with the map `depth` it
/// reads: its own focus, else Auto ([`auto_focus`]).
pub fn focus_of(stage: &LensBlurStage, depth: &DepthRef) -> f32 {
    stage
        .options
        .focus
        .unwrap_or_else(|| auto_focus(&depth.map, depth.af))
}

/// The Auto focus on the low-resolution disparity `map`: the median
/// over the AF area `af` (fractions of the frame) where there is one and
/// it holds ground, else the nearest tenth of the ground; 1 (the near
/// plane) on a frame that is all sky.
pub fn auto_focus(map: &greycard_ai::Mask, af: Option<[f32; 4]>) -> f32 {
    if let Some(q) = af.and_then(|a| median_in(map, a)) {
        return q;
    }
    let mut ground: Vec<f32> = map
        .data
        .iter()
        .copied()
        .filter(|q| q.is_finite() && *q > SKY)
        .collect();
    if ground.is_empty() {
        return 1.0;
    }
    ground.sort_by(f32::total_cmp);
    let at = ((ground.len() - 1) as f32 * (1.0 - NEAREST)).round() as usize;
    ground[at]
}

/// The median disparity of `map` over the area `[x, y, w, h]` (fractions
/// of the frame), its ground alone: the texels whose middles lie in it,
/// or the one under its middle when none do. None where all of it is
/// sky.
pub fn median_in(map: &greycard_ai::Mask, [x, y, w, h]: [f32; 4]) -> Option<f32> {
    let (mw, mh) = (map.width, map.height);
    if mw == 0 || mh == 0 || ![x, y, w, h].iter().all(|v| v.is_finite()) {
        return None;
    }
    let mut inside = Vec::new();
    for ty in 0..mh {
        let cy = (ty as f32 + 0.5) / mh as f32;
        if cy < y || cy > y + h {
            continue;
        }
        for tx in 0..mw {
            let cx = (tx as f32 + 0.5) / mw as f32;
            if cx >= x && cx <= x + w {
                inside.push(map.data[ty * mw + tx]);
            }
        }
    }
    if inside.is_empty() {
        let tx = (((x + w / 2.0) * mw as f32) as usize).min(mw - 1);
        let ty = (((y + h / 2.0) * mh as f32) as usize).min(mh - 1);
        inside.push(map.data[ty * mw + tx]);
    }
    let mut ground: Vec<f32> = inside
        .into_iter()
        .filter(|q| q.is_finite() && *q > SKY)
        .collect();
    if ground.is_empty() {
        return None;
    }
    ground.sort_by(f32::total_cmp);
    Some(ground[ground.len() / 2])
}

/// The median disparity of `map` near the point `(x, y)` (fractions of
/// the frame): over a square a fiftieth of the frame's long side about
/// it. What Pick focus sets the Focus to.
pub fn focus_near(map: &greycard_ai::Mask, (x, y): (f32, f32)) -> Option<f32> {
    if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
        return None;
    }
    let long = map.width.max(map.height).max(1) as f32;
    let (hw, hh) = (
        0.01 * long / map.width.max(1) as f32,
        0.01 * long / map.height.max(1) as f32,
    );
    median_in(map, [x - hw, y - hh, 2.0 * hw, 2.0 * hh])
}

/// What lies in the focus `focus` on the low-resolution disparity
/// `map`, one value a texel, 0 to 255: the in-focus share the
/// reference gives it. What the window's Show focus paints.
pub fn in_focus(map: &greycard_ai::Mask, focus: &op::Focus) -> Vec<u8> {
    map.data
        .iter()
        .map(|&q| {
            let (a, ..) = op::parts(op::relative_coc(q, focus), 0.0);
            (a.clamp(0.0, 1.0) * 255.0).round() as u8
        })
        .collect()
}

/// The picture `image` blurred by `stage` with the depth it was given,
/// its Boost measured from `clip`; none where it has no depth or draws
/// nothing at this size (Amount 0 at a picture this small), and the
/// picture is left as it is.
pub fn apply(image: &WorkingImage, stage: &LensBlurStage, clip: f32) -> Option<WorkingImage> {
    let depth = stage.depth.as_ref()?;
    let (w, h) = (image.width, image.height);
    let blur = op::Blur {
        radius: op::radius(stage.options.amount, w, h),
        boost: stage.options.boost,
        clip,
    };
    if op::BINS.iter().all(|b| blur.radius * b.abs() < 0.5) {
        return None;
    }
    let started = std::time::Instant::now();
    let map = &depth.map;
    let q = depth_edge::disparity(
        &map.data,
        (map.width, map.height),
        image,
        &EdgeParams::default(),
    )?;
    if q.len() != w * h {
        return None;
    }
    let upsampled = started.elapsed().as_secs_f64();
    let focus = stage.options.focus_at(focus_of(stage, depth));
    // The Subject matte would go here, where its model is at hand and
    // the focus is on the subject; never fetched for this.
    let out = blurred(image, q, &focus, &blur, STRIP_PIXELS);
    tracing::info!(
        "lens blur {w}x{h}: focus {:.3}, radius {:.1} px; depth upsampled in {upsampled:.2} s, \
         blurred in {:.2} s",
        focus.disparity,
        blur.radius,
        started.elapsed().as_secs_f64() - upsampled
    );
    Some(out)
}

/// What the device's prepare made for a picture, kept between a
/// viewport's walks: an Amount or Boost drag resumes from the kept
/// picture before the blur, the very one, and blurs again from these
/// planes alone. 32 bytes a pixel on the card (the upload and the
/// planes), let go with what else the walk keeps there, and off a
/// discrete card once the picture rests ([`crate::walk::Kept::at_rest`]).
#[derive(Clone)]
pub(crate) struct Prepared {
    input: Arc<WorkingImage>,
    /// The map's key, and the focus's bits.
    key: (u64, u32, u32),
    image: Arc<greycard_gpu::Image>,
    planes: Arc<greycard_gpu::LensBlurPlanes>,
}

impl Prepared {
    /// The picture's size.
    pub(crate) fn size(&self) -> (usize, usize) {
        (self.input.width, self.input.height)
    }

    /// Whether these were made from `image`.
    pub(crate) fn made_from(&self, image: &Arc<WorkingImage>) -> bool {
        Arc::ptr_eq(&self.input, image)
    }

    /// The planes' address, for the tests of what an Amount move keeps.
    #[cfg(test)]
    pub(crate) fn planes_ptr(&self) -> usize {
        Arc::as_ptr(&self.planes) as usize
    }

    /// Whether `held` says a kept point holds the picture these were
    /// made from: once none does, a walk cannot resume at it.
    pub(crate) fn held_by(&self, held: &dyn Fn(&Arc<WorkingImage>) -> bool) -> bool {
        held(&self.input)
    }
}

/// [`apply`] on the device: the same picture as the reference's within
/// its twin's tolerance (`greycard-gpu`'s `tests/lens_blur.rs`), by
/// strips of the same size. `kept`, where given, holds what the prepare
/// made for the next walk, and is read first: a move of the Amount or
/// the Boost blurs again from it. Any error is the device's, for the
/// walk to step down by.
pub(crate) fn apply_on_device(
    ctx: &greycard_gpu::Context,
    image: &Arc<WorkingImage>,
    stage: &LensBlurStage,
    clip: f32,
    mut kept: Option<&mut Option<Prepared>>,
) -> greycard_gpu::Result<Option<WorkingImage>> {
    let Some(depth) = stage.depth.as_ref() else {
        return Ok(None);
    };
    let (w, h) = (image.width, image.height);
    let blur = op::Blur {
        radius: op::radius(stage.options.amount, w, h),
        boost: stage.options.boost,
        clip,
    };
    let map = &depth.map;
    if op::BINS.iter().all(|b| blur.radius * b.abs() < 0.5)
        || map.width == 0
        || map.height == 0
        || map.data.len() != map.width * map.height
    {
        return Ok(None);
    }
    // Too wide for its row sums, or held back for room: said before
    // anything is made on the card.
    ctx.lens_blur_fits(w, h)?;
    let started = std::time::Instant::now();
    let focus = stage.options.focus_at(focus_of(stage, depth));
    let key = (depth.key, focus.disparity.to_bits(), focus.range.to_bits());
    let held = kept
        .as_deref()
        .and_then(|k| k.as_ref())
        .filter(|k| k.made_from(image) && k.key == key)
        .cloned();
    let made = held.is_none();
    let prepared = match held {
        Some(p) => p,
        None => {
            // What an earlier focus made goes before this one's is made.
            if let Some(k) = kept.as_deref_mut() {
                *k = None;
            }
            let uploaded = Arc::new(ctx.upload(image)?);
            let planes = ctx.lens_blur_prepare(
                &uploaded,
                image,
                greycard_gpu::LensBlurDepth::Low {
                    q: &map.data,
                    size: (map.width, map.height),
                    params: EdgeParams::default(),
                },
                &focus,
            )?;
            Prepared {
                input: image.clone(),
                key,
                image: uploaded,
                planes: Arc::new(planes),
            }
        }
    };
    let prepare = started.elapsed().as_secs_f64();
    let rows = if w * h > STRIP_PIXELS {
        (STRIP_PIXELS / w.max(1)).max(1)
    } else {
        h
    };
    let out = ctx.lens_blur_apply(&prepared.image, &prepared.planes, &blur, rows)?;
    tracing::info!(
        "lens blur on the GPU {w}x{h}: focus {:.3}, radius {:.1} px; {} in {prepare:.2} s, \
         blurred in {:.2} s",
        focus.disparity,
        blur.radius,
        if made { "prepared" } else { "planes kept" },
        started.elapsed().as_secs_f64() - prepare
    );
    if let Some(k) = kept {
        *k = Some(prepared);
    }
    Ok(Some(out))
}

/// `image` blurred with its full-resolution disparity `q`, which is let
/// go once the planes are made from it: the core's `lens_blur`, by
/// strips of `strip` pixels on a frame past that ([`STRIP_PIXELS`]).
fn blurred(
    image: &WorkingImage,
    q: Vec<f32>,
    focus: &op::Focus,
    blur: &op::Blur,
    strip: usize,
) -> WorkingImage {
    let (w, h) = (image.width, image.height);
    let prepared = op::prepare(image, &q, None, focus);
    drop(q);
    if w * h > strip {
        op::blur_strips(image, &prepared, blur, (strip / w.max(1)).max(1))
    } else {
        op::blur(image, &prepared, blur, prepared.rect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(w: usize, h: usize, f: impl Fn(usize, usize) -> f32) -> greycard_ai::Mask {
        let mut data = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                data.push(f(x, y));
            }
        }
        greycard_ai::Mask::new(w, h, data)
    }

    /// Auto takes the AF area's median where it holds ground, else the
    /// nearest tenth of the ground, sky left out.
    #[test]
    fn auto_goes_by_the_af_point_then_the_nearest_tenth() {
        // Near on the left half, far on the right; the top row sky.
        let m = map(20, 10, |x, y| match (x, y) {
            (_, 0) => 0.0,
            (x, _) if x < 10 => 0.8,
            _ => 0.2,
        });
        assert_eq!(auto_focus(&m, Some([0.6, 0.4, 0.2, 0.2])), 0.2);
        assert_eq!(auto_focus(&m, Some([0.1, 0.4, 0.2, 0.2])), 0.8);
        // An AF area on the sky goes by the ground.
        assert_eq!(auto_focus(&m, Some([0.0, 0.0, 1.0, 0.05])), 0.8);
        assert_eq!(auto_focus(&m, None), 0.8);
        let sky = map(4, 4, |_, _| 0.0);
        assert_eq!(auto_focus(&sky, None), 1.0);
    }

    /// Pick focus reads the median about the point, and nothing off
    /// the frame.
    #[test]
    fn a_pick_reads_the_median_about_the_point() {
        let m = map(100, 50, |x, _| if x < 50 { 0.9 } else { 0.3 });
        assert_eq!(focus_near(&m, (0.2, 0.5)), Some(0.9));
        assert_eq!(focus_near(&m, (0.8, 0.5)), Some(0.3));
        assert_eq!(focus_near(&m, (1.2, 0.5)), None);
    }

    /// The in-focus share: whole at the focus, nothing far behind it.
    #[test]
    fn the_in_focus_share_is_whole_at_the_focus() {
        let m = greycard_ai::Mask::new(3, 1, vec![0.5, 0.52, 0.1]);
        let focus = op::Focus {
            disparity: 0.5,
            range: 0.1,
        };
        assert_eq!(in_focus(&m, &focus), vec![255, 255, 0]);
    }

    /// The stage's blur, by strips or whole, is the core's `lens_blur`
    /// to the bit: a frame past the strips' size (strips cut small here),
    /// and one under it; and a frame 1200 wide at Amount 60 to 100,
    /// whose wider bins (to 36 px) are gathered averaged down by steps
    /// of 2 and 3, in strips 37 rows high, a multiple of neither.
    #[test]
    fn by_strips_the_blur_is_the_whole_to_the_bit() {
        for (w, h, strip, amount) in [
            (300usize, 201usize, 9_000, 60.0),
            (300, 200, 60_000, 60.0),
            (1200, 160, 1200 * 37, 100.0),
        ] {
            let mut data = Vec::with_capacity(w * h * 3);
            for i in 0..w * h {
                let v = ((i * 2_654_435_761) % 1000) as f32 / 1000.0;
                data.extend_from_slice(&if v > 0.998 { [3.0; 3] } else { [v, 0.5, 0.2] });
            }
            let image = WorkingImage::from_data(w, h, data).unwrap();
            let q: Vec<f32> = (0..w * h)
                .map(|i| {
                    if i % w < w / 2 {
                        0.8
                    } else {
                        0.1 + 0.3 * (i / w) as f32 / h as f32
                    }
                })
                .collect();
            let focus = op::Focus {
                disparity: 0.8,
                range: 0.05,
            };
            let blur = op::Blur {
                radius: op::radius(amount, w, h),
                boost: 0.5,
                clip: 1.0,
            };
            assert!(w < 1200 || op::step_of(blur.radius * 2.0) == 3);
            let whole = op::lens_blur(&image, &q, None, &focus, &blur);
            let ours = blurred(&image, q, &focus, &blur, strip);
            assert!(
                ours.data
                    .iter()
                    .zip(&whole.data)
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{w}x{h}"
            );
        }
    }

    /// No depth, or no blur at the picture's size, leaves the picture.
    #[test]
    fn without_a_depth_the_picture_is_left() {
        let image = WorkingImage::from_data(8, 8, vec![0.5; 8 * 8 * 3]).unwrap();
        let mut stage = LensBlurStage {
            options: greycard_edit::lens_blur::Options {
                amount: 100.0,
                focus: None,
                range: 0.1,
                boost: 0.0,
            },
            depth: None,
        };
        assert!(apply(&image, &stage, 1.0).is_none());
        stage.depth = Some(DepthRef {
            key: 1,
            map: Arc::new(map(4, 4, |_, _| 0.5)),
            af: None,
        });
        // 1.5% of 8 px is under half a pixel at every bin.
        assert!(apply(&image, &stage, 1.0).is_none());
    }
}
