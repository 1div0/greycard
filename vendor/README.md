# Vendored crates

`i-slint-renderer-femtovg/` is Slint's femtovg renderer, version 1.19.0 from
crates.io, patched in through `[patch.crates-io]` in the root `Cargo.toml`.
It is byte-identical to that release except for three changes, each named in
the header of every file it touches.

`draw_glyph_run` in `itemrenderer.rs`: since Slint 1.19 a centered label in a
box of odd physical size is drawn from a half-pixel origin, and femtovg's
nearest-sampled glyph atlas then drops or doubles rows of each glyph (issue
271). We draw each glyph run from a whole-pixel origin instead.
`crates/greycard-ui/tests/text_pixel_grid.rs` tests it.

`interface_colors.rs`, and its calls in `itemrenderer.rs`, `images.rs`, and
`lib.rs`: a re-encoding of every color and pixel buffer the renderer draws,
native textures aside. A Mac's window tagged with the monitor's color space
shows the picture as it is, encoded for that monitor; the interface, drawn
as sRGB values, is re-encoded for the same space so it looks as it does in
an sRGB window (`crates/greycard-ui/src/layer_space.rs`). Nothing sets one
off a Mac, and with none set nothing changes.
`crates/greycard-ui/tests/interface_colors.rs` tests it.

`surface_configure_failed` and `StaleSurface` in `wgpu.rs`, and
`BeginRendering::Retry` in `lib.rs`: a configure that fails (a resize racing
the develop's submits, `crates/greycard-ui/src/gpu_errors.rs`) leaves the
surface at its old size while wgpu's textures report the new one, and a frame
drawn on it fails validation. wgpu drops that frame's command buffer with the
glyphs femtovg uploaded in it, and they stay blank (issue 737). Our error
handler marks the surface stale; until a configure succeeds the renderer draws
nothing, presenting any texture it acquires as it is (which paces the frames
asked for meanwhile; on Wayland nothing else does), and its frames configure
again themselves at most every 100 ms, the next one asked for by a timer.
`crates/greycard-ui/tests/stale_surface.rs` tests it, and
`crates/greycard-ui/tests/failed_frame_glyphs.rs` shows the loss it avoids.

The copy goes when Slint fixes the first and third upstream and offers a way
to the second, a color-managed surface.
