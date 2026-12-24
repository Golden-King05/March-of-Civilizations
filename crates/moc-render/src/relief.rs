//! The relief of the world: mountains and valleys shaded over the land, the floor of the sea, and a realistic picture
//! of the earth to lay under the countries.
//!
//! All are pictures of the whole world in the map's own projection, uploaded once and drawn as a single quad. The
//! shading is grey and is *multiplied* over the land that has been painted, so it works under any colours. The
//! realistic picture is drawn first and the land fill goes over it, with as much of its own colour as the style asks.
//! The sea's depth goes down before the land too: it colours the sea from the shore's colour to the deep's, or, over
//! the realistic picture, darkens it the same way.

use bytemuck::{Pod, Zeroable};
use moc_core::Color;
use wgpu::util::DeviceExt;

use crate::gpu::{GpuContext, LAND_STENCIL, STENCIL_FORMAT};

/// A grey picture, a byte to each pixel.
#[derive(Debug, Clone)]
pub struct GrayImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// A colour picture, four bytes to each pixel.
#[derive(Debug, Clone)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// How far from the shore colour to the deepest the open ocean sits: most of it is some four kilometres down.
const OPEN_OCEAN: f32 = 0.85;

/// The pictures to upload. Either may be missing, and what needs it is then left out.
#[derive(Debug, Clone, Default)]
pub struct ReliefImages {
    pub shade: Option<GrayImage>,
    pub colour: Option<RgbaImage>,
    /// How deep the sea is: nought on land, rising with the square root of the depth.
    pub depth: Option<GrayImage>,
}

/// What of the relief is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReliefStyle {
    /// Shade the land with its mountains, and the sea with its depth.
    pub terrain: bool,
    /// How dark and light the shading goes, around 1.0.
    pub strength: f32,
    /// Lay the realistic picture of the earth under the land.
    pub realistic: bool,
    /// The sea by the shore and at its deepest.
    pub sea: Color,
    pub deep: Color,
}

