use super::super::video_underlay::{Layout, NativeSurface};
use anyhow::{Context as _, Result, anyhow, ensure};
use block::ConcreteBlock;
use foreign_types::ForeignType as _;
use futures::channel::oneshot;
use gpui::{StreamImageBudgets, StreamImageLease, Window};
use metal::{Device, MTLPixelFormat, MetalLayer, RenderPipelineState};
use objc2_core_foundation::CGSize;
use objc2_quartz_core::CALayer;
use std::sync::{Arc, Mutex};

const WIDTH: u64 = 960;
const HEIGHT: u64 = 540;
const DRAWABLES: u64 = 3;
const VERTEX: &str = r#"
#include <metal_stdlib>
vertex metal::float4 wallpaper_vertex(uint vertex [[vertex_id]]) {
    const metal::float2 points[3] = { metal::float2(-1, 1), metal::float2(3, 1), metal::float2(-1, -3) };
    return metal::float4(points[vertex], 0, 1);
}
"#;

pub(crate) struct Program {
    device: Device,
    pipeline: RenderPipelineState,
}

impl Program {
    pub(crate) fn available() -> bool {
        true
    }

    /// Called only by the existing bounded background compiler.
    pub(crate) fn compile(source: &str, entry: &str) -> Result<Self> {
        ensure!(source.len() <= 256 * 1024 && entry.len() <= 256, "invalid native shader source");
        let device = Device::system_default().context("no Metal device for wallpaper")?;
        let options = metal::CompileOptions::new();
        options.set_language_version(metal::MTLLanguageVersion::V2_1);
        options.set_fast_math_enabled(false);
        let vertex = device
            .new_library_with_source(VERTEX, &options)
            .map_err(|e| anyhow!(e))?
            .get_function("wallpaper_vertex", None)
            .map_err(|e| anyhow!(e))?;
        let library = device.new_library_with_source(source, &options).map_err(|e| {
            anyhow!("native background compilation: {}", e.chars().take(4096).collect::<String>())
        })?;
        let fragment = library.get_function(entry, None).map_err(|e| anyhow!(e))?;
        let descriptor = metal::RenderPipelineDescriptor::new();
        descriptor.set_vertex_function(Some(&vertex));
        descriptor.set_fragment_function(Some(&fragment));
        descriptor.set_sample_count(1);
        descriptor
            .color_attachments()
            .object_at(0)
            .context("missing color target")?
            .set_pixel_format(MTLPixelFormat::BGRA8Unorm);
        let pipeline = device.new_render_pipeline_state(&descriptor).map_err(|e| anyhow!(e))?;
        Ok(Self { device, pipeline })
    }
}

struct Resources {
    program: Arc<Program>,
    layer: MetalLayer,
    queue: metal::CommandQueue,
    _lease: StreamImageLease,
}

pub(crate) struct Target {
    surface: NativeSurface,
    resources: Arc<Resources>,
}

impl Target {
    pub(crate) fn new(
        program: Arc<Program>,
        budgets: &StreamImageBudgets,
        window: &Window,
    ) -> Result<Self> {
        let lease = budgets.reserve(WIDTH * HEIGHT * 4 * DRAWABLES + 16)?;
        let layer = MetalLayer::new();
        layer.set_device(&program.device);
        layer.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
        layer.set_maximum_drawable_count(DRAWABLES);
        layer.set_framebuffer_only(true);
        layer.set_opaque(false);
        layer.set_presents_with_transaction(false);
        // CAMetalLayer is a CALayer subclass; the Metal owner outlives all borrowed calls.
        let native_layer = unsafe { &*layer.as_ptr().cast::<CALayer>() };
        unsafe {
            let _: () = objc2::msg_send![native_layer, setDrawableSize: CGSize::new(WIDTH as f64, HEIGHT as f64)];
        }
        let surface = NativeSurface::place(native_layer, window)?;
        let queue = program.device.new_command_queue();
        Ok(Self {
            surface,
            resources: Arc::new(Resources { program, layer, queue, _lease: lease }),
        })
    }

    pub(crate) fn arrange(&self, layout: &Layout, window: &Window) {
        let layer = unsafe { &*self.resources.layer.as_ptr().cast::<CALayer>() };
        self.surface.arrange(layer, Some(CGSize::new(WIDTH as f64, HEIGHT as f64)), layout, window);
    }
    pub(crate) fn active(&self) -> bool {
        self.surface.active()
    }
    pub(crate) fn set_enabled(&self, enabled: bool) {
        self.surface.set_enabled(enabled);
    }
    pub(crate) fn frame(&self) -> Frame {
        Frame(self.resources.clone())
    }
}

pub(crate) struct Frame(Arc<Resources>);

impl Frame {
    /// Drawable acquisition and command encoding run off the UI thread. The completion
    /// block retains the complete native resources even if its awaiting task is dropped.
    pub(crate) async fn render(self, values: [f32; 4]) -> Result<()> {
        ensure!(values.iter().all(|v| v.is_finite()), "invalid native wallpaper uniforms");
        let result = objc2::rc::autoreleasepool(|_| -> Result<_> {
            let drawable =
                self.0.layer.next_drawable().context("native wallpaper drawable unavailable")?;
            let descriptor = metal::RenderPassDescriptor::new();
            let color =
                descriptor.color_attachments().object_at(0).context("missing drawable color")?;
            color.set_texture(Some(drawable.texture()));
            color.set_load_action(metal::MTLLoadAction::Clear);
            color.set_clear_color(metal::MTLClearColor::new(0.0, 0.0, 0.0, 0.0));
            color.set_store_action(metal::MTLStoreAction::Store);
            let command = self.0.queue.new_command_buffer();
            let encoder = command.new_render_command_encoder(descriptor);
            encoder.set_render_pipeline_state(&self.0.program.pipeline);
            encoder.set_fragment_bytes(0, 16, values.as_ptr().cast());
            encoder.draw_primitives(metal::MTLPrimitiveType::Triangle, 0, 3);
            encoder.end_encoding();
            let (send, receive) = oneshot::channel();
            let send = Mutex::new(Some(send));
            let resources = self.0.clone();
            let complete = ConcreteBlock::new(move |command: &metal::CommandBufferRef| {
                let _keep = &resources;
                let outcome = if command.status() == metal::MTLCommandBufferStatus::Completed {
                    Ok(())
                } else {
                    Err(anyhow!("Metal wallpaper command failed: {:?}", command.status()))
                };
                if let Some(send) = send.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    let _ = send.send(outcome);
                }
            })
            .copy();
            command.add_completed_handler(&complete);
            command.present_drawable(drawable);
            command.commit();
            Ok(receive)
        })?;
        result.await.context("Metal wallpaper completion was lost")?
    }
}
