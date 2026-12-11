use egui_wgpu::wgpu;
use rs_cam_core::stock::stock_mesh::StockMesh;

use super::LineVertex;
use super::gpu_safety::{self, GpuLimits};

/// GPU vertex for per-vertex colored mesh rendering (simulation stock).
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ColoredMeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

impl ColoredMeshVertex {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ColoredMeshVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x3,
                },
            ],
        }
    }
}

/// One GPU buffer pair for a chunk of the simulation mesh.
pub struct SimMeshChunk {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
    /// Allocated byte capacity of `vertex_buffer`. Playback can rewrite into
    /// the existing buffer while the new mesh fits, avoiding expensive GPU
    /// buffer destruction/recreation on every frame.
    pub vertex_capacity_bytes: usize,
    /// Allocated byte capacity of `index_buffer`.
    pub index_capacity_bytes: usize,
}

/// Simulation result mesh uploaded to GPU, possibly split across multiple
/// buffer chunks when the mesh exceeds the device's max buffer size.
///
/// It used to carry a `generation` counter, documented as a
/// "callers compare against their last-seen generation" protocol. No caller
/// ever implemented it: the live paths branch on `chunks.len() == 1` and on
/// the colour fingerprint instead. Write-only state describing a protocol
/// that does not exist, deleted in P6 (audit §4.1, fix §6.16).
pub struct SimMeshGpuData {
    pub chunks: Vec<SimMeshChunk>,
    /// Cached color fingerprint: (num_vertices, viz_mode_tag, first+last color).
    /// Used by `update_colors_if_changed` to skip redundant color re-uploads.
    cached_color_fingerprint: ColorFingerprint,
}

/// Lightweight fingerprint to detect whether the color array has changed.
#[derive(Clone, Copy, PartialEq)]
struct ColorFingerprint {
    len: usize,
    first: [f32; 3],
    last: [f32; 3],
    /// Simple hash: sum of every 64th color entry for fast change detection.
    sample_sum: f32,
}

impl ColorFingerprint {
    #[expect(
        clippy::indexing_slicing,
        reason = "stride loop bounded by colors.len()"
    )]
    fn from_colors(colors: &[[f32; 3]]) -> Self {
        let len = colors.len();
        let first = colors.first().copied().unwrap_or([0.0; 3]);
        let last = colors.last().copied().unwrap_or([0.0; 3]);
        let mut sample_sum: f32 = 0.0;
        let stride = 64;
        let mut i = 0;
        while i < len {
            let c = colors[i];
            sample_sum += c[0] + c[1] + c[2];
            i += stride;
        }
        Self {
            len,
            first,
            last,
            sample_sum,
        }
    }
}

/// Compute per-vertex colors based on deviation from model surface.
///
/// Each entry in `deviations` is `sim_z - model_z` for that vertex:
/// - Positive = material remaining (stock not yet cut away)
/// - Negative = overcut (cut below the model surface)
/// - Zero = on target
///
/// Color mapping:
/// - Green: on target (deviation in ±0.1 mm)
/// - Blue: material remaining (deviation > 0.1 mm)
/// - Yellow: slight overcut (deviation in -0.5..−0.1 mm)
/// - Red: major overcut (deviation < -0.5 mm)
///
/// Returns one `[r, g, b]` per vertex.
pub fn deviation_colors(deviations: &[f32]) -> Vec<[f32; 3]> {
    deviations
        .iter()
        .map(|&d| super::colors::deviation_color(d))
        .collect()
}

/// The deviation colours for a shown stock mesh, or `None` when they do not
/// belong to it.
///
/// `deviations` holds one value per vertex of the run's final composite
/// mesh. The colours apply only when the shown mesh IS that mesh
/// (`mesh_is_final`) and has one vertex per value. A live, preview or
/// checkpoint mesh gets `None`, also when its vertex count is the same: its
/// vertex `i` is a different point. The caller then draws the plain stock
/// colours (render review 2026-10-09, F4).
#[must_use]
pub fn deviation_colors_for_mesh(
    deviations: Option<&[f32]>,
    mesh_is_final: bool,
    vertex_count: usize,
) -> Option<Vec<[f32; 3]>> {
    let deviations = deviations?;
    (mesh_is_final && deviations.len() == vertex_count).then(|| deviation_colors(deviations))
}

