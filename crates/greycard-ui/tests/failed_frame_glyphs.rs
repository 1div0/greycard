//! Why the window draws no frame on a surface a failed configure left
//! at its old size (issue 737; `gpu_errors`, and our vendored
//! renderer's `begin_surface_rendering`).
//!
//! femtovg records the glyphs a frame first draws, and any image it
//! updates, into that frame's own command buffer, and marks them
//! uploaded as it does. A frame whose attachments differ in size fails
//! validation, and wgpu drops its whole command buffer, uploads too: the
//! glyphs stay blank in the atlas for as long as the window lives. Here a
//! frame told a size its texture does not have fails as the window's did
//! on the Mac (a stencil of one size, a color target of another), and
//! the next good frame draws the label it held blank, while a label
//! first drawn in the good frame shows.
//!
//! This pins femtovg's behavior, not ours: once a failed frame no longer
//! loses its uploads, this test fails, and the skip in the renderer can
//! be weighed again.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use greycard_gpu::wgpu as gpu;
use slint::platform::femtovg_renderer::FemtoVGWGPURenderer;
use slint::platform::{Platform, PlatformError, Renderer, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize};

// No edition, as the editor's own build sets none.
#[allow(deprecated)]
mod labels_ui {
    slint::slint! {
        export component Labels inherits Window {
            in property <bool> second;
            background: #000000;
            // A concave fill, which takes the stencil, so the frame
            // attaches one of the size it was told.
            Path {
                x: 0; y: 0; width: 32px; height: 32px;
                commands: "M 0 0 L 32 0 L 16 16 L 32 32 L 0 32 Z";
                fill: #ffffff;
            }
            Text {
                x: 64px; y: 0; width: 64px; height: 64px;
                text: "H";
                font-size: 48px;
                color: #ffffff;
            }
            if root.second: Text {
                x: 160px; y: 0; width: 64px; height: 64px;
                text: "W";
                font-size: 48px;
                color: #ffffff;
            }
        }
    }
}
use labels_ui::Labels;

struct Adapter {
    window: slint::Window,
    renderer: FemtoVGWGPURenderer,
    size: Cell<PhysicalSize>,
}

impl WindowAdapter for Adapter {
    fn window(&self) -> &slint::Window {
        &self.window
    }
    fn size(&self) -> PhysicalSize {
        self.size.get()
    }
    fn renderer(&self) -> &dyn Renderer {
        &self.renderer
    }
}

struct Headless(Rc<Adapter>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

// A row of the read back a multiple of wgpu's 256 bytes.
const W: u32 = 256;
const H: u32 = 64;

fn target(device: &gpu::Device) -> gpu::Texture {
    device.create_texture(&gpu::TextureDescriptor {
        label: Some("labels"),
        size: gpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: gpu::TextureDimension::D2,
        format: gpu::TextureFormat::Rgba8Unorm,
        usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn read_back(device: &gpu::Device, queue: &gpu::Queue, texture: &gpu::Texture) -> Vec<u8> {
    let row = W * 4;
    let buffer = device.create_buffer(&gpu::BufferDescriptor {
        label: Some("labels read back"),
        size: u64::from(row * H),
        usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        gpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: gpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(H),
            },
        },
        texture.size(),
    );
    queue.submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(gpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(gpu::PollType::wait_indefinitely())
        .expect("waiting for the read back");
    rx.recv()
        .expect("map callback")
        .expect("mapping the read back");
    slice
        .get_mapped_range()
        .expect("reading the read back")
        .to_vec()
}

/// How many pixels in columns `x0..x1` are lit.
fn ink(frame: &[u8], x0: u32, x1: u32) -> usize {
    (0..H)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| frame[((y * W + x) * 4) as usize] > 128)
        .count()
}

#[test]
fn a_failed_frame_loses_the_glyphs_it_uploaded() {
    let Some((device, queue)) = greycard_viewport::testing::device("failed_frame_glyphs") else {
        return;
    };
    let instance = greycard_gpu::instance();
    let adapter = Rc::new_cyclic(|weak: &Weak<Adapter>| Adapter {
        window: slint::Window::new(weak.clone() as Weak<dyn WindowAdapter>),
        renderer: FemtoVGWGPURenderer::new(instance, device.clone(), queue.clone())
            .expect("a femtovg renderer"),
        size: Cell::new(PhysicalSize::new(W, H)),
    });
    slint::platform::set_platform(Box::new(Headless(adapter.clone()))).expect("our platform");
    let ui = Labels::new().expect("the labels");
    ui.show().expect("showing the labels");

    // The failed frame: told twice the texture's size, as the window's
    // surface texture reports the size its failed configure asked for.
    let texture = target(&device);
    let view = texture.create_view(&Default::default());
    let scope = device.push_error_scope(gpu::ErrorFilter::Validation);
    adapter
        .renderer
        .render_to_texture_view(&view, 2 * W, 2 * H, texture.format())
        .expect("recording the frame");
    let error = pollster::block_on(scope.pop());
    assert!(
        error.is_some(),
        "the frame told the wrong size fails validation"
    );

    ui.set_second(true);
    let texture = target(&device);
    adapter
        .renderer
        .render_to_texture(&texture)
        .expect("rendering the labels");
    let frame = read_back(&device, &queue, &texture);
    assert!(ink(&frame, 0, 32) > 100, "the fill is drawn");
    assert!(
        ink(&frame, 160, 224) > 50,
        "the label first drawn now shows"
    );
    assert_eq!(
        ink(&frame, 64, 128),
        0,
        "the label first drawn in the failed frame stays blank"
    );
}
