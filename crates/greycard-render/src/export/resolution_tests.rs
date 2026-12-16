//! Every export says it is 300 pixels per inch wherever its container
//! has a standard place for it, read back from the file's own bytes:
//! a JPEG's JFIF density and its EXIF alike, a TIFF's tags, and a PNG's
//! `pHYs`.

use super::grey_tests::scratch;
use super::*;

/// What a TIFF structure's first directory says: `XResolution` and
/// `YResolution` as numerator and denominator, and `ResolutionUnit`.
type Said = ((u32, u32), (u32, u32), u16);

fn tiff_resolution(tiff: &[u8]) -> Option<Said> {
    let little = match &tiff[..2] {
        b"II" => true,
        b"MM" => false,
        _ => panic!("not a TIFF structure"),
    };
    let u16_at = |at: usize| {
        let b = [tiff[at], tiff[at + 1]];
        if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        }
    };
    let u32_at = |at: usize| {
        let b = [tiff[at], tiff[at + 1], tiff[at + 2], tiff[at + 3]];
        if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }
    };
    let ifd = u32_at(4) as usize;
    let (mut x, mut y, mut unit) = (None, None, None);
    for i in 0..u16_at(ifd) as usize {
        let entry = ifd + 2 + 12 * i;
        let (tag, kind, count) = (u16_at(entry), u16_at(entry + 2), u32_at(entry + 4));
        let rational = || {
            assert_eq!((kind, count), (5, 1), "tag {tag} is one RATIONAL");
            let at = u32_at(entry + 8) as usize;
            (u32_at(at), u32_at(at + 4))
        };
        match tag {
            282 => x = Some(rational()),
            283 => y = Some(rational()),
            296 => {
                assert_eq!((kind, count), (3, 1), "ResolutionUnit is one SHORT");
                unit = Some(u16_at(entry + 8));
            }
            _ => {}
        }
    }
    match (x, y, unit) {
        (None, None, None) => None,
        (Some(x), Some(y), Some(unit)) => Some((x, y, unit)),
        said => panic!("only some of the resolution: {said:?}"),
    }
}

/// A JFIF density: its unit (1 inches), then x and y.
type Density = (u8, u16, u16);

/// A JPEG's JFIF density and its EXIF's TIFF structure, from the
/// segments before the scan.
fn jpeg_segments(jpeg: &[u8]) -> (Option<Density>, Option<Vec<u8>>) {
    assert_eq!(&jpeg[..2], [0xFF, 0xD8]);
    let (mut jfif, mut exif) = (None, None);
    let mut at = 2;
    while jpeg[at] == 0xFF && jpeg[at + 1] != 0xDA {
        let len = u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]) as usize;
        let data = &jpeg[at + 4..at + 2 + len];
        match jpeg[at + 1] {
            0xE0 if data.starts_with(b"JFIF\0") => {
                let be = |i: usize| u16::from_be_bytes([data[i], data[i + 1]]);
                jfif = Some((data[7], be(8), be(10)));
            }
            0xE1 if data.starts_with(b"Exif\0\0") => exif = Some(data[6..].to_vec()),
            _ => {}
        }
        at += 2 + len;
    }
    (jfif, exif)
}

/// A PNG's chunks by type, in order.
fn png_chunks(png: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let mut chunks = Vec::new();
    let mut at = 8;
    while at < png.len() {
        let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = png[at + 4..at + 8].try_into().unwrap();
        chunks.push((kind, png[at + 8..at + 8 + len].to_vec()));
        at += 12 + len;
    }
    chunks
}

fn camera() -> RawMetadata {
    RawMetadata {
        exif: Default::default(),
        model: "EOS R6m2".into(),
        make: "Canon".into(),
        lens: None,
        unique_image_id: None,
        rating: None,
    }
}

fn eight(w: u32, h: u32) -> Vec<u8> {
    (0..w * h * 3)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect()
}

