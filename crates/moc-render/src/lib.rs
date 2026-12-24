//! In-house renderer for March of Civilizations.
//!
//! A thin, explicit wgpu renderer rather than a general-purpose engine: it owns
//! the device and swapchain ([`gpu`]), the 2D map camera ([`camera`]) and the
//! world map passes ([`map`]). Frames are composed by the caller, so the UI
//! layer can insert its own pass without this crate knowing anything about it.

pub mod camera;
pub mod colour_vision;
pub mod gpu;
pub mod map;
pub mod province;
pub mod relief;
pub mod water;

pub use camera::Camera2d;
pub use gpu::{FrameSkipped, GpuContext, GpuError};
pub use map::{MapRenderer, MapStyle};
pub use province::{OverlayStyle, ProvinceLayer};
pub use relief::{GrayImage, Relief, ReliefImages, ReliefStyle, RgbaImage};
pub use water::{WaterGeometry, WaterLayer, WaterStyle};

use moc_core::Color;
use moc_geo::MapGeometry;
use moc_map::ProvinceOverlay;

/// A frame in progress: the acquired swapchain image and its command encoder.
///
/// Held by the caller between passes so the map and the UI can be recorded into
/// one command buffer and submitted together.
pub struct Frame {
    surface_texture: wgpu::SurfaceTexture,
    /// The swapchain image view, and the resolve target when multisampling.
    pub view: wgpu::TextureView,
    pub encoder: wgpu::CommandEncoder,
}

/// Owns the GPU context and the world map.
pub struct Renderer {
    pub gpu: GpuContext,
    map: Option<MapRenderer>,
    provinces: Option<ProvinceLayer>,
    /// The sub-province map, drawn over the provinces while it is the map being looked at.
    subprovinces: Option<ProvinceLayer>,
    water: Option<WaterLayer>,
    relief: Option<Relief>,
}

impl Renderer {
    pub fn new(gpu: GpuContext) -> Self {
        Self {
            gpu,
            map: None,
            provinces: None,
            subprovinces: None,
            water: None,
            relief: None,
        }
    }

    /// Uploads a tessellated world, replacing any previously loaded one.
    pub fn set_map(&mut self, geometry: &MapGeometry, style: MapStyle) {
        self.map = Some(MapRenderer::new(&self.gpu, geometry, style));
    }

    /// Changes the colours of the map already uploaded: the sea, the border lines and the neutral land. The land
    /// is only repainted when its colours are next applied.
    pub fn set_map_style(&mut self, style: MapStyle) {
        if let Some(map) = &mut self.map {
            map.set_style(&self.gpu.queue, style);
        }
    }

    /// Uploads the relief pictures, which need the map to be there. Replaces any uploaded before.
    pub fn set_relief(&mut self, images: &ReliefImages) {
        let Some(map) = &self.map else {
            return;
        };
        let style = self.relief.as_ref().map(Relief::style).unwrap_or_default();
        let mut relief = Relief::new(
            &self.gpu,
            map.camera_layout(),
            images,
            [-180.0, -90.0, 180.0, 90.0],
        );
        relief.set_style(&self.gpu.queue, style);
        self.relief = Some(relief);
    }

    /// Whether the relief pictures have been uploaded.
    pub fn has_relief(&self) -> bool {
        self.relief.is_some()
    }

    /// Chooses what of the relief is drawn.
    pub fn set_relief_style(&mut self, style: ReliefStyle) {
        if let Some(relief) = &mut self.relief {
            relief.set_style(&self.gpu.queue, style);
        }
    }

    /// Uploads the province overlay drawn on top of the base map.
    pub fn set_provinces(&mut self, overlay: &ProvinceOverlay, style: OverlayStyle) {
        self.provinces = Some(ProvinceLayer::new(&self.gpu, overlay, style));
    }

    /// Uploads the sub-province overlay. It is hidden until the caller shows it.
    pub fn set_subprovinces(&mut self, overlay: &ProvinceOverlay, style: OverlayStyle) {
        let mut layer = ProvinceLayer::new(&self.gpu, overlay, style);
        layer.set_visible(false);
        self.subprovinces = Some(layer);
    }

    pub fn subprovinces_mut(&mut self) -> Option<&mut ProvinceLayer> {
        self.subprovinces.as_mut()
    }

    /// Uploads the lakes and rivers drawn over the land.
    pub fn set_water(&mut self, geometry: &WaterGeometry, style: WaterStyle) {
        self.water = Some(WaterLayer::new(&self.gpu, geometry, style));
    }

    pub fn water_mut(&mut self) -> Option<&mut WaterLayer> {
        self.water.as_mut()
    }

    pub fn has_water(&self) -> bool {
        self.water.is_some()
    }

    pub fn provinces_mut(&mut self) -> Option<&mut ProvinceLayer> {
        self.provinces.as_mut()
    }

    pub fn has_provinces(&self) -> bool {
        self.provinces.is_some()
    }

    /// Drops the world map, freeing its GPU buffers when returning to the menu.
    pub fn clear_map(&mut self) {
        self.map = None;
        self.provinces = None;
        self.subprovinces = None;
        self.water = None;
    }