impl SimMeshGpuData {
    /// Upload a StockMesh to the GPU using its embedded wood-tone colors.
    /// Returns `None` if the buffer exceeds GPU device limits.
    #[expect(
        clippy::indexing_slicing,
        reason = "stride-3 loop bounded by num_verts = vertices.len()/3"
    )]
    pub fn from_heightmap_mesh(
        device: &wgpu::Device,
        limits: &GpuLimits,
        hm: &StockMesh,
    ) -> Option<Self> {
        let num_verts = hm.vertices.len() / 3;
        let colors: Vec<[f32; 3]> = if hm.colors.len() >= num_verts * 3 {
            (0..num_verts)
                .map(|i| [hm.colors[i * 3], hm.colors[i * 3 + 1], hm.colors[i * 3 + 2]])
                .collect()
        } else {
            vec![super::colors::SIM_STOCK_WOOD; num_verts]
        };
        Self::from_heightmap_mesh_colored(device, limits, hm, &colors)
    }

    /// Upload a StockMesh with per-vertex custom colors.
    /// `colors` is one `[r, g, b]` per vertex (from deviation_colors, height_gradient_colors, etc.).
    ///
    /// When the mesh exceeds the GPU's max buffer size, it is automatically
    /// split into multiple chunks so it still renders (just with more draw calls).
    /// Returns `None` only if the mesh is empty.
    pub fn from_heightmap_mesh_colored(
        device: &wgpu::Device,
        limits: &GpuLimits,
        hm: &StockMesh,
        colors: &[[f32; 3]],
    ) -> Option<Self> {
        if hm.indices.is_empty() {
            return None;
        }

        let mesh_verts = Self::build_vertex_data(hm, colors);
        let fingerprint = ColorFingerprint::from_colors(colors);

        let vertex_bytes = bytemuck::cast_slice::<_, u8>(&mesh_verts);
        let index_bytes = bytemuck::cast_slice::<_, u8>(&hm.indices);

        // Try single-buffer fast path first. Sim perf item A: a count past
        // `u32` takes the chunked path, whose chunks fit one buffer each.
        if vertex_bytes.len() <= limits.max_buffer_size
            && index_bytes.len() <= limits.max_buffer_size
            && let Ok(index_count) = u32::try_from(hm.indices.len())
            && let (Some(vb), Some(ib)) = (
                gpu_safety::try_create_buffer(
                    device,
                    limits,
                    "sim_mesh_vertices",
                    vertex_bytes,
                    wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                ),
                gpu_safety::try_create_buffer(
                    device,
                    limits,
                    "sim_mesh_indices",
                    index_bytes,
                    wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                ),
            )
        {
            return Some(Self {
                chunks: vec![SimMeshChunk {
                    vertex_buffer: vb,
                    index_buffer: ib,
                    index_count,
                    vertex_capacity_bytes: vertex_bytes.len(),
                    index_capacity_bytes: index_bytes.len(),
                }],
                cached_color_fingerprint: fingerprint,
            });
        }

        // Slow path: split the mesh into triangle-aligned chunks that each fit
        // in a single GPU buffer.
        tracing::info!(
            total_verts = mesh_verts.len(),
            total_indices = hm.indices.len(),
            max_buffer_mb = limits.max_buffer_size / (1024 * 1024),
            "Sim mesh exceeds single buffer — splitting into chunks"
        );

        let chunks = Self::upload_chunked(device, limits, &mesh_verts, &hm.indices);
        if chunks.is_empty() {
            return None;
        }

        Some(Self {
            chunks,
            cached_color_fingerprint: fingerprint,
        })
    }

    /// Split a mesh into GPU-buffer-sized chunks. Each chunk gets its own
    /// vertex and index buffer with re-based indices starting from 0.
    #[expect(
        clippy::indexing_slicing,
        reason = "triangle stride-3 access bounded by loop"
    )]
    fn upload_chunked(
        device: &wgpu::Device,
        limits: &GpuLimits,
        all_verts: &[ColoredMeshVertex],
        all_indices: &[u32],
    ) -> Vec<SimMeshChunk> {
        use wgpu::util::DeviceExt;

        let vert_size = std::mem::size_of::<ColoredMeshVertex>();
        let idx_size = std::mem::size_of::<u32>();
        // Leave 5% headroom below the buffer limit.
        let usable = (limits.max_buffer_size as f64 * 0.95) as usize;
        // Max triangles per chunk limited by both vertex and index buffer sizes.
        let max_verts_per_chunk = usable / vert_size;
        let max_indices_per_chunk = (usable / idx_size) / 3 * 3; // triangle-aligned
        let max_tris = (max_verts_per_chunk / 3).min(max_indices_per_chunk / 3);

        let num_tris = all_indices.len() / 3;
        let mut chunks = Vec::new();
        let mut tri_offset = 0;

        while tri_offset < num_tris {
            let chunk_tris = max_tris.min(num_tris - tri_offset);
            let chunk_idx_start = tri_offset * 3;
            let chunk_idx_end = chunk_idx_start + chunk_tris * 3;
            let chunk_indices = &all_indices[chunk_idx_start..chunk_idx_end];

            // Collect unique vertex indices and build a remapping table.
            let mut seen = std::collections::HashMap::new();
            let mut local_verts: Vec<ColoredMeshVertex> = Vec::new();
            let mut local_indices: Vec<u32> = Vec::with_capacity(chunk_indices.len());

            for &idx in chunk_indices {
                let local_idx = *seen.entry(idx).or_insert_with(|| {
                    // A chunk fits one GPU buffer, so its local ids fit
                    // `u32`; the fallback is never a wrapped id.
                    let li = u32::try_from(local_verts.len()).unwrap_or(u32::MAX);
                    if let Some(v) = all_verts.get(idx as usize) {
                        local_verts.push(*v);
                    }
                    li
                });
                local_indices.push(local_idx);
            }

            let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("sim_mesh_chunk_vertices"),
                contents: bytemuck::cast_slice(&local_verts),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            let index_bytes = bytemuck::cast_slice(&local_indices);
            let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("sim_mesh_chunk_indices"),
                contents: index_bytes,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            });

            chunks.push(SimMeshChunk {
                vertex_buffer: vb,
                index_buffer: ib,
                index_count: u32::try_from(local_indices.len()).unwrap_or(u32::MAX),
                vertex_capacity_bytes: bytemuck::cast_slice::<_, u8>(&local_verts).len(),
                index_capacity_bytes: index_bytes.len(),
            });

            tri_offset += chunk_tris;
        }

        tracing::info!(
            chunk_count = chunks.len(),
            "Sim mesh chunked for GPU upload"
        );
        chunks
    }

    /// Rewrite the already-allocated single-chunk GPU buffers if the new mesh
    /// fits inside their existing capacities.
    ///
    /// Playback changes mesh vertices every refresh and may change index count
    /// as holes/cavities appear. Reusing buffers avoids the Vulkan/kernel cost
    /// of destroying/recreating large buffers on every playback frame. Returns
    /// `false` when the mesh no longer fits or the data is chunked, in which
    /// case callers should rebuild via [`Self::from_heightmap_mesh_colored`].
    pub fn update_mesh_if_fits(
        &mut self,
        queue: &wgpu::Queue,
        hm: &StockMesh,
        colors: &[[f32; 3]],
    ) -> bool {
        #[expect(clippy::indexing_slicing, reason = "length checked on the line above.")]
        let Some(chunk) = (self.chunks.len() == 1).then(|| &mut self.chunks[0]) else {
            return false;
        };
        if hm.indices.is_empty() {
            return false;
        }

        let mesh_verts = Self::build_vertex_data(hm, colors);
        let vertex_bytes = bytemuck::cast_slice::<_, u8>(&mesh_verts);
        let index_bytes = bytemuck::cast_slice::<_, u8>(&hm.indices);
        if vertex_bytes.len() > chunk.vertex_capacity_bytes
            || index_bytes.len() > chunk.index_capacity_bytes
        {
            return false;
        }

        let Ok(index_count) = u32::try_from(hm.indices.len()) else {
            return false;
        };
        queue.write_buffer(&chunk.vertex_buffer, 0, vertex_bytes);
        queue.write_buffer(&chunk.index_buffer, 0, index_bytes);
        chunk.index_count = index_count;
        self.cached_color_fingerprint = ColorFingerprint::from_colors(colors);
        true
    }

    /// Re-upload colors only if they differ from the cached fingerprint.
    ///
    /// When only the viz mode changes (not the geometry), this avoids rebuilding
    /// the full vertex buffer from scratch when the colors haven't actually changed.
    /// Returns `true` if the buffer was updated, `false` if skipped.
    ///
    /// Note: for multi-chunk meshes, this only works for single-chunk data (the
    /// common case). Multi-chunk meshes require a full rebuild via `from_heightmap_mesh_colored`.
    pub fn update_colors_if_changed(
        &mut self,
        queue: &wgpu::Queue,
        hm: &StockMesh,
        colors: &[[f32; 3]],
    ) -> bool {
        let new_fingerprint = ColorFingerprint::from_colors(colors);
        if new_fingerprint == self.cached_color_fingerprint {
            return false;
        }

        // Fast path: single chunk — write directly.
        #[expect(clippy::indexing_slicing, reason = "length checked on the line above.")]
        if self.chunks.len() == 1 {
            let mesh_verts = Self::build_vertex_data(hm, colors);
            queue.write_buffer(
                &self.chunks[0].vertex_buffer,
                0,
                bytemuck::cast_slice(&mesh_verts),
            );
            self.cached_color_fingerprint = new_fingerprint;
            return true;
        }

        // Multi-chunk: can't do incremental update, so report `false` and let
        // the caller rebuild through `from_heightmap_mesh_colored`.
        false
    }

    /// Build the full vertex array (positions + normals + colors) from a StockMesh.
    #[expect(
        clippy::indexing_slicing,
        reason = "stride-3 loops bounded by vertex/index counts"
    )]
    fn build_vertex_data(hm: &StockMesh, colors: &[[f32; 3]]) -> Vec<ColoredMeshVertex> {
        let num_verts = hm.vertices.len() / 3;
        // One colour per vertex. A shorter list was filled in silently and
        // hid colours made for another mesh (render review 2026-10-09, F4).
        debug_assert_eq!(
            colors.len(),
            num_verts,
            "a sim mesh colour list must have one colour per vertex"
        );
        let mut mesh_verts = Vec::with_capacity(num_verts);

        for i in 0..num_verts {
            mesh_verts.push(ColoredMeshVertex {
                position: [
                    hm.vertices[i * 3],
                    hm.vertices[i * 3 + 1],
                    hm.vertices[i * 3 + 2],
                ],
                normal: [0.0, 0.0, 1.0],
                color: colors
                    .get(i)
                    .copied()
                    .unwrap_or(super::colors::SIM_STOCK_WOOD),
            });
        }

        // Compute per-face normals and accumulate to vertices
        let num_tris = hm.indices.len() / 3;
        let mut normals = vec![[0.0f32; 3]; num_verts];

        for t in 0..num_tris {
            let i0 = hm.indices[t * 3] as usize;
            let i1 = hm.indices[t * 3 + 1] as usize;
            let i2 = hm.indices[t * 3 + 2] as usize;

            let v0 = &mesh_verts[i0].position;
            let v1 = &mesh_verts[i1].position;
            let v2 = &mesh_verts[i2].position;

            let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
            let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
            let n = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];

            for idx in [i0, i1, i2] {
                normals[idx][0] += n[0];
                normals[idx][1] += n[1];
                normals[idx][2] += n[2];
            }
        }

        // Normalize and assign
        for (i, n) in normals.iter().enumerate() {
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len > 1e-8 {
                mesh_verts[i].normal = [n[0] / len, n[1] / len, n[2] / len];
            }
        }

        mesh_verts
    }
}