impl Default for ReliefStyle {
    fn default() -> Self {
        Self {
            terrain: false,
            strength: 1.0,
            realistic: false,
            sea: crate::MapStyle::default().ocean,
            deep: crate::MapStyle::default().deep,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ReliefUniform {
    rect: [f32; 4],
    params: [f32; 4],
    sea: [f32; 4],
    deep: [f32; 4],
}

/// The grey a flat place has in the shaded-relief picture, which is a light grey rather than white.
const FLAT_GREY: f32 = 0.855;
/// How much a step away from it is made of, at a strength of one.
const GAIN: f32 = 2.6;

struct Picture {
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

/// The relief pictures on the GPU.
pub struct Relief {
    base_pipeline: wgpu::RenderPipeline,
    shade_pipeline: wgpu::RenderPipeline,
    ocean_pipeline: wgpu::RenderPipeline,
    deepen_pipeline: wgpu::RenderPipeline,
    shade: Option<Picture>,
    colour: Option<Picture>,
    depth: Option<Picture>,
    world: [f32; 4],
    style: ReliefStyle,
}

impl Relief {
    /// Uploads the pictures. `world` is the rectangle they cover: west, south, east, north.
    pub fn new(
        gpu: &GpuContext,
        camera_layout: &wgpu::BindGroupLayout,
        images: &ReliefImages,
        world: [f32; 4],
    ) -> Self {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("relief layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("relief sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });

        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/relief.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("relief pipeline layout"),
            bind_group_layouts: &[Some(camera_layout), Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |label: &str,
                        entry: &str,
                        blend: wgpu::BlendState,
                        depth_stencil: wgpu::DepthStencilState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: gpu.surface_format(),
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(depth_stencil),
                multisample: wgpu::MultisampleState {
                    count: gpu.sample_count(),
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        // The realistic picture goes down first and covers everything, sea included.
        let base_pipeline = pipeline(
            "relief base",
            "fs_base",
            wgpu::BlendState::REPLACE,
            ignores_stencil(),
        );
        // The shading multiplies what is there, on land only.
        let multiply = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Dst,
                dst_factor: wgpu::BlendFactor::Zero,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let shade_pipeline = pipeline("relief shade", "fs_shade", multiply, masked_by_land());
        // The sea goes down under the land, in its own colours or darkening the realistic picture.
        let ocean_pipeline = pipeline(
            "relief ocean",
            "fs_ocean",
            wgpu::BlendState::REPLACE,
            ignores_stencil(),
        );
        let deepen_pipeline = pipeline("relief deepen", "fs_deepen", multiply, ignores_stencil());

        let shade = images.shade.as_ref().map(|image| {
            picture(
                gpu,
                &layout,
                &sampler,
                "relief shade",
                wgpu::TextureFormat::R8Unorm,
                1,
                image.width,
                image.height,
                &image.pixels,
                world,
            )
        });
        let colour = images.colour.as_ref().map(|image| {
            picture(
                gpu,
                &layout,
                &sampler,
                "relief colour",
                wgpu::TextureFormat::Rgba8UnormSrgb,
                4,
                image.width,
                image.height,
                &image.pixels,
                world,
            )
        });
        let depth = images.depth.as_ref().map(|image| {
            picture(
                gpu,
                &layout,
                &sampler,
                "relief depth",
                wgpu::TextureFormat::R8Unorm,
                1,
                image.width,
                image.height,
                &image.pixels,
                world,
            )
        });

        Self {
            base_pipeline,
            shade_pipeline,
            ocean_pipeline,
            deepen_pipeline,
            shade,
            colour,
            depth,
            world,
            style: ReliefStyle::default(),
        }
    }

    pub fn has_shade(&self) -> bool {
        self.shade.is_some()
    }

    pub fn has_colour(&self) -> bool {
        self.colour.is_some()
    }

    pub fn style(&self) -> ReliefStyle {
        self.style
    }

    /// Chooses what is drawn, how strongly the shading is laid on, and the colours of the sea.
    pub fn set_style(&mut self, queue: &wgpu::Queue, style: ReliefStyle) {
        self.style = style;
        for picture in [&self.shade, &self.depth].into_iter().flatten() {
            queue.write_buffer(
                &picture.uniform,
                0,
                bytemuck::bytes_of(&uniform(self.world, style)),
            );
        }
    }

    /// The colour of the sea beyond the edges of the map: that of open ocean, when the depth of the sea is shaded.
    pub fn open_sea(&self) -> Option<wgpu::Color> {
        let shaded = self.style.terrain && self.depth.is_some();
        shaded.then(|| {
            let ends = uniform(self.world, self.style);
            let at = |i: usize| f64::from(ends.sea[i] + (ends.deep[i] - ends.sea[i]) * OPEN_OCEAN);
            wgpu::Color {
                r: at(0),
                g: at(1),
                b: at(2),
                a: 1.0,
            }
        })
    }

    /// What is laid under the land fill: the realistic picture, and the sea's depth.
    pub fn draw_base(&self, pass: &mut wgpu::RenderPass<'_>, camera: &wgpu::BindGroup) {
        let colour = self.colour.as_ref().filter(|_| self.style.realistic);
        let depth = self.depth.as_ref().filter(|_| self.style.terrain);
        pass.set_bind_group(0, camera, &[]);
        if let Some(colour) = colour {
            pass.set_pipeline(&self.base_pipeline);
            pass.set_bind_group(1, &colour.bind_group, &[]);
            pass.draw(0..6, 0..1);
        }
        if let Some(depth) = depth {
            pass.set_pipeline(if colour.is_some() {
                &self.deepen_pipeline
            } else {
                &self.ocean_pipeline
            });
            pass.set_bind_group(1, &depth.bind_group, &[]);
            pass.draw(0..6, 0..1);
        }
    }

    /// The shading, over the land fill and under whatever else is drawn on it.
    pub fn draw_shade(&self, pass: &mut wgpu::RenderPass<'_>, camera: &wgpu::BindGroup) {
        let Some(shade) = self.shade.as_ref().filter(|_| self.style.terrain) else {
            return;
        };
        pass.set_stencil_reference(LAND_STENCIL);
        pass.set_bind_group(0, camera, &[]);
        pass.set_pipeline(&self.shade_pipeline);
        pass.set_bind_group(1, &shade.bind_group, &[]);
        pass.draw(0..6, 0..1);
    }
}

fn uniform(world: [f32; 4], style: ReliefStyle) -> ReliefUniform {
    let linear = |color: Color| {
        let [r, g, b] = crate::colour_vision::adapt_linear(color.to_linear_rgb());
        [r, g, b, 1.0]
    };
    ReliefUniform {
        rect: world,
        params: [GAIN * style.strength, FLAT_GREY, 0.0, 0.0],
        sea: linear(style.sea),
        deep: linear(style.deep),
    }
}

#[allow(clippy::too_many_arguments)]
fn picture(
    gpu: &GpuContext,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    label: &str,
    format: wgpu::TextureFormat,
    bytes_per_pixel: u32,
    width: u32,
    height: u32,
    pixels: &[u8],
    world: [f32; 4],
) -> Picture {
    let device = &gpu.device;
    let levels = mip_levels(width, height);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    // Every level from the picture down, so that the world seen whole is not a shimmer of aliasing.
    let (mut level_width, mut level_height) = (width, height);
    let mut level_pixels = pixels.to_vec();
    for level in 0..levels {
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &level_pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(level_width * bytes_per_pixel),
                rows_per_image: Some(level_height),
            },
            wgpu::Extent3d {
                width: level_width,
                height: level_height,
                depth_or_array_layers: 1,
            },
        );
        if level + 1 < levels {
            level_pixels = halve(
                &level_pixels,
                level_width,
                level_height,
                bytes_per_pixel as usize,
            );
            level_width = (level_width / 2).max(1);
            level_height = (level_height / 2).max(1);
        }
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::bytes_of(&uniform(world, ReliefStyle::default())),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    Picture {
        uniform: uniform_buffer,
        bind_group,
    }
}

/// How many levels a picture of this size is halved through: down to a hundred pixels or so across.
fn mip_levels(width: u32, height: u32) -> u32 {
    let mut levels = 1;
    let (mut w, mut h) = (width, height);
    while w > 128 && h > 64 {
        w /= 2;
        h /= 2;
        levels += 1;
    }
    levels
}

/// The picture at half the size, each new pixel the average of the four it replaces.
fn halve(pixels: &[u8], width: u32, height: u32, channels: usize) -> Vec<u8> {
    let (new_width, new_height) = ((width / 2).max(1) as usize, (height / 2).max(1) as usize);
    let (width, height) = (width as usize, height as usize);
    let mut out = vec![0u8; new_width * new_height * channels];
    for y in 0..new_height {
        for x in 0..new_width {
            for channel in 0..channels {
                let mut sum = 0u32;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let source_x = (x * 2 + dx).min(width - 1);
                    let source_y = (y * 2 + dy).min(height - 1);
                    sum += u32::from(pixels[(source_y * width + source_x) * channels + channel]);
                }
                out[(y * new_width + x) * channels + channel] = (sum / 4) as u8;
            }
        }
    }
    out
}

/// Stencil state for a pass that draws everywhere and changes nothing.
fn ignores_stencil() -> wgpu::DepthStencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Always,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Keep,
    };
    stencil(face, 0)
}

/// Stencil state that draws only where the land fill left its mark.
fn masked_by_land() -> wgpu::DepthStencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Equal,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Keep,
    };
    stencil(face, 0)
}

