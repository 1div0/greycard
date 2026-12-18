//! Exports to an ICC profile loaded from a file: matrix profiles built
//! here with lcms, each conversion held to lcms's own transform from
//! the working space, the refusals, and the file's own bytes embedded
//! in every format.

use super::grey_tests::scratch;
use super::*;
use lcms2::{
    CIExyY, CIExyYTRIPLE, ColorSpaceSignature, Flags, Intent, Locale, MLU, PixelFormat, Profile,
    ProfileClassSignature, Tag, TagSignature, ToneCurve, Transform,
};
use std::path::PathBuf;
use std::sync::Arc;

fn point(x: f64, y: f64) -> CIExyY {
    CIExyY { x, y, Y: 1.0 }
}

/// Odd primaries, wider than Rec.2020's green and narrower in its red,
/// under a D50 white.
fn odd_primaries() -> CIExyYTRIPLE {
    CIExyYTRIPLE {
        Red: point(0.66, 0.32),
        Green: point(0.19, 0.76),
        Blue: point(0.14, 0.05),
    }
}

fn described(mut profile: Profile, words: &str) -> Vec<u8> {
    let mut description = MLU::new(1);
    description.set_text_ascii(words, Locale::none());
    profile.write_tag(TagSignature::ProfileDescriptionTag, Tag::MLU(&description));
    profile.icc().unwrap()
}

/// A version 4 matrix profile, D50 white, odd primaries, a different
/// gamma a channel (parametric curves).
fn gammas_profile() -> Vec<u8> {
    let curves = [1.8, 2.2, 2.6].map(|g| ToneCurve::new_parametric(1, &[g]).unwrap());
    let profile = Profile::new_rgb(
        &point(0.3457, 0.3585),
        &odd_primaries(),
        &[&curves[0], &curves[1], &curves[2]],
    )
    .unwrap();
    described(profile, "Odd gammas, D50")
}

/// A matrix profile under D65 with a sampled curve a channel, each
/// `entries` long and each its own shape: a toe, a plain power, and a
/// shoulder. Long enough, the profile is over a JPEG segment's 64 KB.
fn sampled_profile(entries: usize, words: &str) -> Vec<u8> {
    let table = |f: &dyn Fn(f64) -> f64| -> ToneCurve {
        let values: Vec<u16> = (0..entries)
            .map(|i| (f(i as f64 / (entries - 1) as f64) * 65535.0).round() as u16)
            .collect();
        ToneCurve::new_tabulated(&values)
    };
    let curves = [
        table(&|v: f64| {
            if v < 0.08 {
                v / 9.0
            } else {
                ((v + 0.1) / 1.1).powf(2.3)
            }
        }),
        table(&|v: f64| v.powf(2.0)),
        table(&|v: f64| v.powf(2.4) * 0.6 + v * 0.4),
    ];
    let profile = Profile::new_rgb(
        &point(0.3127, 0.3290),
        &CIExyYTRIPLE {
            Red: point(0.68, 0.31),
            Green: point(0.24, 0.70),
            Blue: point(0.15, 0.06),
        },
        &[&curves[0], &curves[1], &curves[2]],
    )
    .unwrap();
    described(profile, words)
}

/// The profile's colorants under a linear curve: the matrix half of
/// it, as lcms would make it, for the reference's clip in its cube.
fn linear_twin(icc: &[u8]) -> Profile {
    let loaded = Profile::new_icc(icc).unwrap();
    let mut twin = Profile::new_placeholder();
    twin.set_version(4.3);
    twin.set_device_class(ProfileClassSignature::DisplayClass);
    twin.set_color_space(ColorSpaceSignature::RgbData);
    twin.set_pcs(ColorSpaceSignature::XYZData);
    let linear = ToneCurve::new(1.0);
    let d50 = lcms2::CIEXYZ {
        X: 0.9642,
        Y: 1.0,
        Z: 0.8249,
    };
    twin.write_tag(TagSignature::MediaWhitePointTag, Tag::CIEXYZ(&d50));
    for sig in [
        TagSignature::RedColorantTag,
        TagSignature::GreenColorantTag,
        TagSignature::BlueColorantTag,
    ] {
        let Tag::CIEXYZ(xyz) = loaded.read_tag(sig) else {
            panic!("no {sig:?}")
        };
        let xyz = *xyz;
        assert!(twin.write_tag(sig, Tag::CIEXYZ(&xyz)));
    }
    for sig in [
        TagSignature::RedTRCTag,
        TagSignature::GreenTRCTag,
        TagSignature::BlueTRCTag,
    ] {
        assert!(twin.write_tag(sig, Tag::ToneCurve(&linear)));
    }
    Profile::new_icc(&twin.icc().unwrap()).unwrap()
}

