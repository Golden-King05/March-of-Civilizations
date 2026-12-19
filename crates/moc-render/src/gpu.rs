//! Device, surface and swapchain management.
//!
//! One place owns adapter selection, surface configuration and the
//! multisampled colour target, so the rest of the renderer never has to think
//! about them.

use std::sync::Arc;

use winit::window::Window;

/// Format of the stencil buffer that masks the province overlay to land.
///
/// A combined depth/stencil format rather than `Stencil8`, which is optional in
/// the WebGPU specification and not guaranteed on every desktop driver. The
/// depth half is never used.
pub const STENCIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// Stencil value written by the land pass and tested by the overlay.
pub const LAND_STENCIL: u32 = 1;

/// Multisample level requested for the map.
///
/// Country borders are long, near-horizontal edges — exactly the case where
/// aliasing is most visible — and 4x is universally supported on the desktop
/// hardware this targets.
const PREFERRED_SAMPLE_COUNT: u32 = 4;

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("could not create a rendering surface for the window: {0}")]
    Surface(#[from] wgpu::CreateSurfaceError),
    #[error("no compatible graphics adapter was found: {0}")]
    NoAdapter(#[from] wgpu::RequestAdapterError),
    #[error("the graphics adapter could not provide a device: {0}")]
    NoDevice(#[from] wgpu::RequestDeviceError),
}

/// Why a frame could not be drawn. None of these are fatal: the caller skips
/// the frame and tries again on the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FrameSkipped {
    #[error("the surface was stale and has been reconfigured")]
    SurfaceReconfigured,
    #[error("timed out waiting for the next frame")]
    Timeout,
    #[error("the window is not visible")]
    Occluded,
    #[error("the surface rejected the request")]
    Validation,
}

/// Owns the GPU device and the window surface it presents to.
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    adapter_info: wgpu::AdapterInfo,
    sample_count: u32,
    /// Multisampled colour target, resolved into the surface each frame.
    /// `None` when the adapter cannot multisample the surface format.
    msaa_view: Option<wgpu::TextureView>,
    /// Stencil target marking which pixels the land pass covered.
    stencil_view: wgpu::TextureView,
}

impl GpuContext {
    /// Creates a device and configures the surface for `window`.
    ///
    /// The window is held by `Arc` so the surface can borrow it for `'static`,
    /// which is what lets the context outlive the call that created it.
    pub fn new(window: Arc<Window>) -> Result<Self, GpuError> {
        let size = window.inner_size();

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            // Vulkan and DX12 only: this is a PC title, and excluding the GL
            // fallback keeps us from silently landing on a compatibility path
            // that would not support the storage buffers the map relies on.
            backends: wgpu::Backends::VULKAN | wgpu::Backends::DX12,
            flags: wgpu::InstanceFlags::from_build_config(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::default(),
            display: None,
        });