/// Tool model visualization: a simple wireframe representation of the tool at a position.
/// Uses line segments to draw the tool outline (simpler than a mesh, no new pipeline needed).
pub struct ToolModelGpuData {
    pub vertex_buffer: wgpu::Buffer,
    pub vertex_count: u32,
}

/// Which geometric shape to draw for the tool wireframe.
#[derive(Debug, Clone, Copy)]
pub enum ToolShape {
    FlatEnd,
    BallNose,
    BullNose,
    VBit,
    TaperedBallNose,
}

/// Full tool geometry for wireframe rendering.
#[derive(Debug, Clone, Copy)]
pub struct ToolGeometry {
    pub radius: f32,
    pub cutting_length: f32,
    pub shape: ToolShape,
    /// Corner radius for BullNose tools.
    pub corner_radius: f32,
    /// Full included angle in degrees for VBit tools.
    pub included_angle: f32,
    /// The radius of the flat tip face of a VBit tool (`0.0` for a sharp
    /// point), from `ToolConfig::v_tip_planning_mm`.
    pub tip_radius: f32,
    /// Half-angle in degrees for TaperedBallNose tools.
    pub taper_half_angle: f32,
}

/// The holder has no length in the tool model: it starts at the holder
/// face and continues upward (`rs_cam_core::tool::body::SpanTop::Open`).
/// A head part with no height that is the last part of its list has no top
/// either. A drawing must stop somewhere, so it draws such a part this many
/// part diameters tall. A drawing choice, not a model value.
pub(crate) const HOLDER_DRAW_LENGTH_OVER_DIAMETER: f32 = 1.0;