/// The working space as lcms builds it: Rec.2020's primaries and D65,
/// linear.
fn working_profile() -> Profile {
    let s = WORKING_SPACE;
    let linear = ToneCurve::new(1.0);
    Profile::new_rgb(
        &point(s.white.x, s.white.y),
        &CIExyYTRIPLE {
            Red: point(s.red.x, s.red.y),
            Green: point(s.green.x, s.green.y),
            Blue: point(s.blue.x, s.blue.y),
        },
        &[&linear, &linear, &linear],
    )
    .unwrap()
}

fn transform(from: &Profile, to: &Profile) -> Transform<[f32; 3], [f32; 3]> {
    // Relative colorimetric, no black point compensation, nothing
    // optimized away: lcms's own arithmetic.
    Transform::new_flags(
        from,
        PixelFormat::RGB_FLT,
        to,
        PixelFormat::RGB_FLT,
        Intent::RelativeColorimetric,
        Flags::NO_OPTIMIZE,
    )
    .unwrap()
}

/// A spread of working-space colors: a grid over and past the cube,
/// saturated lights out of any gamut, and near-black values.
fn spread() -> Vec<[f32; 3]> {
    let steps = [-0.1f32, 0.0, 0.02, 0.1, 0.3, 0.55, 0.8, 1.0, 1.2];
    let mut colors = Vec::new();
    for &r in &steps {
        for &g in &steps {
            for &b in &steps {
                colors.push([r, g, b]);
            }
        }
    }
    for v in [1e-6f32, 1e-5, 5e-5, 1e-4, 5e-4, 1e-3, 3e-3] {
        colors.push([v; 3]);
        colors.push([v, 0.5 * v, 0.2 * v]);
        colors.push([0.1 * v, v, 0.3 * v]);
    }
    colors
}

/// Our encode of a working color into the file: the profile's matrix,
/// the cube's clip (where the gamut op leaves a color already inside
/// it), the finish's sRGB curve, and the profile's own curves.
fn ours(p: &FileProfile, c: [f32; 3]) -> [f32; 3] {
    let m = p.matrix();
    let lin = [0, 1, 2].map(|r| (m[r][0] * c[0] + m[r][1] * c[1] + m[r][2] * c[2]).clamp(0.0, 1.0));
    [0, 1, 2].map(|k| p.recode(k, finish::encode(lin[k])))
}

