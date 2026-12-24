//! The world map passes: land fill, then borders on top.

use bytemuck::{Pod, Zeroable};
use moc_core::Color;
use moc_geo::{MapGeometry, MapVertex};
use wgpu::util::DeviceExt;

use crate::camera::Camera2d;
use crate::gpu::{GpuContext, LAND_STENCIL, STENCIL_FORMAT};

/// Camera data shared by both map pipelines.
///
/// `viewport` and `border_width` live here rather than in a second uniform so
/// the two pipelines can share one bind group and one buffer write per frame.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct CameraUniform {
    view_projection: [[f32; 4]; 4],
    viewport: [f32; 2],
    border_width: f32,
    _padding: f32,
}

impl CameraUniform {
    pub(crate) fn new(camera: &Camera2d, border_width: f32) -> Self {
        Self {
            view_projection: camera.view_projection().to_cols_array_2d(),
            viewport: camera.viewport().into(),
            border_width,
            _padding: 0.0,
        }
    }
}

/// Stencil state for the land fill: marks every pixel it covers.
///
/// The province overlay tests this mask, which is what stops provinces from
/// bleeding into the sea without clipping any geometry on the CPU.
fn writes_land_stencil() -> wgpu::DepthStencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Always,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Replace,
    };
    wgpu::DepthStencilState {
        format: STENCIL_FORMAT,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::Always),
        stencil: wgpu::StencilState {
            front: face,
            back: face,
            read_mask: 0xff,
            write_mask: 0xff,
        },
        bias: wgpu::DepthBiasState::default(),
    }
}

/// Stencil state for passes that draw everywhere and change nothing.
fn ignores_stencil() -> wgpu::DepthStencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Always,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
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

/// Colours and weights for the map. Authored in sRGB, uploaded linear.
#[derive(Debug, Clone)]
pub struct MapStyle {
    /// The sea by the shore, and the colour of every lake, river and canal.
    pub ocean: Color,
    /// The sea at its deepest.
    pub deep: Color,
    pub land: Color,
    pub border: Color,
    /// How much of itself the neutral land fill lays over what is under it: all of it for a flat map, none for one
    /// drawn over a picture of the earth.
    pub neutral_opacity: f32,
    /// The same for a country's colour or any other colour put on the land.
    pub tint_opacity: f32,
    /// Border thickness in physical pixels, constant at every zoom level.
    pub border_width: f32,
}

impl Default for MapStyle {
    fn default() -> Self {
        Self {
            // A desaturated slate blue: dark enough that light landmasses read
            // clearly against it, muted enough not to fight the political
            // colours that will sit on top.
            ocean: Color([52, 80, 110]),
            deep: Color([22, 36, 56]),
            land: Color([206, 199, 182]),
            border: Color([54, 48, 42]),
            neutral_opacity: 1.0,
            tint_opacity: 1.0,
            border_width: 1.25,
        }
    }
}

/// Uploads and draws the tessellated world.
pub struct MapRenderer {
    land_pipeline: wgpu::RenderPipeline,
    border_pipeline: wgpu::RenderPipeline,

    camera_layout: wgpu::BindGroupLayout,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,

    /// Per-feature colours, indexed by the feature index stored in each vertex.
    feature_colors: Vec<[f32; 4]>,
    feature_color_buffer: wgpu::Buffer,
    feature_color_bind_group: wgpu::BindGroup,
    feature_colors_dirty: bool,

    border_color_buffer: wgpu::Buffer,
    border_color_bind_group: wgpu::BindGroup,

    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,

    border_buffer: wgpu::Buffer,
    border_count: u32,

    style: MapStyle,
}

impl MapRenderer {
    pub fn new(gpu: &GpuContext, geometry: &MapGeometry, style: MapStyle) -> Self {
        let device = &gpu.device;

        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("map camera layout"),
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
            label: Some("map camera uniform"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("map camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        // --- Per-feature colours -------------------------------------------
        // Start every feature on the neutral land colour; the game recolours
        // them once countries exist.
        let land_linear = to_linear_rgba(style.land, style.neutral_opacity);
        // A zero-length storage buffer is invalid, so an empty map still gets
        // one entry.
        let feature_colors = vec![land_linear; geometry.features.len().max(1)];

        let feature_color_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("feature colour layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        // Read-only storage rather than a uniform: a uniform
                        // array is capped at 64 KiB, which countries fit today
                        // but provinces will not.
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let feature_color_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("feature colours"),
            contents: bytemuck::cast_slice(&feature_colors),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let feature_color_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("feature colours"),
            layout: &feature_color_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: feature_color_buffer.as_entire_binding(),
            }],
        });