/// A shelf has no width limit and no height in the head model
/// (`rs_cam_core::machine::head`). The 3D ghost draws it this many times
/// the widest part radius wide. A drawing choice, not a model value.
pub(crate) const SHELF_DRAW_RADIUS_OVER_WIDEST: f32 = 1.5;

/// The 3D ghost draws a shelf this many times its drawn radius tall. A
/// drawing choice, not a model value.
pub(crate) const SHELF_DRAW_HEIGHT_OVER_RADIUS: f32 = 0.25;

/// The radius (mm) the 3D ghost gives a shelf when no head part has a
/// width. A drawing choice, not a model value.
pub(crate) const SHELF_DRAW_MIN_RADIUS_MM: f32 = 10.0;

/// One head part as a drawing reads it (H2). Heights are in mm above the
/// tip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadDrawPart {
    /// The bottom of the part.
    pub bottom: f32,
    /// The top of the part: its height above the bottom, or the drawing
    /// length of a part with no top ([`HOLDER_DRAW_LENGTH_OVER_DIAMETER`]).
    /// A shelf has `top == bottom`; the drawing gives it its own height.
    pub top: f32,
    /// Half the part diameter. A shelf has 0: it has no width limit.
    pub radius: f32,
    /// A shelf: no width limit.
    pub shelf: bool,
    /// A soft part (a brush). The drawing draws it lighter.
    pub soft: bool,
}

/// The parts of a head in drawing order, from core's one walk of the head
/// (`MachineHead::part_spans`): the fixed parts from the holder face up,
/// then the shoe parts from the brush end up. The shoe is in the walk only
/// at a gap; a raised or removed shoe is not in the model
/// (`ShoePosition::Clear`). A hard part is a contact zone of the mounted
/// body (`MountedBody::zones`), at the same bottom and radius; the drawing
/// adds the soft parts and the part tops, which no check reads.
#[must_use]
pub fn head_draw_parts(spans: &[rs_cam_core::machine::head::PartSpan<'_>]) -> Vec<HeadDrawPart> {
    use rs_cam_core::machine::head::PartKind;
    spans
        .iter()
        .enumerate()
        .map(|(index, span)| {
            let part = span.part;
            let bottom = span.bottom_mm as f32;
            let soft = part.kind == PartKind::Soft;
            match part.diameter_mm {
                None => HeadDrawPart {
                    bottom,
                    top: bottom,
                    radius: 0.0,
                    shelf: true,
                    soft,
                },
                Some(diameter) => {
                    // The last part of its own list with no height has no
                    // top in the model: draw it a drawing length tall.
                    let last = spans
                        .get(index + 1)
                        .is_none_or(|next| next.kind != span.kind);
                    let height = if part.height_mm <= 0.0 && last {
                        diameter * f64::from(HOLDER_DRAW_LENGTH_OVER_DIAMETER)
                    } else {
                        part.height_mm
                    };
                    HeadDrawPart {
                        bottom,
                        top: (span.bottom_mm + height) as f32,
                        radius: (diameter / 2.0) as f32,
                        shelf: false,
                        soft,
                    }
                }
            }
        })
        .collect()
}

/// The radius the 3D ghost draws a shelf with: a multiple of the widest
/// part radius of `parts`.
#[must_use]
pub fn shelf_draw_radius(parts: &[HeadDrawPart]) -> f32 {
    let widest = parts.iter().map(|part| part.radius).fold(0.0_f32, f32::max);
    if widest > 0.0 {
        widest * SHELF_DRAW_RADIUS_OVER_WIDEST
    } else {
        SHELF_DRAW_MIN_RADIUS_MM
    }
}

/// The shank as a drawing reads it, from the `Shank` zone of the mounted
/// body. Heights are in mm above the tip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShankDraw {
    /// The zone bottom: the flute top.
    pub bottom: f32,
    /// The zone top: the holder face.
    pub top: f32,
    /// The zone radius.
    pub radius: f32,
}

/// The body above the cutter as both drawings read it (P22-0c-5, design
/// D7): the tool panel preview and the simulation tool mesh. Every span and
/// radius comes from `MountedBody::zones` (the shank, the holder face) or
/// from core's walk of the head (`MachineHead::part_spans`, whose hard
/// parts are the head zones). No drawing re-derives a span.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolBodyDraw {
    /// The `Shank` zone; `None` when the body shows no shank.
    pub shank: Option<ShankDraw>,
    /// H2: the machine head parts above the holder face, and the dust shoe
    /// at the gap of the check ([`head_draw_parts`]).
    pub head: Vec<HeadDrawPart>,
    /// The holder face (mm above the tip).
    pub holder_face: f32,
}

