//! The province overlay: a translucent layer drawn on top of the base map.
//!
//! The base map keeps its crisp vector coastline and country borders. Provinces
//! are painted over it and clipped to land by the stencil the land pass wrote,
//! so a province whose artwork spills a pixel or two into the sea is trimmed by
//! the GPU rather than showing up as land in the water.
//!
//! The fill and border shaders are the base map's, unchanged: the geometry has
//! the same layout, and the only real difference is the stencil test and the
//! alpha in the palette.

use moc_core::Color;
use moc_map::{OverlaySegment, OverlayVertex, ProvinceOverlay};
use wgpu::util::DeviceExt;

use crate::camera::Camera2d;
use crate::gpu::{GpuContext, LAND_STENCIL, STENCIL_FORMAT};
use crate::map::CameraUniform;

/// How the province layer is drawn.
#[derive(Debug, Clone)]
pub struct OverlayStyle {
    /// Opacity of the province fill. Low enough that the base map still reads
    /// through it — this is an overlay, not a replacement.
    pub fill_alpha: f32,
    pub border: Color,
    pub border_width: f32,
    /// Colour used for a province with no other colour assigned.
    pub neutral: Color,
}

impl Default for OverlayStyle {
    fn default() -> Self {
        Self {
            fill_alpha: 0.55,
            // Lighter and thinner than a country border, so the two read as
            // different weights of line rather than competing.
            border: Color([70, 62, 52]),
            border_width: 0.9,
            neutral: Color([190, 184, 168]),
        }
    }
}

/// One province's colours as the GPU reads them.
type ProvinceColors = [[f32; 4]; 2];

/// Stripes of a second culture's colour across a province, as `(colour, coverage)`,
/// where coverage is the fraction of each stripe period the lines fill.
pub type Stripe = (Color, f32);

/// Draws the province layer.
pub struct ProvinceLayer {
    fill_pipeline: wgpu::RenderPipeline,
    border_pipeline: wgpu::RenderPipeline,

    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,

    /// Per province: fill colour, then a stripe colour whose alpha is stripe
    /// coverage (see `province_fill.wgsl`).
    colors: Vec<ProvinceColors>,
    color_buffer: wgpu::Buffer,
    color_bind_group: wgpu::BindGroup,
    colors_dirty: bool,

    border_color_bind_group: wgpu::BindGroup,
    border_color_buffer: wgpu::Buffer,
    /// How opaque province borders are drawn, 0 to 1. The culture map fades them
    /// so neighbouring provinces of one culture read as one region.
    border_opacity: f32,
    border_opacity_dirty: bool,

    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    border_buffer: wgpu::Buffer,
    border_count: u32,

    style: OverlayStyle,
    visible: bool,
    /// Border width for the current frame, faded out when zoomed far out.
    effective_border_width: f32,
}

