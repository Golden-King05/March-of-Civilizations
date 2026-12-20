//! Lakes and rivers, drawn over the land.
//!
//! Water is the one map layer with no province behind it. Natural Earth's
//! country polygons treat Lake Superior as solid United States, so without this
//! layer the Great Lakes are painted as ground and the Caspian as steppe. Both
//! kinds of water are drawn here, on top of the land and the province overlay
//! but under country borders, so a border still reads across a lake it divides.
//!
//! The shaders are the base map's, unchanged, exactly as the province overlay
//! reuses them: lakes are triangles with a per-body colour looked up by index,
//! and rivers are segments expanded into screen-space-width quads, which is
//! what keeps a river the same weight at every zoom instead of vanishing when
//! zoomed out.

use moc_core::Color;
use moc_geo::{BorderSegment, MapVertex};
use wgpu::util::DeviceExt;

use crate::camera::Camera2d;
use crate::gpu::{GpuContext, LAND_STENCIL, STENCIL_FORMAT};
use crate::map::CameraUniform;

/// How the water layer is drawn.
#[derive(Debug, Clone)]
pub struct WaterStyle {
    /// Ordinary fresh water.
    pub fresh: Color,
    /// Saltier than the sea. Kept visibly paler and greyer than fresh water,
    /// because a salt pan does not look like a lake and should not read as one.
    pub saline: Color,
    /// River lines. Slightly lighter than lake fill so a river crossing a lake
    /// outlet stays legible against it.
    pub river: Color,
    /// Width of a navigable river, in screen pixels.
    pub river_width: f32,
    /// Width of everything else. Thinner, so the navigable network reads as a
    /// network at a glance rather than every creek competing with the Rhine.
    pub minor_river_width: f32,
}

impl Default for WaterStyle {
    fn default() -> Self {
        Self {
            fresh: Color([64, 92, 128]),
            saline: Color([120, 128, 136]),
            river: Color([78, 108, 146]),
            river_width: 1.6,
            minor_river_width: 0.9,
        }
    }
}

/// Geometry for the water layer, built on the CPU at load.
#[derive(Debug, Clone, Default)]
pub struct WaterGeometry {
    /// Lake triangles. The `feature` field indexes [`WaterGeometry::colors`].
    pub vertices: Vec<MapVertex>,
    pub indices: Vec<u32>,
    /// One colour per lake, so salinity can show on the map.
    pub colors: Vec<[f32; 4]>,
    /// Rivers big enough to carry cargo.
    pub navigable_rivers: Vec<BorderSegment>,
    /// Everything else.
    pub minor_rivers: Vec<BorderSegment>,
}

impl WaterGeometry {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty() && self.navigable_rivers.is_empty() && self.minor_rivers.is_empty()
    }
}

/// Draws lakes and rivers.
pub struct WaterLayer {
    fill_pipeline: wgpu::RenderPipeline,
    river_pipeline: wgpu::RenderPipeline,

    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    /// A second camera uniform holding the minor-river width.
    ///
    /// Two buffers rather than one rewritten between passes, because
    /// `Queue::write_buffer` is staged ahead of the whole command buffer: a
    /// second write would silently apply to both draws and every river would
    /// come out the same weight.
    minor_camera_buffer: wgpu::Buffer,
    minor_camera_bind_group: wgpu::BindGroup,
    color_bind_group: wgpu::BindGroup,
    river_color_bind_group: wgpu::BindGroup,

    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    navigable_buffer: wgpu::Buffer,
    navigable_count: u32,
    minor_buffer: wgpu::Buffer,
    minor_count: u32,

    style: WaterStyle,
    visible: bool,
}