impl ToolBodyDraw {
    /// The drawing of `tool` mounted in `head` with the shoe at `shoe`.
    #[must_use]
    pub fn of(
        tool: &rs_cam_core::tool::ToolDefinition,
        head: &rs_cam_core::machine::head::MachineHead,
        shoe: rs_cam_core::machine::head::ShoePosition,
    ) -> Self {
        use rs_cam_core::tool::body::{ContactKind, ContactRadius, SpanTop, Zone};
        let fit = rs_cam_core::machine::head::HeadFit {
            head: std::sync::Arc::new(head.clone()),
            shoe,
        };
        let mounted = tool.mounted(&fit);
        let holder_face = mounted.body().holder_face_mm();
        let shank = mounted.zones().into_iter().find_map(|zone| match zone {
            Zone::Contact(contact) => match (contact.kind, contact.outer, contact.span.top) {
                (ContactKind::Shank, ContactRadius::Mm(radius), SpanTop::At(top)) => {
                    Some(ShankDraw {
                        bottom: contact.span.bottom_mm as f32,
                        top: top as f32,
                        radius: radius as f32,
                    })
                }
                (ContactKind::Shank, ContactRadius::Shelf, _)
                | (ContactKind::Shank, _, SpanTop::Open)
                | (
                    ContactKind::Core
                    | ContactKind::FluteTop
                    | ContactKind::Holder
                    | ContactKind::Shoe,
                    _,
                    _,
                ) => None,
            },
            Zone::Cutting(_) => None,
        });
        Self {
            shank,
            head: head_draw_parts(&head.part_spans(holder_face, shoe)),
            holder_face: holder_face as f32,
        }
    }
}

impl ToolGeometry {
    /// Build from a `ToolConfig`, deriving all fields.
    ///
    /// Note: `radius` is set from `tool.diameter` (the UI/project diameter), not from
    /// `MillingCutter::diameter()`. For tapered ball endmills these differ — the trait
    /// returns shaft_diameter while the UI stores ball_diameter. The wireframe tip arc
    /// needs ball_diameter.
    pub fn from_tool_config(tool: &crate::state::job::ToolConfig) -> Self {
        use crate::state::job::ToolType;
        let shape = match tool.tool_type {
            ToolType::EndMill => ToolShape::FlatEnd,
            ToolType::BallNose => ToolShape::BallNose,
            ToolType::BullNose => ToolShape::BullNose,
            ToolType::VBit => ToolShape::VBit,
            ToolType::TaperedBallNose => ToolShape::TaperedBallNose,
        };
        Self {
            radius: (tool.diameter / 2.0) as f32,
            cutting_length: tool.cutting_length_planning_mm() as f32,
            shape,
            corner_radius: tool.corner_radius as f32,
            included_angle: tool.included_angle as f32,
            tip_radius: (tool.v_tip_planning_mm() / 2.0) as f32,
            taper_half_angle: tool.taper_half_angle_planning_deg() as f32,
        }
    }
}

impl ToolModelGpuData {
    /// Generate wireframe for the complete tool assembly with a custom cutter color.
    /// Used by simulation playback to tint the cutter by live deflection while
    /// leaving shank/holder colors stable.
    pub fn from_tool_assembly_colored(
        device: &wgpu::Device,
        geom: &ToolGeometry,
        info: &ToolBodyDraw,
        position: [f32; 3],
        cutter_color: [f32; 3],
    ) -> Self {
        use wgpu::util::DeviceExt;

        let shank_color = super::colors::TOOL_SHANK.array();
        let holder_color = super::colors::TOOL_HOLDER.array();
        let segments: usize = 24;
        let mut verts = Vec::new();

        let tip_z = position[2];
        let r = geom.radius;

        // --- Cutter body (per-shape wireframe) ---
        let cutter_ctx = ToolWireCtx {
            cx: position[0],
            cy: position[1],
            segments,
            color: cutter_color,
        };

        match geom.shape {
            ToolShape::FlatEnd => {
                cutter_ctx.draw_flat_end(&mut verts, tip_z, r, geom.cutting_length);
            }
            ToolShape::BallNose => {
                cutter_ctx.draw_ball_nose(&mut verts, tip_z, r, geom.cutting_length);
            }
            ToolShape::BullNose => {
                let cr = geom.corner_radius.min(r);
                cutter_ctx.draw_bull_nose(&mut verts, tip_z, r, cr, geom.cutting_length);
            }
            ToolShape::VBit => {
                cutter_ctx.draw_vbit(
                    &mut verts,
                    tip_z,
                    r,
                    geom.included_angle,
                    geom.tip_radius,
                    geom.cutting_length,
                );
            }
            ToolShape::TaperedBallNose => {
                cutter_ctx.draw_tapered_ball_nose(
                    &mut verts,
                    tip_z,
                    r,
                    geom.taper_half_angle,
                    geom.cutting_length,
                );
            }
        }

        // --- Shank cylinder (the `Shank` zone) ---
        if let Some(shank) = info.shank
            && shank.radius > 0.01
            && shank.top - shank.bottom > 0.01
        {
            let shank_bottom_z = tip_z + shank.bottom;
            let shank_top_z = tip_z + shank.top;
            let sr = shank.radius;

            let shank_ctx = ToolWireCtx {
                cx: position[0],
                cy: position[1],
                segments,
                color: shank_color,
            };
            shank_ctx.push_circle(&mut verts, shank_bottom_z, sr);
            shank_ctx.push_circle(&mut verts, shank_top_z, sr);
            shank_ctx.push_verticals(&mut verts, sr, shank_bottom_z, sr, shank_top_z);
        }

        // --- Head parts (H2) ---
        // The fixed parts sit on the holder face, at the stickout above the
        // tip; the shoe sits at its gap. A soft part draws lighter. A shelf
        // has no width limit, so it draws as a wide flat disc.
        let shelf_r = shelf_draw_radius(&info.head);
        for part in &info.head {
            let color = if part.soft {
                super::colors::TOOL_HEAD_SOFT.array()
            } else {
                holder_color
            };
            let ctx = ToolWireCtx {
                cx: position[0],
                cy: position[1],
                segments,
                color,
            };
            let (r, bottom_z, top_z) = if part.shelf {
                (
                    shelf_r,
                    tip_z + part.bottom,
                    tip_z + part.bottom + shelf_r * SHELF_DRAW_HEIGHT_OVER_RADIUS,
                )
            } else {
                (part.radius, tip_z + part.bottom, tip_z + part.top)
            };
            if r <= 0.01 {
                continue;
            }
            ctx.push_circle(&mut verts, bottom_z, r);
            if top_z - bottom_z > 0.01 {
                ctx.push_circle(&mut verts, top_z, r);
                ctx.push_verticals(&mut verts, r, bottom_z, r, top_z);
            }
        }

        if verts.is_empty() {
            verts.push(LineVertex {
                position: [0.0; 3],
                color: [0.0; 3],
            });
        }

        let vertex_count = verts.len() as u32;
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tool_model"),
            contents: bytemuck::cast_slice(&verts),
            usage: wgpu::BufferUsages::VERTEX,
        });

        Self {
            vertex_buffer,
            vertex_count,
        }
    }
}