impl ProvinceLayer {
    pub fn new(gpu: &GpuContext, overlay: &ProvinceOverlay, style: OverlayStyle) -> Self {
        let device = &gpu.device;

        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("province camera layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("province camera uniform"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("province camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        // --- Per-province colours -------------------------------------------
        let neutral = plain(to_rgba(style.neutral, style.fill_alpha));
        let colors = vec![neutral; overlay.ranges.len().max(1)];

        let color_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("province colour layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    // Tens of thousands of provinces: far past what a uniform
                    // array can hold, so read-only storage it is.
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let color_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("province colours"),
            contents: bytemuck::cast_slice(&colors),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let color_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("province colours"),
            layout: &color_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: color_buffer.as_entire_binding(),
            }],
        });

        // --- Border colour ---------------------------------------------------
        let border_color_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("province border colour layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let border_color_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("province border colour"),
            contents: bytemuck::cast_slice(&[to_rgba(style.border, 1.0)]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let border_color_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("province border colour"),
            layout: &border_color_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: border_color_buffer.as_entire_binding(),
            }],
        });

        // --- Pipelines -------------------------------------------------------
        let fill_shader =
            device.create_shader_module(wgpu::include_wgsl!("shaders/province_fill.wgsl"));
        let border_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/border.wgsl"));

        let fill_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("province fill"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("province fill layout"),
                    bind_group_layouts: &[Some(&camera_layout), Some(&color_layout)],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &fill_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<OverlayVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &fill_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.surface_format(),
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(masked_by_land()),
            multisample: wgpu::MultisampleState {
                count: gpu.sample_count(),
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });

        let border_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("province borders"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("province border layout"),
                    bind_group_layouts: &[Some(&camera_layout), Some(&border_color_layout)],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &border_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<OverlaySegment>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &border_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.surface_format(),
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(masked_by_land()),
            multisample: wgpu::MultisampleState {
                count: gpu.sample_count(),
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });

        // --- Geometry --------------------------------------------------------
        let vertices: &[OverlayVertex] = if overlay.vertices.is_empty() {
            &[OverlayVertex {
                position: [0.0, 0.0],
                province: 0,
            }]
        } else {
            &overlay.vertices
        };
        let indices: &[u32] = if overlay.indices.is_empty() {
            &[0, 0, 0]
        } else {
            &overlay.indices
        };
        let borders: &[OverlaySegment] = if overlay.borders.is_empty() {
            &[OverlaySegment {
                start: [0.0, 0.0],
                end: [0.0, 0.0],
            }]
        } else {
            &overlay.borders
        };

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("province vertices"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("province indices"),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let border_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("province borders"),
            contents: bytemuck::cast_slice(borders),
            usage: wgpu::BufferUsages::VERTEX,
        });

        log::info!(
            "uploaded the province overlay: {} vertices, {} triangles, {} border segments",
            overlay.vertices.len(),
            overlay.triangle_count(),
            overlay.borders.len(),
        );

        Self {
            fill_pipeline,
            border_pipeline,
            camera_buffer,
            camera_bind_group,
            colors,
            color_buffer,
            color_bind_group,
            colors_dirty: false,
            border_color_bind_group,
            border_color_buffer,
            border_opacity: 1.0,
            border_opacity_dirty: false,
            vertex_buffer,
            index_buffer,
            index_count: overlay.indices.len() as u32,
            border_buffer,
            border_count: overlay.borders.len() as u32,
            style,
            visible: true,
            effective_border_width: 0.0,
        }
    }

    pub fn style(&self) -> &OverlayStyle {
        &self.style
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    pub fn province_count(&self) -> usize {
        self.colors.len()
    }

    /// Sets one province's colour, with no stripes. Takes effect on the next
    /// frame.
    pub fn set_province_color(&mut self, province: usize, color: Color) {
        self.set_province_pattern(province, color, None);
    }

    /// Sets one province's fill and, optionally, a stripe colour laid across it.
    pub fn set_province_pattern(&mut self, province: usize, color: Color, stripe: Option<Stripe>) {
        let stripe = stripe.map_or([0.0; 4], |(color, coverage)| {
            to_rgba(color, coverage.clamp(0.05, 0.9))
        });
        let value = [to_rgba(color, self.style.fill_alpha), stripe];
        if let Some(slot) = self.colors.get_mut(province)
            && *slot != value
        {
            *slot = value;
            self.colors_dirty = true;
        }
    }

    /// Sets how opaque province borders are, 0 to 1. Takes effect on the next
    /// frame.
    pub fn set_border_opacity(&mut self, opacity: f32) {
        let opacity = opacity.clamp(0.0, 1.0);
        if (self.border_opacity - opacity).abs() > f32::EPSILON {
            self.border_opacity = opacity;
            self.border_opacity_dirty = true;
        }
    }

    /// Resets every province to the neutral colour.
    pub fn reset_colors(&mut self) {
        let neutral = plain(to_rgba(self.style.neutral, self.style.fill_alpha));
        self.colors.fill(neutral);
        self.colors_dirty = true;
    }

    /// Uploads per-frame data. Must run before [`ProvinceLayer::draw`].
    pub fn prepare(&mut self, queue: &wgpu::Queue, camera: &Camera2d) {
        self.effective_border_width = self.style.border_width * border_fade(camera);
        queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform::new(camera, self.effective_border_width)),
        );
        if self.border_opacity_dirty {
            queue.write_buffer(
                &self.border_color_buffer,
                0,
                bytemuck::cast_slice(&[to_rgba(self.style.border, self.border_opacity)]),
            );
            self.border_opacity_dirty = false;
        }
        if self.colors_dirty {
            queue.write_buffer(&self.color_buffer, 0, bytemuck::cast_slice(&self.colors));
            self.colors_dirty = false;
        }
    }

    /// Records the overlay draws into an already-begun render pass.
    ///
    /// The pass must have the land stencil attached; the fill and border
    /// pipelines both test against it, so anything the land pass did not cover
    /// is discarded.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.visible || self.index_count == 0 {
            return;
        }

        pass.set_stencil_reference(LAND_STENCIL);
        pass.set_bind_group(0, &self.camera_bind_group, &[]);

        pass.set_pipeline(&self.fill_pipeline);
        pass.set_bind_group(1, &self.color_bind_group, &[]);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, 0..1);

        if self.border_count > 0 && self.effective_border_width > 0.0 {
            pass.set_pipeline(&self.border_pipeline);
            pass.set_bind_group(1, &self.border_color_bind_group, &[]);
            pass.set_vertex_buffer(0, self.border_buffer.slice(..));
            pass.draw(0..6, 0..self.border_count);
        }
    }
}