/// The worst difference, in 16-bit levels, between our encode and
/// lcms's over the spread: lcms through the profile's linear twin, the
/// clip in its cube, then on to the profile; and, for the colors
/// inside the gamut, lcms's one transform straight to the profile.
fn worst_against_lcms(icc: &[u8], name: &str) -> Worst {
    let p = FileProfile::from_bytes(Path::new("test.icc"), icc.to_vec()).unwrap();
    let loaded = Profile::new_icc(icc).unwrap();
    let twin = linear_twin(icc);
    let working = working_profile();
    let (to_twin, twin_to, straight) = (
        transform(&working, &twin),
        transform(&twin, &loaded),
        transform(&working, &loaded),
    );
    let colors = spread();
    let mut lin = vec![[0f32; 3]; colors.len()];
    to_twin.transform_pixels(&colors, &mut lin);
    let clipped: Vec<[f32; 3]> = lin.iter().map(|c| c.map(|v| v.clamp(0.0, 1.0))).collect();
    let mut want = vec![[0f32; 3]; colors.len()];
    twin_to.transform_pixels(&clipped, &mut want);
    let mut direct = vec![[0f32; 3]; colors.len()];
    straight.transform_pixels(&colors, &mut direct);
    // Ours read back through lcms's forward curves: the light each
    // value is, against the clipped light it was made for.
    let got: Vec<[f32; 3]> = colors.iter().map(|c| ours(&p, *c)).collect();
    let mut back = vec![[0f32; 3]; colors.len()];
    let from_loaded = transform(&loaded, &twin);
    from_loaded.transform_pixels(&got, &mut back);
    // And lcms's own values read back alike, for scale.
    let mut own = vec![[0f32; 3]; colors.len()];
    let lcms_values: Vec<[f32; 3]> = want.iter().map(|c| c.map(|v| v.clamp(0.0, 1.0))).collect();
    from_loaded.transform_pixels(&lcms_values, &mut own);
    let mut worst = Worst::default();
    for (i, c) in colors.iter().enumerate() {
        let inside = lin[i].iter().all(|v| (0.0..=1.0).contains(v));
        for k in 0..3 {
            let off = (got[i][k] - want[i][k].clamp(0.0, 1.0)).abs() * 65535.0;
            let direct = (got[i][k] - direct[i][k].clamp(0.0, 1.0)).abs() * 65535.0;
            let off = if inside { off.max(direct) } else { off };
            let at = (off, *c);
            if off > worst.all.0 {
                worst.all = at;
            }
            if clipped[i][k] >= SHADOW && off > worst.lit.0 {
                worst.lit = at;
            }
            let light = (back[i][k] - clipped[i][k]).abs() / clipped[i][k].max(SHADOW);
            if light > worst.light.0 {
                worst.light = (light, *c);
            }
            let theirs = (own[i][k] - clipped[i][k]).abs() / clipped[i][k].max(SHADOW);
            worst.lcms_light = worst.lcms_light.max(theirs);
        }
    }
    eprintln!(
        "{name}: against lcms, worst {:.3} 16-bit levels at {:?}; {:.3} at a light \
         of 1/256 or more, at {:?}; read back through lcms's curves, worst {:.2e} \
         of the light (or of 1/256 under it), at {:?}, where lcms's own values read \
         back at {:.2e}",
        worst.all.0,
        worst.all.1,
        worst.lit.0,
        worst.lit.1,
        worst.light.0,
        worst.light.1,
        worst.lcms_light
    );
    worst
}

/// The light under which lcms's own inverse of a sampled curve, a
/// table of 4096 even steps, is coarse: a power curve's slope at black
/// is steeper than its first step can follow.
const SHADOW: f32 = 1.0 / 256.0;

/// The worst of [`worst_against_lcms`]: against lcms anywhere, and at a
/// light of [`SHADOW`] or more, in 16-bit levels, with the color; and
/// lcms's forward curves' reading of ours against the light asked for,
/// relative.
#[derive(Default)]
struct Worst {
    all: (f32, [f32; 3]),
    lit: (f32, [f32; 3]),
    light: (f32, [f32; 3]),
    lcms_light: f32,
}

/// A D50 matrix profile of odd primaries and a gamma a channel is
/// converted to as lcms converts to it, in and out of its gamut and
/// near black, to well under a 16-bit level.
#[test]
fn a_gamma_profile_converts_as_lcms_does() {
    let worst = worst_against_lcms(&gammas_profile(), "gammas");
    assert!(worst.all.0 < 0.5, "{}", worst.all.0);
    assert!(worst.light.0 < 1e-3, "{}", worst.light.0);
}

/// Sampled curves, each its own shape, converted as lcms converts to
/// them where there is light, and read back by lcms's own forward
/// curves nearer the light asked for than lcms's own values are. lcms
/// inverts a sampled curve by a table of 4096 even steps, which a
/// square root's slope near black outruns, where we halve on the
/// curve itself: in the deepest shadow the two part by many levels,
/// and the curve takes our side.
#[test]
fn a_sampled_profile_converts_as_lcms_does() {
    let worst = worst_against_lcms(&sampled_profile(1024, "Sampled"), "sampled");
    assert!(worst.lit.0 < 8.0, "{}", worst.lit.0);
    assert!(worst.light.0 < 1e-2, "{}", worst.light.0);
    assert!(
        worst.light.0 <= worst.lcms_light,
        "{} {}",
        worst.light.0,
        worst.lcms_light
    );
}