fn stencil(face: wgpu::StencilFaceState, write_mask: u32) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: STENCIL_FORMAT,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::Always),
        stencil: wgpu::StencilState {
            front: face,
            back: face,
            read_mask: 0xff,
            write_mask,
        },
        bias: wgpu::DepthBiasState::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_uniform_matches_the_shader_layout() {
        // Four vec4s: 64 bytes, which WGSL's 16-byte uniform alignment divides.
        assert_eq!(std::mem::size_of::<ReliefUniform>(), 64);
    }

    #[test]
    fn halving_averages_each_block_of_four() {
        let picture = [10u8, 20, 30, 40];
        assert_eq!(halve(&picture, 2, 2, 1), vec![25]);
        // Colour keeps each of its channels apart.
        let colour = [
            0u8, 100, 200, 255, 100, 100, 200, 255, 0, 100, 200, 255, 100, 100, 200, 255,
        ];
        assert_eq!(halve(&colour, 2, 2, 4), vec![50, 100, 200, 255]);
    }

    #[test]
    fn a_picture_is_halved_down_to_about_a_hundred_pixels() {
        assert_eq!(mip_levels(8192, 4096), 7);
        assert_eq!(mip_levels(64, 32), 1);
    }

    #[test]
    fn the_shading_leaves_flat_ground_alone() {
        // The shader's factor for the flat grey is exactly one, whatever the strength.
        let u = uniform(
            [0.0; 4],
            ReliefStyle {
                strength: 1.7,
                ..Default::default()
            },
        );
        assert!((1.0 + (u.params[1] - FLAT_GREY) * u.params[0] - 1.0).abs() < 1e-6);
    }
}
