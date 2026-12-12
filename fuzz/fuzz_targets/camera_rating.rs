// SPDX-License-Identifier: GPL-3.0-or-later
//! What a file embeds, read from its head: a CR3's boxes to its XMP
//! box, a TIFF's first IFD to its packet and its `Rating` tag, a RAF's
//! header to its JPEG's XMP segment, a JPEG's segments to its own; and
//! the stars and words the packet or the tag gives. Never a panic, the
//! stars are 1 to 5 or none.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let found = greycard_core::decode::camera_rating_bytes(data);
    if let Some(stars) = greycard_edit_io::xmp::camera_stars(&found) {
        assert!((1..=5).contains(&stars), "{stars} stars");
    }
    let inside = greycard_edit_io::xmp::inside(&found);
    if let Some(stars) = inside.stars {
        assert!((1..=5).contains(&stars), "{stars} stars");
    }
    assert_eq!(inside.words.rating, 0, "the stars are apart from the words");
});