/// White, grey, and black are neutral in the profile, its white the
/// cube's corner whatever its own white point.
#[test]
fn the_working_white_is_the_profiles_white() {
    for icc in [gammas_profile(), sampled_profile(256, "Sampled")] {
        let p = FileProfile::from_bytes(Path::new("t.icc"), icc).unwrap();
        for row in p.matrix() {
            let sum: f32 = row.iter().sum();
            assert!((sum - 1.0).abs() < 2e-4, "{:?}", p.matrix());
        }
        let white = ours(&p, [1.0; 3]);
        assert!(white.iter().all(|v| (v - 1.0).abs() < 1e-5), "{white:?}");
        assert_eq!(ours(&p, [0.0; 3]), [0.0; 3]);
    }
}

/// Our own version 2 profiles, loaded as files, export as their spaces
/// do: the same matrix, and the same values to a 16-bit level, through
/// a D65 white (Adobe RGB, a gamma) and a D50 one (ProPhoto RGB).
/// Display P3's matrix too; its file holds the sRGB curve as a table of
/// 1024 16-bit values of light, coarser in the shadows than the curve
/// its export encodes, so its values are the file's and not compared.
#[test]
fn our_own_profiles_loaded_from_files_export_as_their_spaces() {
    for space in [Space::AdobeRgb, Space::ProPhotoRgb, Space::DisplayP3] {
        let p = FileProfile::from_bytes(Path::new("own.icc"), space.icc().unwrap()).unwrap();
        for (got, want) in p
            .matrix()
            .iter()
            .flatten()
            .zip(space.matrix().iter().flatten())
        {
            assert!((got - want).abs() < 2e-4, "{space:?}: {:?}", p.matrix());
        }
        if space == Space::DisplayP3 {
            continue;
        }
        let mut worst = 0f32;
        for i in 0..=1000 {
            let v = i as f32 / 1000.0;
            for k in 0..3 {
                worst = worst.max((p.recode(k, v) - space.recode(v)).abs() * 65535.0);
            }
        }
        eprintln!("{space:?} from its file: worst {worst:.3} 16-bit levels");
        assert!(worst < 1.0, "{space:?}: {worst}");
    }
}

/// A file of `bytes` in a scratch folder of `dir`'s.
fn file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn refusal(bytes: Vec<u8>) -> Refused {
    FileProfile::from_bytes(Path::new("t.icc"), bytes).unwrap_err()
}

/// A table profile, a CMYK one, a grey one, a printer's, a link, a
/// curve that falls, and bytes that are no profile are each refused
/// with their reason.
#[test]
fn what_is_not_an_rgb_matrix_profile_is_refused() {
    // The gamma profile with an A2B0 table beside its matrix: lcms
    // would read the table, so it is refused.
    let mut tabled = Profile::new_icc(&gammas_profile()).unwrap();
    let lut = lcms2::Pipeline::new(3, 3).unwrap();
    assert!(tabled.write_tag(TagSignature::AToB0Tag, Tag::Pipeline(&lut)));
    assert_eq!(refusal(tabled.icc().unwrap()), Refused::Tables);
    let cmyk = Profile::ink_limiting(ColorSpaceSignature::CmykData, 300.0).unwrap();
    assert_eq!(refusal(cmyk.icc().unwrap()), Refused::NotRgb("CMYK".into()));
    let grey = Profile::new_gray(&point(0.3457, 0.3585), &ToneCurve::new(2.2)).unwrap();
    assert_eq!(refusal(grey.icc().unwrap()), Refused::NotRgb("grey".into()));
    let mut printer = Profile::new_icc(&gammas_profile()).unwrap();
    printer.set_device_class(ProfileClassSignature::OutputClass);
    assert_eq!(
        refusal(printer.icc().unwrap()),
        Refused::Class("printer".into())
    );
    // A curve that turns back.
    let falls: Vec<u16> = (0..64u32)
        .map(|i| {
            if i < 40 {
                i * 1000
            } else {
                40000 - (i - 40) * 500
            }
        })
        .map(|v| v as u16)
        .collect();
    let falls = ToneCurve::new_tabulated(&falls);
    let rises = ToneCurve::new(2.2);
    let bad = Profile::new_rgb(
        &point(0.3127, 0.3290),
        &odd_primaries(),
        &[&rises, &falls, &rises],
    )
    .unwrap();
    assert_eq!(refusal(bad.icc().unwrap()), Refused::Curve("green"));
    assert_eq!(
        refusal(b"not a profile at all".to_vec()),
        Refused::NotAProfile
    );
    assert_eq!(refusal(Vec::new()), Refused::NotAProfile);
    // Each says why in words.
    for r in [
        Refused::Tables,
        Refused::NotRgb("CMYK".into()),
        Refused::Class("printer".into()),
        Refused::Curve("green"),
    ] {
        assert!(r.to_string().len() > 10, "{r}");
    }
}