/// Shared context for tool wireframe drawing to reduce argument count.
struct ToolWireCtx {
    cx: f32,
    cy: f32,
    segments: usize,
    color: [f32; 3],
}

impl ToolWireCtx {
    /// Add a circle of line segments at the given z height and radius.
    fn push_circle(&self, verts: &mut Vec<LineVertex>, z: f32, radius: f32) {
        for i in 0..self.segments {
            let a0 = std::f32::consts::TAU * (i as f32) / (self.segments as f32);
            let a1 = std::f32::consts::TAU * ((i + 1) as f32) / (self.segments as f32);
            verts.push(LineVertex {
                position: [self.cx + radius * a0.cos(), self.cy + radius * a0.sin(), z],
                color: self.color,
            });
            verts.push(LineVertex {
                position: [self.cx + radius * a1.cos(), self.cy + radius * a1.sin(), z],
                color: self.color,
            });
        }
    }

    /// Add 4 vertical lines connecting two circles at 90-degree intervals.
    fn push_verticals(
        &self,
        verts: &mut Vec<LineVertex>,
        bottom_r: f32,
        bottom_z: f32,
        top_r: f32,
        top_z: f32,
    ) {
        for i in 0..4 {
            let a = std::f32::consts::TAU * (i as f32) / 4.0;
            verts.push(LineVertex {
                position: [
                    self.cx + bottom_r * a.cos(),
                    self.cy + bottom_r * a.sin(),
                    bottom_z,
                ],
                color: self.color,
            });
            verts.push(LineVertex {
                position: [self.cx + top_r * a.cos(), self.cy + top_r * a.sin(), top_z],
                color: self.color,
            });
        }
    }

    /// Add hemisphere arcs (XZ and YZ planes) centered at center_z.
    fn push_hemisphere_arcs(&self, verts: &mut Vec<LineVertex>, center_z: f32, radius: f32) {
        for i in 0..self.segments {
            let a0 = std::f32::consts::PI * (i as f32) / (self.segments as f32);
            let a1 = std::f32::consts::PI * ((i + 1) as f32) / (self.segments as f32);
            // XZ arc
            verts.push(LineVertex {
                position: [
                    self.cx + radius * a0.sin(),
                    self.cy,
                    center_z - radius * a0.cos(),
                ],
                color: self.color,
            });
            verts.push(LineVertex {
                position: [
                    self.cx + radius * a1.sin(),
                    self.cy,
                    center_z - radius * a1.cos(),
                ],
                color: self.color,
            });
            // YZ arc
            verts.push(LineVertex {
                position: [
                    self.cx,
                    self.cy + radius * a0.sin(),
                    center_z - radius * a0.cos(),
                ],
                color: self.color,
            });
            verts.push(LineVertex {
                position: [
                    self.cx,
                    self.cy + radius * a1.sin(),
                    center_z - radius * a1.cos(),
                ],
                color: self.color,
            });
        }
    }

    /// Flat end mill: bottom circle + top circle + 4 verticals.
    fn draw_flat_end(&self, verts: &mut Vec<LineVertex>, tip_z: f32, r: f32, cutting_length: f32) {
        let top_z = tip_z + cutting_length;
        self.push_circle(verts, tip_z, r);
        self.push_circle(verts, top_z, r);
        self.push_verticals(verts, r, tip_z, r, top_z);
    }

    /// Ball nose: hemisphere at bottom + cylinder above.
    fn draw_ball_nose(&self, verts: &mut Vec<LineVertex>, tip_z: f32, r: f32, cutting_length: f32) {
        let body_bottom = tip_z + r;
        let top_z = tip_z + cutting_length;
        self.push_circle(verts, body_bottom, r);
        self.push_circle(verts, top_z, r);
        self.push_verticals(verts, r, body_bottom, r, top_z);
        self.push_hemisphere_arcs(verts, body_bottom, r);
    }

    /// Bull nose: flat bottom with rounded corners (torus profile).
    fn draw_bull_nose(
        &self,
        verts: &mut Vec<LineVertex>,
        tip_z: f32,
        r: f32,
        corner_radius: f32,
        cutting_length: f32,
    ) {
        let cr = corner_radius;
        let inner_r = r - cr;
        let body_bottom = tip_z + cr;
        let top_z = tip_z + cutting_length;

        self.push_circle(verts, tip_z, inner_r);
        self.push_circle(verts, body_bottom, r);
        self.push_circle(verts, top_z, r);
        self.push_verticals(verts, r, body_bottom, r, top_z);

        // Corner radius arcs at 4 cardinal points
        let arc_segments = self.segments / 2;
        for i in 0..4 {
            let a = std::f32::consts::TAU * (i as f32) / 4.0;
            let arc_cx = self.cx + inner_r * a.cos();
            let arc_cy = self.cy + inner_r * a.sin();
            for j in 0..arc_segments {
                let t0 = std::f32::consts::FRAC_PI_2 * (j as f32) / (arc_segments as f32);
                let t1 = std::f32::consts::FRAC_PI_2 * ((j + 1) as f32) / (arc_segments as f32);
                let r0_offset = cr * t0.sin();
                let z0_offset = cr * t0.cos();
                let r1_offset = cr * t1.sin();
                let z1_offset = cr * t1.cos();
                verts.push(LineVertex {
                    position: [
                        arc_cx + r0_offset * a.cos(),
                        arc_cy + r0_offset * a.sin(),
                        body_bottom - z0_offset,
                    ],
                    color: self.color,
                });
                verts.push(LineVertex {
                    position: [
                        arc_cx + r1_offset * a.cos(),
                        arc_cy + r1_offset * a.sin(),
                        body_bottom - z1_offset,
                    ],
                    color: self.color,
                });
            }
        }
    }