/// How strongly province borders are drawn at the current zoom.
///
/// There are tens of thousands of provinces. Seen from orbit each is a few
/// pixels across, so drawing every border turns the map into a mesh that hides
/// the fill underneath. The lines fade in as the player zooms toward the scale
/// where individual provinces actually mean something.
fn border_fade(camera: &Camera2d) -> f32 {
    /// Half-view height, in degrees, at which borders are fully drawn.
    const FULL: f32 = 25.0;
    /// Half-view height beyond which they are gone entirely.
    const NONE: f32 = 60.0;

    ((NONE - camera.half_height()) / (NONE - FULL)).clamp(0.0, 1.0)
}

/// Stencil state that draws only where the land pass left its mark.
fn masked_by_land() -> wgpu::DepthStencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Equal,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        // Read-only: the overlay tests the mask but must not change it, or the
        // border pass would be clipped by the fill pass.
        pass_op: wgpu::StencilOperation::Keep,
    };
    wgpu::DepthStencilState {
        format: STENCIL_FORMAT,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::Always),
        stencil: wgpu::StencilState {
            front: face,
            back: face,
            read_mask: 0xff,
            write_mask: 0,
        },
        bias: wgpu::DepthBiasState::default(),
    }
}

/// A fill colour with no stripes.
fn plain(color: [f32; 4]) -> ProvinceColors {
    [color, [0.0; 4]]
}

fn to_rgba(color: Color, alpha: f32) -> [f32; 4] {
    let [r, g, b] = crate::colour_vision::adapt_linear(color.to_linear_rgb());
    [r, g, b, alpha]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_geometry_matches_the_vertex_layout() {
        // The pipeline declares these strides; a mismatch reads every attribute
        // after the first from the wrong offset.
        assert_eq!(std::mem::size_of::<OverlayVertex>(), 12);
        assert_eq!(std::mem::size_of::<OverlaySegment>(), 16);
    }

    #[test]
    fn the_overlay_never_writes_to_the_stencil() {
        // The fill and the borders are two passes over the same mask. If either
        // wrote to it, the second would be clipped by the first.
        let state = masked_by_land();
        assert_eq!(state.stencil.write_mask, 0);
        assert_eq!(state.stencil.front.compare, wgpu::CompareFunction::Equal);
        assert_eq!(state.stencil.front.pass_op, wgpu::StencilOperation::Keep);
        assert_eq!(state.depth_write_enabled, Some(false));
    }

    #[test]
    fn province_borders_fade_out_when_zoomed_out() {
        let world = moc_geo::Bounds {
            min: [-180.0, -90.0],
            max: [180.0, 90.0],
        };
        let mut camera = Camera2d::new(world, 1600, 900);

        // Framing the whole world, individual provinces are a few pixels wide
        // and their borders would drown the map.
        assert_eq!(border_fade(&camera), 0.0);

        // Zoomed in to a country, they are drawn in full.
        camera.focus_on(moc_geo::Bounds {
            min: [-5.0, 42.0],
            max: [8.0, 51.0],
        });
        assert_eq!(border_fade(&camera), 1.0);
    }

    #[test]
    fn the_default_style_leaves_the_base_map_visible() {
        let style = OverlayStyle::default();
        assert!(
            style.fill_alpha > 0.0 && style.fill_alpha < 1.0,
            "an opaque overlay would hide the map it sits on"
        );
        // Province borders should be lighter than country borders, which are
        // 1.25 wide in the base map style.
        assert!(style.border_width < 1.25);
    }
}