/// A file over the cap is refused before it is read, a missing one
/// with the system's words, and either is a sheet's unusable output,
/// which the export refuses and writes nothing for.
#[test]
fn a_file_too_large_or_gone_is_refused_and_writes_nothing() {
    let dir = scratch("profile-refused");
    let big = dir.join("huge.icc");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(file_profile::MAX_BYTES + 1)
        .unwrap();
    assert_eq!(
        FileProfile::load(&big).unwrap_err(),
        Refused::TooLarge(file_profile::MAX_BYTES + 1)
    );
    let gone = dir.join("gone.icc");
    assert!(matches!(
        FileProfile::load(&gone).unwrap_err(),
        Refused::Unreadable(_)
    ));
    let output = Output::from_key(&gone.to_string_lossy()).unwrap();
    assert!(matches!(output, Output::Unusable { .. }), "{output:?}");
    assert!(output.check().is_err());
    // A name that is neither a space nor a profile's path is nothing.
    assert_eq!(Output::from_key("Dot Gain 20%"), None);
    // Without the profile embedded, so the refusal is the space's
    // own and not the embedding's.
    let settings = Settings {
        space: output,
        format: Format::Png,
        embed_profile: false,
        ..Settings::default()
    };
    let rendered = Rendered {
        width: 1,
        height: 1,
        pixels: Pixels::Eight(vec![1, 2, 3]),
        picture: None,
    };
    let path = dir.join("out.png");
    let err = write(&rendered, &settings, &path, None, &Origin::default()).unwrap_err();
    assert!(format!("{err:#}").contains("gone.icc"), "{err:#}");
    assert!(!path.exists());
    crate::testing::remove_dir_retry(&dir);
}

/// The description is for a label: control characters out, a long one
/// cut, and the file's name where it has none.
#[test]
fn the_description_is_cleaned_and_cut() {
    let long = format!("Paper\tone\u{7}{}", "x".repeat(200));
    let icc = described(Profile::new_icc(&gammas_profile()).unwrap(), &long);
    let p = FileProfile::from_bytes(Path::new("/p/paper.icc"), icc).unwrap();
    let shown = p.description();
    assert!(shown.starts_with("Paper one x"), "{shown}");
    assert!(!shown.chars().any(char::is_control), "{shown}");
    assert_eq!(shown.chars().count(), 64);
    assert!(shown.ends_with('\u{2026}'));
    let icc = described(Profile::new_icc(&gammas_profile()).unwrap(), " \n ");
    let p = FileProfile::from_bytes(Path::new("/p/plain.icm"), icc).unwrap();
    assert_eq!(p.description(), "plain.icm");
}

/// A profile read once is the one read again until the file changes.
#[test]
fn a_profile_is_read_again_only_when_its_file_changes() {
    let dir = scratch("profile-cache");
    let path = file(&dir, "a.icc", &gammas_profile());
    let first = FileProfile::load(&path).unwrap();
    assert!(Arc::ptr_eq(&first, &FileProfile::load(&path).unwrap()));
    std::fs::write(&path, sampled_profile(300, "Changed")).unwrap();
    let again = FileProfile::load(&path).unwrap();
    assert_eq!(again.description(), "Changed");
    crate::testing::remove_dir_retry(&dir);
}

