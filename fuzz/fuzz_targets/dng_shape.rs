//! A DNG's raw image's shape from its tags, as the background's memory
//! gate reads it: never a panic, whatever the directories say.
#![no_main]

use greycard_core::decode::dng_shape_from;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = dng_shape_from(std::io::Cursor::new(data));
});