    /// V-bit: the flat tip face (a point for a sharp bit), then the cone
    /// from the tip rim to the cutting diameter. The cone height is the
    /// flank height of the core owner (`rs_cam_core::tool::vbit_flank_height`).
    fn draw_vbit(
        &self,
        verts: &mut Vec<LineVertex>,
        tip_z: f32,
        r: f32,
        included_angle_deg: f32,
        tip_radius: f32,
        cutting_length: f32,
    ) {
        let tan_half = (f64::from(included_angle_deg) * 0.5).to_radians().tan();
        let cone_height = if tan_half.abs() > 1e-6 {
            rs_cam_core::tool::vbit_flank_height(tan_half, f64::from(tip_radius), f64::from(r))
                as f32
        } else {
            cutting_length
        };
        let cone_height = cone_height.min(cutting_length);
        let cone_top_z = tip_z + cone_height;
        let top_z = tip_z + cutting_length;

        self.push_circle(verts, cone_top_z, r);

        if cone_height < cutting_length - 0.01 {
            self.push_circle(verts, top_z, r);
            self.push_verticals(verts, r, cone_top_z, r, top_z);
        }

        if tip_radius > 0.0 {
            self.push_circle(verts, tip_z, tip_radius);
        }
        for i in 0..4 {
            let a = std::f32::consts::TAU * (i as f32) / 4.0;
            verts.push(LineVertex {
                position: [
                    self.cx + tip_radius * a.cos(),
                    self.cy + tip_radius * a.sin(),
                    tip_z,
                ],
                color: self.color,
            });
            verts.push(LineVertex {
                position: [self.cx + r * a.cos(), self.cy + r * a.sin(), cone_top_z],
                color: self.color,
            });
        }
    }

    /// Tapered ball nose: partial ball arc at tip + tapered cone to cutting length.
    ///
    /// The ball and cone meet tangentially at `r_contact = ball_r * cos(alpha)`,
    /// `h_contact = ball_r * (1 - sin(alpha))`, which is below the ball equator.
    fn draw_tapered_ball_nose(
        &self,
        verts: &mut Vec<LineVertex>,
        tip_z: f32,
        r: f32,
        taper_half_angle_deg: f32,
        cutting_length: f32,
    ) {
        let alpha = taper_half_angle_deg.to_radians();
        let ball_r = r;
        let ball_center_z = tip_z + ball_r;

        // Tangent junction between ball and cone
        let r_contact = ball_r * alpha.cos();
        let h_contact = ball_r * (1.0 - alpha.sin());
        let junction_z = tip_z + h_contact;

        // Ball arc spans from -arc_angle to +arc_angle around the tip
        let arc_angle = std::f32::consts::FRAC_PI_2 - alpha;
        self.push_ball_arcs(verts, ball_center_z, ball_r, arc_angle);
        self.push_circle(verts, junction_z, r_contact);

        // Cone from junction to top of cutting length
        let cone_height = cutting_length - h_contact;
        let top_r = if cone_height > 0.0 {
            r_contact + cone_height * alpha.tan()
        } else {
            r_contact
        };
        let top_z = tip_z + cutting_length;

        self.push_circle(verts, top_z, top_r);
        self.push_verticals(verts, r_contact, junction_z, top_r, top_z);
    }

    /// Draw arcs in XZ and YZ planes spanning symmetrically from -max_angle to
    /// +max_angle around the bottom pole of a sphere centered at `center_z`.
    fn push_ball_arcs(
        &self,
        verts: &mut Vec<LineVertex>,
        center_z: f32,
        radius: f32,
        max_angle: f32,
    ) {
        let span = 2.0 * max_angle;
        for i in 0..self.segments {
            let a0 = -max_angle + span * (i as f32) / (self.segments as f32);
            let a1 = -max_angle + span * ((i + 1) as f32) / (self.segments as f32);
            // XZ arc
            verts.push(LineVertex {
                position: [
                    self.cx + radius * a0.sin(),
                    self.cy,
                    center_z - radius * a0.cos(),
                ],
                color: self.color,
            });
            verts.push(LineVertex {
                position: [
                    self.cx + radius * a1.sin(),
                    self.cy,
                    center_z - radius * a1.cos(),
                ],
                color: self.color,
            });
            // YZ arc
            verts.push(LineVertex {
                position: [
                    self.cx,
                    self.cy + radius * a0.sin(),
                    center_z - radius * a0.cos(),
                ],
                color: self.color,
            });
            verts.push(LineVertex {
                position: [
                    self.cx,
                    self.cy + radius * a1.sin(),
                    center_z - radius * a1.cos(),
                ],
                color: self.color,
            });
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code; a failed lookup is a failed test."
)]
mod head_draw_tests {
    use super::*;
    use rs_cam_core::machine::head::{MachineHead, ShoePosition};

