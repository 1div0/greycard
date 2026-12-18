//! What a frame of the window does while its surface is stale, a
//! configure having failed (issue 737; our vendored renderer's
//! `StaleSurface`, run by `begin_surface_rendering` before it acquires a
//! texture). One test, as the stale mark is the process's.
//!
//! No surface can be had on lavapipe without a window, so the seam is
//! `StaleSurface::begin`, which `begin_surface_rendering` hands its
//! configure and its acquire: what the frame does with the texture is
//! decided there.

use std::cell::Cell;
use std::time::{Duration, Instant};

use i_slint_renderer_femtovg::BeginRendering;
use i_slint_renderer_femtovg::wgpu::{
    CONFIGURE_AGAIN_AFTER, Gate, StaleSurface, configure_with, surface_configure_failed,
    surface_stale,
};

/// A configure that succeeds, and one that fails as a raced one does:
/// wgpu's error handler marks the surface inside it.
fn succeeds() {
    configure_with(|| {});
}

fn fails() {
    configure_with(surface_configure_failed);
}

#[test]
fn a_stale_surface_holds_its_frames_and_mends_itself() {
    let gate = StaleSurface::default();
    let t0 = Instant::now();
    let tries = Cell::new(0);
    let counted = |configure: fn()| {
        let tries = &tries;
        move || {
            tries.set(tries.get() + 1);
            configure();
        }
    };

    // A good surface: frames draw, and nothing configures.
    succeeds();
    assert!(
        !surface_stale(),
        "a configure that succeeds clears the mark"
    );
    assert_eq!(gate.before_acquire(t0, counted(fails)), Gate::Draw);
    assert_eq!(tries.get(), 0);

    // A configure fails: the next frame configures again itself, with no
    // resize from outside, and as that one fails too acquires nothing.
    fails();
    assert!(surface_stale());
    assert_eq!(
        gate.before_acquire(t0, counted(fails)),
        Gate::Wait(CONFIGURE_AGAIN_AFTER)
    );
    assert_eq!(tries.get(), 1);

    // Frames before the wait is out acquire nothing and configure nothing,
    // and are put off to its end.
    let soon = t0 + Duration::from_millis(30);
    assert_eq!(
        gate.before_acquire(soon, counted(succeeds)),
        Gate::Wait(CONFIGURE_AGAIN_AFTER - Duration::from_millis(30))
    );
    assert_eq!(tries.get(), 1);
    assert!(surface_stale());

    // The first frame after it configures again, which succeeds, and draws.
    let later = t0 + CONFIGURE_AGAIN_AFTER;
    assert_eq!(gate.before_acquire(later, counted(succeeds)), Gate::Draw);
    assert_eq!(tries.get(), 2);
    assert!(!surface_stale());

    // A configure the renderer makes on its own (a surface reported
    // outdated) that fails holds frames too, and starts the wait.
    fails();
    let then = later + Duration::from_secs(1);
    assert_eq!(
        gate.after_configure(then),
        Gate::Wait(CONFIGURE_AGAIN_AFTER)
    );
    assert_eq!(
        gate.before_acquire(then, counted(succeeds)),
        Gate::Wait(CONFIGURE_AGAIN_AFTER)
    );
    assert_eq!(tries.get(), 2);
    succeeds();
    assert_eq!(gate.after_configure(then), Gate::Draw);

    // A frame's beginning: on a good surface the texture is drawn on;
    // on a stale one it is only presented, and the next frame put off.
    let acquired = || Ok::<_, ()>(BeginRendering::Acquired("texture"));
    assert!(matches!(
        gate.begin(then, || {}, acquired),
        Ok(BeginRendering::Acquired("texture"))
    ));
    fails();
    let late = then + Duration::from_secs(1);
    assert!(matches!(
        gate.begin(late, counted(fails), acquired),
        Ok(BeginRendering::Retry { after, present: Some("texture") })
            if after == CONFIGURE_AGAIN_AFTER
    ));
    assert_eq!(tries.get(), 3);
    // And it mends itself at the next frame due, which draws.
    assert!(matches!(
        gate.begin(late + CONFIGURE_AGAIN_AFTER, counted(succeeds), acquired),
        Ok(BeginRendering::Acquired("texture"))
    ));
    assert_eq!(tries.get(), 4);
}
