//! A DNG's preview found in its pieces against the same preview from
//! its whole bytes: never more read than the file holds, and an answer
//! from the pieces always the whole file's.
#![no_main]

use greycard_core::decode::rawler_backend::PreviewSize;
use greycard_core::decode::{dng_preview_in_pieces_from, preview_whole_from};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&first, file)) = data.split_first() else {
        return;
    };
    let want = match first {
        0 => PreviewSize::Largest,
        n => PreviewSize::AtLeast(u32::from(n) * 16),
    };
    let len = file.len() as u64;
    let Ok((pieces, read)) = dng_preview_in_pieces_from(std::io::Cursor::new(file), len, want)
    else {
        return;
    };
    assert!(read <= len, "read {read} of {len}");
    if let Some(pieces) = pieces {
        let whole = preview_whole_from(file, want).expect("the whole file reads");
        assert!(pieces == whole, "the pieces' preview is not the whole file's");
    }
});