/// Every format embeds the profile file byte for byte, a profile over
/// a JPEG segment's 64 KB among them, and our reader takes each file
/// back through it to the colors the sRGB file of the same picture
/// holds: within the 16-bit TIFF's rounding and the 8-bit files'
/// coarser steps.
#[test]
fn every_format_embeds_the_file_and_reads_back() {
    let dir = scratch("profile-files");
    let big = sampled_profile(12000, "Sampled, large");
    assert!(big.len() > 70_000, "{}", big.len());
    let from_srgb = RgbSpace::SRGB
        .to_space_matrix(&WORKING_SPACE, CAT)
        .unwrap()
        .rows
        .map(|r| r.map(|v| v as f32));
    // Ramps of colors well inside sRGB, where its gamut op leaves them,
    // in the working space.
    let picture = |w: usize, h: usize| {
        let mut image = WorkingImage::new(w, h);
        for (i, px) in image.data.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let t = (i % w) as f32 / (w - 1) as f32;
            let srgb = [[0.05 + 0.4 * t, 0.12, 0.08], [0.1, 0.06 + 0.25 * t, 0.2]][(i / w) % 2];
            *px = greycard_core::color::apply3(&from_srgb, srgb);
        }
        image
    };
    let edit = greycard_edit::Edit::default();
    for (name, icc, description, (w, h)) in [
        ("gammas.icc", gammas_profile(), "Odd gammas, D50", (128, 32)),
        ("large.icc", big, "Sampled, large", (128, 32)),
    ] {
        let image = picture(w, h);
        let path = file(&dir, name, &icc);
        let output = Output::from_key(&path.to_string_lossy()).unwrap();
        assert_eq!(output.name(), description);
        let read = |space: Output, format: Format| {
            let settings = Settings {
                format,
                space: space.clone(),
                quality: 100,
                ..Settings::default()
            };
            let rendered = render(
                &image,
                &edit,
                &greycard_edit::NoStores,
                (w as u32, h as u32),
                &settings,
                &Default::default(),
                1.0,
                None,
                finish::Source::SCENE,
                None,
                None,
            );
            let out = dir.join(format!(
                "{name}-{}.{}",
                space.space().is_some(),
                format.extension()
            ));
            write(&rendered, &settings, &out, None, &Origin::default()).unwrap();
            let want = space.icc().unwrap();
            if matches!(format, Format::Tiff | Format::Tiff8) {
                let bytes = std::fs::read(&out).unwrap();
                assert!(bytes.windows(want.len()).any(|b| b == want), "{name}");
            } else {
                let mut decoder = image::ImageReader::open(&out)
                    .unwrap()
                    .into_decoder()
                    .unwrap();
                let icc = image::ImageDecoder::icc_profile(&mut decoder).unwrap();
                assert!(icc == Some(want), "{name} {format:?}: not the file's bytes");
            }
            greycard_core::picture::decode_picture_path(&out).unwrap()
        };
        for (format, within) in [
            (Format::Tiff, 3e-4),
            (Format::Png, 1e-2),
            (Format::Tiff8, 1e-2),
            (Format::WebP, 1e-2),
            (Format::Jpeg, 2.5e-2),
        ] {
            let loaded = read(output.clone(), format);
            let srgb = read(Space::Srgb.into(), format);
            assert_eq!(loaded.space, description, "{format:?}");
            let worst = loaded
                .image
                .data
                .iter()
                .zip(&srgb.image.data)
                .map(|(a, b)| (a - b).abs())
                .fold(0f32, f32::max);
            eprintln!("{name} {format:?}: read back against sRGB, worst {worst:e}");
            assert!(worst < within, "{name} {format:?}: {worst}");
        }
    }
    crate::testing::remove_dir_retry(&dir);
}

/// A profile from a file is written with the switch off too: the file
/// is in its space, which no viewer could guess.
#[test]
fn a_file_profile_is_embedded_with_the_switch_off() {
    let dir = scratch("profile-file-off");
    let icc = gammas_profile();
    let path = file(&dir, "gammas.icc", &icc);
    let output = Output::from_key(&path.to_string_lossy()).unwrap();
    let (w, h) = (8usize, 6usize);
    let image = WorkingImage {
        width: w,
        height: h,
        data: vec![0.2; w * h * 3],
    };
    for format in Format::ALL {
        let settings = Settings {
            format,
            space: output.clone(),
            embed_profile: false,
            ..Settings::default()
        };
        assert!(settings.embeds_profile(), "{format:?}");
        let rendered = render(
            &image,
            &greycard_edit::Edit::default(),
            &greycard_edit::NoStores,
            (w as u32, h as u32),
            &settings,
            &Default::default(),
            1.0,
            None,
            finish::Source::SCENE,
            None,
            None,
        );
        let out = dir.join(format!("off.{}", format.extension()));
        write(&rendered, &settings, &out, None, &Origin::default()).unwrap();
        assert_eq!(
            super::tests::embedded(&out, format, &icc),
            Some(icc.clone()),
            "{format:?}"
        );
    }
    crate::testing::remove_dir_retry(&dir);
}