        let surface = instance.create_surface(window)?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            // Prefer the discrete GPU when the machine has one.
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))?;

        let adapter_info = adapter.get_info();
        log::info!(
            "using {} ({:?}) via {:?}",
            adapter_info.name,
            adapter_info.device_type,
            adapter_info.backend
        );

        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("moc device"),
                required_features: wgpu::Features::empty(),
                // The adapter's own limits rather than the conservative
                // defaults: this is a native PC target, and the map's vertex
                // and storage buffers benefit from the real hardware ceiling.
                required_limits: adapter.limits(),
                ..Default::default()
            }))?;

        let capabilities = surface.get_capabilities(&adapter);
        // An sRGB surface makes the hardware do the encode on write, so the
        // renderer can blend in linear space, which is where blending is
        // physically correct.
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .unwrap_or(capabilities.formats[0]);

        let sample_count = if adapter
            .get_texture_format_features(format)
            .flags
            .sample_count_supported(PREFERRED_SAMPLE_COUNT)
        {
            PREFERRED_SAMPLE_COUNT
        } else {
            log::warn!("{PREFERRED_SAMPLE_COUNT}x multisampling unsupported; falling back to 1x");
            1
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            // Fifo is guaranteed present on every backend and caps the frame
            // rate at the refresh rate, which is what a paused strategy map
            // wants rather than an uncapped spin.
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: capabilities.alpha_modes[0],
            view_formats: Vec::new(),
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let msaa_view = create_msaa_view(&device, &config, sample_count);
        let stencil_view = create_stencil_view(&device, &config, sample_count);

        Ok(Self {
            device,
            queue,
            surface,
            config,
            adapter_info,
            sample_count,
            msaa_view,
            stencil_view,
        })
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn sample_count(&self) -> u32 {
        self.sample_count
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// Reconfigures the surface after the window changes size.
    ///
    /// A zero dimension — which a minimised window reports — is ignored rather
    /// than clamped, because reconfiguring at that point is wasted work that
    /// some drivers reject outright.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.size() {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.msaa_view = create_msaa_view(&self.device, &self.config, self.sample_count);
        self.stencil_view = create_stencil_view(&self.device, &self.config, self.sample_count);
    }

    /// Waits for the screen before showing a frame (`true`), or shows it at once, which can tear but answers
    /// sooner. The frame rate is capped by the screen only in the first case.
    pub fn set_vsync(&mut self, vsync: bool) {
        let mode = if vsync {
            wgpu::PresentMode::Fifo
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// Re-applies the current configuration, used to recover from a lost
    /// surface.
    pub fn reconfigure(&mut self) {
        self.surface.configure(&self.device, &self.config);
    }

    /// Acquires the next swapchain image, recovering from a stale surface.
    ///
    /// wgpu reports several non-fatal conditions here — the window was resized,
    /// the display changed, the window is occluded, the driver timed out. Those
    /// that a reconfigure fixes are fixed in place; the rest simply mean this
    /// frame is skipped, which is always safe.
    pub fn acquire(&mut self) -> Result<wgpu::SurfaceTexture, FrameSkipped> {
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => Ok(texture),
            // Usable, but the configuration no longer matches the window —
            // present this frame, then reconfigure for the next one.
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                self.reconfigure();
                Ok(texture)
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.reconfigure();
                Err(FrameSkipped::SurfaceReconfigured)
            }
            wgpu::CurrentSurfaceTexture::Timeout => Err(FrameSkipped::Timeout),
            wgpu::CurrentSurfaceTexture::Occluded => Err(FrameSkipped::Occluded),
            wgpu::CurrentSurfaceTexture::Validation => Err(FrameSkipped::Validation),
        }
    }

    /// Attachment for the stencil mask, cleared at the start of every frame.
    ///
    /// The land pass writes into it and the province overlay tests against it, so
    /// provinces are clipped to the coastline by the GPU rather than by clipping
    /// polygons on the CPU — which would mean giving up the crisp vector coastline
    /// the base map already draws.
    pub fn stencil_attachment(&self) -> wgpu::RenderPassDepthStencilAttachment<'_> {
        wgpu::RenderPassDepthStencilAttachment {
            view: &self.stencil_view,
            // The depth half of the format is unused, but a combined format still
            // requires operations for it.
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0),
                store: wgpu::StoreOp::Store,
            }),
        }
    }

    /// Colour attachment for a pass that should be multisampled.
    ///
    /// With MSAA the pass renders into the multisampled texture and resolves
    /// into `target`; without it, the pass renders straight to `target`.
    pub fn color_attachment<'a>(
        &'a self,
        target: &'a wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
    ) -> wgpu::RenderPassColorAttachment<'a> {
        match &self.msaa_view {
            Some(msaa) => wgpu::RenderPassColorAttachment {
                view: msaa,
                resolve_target: Some(target),
                depth_slice: None,
                ops: wgpu::Operations {
                    load,
                    // The multisampled texture is transient: it is resolved and
                    // never read again, so discarding lets tiled and desktop
                    // drivers alike skip writing it back to memory.
                    store: wgpu::StoreOp::Discard,
                },
            },
            None => wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            },
        }
    }
}

fn create_msaa_view(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    sample_count: u32,
) -> Option<wgpu::TextureView> {
    if sample_count <= 1 {
        return None;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("msaa colour target"),
        size: wgpu::Extent3d {
            width: config.width,
            height: config.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: config.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    Some(texture.create_view(&wgpu::TextureViewDescriptor::default()))
}

fn create_stencil_view(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    sample_count: u32,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("land stencil mask"),
        size: wgpu::Extent3d {
            width: config.width,
            height: config.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: STENCIL_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