        // --- Border colour --------------------------------------------------
        let border_color_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("border colour layout"),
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
            label: Some("border colour"),
            contents: bytemuck::cast_slice(&[to_linear_rgba(style.border, 1.0)]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let border_color_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("border colour"),
            layout: &border_color_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: border_color_buffer.as_entire_binding(),
            }],
        });

        // --- Pipelines ------------------------------------------------------
        let land_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/map.wgsl"));
        let border_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/border.wgsl"));

        let land_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("land fill"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("land layout"),
                    bind_group_layouts: &[Some(&camera_layout), Some(&feature_color_layout)],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &land_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<MapVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &land_shader,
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
                // No back-face culling: the source data does not guarantee a
                // consistent winding order, and ear clipping preserves whatever
                // it is given, so culling would erase roughly half the world.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(writes_land_stencil()),
            multisample: wgpu::MultisampleState {
                count: gpu.sample_count(),
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });

        let border_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("borders"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("border layout"),
                    bind_group_layouts: &[Some(&camera_layout), Some(&border_color_layout)],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &border_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<moc_geo::BorderSegment>() as u64,
                    // One instance per segment; the six quad corners come from
                    // the vertex index, so there is no per-vertex buffer.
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
            depth_stencil: Some(ignores_stencil()),
            multisample: wgpu::MultisampleState {
                count: gpu.sample_count(),
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });

        // --- Geometry -------------------------------------------------------
        // Empty buffers are invalid, so a map with no geometry still allocates
        // one dummy element and simply draws nothing.
        let vertices: &[MapVertex] = if geometry.vertices.is_empty() {
            &[MapVertex {
                position: [0.0, 0.0],
                feature: 0,
            }]
        } else {
            &geometry.vertices
        };
        let indices: &[u32] = if geometry.indices.is_empty() {
            &[0, 0, 0]
        } else {
            &geometry.indices
        };
        let borders: &[moc_geo::BorderSegment] = if geometry.borders.is_empty() {
            &[moc_geo::BorderSegment {
                start: [0.0, 0.0],
                end: [0.0, 0.0],
            }]
        } else {
            &geometry.borders
        };

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("map vertices"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("map indices"),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let border_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("map borders"),
            contents: bytemuck::cast_slice(borders),
            usage: wgpu::BufferUsages::VERTEX,
        });

        log::info!(
            "uploaded {} vertices, {} triangles and {} border segments",
            geometry.vertices.len(),
            geometry.triangle_count(),
            geometry.borders.len(),
        );

        Self {
            land_pipeline,
            border_pipeline,
            camera_layout,
            camera_buffer,
            camera_bind_group,
            feature_colors,
            feature_color_buffer,
            feature_color_bind_group,
            feature_colors_dirty: false,
            border_color_buffer,
            border_color_bind_group,
            vertex_buffer,
            index_buffer,
            index_count: geometry.indices.len() as u32,
            border_buffer,
            border_count: geometry.borders.len() as u32,
            style,
        }
    }

    /// What the relief pass has to match to read the same camera.
    pub(crate) fn camera_layout(&self) -> &wgpu::BindGroupLayout {
        &self.camera_layout
    }

    pub(crate) fn camera_bind_group(&self) -> &wgpu::BindGroup {
        &self.camera_bind_group
    }

    pub fn style(&self) -> &MapStyle {
        &self.style
    }

    /// Replaces the border colour and width.
    pub fn set_style(&mut self, queue: &wgpu::Queue, style: MapStyle) {
        queue.write_buffer(
            &self.border_color_buffer,
            0,
            bytemuck::cast_slice(&[to_linear_rgba(style.border, 1.0)]),
        );
        self.style = style;
    }

    /// Replaces the uploaded border segments outright, e.g. to hide the seam
    /// between a merged disputed country and its claimant.
    ///
    /// Border segments are static for the life of a campaign — the merge
    /// decision is made once at seeding — so this recreates the buffer
    /// directly rather than carrying a dirty flag and a per-frame write the
    /// way feature colours do; it only ever runs once per session.
    pub fn set_borders(&mut self, gpu: &GpuContext, borders: &[moc_geo::BorderSegment]) {
        let borders: &[moc_geo::BorderSegment] = if borders.is_empty() {
            &[moc_geo::BorderSegment {
                start: [0.0, 0.0],
                end: [0.0, 0.0],
            }]
        } else {
            borders
        };
        self.border_buffer = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("map borders"),
                contents: bytemuck::cast_slice(borders),
                usage: wgpu::BufferUsages::VERTEX,
            });
        self.border_count = borders.len() as u32;
    }

    /// The colour used to clear the frame, i.e. the ocean.
    pub fn clear_color(&self) -> wgpu::Color {
        let [r, g, b, a] = to_linear_rgba(self.style.ocean, 1.0).map(f64::from);
        wgpu::Color { r, g, b, a }
    }

    /// Sets one feature's fill colour. Takes effect on the next frame.
    pub fn set_feature_color(&mut self, feature: usize, color: Color) {
        if let Some(slot) = self.feature_colors.get_mut(feature) {
            let linear = to_linear_rgba(color, self.style.tint_opacity);
            if *slot != linear {
                *slot = linear;
                self.feature_colors_dirty = true;
            }
        }
    }

    /// Resets every feature to the neutral land colour.
    pub fn reset_feature_colors(&mut self) {
        let land = to_linear_rgba(self.style.land, self.style.neutral_opacity);
        self.feature_colors.fill(land);
        self.feature_colors_dirty = true;
    }

    /// Uploads per-frame data. Must run before [`MapRenderer::draw`].
    pub fn prepare(&mut self, queue: &wgpu::Queue, camera: &Camera2d) {
        queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform::new(camera, self.style.border_width)),
        );

        // Colours are re-uploaded only when something actually changed, so a
        // static map costs one small uniform write per frame and nothing else.
        if self.feature_colors_dirty {
            queue.write_buffer(
                &self.feature_color_buffer,
                0,
                bytemuck::cast_slice(&self.feature_colors),
            );
            self.feature_colors_dirty = false;
        }
    }

    /// Records the land fill, which also writes the stencil mask the province
    /// overlay is clipped to.
    pub fn draw_land(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.index_count == 0 {
            return;
        }
        pass.set_stencil_reference(LAND_STENCIL);
        pass.set_bind_group(0, &self.camera_bind_group, &[]);
        pass.set_pipeline(&self.land_pipeline);
        pass.set_bind_group(1, &self.feature_color_bind_group, &[]);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, 0..1);
    }

    /// Records the country borders.
    ///
    /// Drawn after the province overlay so national borders stay the heaviest
    /// line on the map rather than being washed out by it.
    pub fn draw_borders(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.border_count == 0 || self.style.border_width <= 0.0 {
            return;
        }
        pass.set_bind_group(0, &self.camera_bind_group, &[]);
        pass.set_pipeline(&self.border_pipeline);
        pass.set_bind_group(1, &self.border_color_bind_group, &[]);
        pass.set_vertex_buffer(0, self.border_buffer.slice(..));
        // Six vertices per instance: two triangles forming the segment quad.
        pass.draw(0..6, 0..self.border_count);
    }
}