/// A neutral border in a profile whose channels have their own curves
/// is neutral light: each channel its own curve's value for the level.
#[test]
fn a_border_takes_each_channels_curve() {
    let p =
        Arc::new(FileProfile::from_bytes(Path::new("t.icc"), sampled_profile(1024, "S")).unwrap());
    let settings = Settings {
        format: Format::Tiff,
        space: Output::File(p.clone()),
        border: Some(crate::border::Border {
            width: 0.25,
            color: crate::border::Color::LightGrey,
        }),
        ..Settings::default()
    };
    let mut rendered = Rendered {
        width: 4,
        height: 4,
        pixels: Pixels::Sixteen(vec![0; 48]),
        picture: None,
    };
    border(&mut rendered, &settings);
    let Pixels::Sixteen(px) = &rendered.pixels else {
        unreachable!()
    };
    let level = 0.8;
    let want = [0, 1, 2].map(|k| (p.recode(k, level) * 65535.0).round() as u16);
    assert_eq!(&px[0..3], &want);
    assert!(want[0] != want[1] && want[1] != want[2], "{want:?}");
}

/// A sheet's key is a profile file by its whole path whatever the name
/// ends in, a chooser's answer is kept by that key only when it reads
/// back as the same path, and a relative key names no file at all.
#[test]
fn a_profile_is_named_by_its_whole_path_whatever_its_suffix() {
    let dir = scratch("profile-keys");
    for name in ["paper", "PAPER.ICC", "paper.Icm"] {
        let path = file(&dir, name, &gammas_profile());
        let key = key_of_file(&path).expect("a whole UTF-8 path");
        match Output::from_key(&key) {
            Some(Output::File(p)) => assert_eq!(p.path(), path),
            other => panic!("{name}: {other:?}"),
        }
    }
    // Relative: never read against the working folder.
    assert_eq!(file_key("paper.icc"), None);
    assert_eq!(Output::from_key("paper.icc"), None);
    assert_eq!(key_of_file(Path::new("paper.icc")), None);
    assert_eq!(
        FileProfile::load(Path::new("paper.icc")).unwrap_err(),
        Refused::NotAbsolute
    );
    // A space's name is the space.
    assert_eq!(Output::from_key("sRGB"), Some(Space::Srgb.into()));
    crate::testing::remove_dir_retry(&dir);
}

/// A path whose name is not UTF-8 has no key that reads back as it,
/// so a chooser's answer of one is refused when it is chosen rather
/// than read as another file at export. Not on a Mac, whose file
/// system takes no such name.
#[cfg(all(unix, not(target_vendor = "apple")))]
#[test]
fn a_path_that_is_not_utf8_has_no_key() {
    use std::os::unix::ffi::OsStrExt;
    let dir = scratch("profile-not-utf8");
    let path = dir.join(std::ffi::OsStr::from_bytes(b"pap\xffer.icc"));
    std::fs::write(&path, gammas_profile()).unwrap();
    assert!(FileProfile::load(&path).is_ok());
    assert_eq!(key_of_file(&path), None);
    crate::testing::remove_dir_retry(&dir);
}

/// A pipe is no file: refused at once rather than read, which would
/// wait on a writer with the window held; and a load of another file
/// meanwhile is not held up either.
#[cfg(unix)]
#[test]
fn a_pipe_is_refused_at_once_and_holds_up_no_other_load() {
    let dir = scratch("profile-fifo");
    let fifo = dir.join("pipe.icc");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    let other = file(&dir, "other.icc", &gammas_profile());
    let (tx, rx) = std::sync::mpsc::channel();
    for path in [fifo.clone(), other.clone()] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send((path.clone(), FileProfile::load(&path).map(|_| ())));
        });
    }
    let mut seen = Vec::new();
    for _ in 0..2 {
        seen.push(
            rx.recv_timeout(std::time::Duration::from_secs(10))
                .expect("a load that returns"),
        );
    }
    seen.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(seen[0], (other, Ok(())));
    assert_eq!(seen[1], (fifo, Err(Refused::NotAFile)));
    // A folder is no file either.
    assert_eq!(FileProfile::load(&dir).unwrap_err(), Refused::NotAFile);
    crate::testing::remove_dir_retry(&dir);
}