/// The file `format` writes of a small picture, with the camera's tags
/// or under `metadata`.
fn written(name: &str, format: Format, metadata: Metadata) -> Vec<u8> {
    let (w, h) = (13u32, 7u32);
    let pixels = match format {
        Format::Tiff => Pixels::Sixteen((0..w * h * 3).map(|i| (i * 1_009) as u16).collect()),
        _ => Pixels::Eight(eight(w, h)),
    };
    let rendered = Rendered {
        width: w,
        height: h,
        pixels,
        picture: None,
    };
    let settings = Settings {
        format,
        metadata,
        ..Settings::default()
    };
    let dir = scratch(name);
    let path = dir.join(format!("r.{}", format.extension()));
    write(
        &rendered,
        &settings,
        &path,
        Some(&camera()),
        &Origin::default(),
    )
    .unwrap();
    std::fs::read(&path).unwrap()
}

const SAID: Said = ((300, 1), (300, 1), 2);

#[test]
fn a_jpeg_says_300_ppi_in_its_jfif_and_its_exif_alike() {
    let bytes = written("ppi-jpeg", Format::Jpeg, Metadata::All);
    let (jfif, exif) = jpeg_segments(&bytes);
    // Unit 1 is inches.
    assert_eq!(jfif, Some((1, 300, 300)));
    let said = tiff_resolution(&exif.expect("EXIF")).expect("a resolution in the EXIF");
    assert_eq!(said, SAID);
    // The two agree: the EXIF's inches, and its values, are the JFIF's.
    let (unit, x, y) = jfif.unwrap();
    assert_eq!((unit, said.2), (1, 2), "inches in both");
    assert_eq!(
        (said.0.0 / said.0.1, said.1.0 / said.1.1),
        (x.into(), y.into())
    );
}

#[test]
fn a_jpeg_with_no_exif_still_says_300_ppi() {
    let bytes = written("ppi-jpeg-none", Format::Jpeg, Metadata::None);
    let (jfif, exif) = jpeg_segments(&bytes);
    assert!(exif.is_none(), "no EXIF under Metadata None");
    assert_eq!(jfif, Some((1, 300, 300)));
}

#[test]
fn a_png_says_300_ppi_in_its_phys_and_keeps_its_pixels() {
    for metadata in [Metadata::All, Metadata::None] {
        let bytes = written(&format!("ppi-png-{metadata:?}"), Format::Png, metadata);
        let chunks = png_chunks(&bytes);
        let phys: Vec<_> = chunks.iter().filter(|(k, _)| k == b"pHYs").collect();
        assert_eq!(phys.len(), 1, "one pHYs");
        let mut want = 11_811u32.to_be_bytes().repeat(2);
        // Unit 1 is the meter.
        want.push(1);
        assert_eq!(phys[0].1, want);
        // Before the pixels, as PNG asks.
        let at = |kind: &[u8; 4]| chunks.iter().position(|(k, _)| k == kind).unwrap();
        assert!(at(b"pHYs") < at(b"IDAT"));
        // The EXIF, when there is one, says the same in inches.
        let exif = chunks.iter().find(|(k, _)| k == b"eXIf");
        match metadata {
            Metadata::None => assert!(exif.is_none()),
            _ => assert_eq!(tiff_resolution(&exif.expect("eXIf").1), Some(SAID)),
        }
        // A reader takes the file, CRC and all, and the pixels are the
        // ones written.
        let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
            .unwrap()
            .into_rgb8();
        assert_eq!(decoded.as_raw(), &eight(13, 7));
    }
}

#[test]
fn a_tiff_says_300_ppi_in_inches_with_tags_or_without() {
    for format in [Format::Tiff, Format::Tiff8] {
        for metadata in [Metadata::All, Metadata::None] {
            let name = format!("ppi-{}-{metadata:?}", format.extension());
            let bytes = written(&name, format, metadata);
            assert_eq!(
                tiff_resolution(&bytes),
                Some(SAID),
                "{} {metadata:?}",
                format.name()
            );
        }
    }
}

/// A WebP has no place of its own written; its EXIF, shared with the
/// JPEG's and the PNG's, carries the resolution along.
#[test]
fn a_webps_exif_carries_the_resolution() {
    let bytes = written("ppi-webp", Format::WebP, Metadata::All);
    let mut decoder =
        image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::WebP)
            .into_decoder()
            .unwrap();
    let exif = image::ImageDecoder::exif_metadata(&mut decoder)
        .unwrap()
        .expect("EXIF");
    let exif = exif.strip_prefix(b"Exif\0\0").unwrap_or(&exif);
    assert_eq!(tiff_resolution(exif), Some(SAID));
}