impl WaterLayer {
    pub fn new(gpu: &GpuContext, geometry: &WaterGeometry, style: WaterStyle) -> Self {
        let device = &gpu.device;

        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water camera layout"),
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
            label: Some("water camera uniform"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });
        let minor_camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water minor river camera uniform"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let minor_camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water minor river camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: minor_camera_buffer.as_entire_binding(),
            }],
        });

        // --- Per-lake colours -------------------------------------------------
        let fallback = [to_rgba(style.fresh, 1.0)];
        let colors: &[[f32; 4]] = if geometry.colors.is_empty() {
            &fallback
        } else {
            &geometry.colors
        };
        let color_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water colour layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let color_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("water colours"),
            contents: bytemuck::cast_slice(colors),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let color_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water colours"),
            layout: &color_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: color_buffer.as_entire_binding(),
            }],
        });

        // --- River colour -----------------------------------------------------
        let river_color_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("water river colour layout"),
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
        let river_color_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("water river colour"),
            contents: bytemuck::cast_slice(&[to_rgba(style.river, 1.0)]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let river_color_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water river colour"),
            layout: &river_color_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: river_color_buffer.as_entire_binding(),
            }],
        });

        // --- Pipelines --------------------------------------------------------
        let fill_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/map.wgsl"));
        let river_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/border.wgsl"));

        let fill_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water fill"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("water fill layout"),
                    bind_group_layouts: &[Some(&camera_layout), Some(&color_layout)],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &fill_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<MapVertex>() as u64,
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

        let river_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water rivers"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("water river layout"),
                    bind_group_layouts: &[Some(&camera_layout), Some(&river_color_layout)],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &river_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<BorderSegment>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &river_shader,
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

        // --- Geometry ---------------------------------------------------------
        // wgpu rejects a zero-length buffer, so an empty layer still uploads one
        // degenerate element and simply never draws it.
        let placeholder_vertex = [MapVertex {
            position: [0.0, 0.0],
            feature: 0,
        }];
        let placeholder_segment = [BorderSegment {
            start: [0.0, 0.0],
            end: [0.0, 0.0],
        }];
        let vertices: &[MapVertex] = if geometry.vertices.is_empty() {
            &placeholder_vertex
        } else {
            &geometry.vertices
        };
        let indices: &[u32] = if geometry.indices.is_empty() {
            &[0, 0, 0]
        } else {
            &geometry.indices
        };
        let navigable: &[BorderSegment] = if geometry.navigable_rivers.is_empty() {
            &placeholder_segment
        } else {
            &geometry.navigable_rivers
        };
        let minor: &[BorderSegment] = if geometry.minor_rivers.is_empty() {
            &placeholder_segment
        } else {
            &geometry.minor_rivers
        };

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("water vertices"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("water indices"),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let navigable_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("navigable rivers"),
            contents: bytemuck::cast_slice(navigable),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let minor_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("minor rivers"),
            contents: bytemuck::cast_slice(minor),
            usage: wgpu::BufferUsages::VERTEX,
        });

        log::info!(
            "uploaded the water layer: {} lakes ({} triangles), {} navigable river segments, {} minor",
            geometry.colors.len(),
            geometry.indices.len() / 3,
            geometry.navigable_rivers.len(),
            geometry.minor_rivers.len(),
        );

        Self {
            fill_pipeline,
            river_pipeline,
            camera_buffer,
            camera_bind_group,
            minor_camera_buffer,
            minor_camera_bind_group,
            color_bind_group,
            river_color_bind_group,
            vertex_buffer,
            index_buffer,
            index_count: geometry.indices.len() as u32,
            navigable_buffer,
            navigable_count: geometry.navigable_rivers.len() as u32,
            minor_buffer,
            minor_count: geometry.minor_rivers.len() as u32,
            style,
            visible: true,
        }
    }

    pub fn style(&self) -> &WaterStyle {
        &self.style
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    /// Uploads per-frame data. Must run before [`WaterLayer::draw`].
    pub fn prepare(&mut self, queue: &wgpu::Queue, camera: &Camera2d) {
        let fade = river_fade(camera);
        queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform::new(camera, self.style.river_width * fade)),
        );
        queue.write_buffer(
            &self.minor_camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform::new(
                camera,
                self.style.minor_river_width * fade,
            )),
        );
    }

    /// Records the water draws into an already-begun render pass.
    ///
    /// Minor rivers first, then navigable ones, so that where a tributary meets
    /// the river it feeds the heavier line is the one drawn on top.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.visible {
            return;
        }

        pass.set_stencil_reference(LAND_STENCIL);

        if self.index_count > 0 {
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_pipeline(&self.fill_pipeline);
            pass.set_bind_group(1, &self.color_bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.index_count, 0, 0..1);
        }

        pass.set_pipeline(&self.river_pipeline);
        pass.set_bind_group(1, &self.river_color_bind_group, &[]);

        if self.minor_count > 0 {
            pass.set_bind_group(0, &self.minor_camera_bind_group, &[]);
            pass.set_vertex_buffer(0, self.minor_buffer.slice(..));
            pass.draw(0..6, 0..self.minor_count);
        }
        if self.navigable_count > 0 {
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_vertex_buffer(0, self.navigable_buffer.slice(..));
            pass.draw(0..6, 0..self.navigable_count);
        }
    }
}

/// Fades rivers out as the camera pulls back.
///
/// Zoomed all the way out, 2,500 rivers at a constant screen width turn the
/// continents into a hatched mess that hides the political map underneath.
/// They thin out instead, and come back as the player zooms in to where a
/// river is something they can act on.
fn river_fade(camera: &Camera2d) -> f32 {
    /// Half-view height, in degrees, at which rivers are fully drawn.
    const FULL: f32 = 20.0;
    /// Half-view height beyond which they are gone entirely. Higher than the
    /// province border's cut-off, so the rivers go before the borders do and
    /// the fully zoomed-out map is political rather than physical.
    const NONE: f32 = 45.0;

    ((NONE - camera.half_height()) / (NONE - FULL)).clamp(0.0, 1.0)
}

/// Water tests the land stencil but does not write it, exactly as the province
/// overlay does: a lake is clipped to the landmass containing it, so artwork
/// that spills a pixel into the sea is trimmed by the GPU.
fn masked_by_land() -> wgpu::DepthStencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Equal,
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
            write_mask: 0x00,
        },
        bias: wgpu::DepthBiasState::default(),
    }
}

fn to_rgba(color: Color, alpha: f32) -> [f32; 4] {
    let [r, g, b] = crate::colour_vision::adapt_linear(color.to_linear_rgb());
    [r, g, b, alpha]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_water_geometry_matches_the_vertex_layout() {
        // The pipeline declares these strides; a mismatch reads every attribute
        // after the first from the wrong offset.
        assert_eq!(std::mem::size_of::<MapVertex>(), 12);
        assert_eq!(std::mem::size_of::<BorderSegment>(), 16);
    }

    #[test]
    fn empty_geometry_reports_empty() {
        assert!(WaterGeometry::default().is_empty());
    }

    #[test]
    fn geometry_with_only_rivers_is_not_empty() {
        // Somewhere with rivers but no lakes still has a water layer worth
        // drawing, so the emptiness test must not key on lakes alone.
        let geometry = WaterGeometry {
            minor_rivers: vec![BorderSegment {
                start: [0.0, 0.0],
                end: [1.0, 1.0],
            }],
            ..Default::default()
        };
        assert!(!geometry.is_empty());
    }
}