/// A profile cut short, one with bytes after its end, and one whose tag
/// table claims what is not there are refused before lcms reads them,
/// since the export would embed them as they are.
#[test]
fn a_profile_that_is_not_whole_is_refused() {
    let good = gammas_profile();
    let n = good.len();
    let malformed = |bytes: Vec<u8>| {
        matches!(
            FileProfile::from_bytes(Path::new("t.icc"), bytes),
            Err(Refused::Malformed(_))
        )
    };
    assert!(malformed(good[..n - 10].to_vec()), "cut short");
    let mut padded = good.clone();
    padded.extend([0u8; 16]);
    assert!(malformed(padded), "padded");
    // The first tag's size, past the end.
    let mut long_tag = good.clone();
    long_tag[140..144].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(malformed(long_tag), "a tag too long");
    // The first tag's offset, inside the header.
    let mut early = good.clone();
    early[136..140].copy_from_slice(&0u32.to_be_bytes());
    assert!(malformed(early), "a tag in the header");
    // A tag table longer than the file.
    let mut many = good.clone();
    many[128..132].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(malformed(many), "a tag table too long");
    assert!(malformed(good[..100].to_vec()), "no header");
    assert!(FileProfile::from_bytes(Path::new("t.icc"), good).is_ok());
}

/// Direction overrides, isolates, and zero-width characters are taken
/// out of a description, and one with nothing left to see is the
/// file's name.
#[test]
fn a_description_loses_what_cannot_be_seen() {
    let profile = |words: &str| {
        let icc = described(Profile::new_icc(&gammas_profile()).unwrap(), words);
        // lcms writes the description as UTF-16, so the characters
        // reach the file as they are.
        FileProfile::from_bytes(Path::new("/p/plain.icc"), icc).unwrap()
    };
    let mut description = MLU::new(1);
    let words = "\u{202E}Matte\u{200B} paper\u{2066}\u{FEFF}";
    description.set_text(words, Locale::none());
    let mut p = Profile::new_icc(&gammas_profile()).unwrap();
    p.write_tag(TagSignature::ProfileDescriptionTag, Tag::MLU(&description));
    let read = FileProfile::from_bytes(Path::new("/p/plain.icc"), p.icc().unwrap()).unwrap();
    assert_eq!(read.description(), "Matte paper");
    let mut description = MLU::new(1);
    description.set_text("\u{202E}\u{200B}\u{2069}", Locale::none());
    let mut p = Profile::new_icc(&gammas_profile()).unwrap();
    p.write_tag(TagSignature::ProfileDescriptionTag, Tag::MLU(&description));
    let read = FileProfile::from_bytes(Path::new("/p/plain.icc"), p.icc().unwrap()).unwrap();
    assert_eq!(read.description(), "plain.icc");
    assert_eq!(profile("Plain").description(), "Plain");
}

/// A measured curve that dips by a 16-bit step where it should hold
/// level is taken, its inverse never falling; one that dips by many is
/// refused.
#[test]
fn a_curve_dipping_a_step_is_taken_and_one_dipping_many_refused() {
    let with_dip = |dip: u16| {
        let mut values: Vec<u16> = (0..256)
            .map(|i| ((i as f64 / 255.0).powf(2.2) * 65535.0).round() as u16)
            .collect();
        values[128] = values[127] - dip;
        let dipped = ToneCurve::new_tabulated(&values);
        let plain = ToneCurve::new(2.2);
        let profile = Profile::new_rgb(
            &point(0.3127, 0.3290),
            &odd_primaries(),
            &[&plain, &dipped, &plain],
        )
        .unwrap();
        FileProfile::from_bytes(Path::new("t.icc"), profile.icc().unwrap())
    };
    let p = with_dip(1).expect("a dip of one step");
    let mut last = 0f32;
    for i in 0..=4096 {
        let v = p.recode(1, i as f32 / 4096.0);
        assert!(v >= last, "{i}: {v} under {last}");
        last = v;
    }
    assert_eq!(with_dip(200).unwrap_err(), Refused::Curve("green"));
}