    #[test]
    fn the_ghost_draws_the_head_parts_and_the_shoe_at_its_gap_h2() {
        let head = MachineHead::dust_shoe();
        let parts = head_draw_parts(&head.part_spans(45.0, ShoePosition::At { gap_mm: 25.0 }));
        // Collet nut 45..75, spindle shelf at 75, brush 25..50 (soft),
        // plate 50..55, shoe mount shelf at 55.
        assert_eq!(parts.len(), 5);
        assert_eq!(
            (parts[0].bottom, parts[0].top, parts[0].radius),
            (45.0, 75.0, 10.0)
        );
        assert!(parts[1].shelf && parts[1].bottom == 75.0);
        assert!(parts[2].soft && !parts[2].shelf);
        assert_eq!(
            (parts[2].bottom, parts[2].top, parts[2].radius),
            (25.0, 50.0, 40.0)
        );
        assert!(!parts[3].soft);
        assert_eq!((parts[3].bottom, parts[3].top), (50.0, 55.0));
        assert!(parts[4].shelf && parts[4].bottom == 55.0);
        assert_eq!(
            shelf_draw_radius(&parts),
            40.0 * SHELF_DRAW_RADIUS_OVER_WIDEST
        );

        // A raised or removed shoe is not in the model: no shoe part draws.
        assert_eq!(
            head_draw_parts(&head.part_spans(45.0, ShoePosition::Clear)).len(),
            2
        );
    }

    #[test]
    fn the_unmodelled_head_draws_the_old_holder_h2() {
        let parts =
            head_draw_parts(&MachineHead::unmodelled().part_spans(30.0, ShoePosition::Clear));
        assert_eq!(parts.len(), 1);
        // One part of 25 mm diameter at the holder face, with no top in the
        // model: one diameter tall, as the holder drew before H2.
        assert_eq!(
            (parts[0].bottom, parts[0].top, parts[0].radius),
            (30.0, 55.0, 12.5)
        );
    }

    /// P22-0c-5 (design D7): the drawn body is the zone table. For every
    /// tool kind, a stickout longer and shorter than the flutes, and three
    /// heads, the drawn shank is the `Shank` zone and the drawn hard head
    /// parts are the head zones of `MountedBody::zones`, in order, at the
    /// same bottom and radius.
    #[test]
    fn the_drawn_body_is_the_zone_table_p22_0c_5() {
        use rs_cam_core::compute::tool_config::ToolMaterial;
        use rs_cam_core::machine::head::HeadFit;
        use rs_cam_core::tool::body::{ContactKind, ContactRadius, SpanTop, Zone};
        use rs_cam_core::tool::{
            BallEndmill, FlatEndmill, MillingCutter, TaperedBallEndmill, ToolDefinition,
        };
        let cutters = |flute: f64| -> Vec<Box<dyn MillingCutter>> {
            vec![
                Box::new(FlatEndmill::new(6.0, flute)),
                Box::new(BallEndmill::new(6.0, flute)),
                Box::new(TaperedBallEndmill::new(2.0, 5.0, 6.0, flute).unwrap()),
            ]
        };
        let heads = [
            (MachineHead::unmodelled(), ShoePosition::Clear),
            (MachineHead::dust_shoe(), ShoePosition::At { gap_mm: 25.0 }),
            (MachineHead::bare_collet(), ShoePosition::Clear),
        ];
        let mut checked_shank = 0;
        for stickout in [45.0, 15.0] {
            for cutter in cutters(20.0) {
                let tool = ToolDefinition::new(cutter, 8.0, stickout, 2, ToolMaterial::Carbide);
                for (head, shoe) in &heads {
                    let drawn = ToolBodyDraw::of(&tool, head, *shoe);
                    let fit = HeadFit {
                        head: std::sync::Arc::new(head.clone()),
                        shoe: *shoe,
                    };
                    let zones = tool.mounted(&fit).zones();
                    let shank = zones.iter().find_map(|zone| match zone {
                        Zone::Contact(c) if c.kind == ContactKind::Shank => Some(c.clone()),
                        Zone::Contact(_) | Zone::Cutting(_) => None,
                    });
                    match (&shank, drawn.shank) {
                        (Some(zone), Some(draw)) => {
                            checked_shank += 1;
                            assert_eq!(draw.bottom, zone.span.bottom_mm as f32);
                            let SpanTop::At(top) = zone.span.top else {
                                panic!("a shank zone has a top");
                            };
                            assert_eq!(draw.top, top as f32);
                            assert_eq!(ContactRadius::Mm(f64::from(draw.radius)), {
                                let ContactRadius::Mm(r) = zone.outer else {
                                    panic!("a shank zone has a radius");
                                };
                                ContactRadius::Mm(f64::from(r as f32))
                            });
                        }
                        (None, None) => {}
                        (zone, draw) => panic!("shank zone {zone:?} vs drawn {draw:?}"),
                    }
                    let head_zones: Vec<(f32, f32, bool)> = zones
                        .iter()
                        .filter_map(|zone| match zone {
                            Zone::Contact(c) => match c.kind {
                                ContactKind::Holder | ContactKind::Shoe => Some(match c.outer {
                                    ContactRadius::Mm(r) => {
                                        (c.span.bottom_mm as f32, r as f32, false)
                                    }
                                    ContactRadius::Shelf => (c.span.bottom_mm as f32, 0.0, true),
                                }),
                                ContactKind::Core | ContactKind::FluteTop | ContactKind::Shank => {
                                    None
                                }
                            },
                            Zone::Cutting(_) => None,
                        })
                        .collect();
                    let drawn_hard: Vec<(f32, f32, bool)> = drawn
                        .head
                        .iter()
                        .filter(|part| !part.soft)
                        .map(|part| (part.bottom, part.radius, part.shelf))
                        .collect();
                    assert_eq!(drawn_hard, head_zones, "stickout {stickout}, {}", head.name);
                    assert_eq!(drawn.holder_face, stickout as f32);
                }
            }
        }
        assert!(checked_shank > 0, "the fixture draws a shank");
    }
}