fn to_linear_rgba(color: Color, alpha: f32) -> [f32; 4] {
    let [r, g, b] = crate::colour_vision::adapt_linear(color.to_linear_rgb());
    [r, g, b, alpha]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_uniform_matches_the_shader_layout() {
        // The WGSL struct is mat4x4 + vec2 + f32 + f32 = 80 bytes, and WGSL
        // requires uniform buffers to be 16-byte aligned. A mismatch here reads
        // garbage on the GPU rather than failing loudly.
        assert_eq!(std::mem::size_of::<CameraUniform>(), 80);
        assert_eq!(std::mem::size_of::<CameraUniform>() % 16, 0);
    }

    #[test]
    fn vertex_layouts_match_the_geometry_types() {
        // The pipeline declares these strides; if the geometry types change
        // size, every attribute after the first would be read from the wrong
        // offset.
        assert_eq!(std::mem::size_of::<MapVertex>(), 12);
        assert_eq!(std::mem::size_of::<moc_geo::BorderSegment>(), 16);
    }

    #[test]
    fn clear_colour_is_the_ocean_in_linear_space() {
        let style = MapStyle::default();
        let expected = style.ocean.to_linear_rgb();
        // Reproduce what `clear_color` does without needing a GPU context.
        let [r, g, b, _] = to_linear_rgba(style.ocean, 1.0);
        assert_eq!([r, g, b], expected);
        assert!(r < 0.2 && g < 0.2 && b < 0.2, "ocean should be dark");
    }
}
