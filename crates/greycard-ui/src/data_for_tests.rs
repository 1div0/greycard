//! The data folder of a test binary, the library's and the binary's
//! alike: a scratch folder of the tests' own, never the user's, so no
//! test reads (or writes) the user's looks, camera profiles, library,
//! or anything else kept there. Set as the binary starts, before any
//! test or thread, as `XDG_DATA_HOME`, which every data folder of ours
//! is found by first on every platform (`looks::store_dir`,
//! `profiles::store_dir`, `Library::data_dir`). Nothing makes the
//! folder: a test that wants a look there brings a folder of its own.
//!
//! Compiled into both test binaries (`lib.rs` and `main.rs` name this
//! file), since each is its own crate and each starts on its own.

use std::path::PathBuf;

/// The tests' data folder, the same for every run from this checkout,
/// so what the window shows of its path (the LOOK section's note)
/// takes the same room run after run.
pub(crate) fn dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scratch/data")
}

/// The binary's start: a constructor the system loader runs before
/// `main`, as the `ctor` crate makes one (`testing`'s off-card checks
/// are another).
#[used]
#[cfg_attr(
    any(target_os = "linux", target_os = "android", target_os = "freebsd"),
    unsafe(link_section = ".init_array")
)]
#[cfg_attr(
    target_vendor = "apple",
    unsafe(link_section = "__DATA,__mod_init_func")
)]
#[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
static DATA_FOR_TESTS: extern "C" fn() = {
    extern "C" fn data_for_tests() {
        // SAFETY: run by the loader before `main`, so before the test
        // harness starts any thread that could read the environment.
        unsafe { std::env::set_var("XDG_DATA_HOME", dir()) };
    }
    data_for_tests
};

/// Every data folder of ours is under the tests' own.
#[test]
fn the_data_folders_are_the_tests_own() {
    assert_eq!(
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from),
        Some(dir())
    );
    let looks = greycard_edit_io::looks::store_dir().unwrap();
    assert!(looks.starts_with(dir()), "{}", looks.display());
    let library = greycard_library::Library::user_path().unwrap();
    assert!(library.starts_with(dir()), "{}", library.display());
}