    pub fn has_map(&self) -> bool {
        self.map.is_some()
    }

    pub fn map_mut(&mut self) -> Option<&mut MapRenderer> {
        self.map.as_mut()
    }

    /// The map and the GPU context together, for a caller that needs to push
    /// geometry rather than just per-frame colours — [`MapRenderer::set_borders`]
    /// takes a device handle that `map_mut` alone cannot provide.
    pub fn map_mut_and_gpu(&mut self) -> (Option<&mut MapRenderer>, &GpuContext) {
        (self.map.as_mut(), &self.gpu)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.gpu.resize(width, height);
    }

    /// Acquires the next swapchain image.
    ///
    /// A surface that has been lost or gone out of date — a resize, a display
    /// change, a driver reset — is reconfigured inside [`GpuContext::acquire`],
    /// and the caller simply skips this frame and continues.
    pub fn begin_frame(&mut self) -> Result<Frame, FrameSkipped> {
        let surface_texture = self.gpu.acquire()?;

        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });

        Ok(Frame {
            surface_texture,
            view,
            encoder,
        })
    }

    /// Records the world map pass, clearing to the ocean colour first.
    ///
    /// With no map loaded this clears to `fallback` instead, which is what the
    /// menu screens draw their background with.
    pub fn draw_world(&mut self, frame: &mut Frame, camera: &Camera2d, fallback: Color) {
        let clear = match &mut self.map {
            Some(map) => {
                map.prepare(&self.gpu.queue, camera);
                self.relief
                    .as_ref()
                    .and_then(Relief::open_sea)
                    .unwrap_or_else(|| map.clear_color())
            }
            None => {
                let [r, g, b] =
                    colour_vision::adapt_linear(fallback.to_linear_rgb()).map(f64::from);
                wgpu::Color { r, g, b, a: 1.0 }
            }
        };

        if let Some(provinces) = &mut self.provinces {
            provinces.prepare(&self.gpu.queue, camera);
        }
        if let Some(subprovinces) = &mut self.subprovinces {
            subprovinces.prepare(&self.gpu.queue, camera);
        }
        if let Some(water) = &mut self.water {
            water.prepare(&self.gpu.queue, camera);
        }

        let mut pass = frame
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world map"),
                color_attachments: &[Some(
                    self.gpu
                        .color_attachment(&frame.view, wgpu::LoadOp::Clear(clear)),
                )],
                // The land pass marks this mask and the province overlay tests
                // it, which is what clips provinces to the coastline.
                depth_stencil_attachment: Some(self.gpu.stencil_attachment()),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

        let Some(map) = &self.map else {
            return;
        };

        // Land first, so it writes the mask. Then provinces over it. Country
        // borders last, so they stay the heaviest line rather than being
        // washed out by the overlay.
        // The realistic picture of the earth, if that is the map, goes down first, and the land over it; the
        // shading of the mountains goes over the land.
        if let Some(relief) = &self.relief {
            relief.draw_base(&mut pass, map.camera_bind_group());
        }
        map.draw_land(&mut pass);
        if let Some(relief) = &self.relief {
            relief.draw_shade(&mut pass, map.camera_bind_group());
        }
        if let Some(provinces) = &self.provinces {
            provinces.draw(&mut pass);
        }
        if let Some(subprovinces) = &self.subprovinces {
            subprovinces.draw(&mut pass);
        }
        // Water over the province overlay, because a lake is not a province and
        // should not be tinted like one, but under the country borders, so a
        // border still reads across a lake it divides.
        if let Some(water) = &self.water {
            water.draw(&mut pass);
        }
        map.draw_borders(&mut pass);
    }

    /// Submits the frame's commands and presents it.
    pub fn finish(&mut self, frame: Frame) {
        self.gpu
            .queue
            .submit(std::iter::once(frame.encoder.finish()));
        frame.surface_texture.present();
    }
}

#[cfg(test)]
mod shader_tests {
    //! Compiles the WGSL shaders on the CPU.
    //!
    //! Shader errors normally surface only when a pipeline is created against a
    //! real GPU. Running the same front end wgpu uses catches syntax and type
    //! errors in an ordinary `cargo test`, on machines with no display at all.

    fn validate(name: &str, source: &str) {
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|error| {
            panic!("{name} failed to parse:\n{}", error.emit_to_string(source))
        });

        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .unwrap_or_else(|error| panic!("{name} failed validation: {error:?}"));
    }

    #[test]
    fn land_shader_compiles() {
        validate("map.wgsl", include_str!("shaders/map.wgsl"));
    }

    #[test]
    fn province_fill_shader_compiles() {
        validate(
            "province_fill.wgsl",
            include_str!("shaders/province_fill.wgsl"),
        );
    }

    #[test]
    fn relief_shader_compiles() {
        validate("relief.wgsl", include_str!("shaders/relief.wgsl"));
    }

    #[test]
    fn border_shader_compiles() {
        validate("border.wgsl", include_str!("shaders/border.wgsl"));
    }
}
