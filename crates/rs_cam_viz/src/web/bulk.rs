//! Meshes, paths and times as binary arrays (`API.md` section 3).
//!
//! Every position is in the VIEW frame of a setup: the setup turn is done
//! and the stock corner is at the origin. The frame rules are the ones of
//! the viewport (`state::job`, `app::gpu_upload`), and no rule is copied.

use std::collections::HashMap;
use std::sync::Arc;

use rs_cam_core::ToolpathId;
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::simulate::SimCheckpointMesh;
use rs_cam_core::dexel_stock::TriDexelStock;
use rs_cam_core::export::material_colour::MaterialPalette;
use rs_cam_core::geo::P2;
use rs_cam_core::ids::{ModelId, SetupId};
use rs_cam_core::selection::Shape;
use rs_cam_core::session::SetupData;
use rs_cam_core::stock::dexel_mesh_mc::display_stride_for;
use rs_cam_core::stock::stock_mesh::StockMesh;
use rs_cam_core::toolpath::MoveType;
use rs_cam_core::trace::toolpath_spans::{AnnotatedToolpath, SpanKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::app::RsCamApp;
use crate::app::gpu_upload::{rotate_mesh_to_setup, solid_sim_colors};
use crate::render::toolpath_render::{arc_draw_deviation_mm, move_draw_points_into};
use crate::state::display_frame::{POINT_MARK_RADIUS_MM, drawing_display_z, item_display_point};
use crate::state::job::SetupFrame;
use crate::state::simulation::SimulationIssueKind;

/// "RSC1" as a little-endian number.
const MAGIC: u32 = 0x3143_5352;

/// One answer in the binary form.
#[derive(Clone)]
pub(super) struct Bulk {
    meta: Value,
    arrays: serde_json::Map<String, Value>,
    body: Vec<u8>,
}

impl Bulk {
    pub(super) fn new(meta: Value) -> Self {
        Self {
            meta,
            arrays: serde_json::Map::new(),
            body: Vec::new(),
        }
    }

    /// The meta of an answer whose arrays come first.
    pub(super) fn set_meta(&mut self, meta: Value) {
        self.meta = meta;
    }

    fn put(&mut self, name: &str, kind: &str, len: usize, bytes: impl Iterator<Item = u8>) {
        let entry = json!({ "type": kind, "offset": self.body.len(), "len": len });
        self.arrays.insert(name.to_owned(), entry);
        self.body.extend(bytes);
        while !self.body.len().is_multiple_of(4) {
            self.body.push(0);
        }
    }

    pub(super) fn f32(&mut self, name: &str, values: &[f32]) {
        self.put(
            name,
            "f32",
            values.len(),
            values.iter().flat_map(|value| value.to_le_bytes()),
        );
    }

    pub(super) fn u32(&mut self, name: &str, values: &[u32]) {
        self.put(
            name,
            "u32",
            values.len(),
            values.iter().flat_map(|value| value.to_le_bytes()),
        );
    }

    pub(super) fn u8(&mut self, name: &str, values: &[u8]) {
        self.put(name, "u8", values.len(), values.iter().copied());
    }

    /// The bytes of the answer.
    pub(super) fn finish(self) -> Vec<u8> {
        let mut head = json!({ "meta": self.meta, "arrays": self.arrays })
            .to_string()
            .into_bytes();
        while !head.len().is_multiple_of(4) {
            head.push(b' ');
        }
        let mut out = Vec::with_capacity(8 + head.len() + self.body.len());
        out.extend(MAGIC.to_le_bytes());
        out.extend(u32::try_from(head.len()).unwrap_or(u32::MAX).to_le_bytes());
        out.extend(head);
        out.extend(self.body);
        out
    }
}

/// The start time of each move of a run, and where each toolpath is in it.
pub(super) struct RunTime {
    pub(super) total_s: f64,
    /// The time at the end of each move, in seconds from the start.
    pub(super) ends: Vec<f32>,
}

/// `GET /api/sim/run`.
#[derive(Debug, Serialize)]
pub(super) struct SimRun {
    key: String,
    total_moves: usize,
    total_s: f64,
    spans: Vec<RunSpan>,
    marks: Vec<RunMark>,
}

#[derive(Debug, Serialize)]
struct RunSpan {
    toolpath_id: usize,
    setup_id: usize,
    start_move: usize,
    end_move: usize,
    start_s: f32,
    end_s: f32,
}

#[derive(Debug, Serialize)]
struct RunMark {
    kind: &'static str,
    toolpath_id: usize,
    #[serde(rename = "move")]
    move_index: usize,
    s: f32,
    label: String,
}

/// The answer of a door that has nothing to give yet.
pub(super) type Found<T> = Result<T, String>;

/// The moves that lead to a cut or join two cuts. The waterline cleanup
/// is a cut, so this is not the transit list of the metrics.
fn link_moves(annotated: &AnnotatedToolpath) -> Vec<bool> {
    let mut links = vec![false; annotated.toolpath.moves.len()];
    for span in &annotated.spans {
        if span.is_boundary()
            || !matches!(
                span.kind,
                SpanKind::Entry | SpanKind::LeadOut | SpanKind::LinkBridge
            )
        {
            continue;
        }
        let count = span.end_move.saturating_sub(span.start_move);
        for link in links.iter_mut().skip(span.start_move).take(count) {
            *link = true;
        }
    }
    links
}

/// The wire word of a mark. `None` for the kinds that are a share of the
/// run time and not a place to look at: the diagnostics tools give those.
fn mark_word(kind: SimulationIssueKind) -> Option<&'static str> {
    match kind {
        SimulationIssueKind::Hotspot => Some("hotspot"),
        SimulationIssueKind::RapidCollision => Some("rapid_collision"),
        SimulationIssueKind::HolderCollision => Some("holder_collision"),
        SimulationIssueKind::Annotation
        | SimulationIssueKind::AirCut
        | SimulationIssueKind::LowEngagement => None,
    }
}

fn stock_bulk(mesh: &StockMesh, colors: &[[f32; 3]], meta: Value) -> Bulk {
    let mut bulk = Bulk::new(meta);
    bulk.f32("position", &mesh.vertices);
    bulk.u32("index", &mesh.indices);
    let bytes: Vec<u8> = colors
        .as_flattened()
        .iter()
        .map(|part| (part * 255.0).round() as u8)
        .collect();
    bulk.u8("color", &bytes);
    bulk
}

/// How fine a stock mesh must be. The run keeps its full grid: this is the
/// size of the answer, and no number of the job reads it.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Fineness {
    /// The 3D view: about one cell for each pixel of a large window.
    #[default]
    View,
    /// The stock while the playhead moves: several meshes in each second.
    #[serde(skip)]
    Moving,
    /// A small picture of the run order.
    Picture,
}

impl Fineness {
    const fn cells(self) -> u64 {
        match self {
            Self::View => 2_000_000,
            Self::Moving => 500_000,
            Self::Picture => 60_000,
        }
    }

    /// The display stride of a stock (`display_stride_for`).
    pub(crate) fn stride(self, stock: &TriDexelStock) -> u32 {
        let cells = stock.z_grid.rows as u64 * stock.z_grid.cols as u64;
        display_stride_for(self.cells(), cells, 1).unwrap_or(1)
    }
}

enum StockSource {
    /// A mesh that the run holds.
    Mesh(Arc<StockMesh>),
    /// The stock after a toolpath, on every `stride`-th row and column.
    Checkpoint(Arc<SimCheckpointMesh>, u32),
}

/// The deviation of each vertex of the mesh that the run holds.
struct Deviation {
    mesh: Arc<StockMesh>,
    values: Vec<f32>,
}

impl Deviation {
    /// The value at each vertex of `shown`: the one of the run at the same
    /// grid corner. A coarse corner is a corner of the full grid
    /// (`z_grid_marching_cubes_strided`), so no value is an average.
    fn at(&self, shown: &StockMesh) -> Vec<f32> {
        if shown.vertices.len() == self.mesh.vertices.len() {
            return self.values.clone();
        }
        let corner = |p: &[f32; 3]| {
            let part = |v: f32| (f64::from(v) * 1000.0).round() as i64;
            (part(p[0]), part(p[1]))
        };
        let (points, _) = shown.vertices.as_chunks::<3>();
        let mut wanted: HashMap<(i64, i64), Vec<usize>> = HashMap::with_capacity(points.len() / 2);
        for (at, point) in points.iter().enumerate() {
            wanted.entry(corner(point)).or_default().push(at);
        }
        let mut found = vec![(f32::INFINITY, f32::NAN); points.len()];
        for (point, value) in self
            .mesh
            .vertices
            .as_chunks::<3>()
            .0
            .iter()
            .zip(&self.values)
        {
            for &at in wanted.get(&corner(point)).into_iter().flatten() {
                if let (Some(best), Some(target)) = (found.get_mut(at), points.get(at)) {
                    let off = (target[2] - point[2]).abs();
                    if off < best.0 {
                        *best = (off, *value);
                    }
                }
            }
        }
        found.into_iter().map(|(_, value)| value).collect()
    }
}

/// The work of one stock answer. It holds what it needs, so it runs away
/// from the host thread, and the application goes on.
pub(super) struct StockJob {
    source: StockSource,
    deviation: Option<Deviation>,
    frame: SetupFrame,
    stock: StockConfig,
    palette: MaterialPalette,
    meta: Value,
}

impl StockJob {
    pub(super) fn build(self) -> Found<Bulk> {
        let mut mesh = match &self.source {
            StockSource::Mesh(mesh) => (**mesh).clone(),
            StockSource::Checkpoint(checkpoint, stride) => checkpoint
                .build_mesh_at_stride(*stride)
                .map_err(|dropped| dropped.to_string())?,
        };
        let deviation = self.deviation.map(|deviation| deviation.at(&mesh));
        rotate_mesh_to_setup(&mut mesh, self.frame, &self.stock);
        let colors = solid_sim_colors(&mesh, &self.palette);
        let mut bulk = stock_bulk(&mesh, &colors, self.meta);
        if let Some(deviation) = deviation {
            bulk.f32("deviation", &deviation);
        }
        Ok(bulk)
    }
}

/// An answer that is ready, or the work that makes it.
pub(super) enum Answered {
    Ready(Bulk),
    Stock(Box<StockJob>),
}

impl Answered {
    pub(super) fn bulk(self) -> Found<Bulk> {
        match self {
            Self::Ready(bulk) => Ok(bulk),
            Self::Stock(job) => job.build(),
        }
    }
}

impl RsCamApp {
    fn setup_by_id(&self, id: usize) -> Found<&SetupData> {
        self.controller
            .state()
            .session()
            .find_setup_by_id(SetupId::from_wire(id))
            .map(|(_, setup)| setup)
            .ok_or_else(|| format!("No setup has the id {id}"))
    }

    /// The model `id` in the view frame of the setup.
    pub(super) fn model_bulk(&self, id: usize, setup: usize) -> Found<Bulk> {
        let session = self.controller.state().session();
        let model = session
            .models()
            .iter()
            .find(|model| model.id == ModelId::from_wire(id))
            .ok_or_else(|| format!("No model has the id {id}"))?;
        let mesh = model
            .enriched_mesh
            .as_ref()
            .map(|enriched| &enriched.mesh)
            .or(model.mesh.as_ref())
            .ok_or_else(|| "The model holds no mesh".to_owned())?;
        let frame = SetupFrame::of(self.setup_by_id(setup)?);
        let mesh = crate::state::job::transform_mesh(mesh, &frame, session.stock_config());
        let position: Vec<f32> = mesh
            .vertices
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect();
        let (min, max) = (mesh.bbox.min, mesh.bbox.max);
        let mut bulk = Bulk::new(json!({
            "bounds": { "min": [min.x, min.y, min.z], "max": [max.x, max.y, max.z] },
        }));
        bulk.f32("position", &position);
        bulk.u32("index", mesh.triangles.as_flattened());
        Ok(bulk)
    }

    /// The lines of a drawing in the view frame of the setup: two vertices
    /// for each line. `item` is the place in `meta.keys`, and a key is the
    /// key of `selection_status`.
    ///
    /// A solid also gives `face_position`, three corners for each triangle,
    /// and `face`, the `brep` number of the key for each triangle.
    ///
    /// The points and the plane are the ones of the viewport (`item_display_point`).
    pub(super) fn drawing_bulk(&self, id: usize, setup: usize) -> Found<Bulk> {
        let session = self.controller.state().session();
        let model = session
            .models()
            .iter()
            .find(|model| model.id == ModelId::from_wire(id))
            .ok_or_else(|| format!("No model has the id {id}"))?;
        let frame = SetupFrame::of(self.setup_by_id(setup)?);
        let stock = session.stock_config();
        let plane = drawing_display_z(Some(&frame), stock);
        let (mut position, mut at_item, mut keys) = (Vec::new(), Vec::new(), Vec::new());
        for item in model.items.iter() {
            let number = u32::try_from(keys.len()).unwrap_or(u32::MAX);
            keys.push(json!(item.key()));
            let mut line = |a: P2, b: P2| {
                for p in [a, b] {
                    let q = item_display_point(Some(&frame), stock, item, p, plane);
                    position.extend([q.x as f32, q.y as f32, q.z as f32]);
                    at_item.push(number);
                }
            };
            if let Some(ring) = item.shape().drawing_ring() {
                for pair in ring.exterior.windows(2) {
                    if let [a, b] = pair {
                        line(*a, *b);
                    }
                }
                if ring.closed
                    && let (Some(a), Some(b)) = (ring.exterior.last(), ring.exterior.first())
                {
                    line(*a, *b);
                }
            } else if let Shape::Point(p) = item.shape() {
                let r = POINT_MARK_RADIUS_MM;
                line(P2::new(p.x - r, p.y - r), P2::new(p.x + r, p.y + r));
                line(P2::new(p.x - r, p.y + r), P2::new(p.x + r, p.y - r));
            }
        }
        if position.is_empty() {
            return Err("The model holds no drawing".to_owned());
        }
        let mut bulk = Bulk::new(json!({ "keys": keys }));
        bulk.f32("position", &position);
        bulk.u32("item", &at_item);
        if let Some(solid) = &model.enriched_mesh {
            let mesh = crate::state::job::transform_mesh(&solid.mesh, &frame, stock);
            let corners: Vec<f32> = mesh
                .triangles
                .iter()
                .flatten()
                .filter_map(|&at| mesh.vertices.get(at as usize))
                .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
                .collect();
            let faces: Vec<u32> = solid.triangle_to_face.iter().map(|&f| f.into()).collect();
            bulk.f32("face_position", &corners);
            bulk.u32("face", &faces);
        }
        Ok(bulk)
    }

    /// The path of a toolpath as line vertices, in the view frame of its
    /// setup. `kind` is 0 for a rapid, 1 for a cut and 2 for an entry, a
    /// lead-out or a link.
    pub(super) fn path_bulk(&self, id: usize) -> Found<Bulk> {
        let id = ToolpathId::from_wire(id);
        let state = self.controller.state();
        let result = state
            .gui
            .toolpath_rt
            .get(&id)
            .and_then(|rt| rt.run.result())
            .ok_or_else(|| "The toolpath has no path yet".to_owned())?;
        let session = state.session();
        let shift = session
            .setup_of_toolpath_id(id)
            .and_then(|index| session.list_setups().get(index))
            .map(|setup| SetupFrame::of(setup).emission_to_display_shift(session.stock_config()))
            .unwrap_or_else(|| rs_cam_core::geo::P3::new(0.0, 0.0, 0.0));
        let transit = link_moves(&result.annotated);
        let moves = &result.toolpath().moves;
        let mut position = Vec::with_capacity(moves.len() * 6);
        let (mut at_move, mut kinds, mut feeds) = (Vec::new(), Vec::new(), Vec::new());
        let mut points = Vec::new();
        for (index, pair) in moves.windows(2).enumerate() {
            let [from, to] = pair else {
                continue;
            };
            let number = index + 1;
            let feed = match to.move_type {
                MoveType::Rapid => 0.0,
                MoveType::Linear { feed_rate }
                | MoveType::ArcCW { feed_rate, .. }
                | MoveType::ArcCCW { feed_rate, .. } => feed_rate as f32,
            };
            let kind = match to.move_type {
                MoveType::Rapid => 0_u8,
                MoveType::Linear { .. } | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                    if transit.get(number).copied().unwrap_or(false) {
                        2
                    } else {
                        1
                    }
                }
            };
            move_draw_points_into(&mut points, from.target, to, arc_draw_deviation_mm());
            for segment in points.windows(2) {
                for p in segment {
                    position.extend([
                        (p.x + shift.x) as f32,
                        (p.y + shift.y) as f32,
                        (p.z + shift.z) as f32,
                    ]);
                    at_move.push(u32::try_from(number).unwrap_or(u32::MAX));
                    kinds.push(kind);
                    feeds.push(feed);
                }
            }
        }
        let mut bulk = Bulk::new(json!({ "moves": moves.len() }));
        bulk.f32("position", &position);
        bulk.u32("move", &at_move);
        bulk.u8("kind", &kinds);
        bulk.f32("feed", &feeds);
        Ok(bulk)
    }

    /// The work for a stock of the run in the view frame of a setup.
    fn stock_job(&self, source: StockSource, setup: &SetupData, meta: Value) -> Answered {
        let session = self.controller.state().session();
        Answered::Stock(Box::new(StockJob {
            source,
            deviation: None,
            frame: SetupFrame::of(setup),
            stock: session.stock_config().clone(),
            palette: session.stock_material_palette(),
            meta,
        }))
    }

    fn checkpoint_source(&self, index: usize, fineness: Fineness) -> Option<StockSource> {
        let checkpoint = self
            .controller
            .state()
            .simulation
            .checkpoints()
            .get(index)?;
        let stride = checkpoint
            .core
            .stock
            .held()
            .map_or(1, |stock| fineness.stride(stock))
            .max(checkpoint.core.display_stride);
        Some(StockSource::Checkpoint(
            Arc::clone(&checkpoint.core),
            stride,
        ))
    }

    /// The stock at the end of the run, no finer than `fineness`.
    ///
    /// The last group on the Z axis replaces the mesh of the run
    /// (`simulate::finish_group`), so its last stock is the end of the run.
    /// A run with lateral groups only keeps its own mesh.
    fn end_source(&self, fineness: Fineness) -> Found<StockSource> {
        let sim = &self.controller.state().simulation;
        let results = sim.results.as_ref().ok_or("No simulation is done")?;
        let coarse = sim
            .checkpoints()
            .iter()
            .rposition(|checkpoint| checkpoint.core.stock_local_to_global.is_none())
            .and_then(|index| self.checkpoint_source(index, fineness));
        Ok(match coarse {
            Some(StockSource::Checkpoint(checkpoint, stride))
                if stride > checkpoint.display_stride =>
            {
                StockSource::Checkpoint(checkpoint, stride)
            }
            Some(_) | None => StockSource::Mesh(Arc::clone(&results.mesh)),
        })
    }

    /// The stock when the setup starts: what the setups before it left, or
    /// the whole block.
    pub(super) fn start_stock(&self, setup: usize, fineness: Fineness) -> Found<Answered> {
        let setup = self.setup_by_id(setup)?;
        let sim = &self.controller.state().simulation;
        let first_move = sim
            .setup_boundaries()
            .iter()
            .find(|boundary| boundary.setup_id == setup.id)
            .map_or(0, |boundary| boundary.start_move);
        let before = sim
            .boundaries()
            .iter()
            .rposition(|boundary| first_move > 0 && boundary.end_move <= first_move)
            .and_then(|index| self.checkpoint_source(index, fineness));
        if let Some(source) = before {
            return Ok(self.stock_job(source, setup, json!({ "block": false })));
        }
        let (x, y, z) =
            SetupFrame::of(setup).effective_stock(self.controller.state().session().stock_config());
        let (x, y, z) = (x as f32, y as f32, z as f32);
        let mut bulk = Bulk::new(json!({ "block": true }));
        bulk.f32(
            "position",
            &[
                0.0, 0.0, 0.0, x, 0.0, 0.0, x, y, 0.0, 0.0, y, 0.0, 0.0, 0.0, z, x, 0.0, z, x, y,
                z, 0.0, y, z,
            ],
        );
        bulk.u32(
            "index",
            &[
                0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2,
                7, 6, 3, 0, 4, 3, 4, 7,
            ],
        );
        Ok(Answered::Ready(bulk))
    }

    /// The stock at the end of the run.
    pub(super) fn final_stock(&self, setup: usize, fineness: Fineness) -> Found<Answered> {
        let setup = self.setup_by_id(setup)?;
        let sim = &self.controller.state().simulation;
        let results = sim.results.as_ref().ok_or("No simulation is done")?;
        let meta = json!({ "key": super::views::arc_key(&results.mesh) });
        let mut work = self.stock_job(self.end_source(fineness)?, setup, meta);
        if let Answered::Stock(job) = &mut work
            && let Some(values) = &sim.playback.display_deviations
            && values.len() * 3 == results.mesh.vertices.len()
        {
            job.deviation = Some(Deviation {
                mesh: Arc::clone(&results.mesh),
                values: values.clone(),
            });
        }
        Ok(work)
    }

    /// The stock after one toolpath of the run, in the frame of its setup.
    pub(super) fn stock_after(&self, id: usize, fineness: Fineness) -> Found<Answered> {
        let id = ToolpathId::from_wire(id);
        let state = self.controller.state();
        let sim = &state.simulation;
        let session = state.session();
        let source = sim
            .boundaries()
            .iter()
            .position(|boundary| boundary.id == id)
            .and_then(|index| self.checkpoint_source(index, fineness))
            .ok_or("The simulation holds no stock for this toolpath")?;
        let setup = session
            .setup_of_toolpath_id(id)
            .and_then(|index| session.list_setups().get(index))
            .ok_or("The toolpath is in no setup")?;
        Ok(self.stock_job(source, setup, json!({ "toolpath_id": id.raw() })))
    }

    /// The cycle time of a toolpath, as every other surface shows it.
    /// `None` when core has no estimate.
    pub(super) fn stated_seconds(&self, id: ToolpathId) -> Option<f64> {
        let time = self.cycle_time(id)?;
        time.basis.map(|_| time.seconds)
    }

    /// The sum of the cycle times of the run.
    pub(super) fn stated_run_seconds(&self) -> f64 {
        self.controller
            .state()
            .simulation
            .boundaries()
            .iter()
            .filter_map(|boundary| self.stated_seconds(boundary.id))
            .sum()
    }

    /// The time of each move: the samples of the cut trace, scaled for each
    /// toolpath to the cycle time that every other surface shows.
    pub(super) fn run_time(&self) -> Option<RunTime> {
        let state = self.controller.state();
        let sim = &state.simulation;
        let results = sim.results.as_ref()?;
        let mut index_of: HashMap<ToolpathId, usize> = HashMap::new();
        let mut seconds: Vec<Vec<f64>> = Vec::new();
        for boundary in sim.boundaries() {
            index_of.insert(boundary.id, seconds.len());
            seconds.push(vec![
                0.0;
                boundary.end_move.saturating_sub(boundary.start_move)
            ]);
        }
        if let Some(trace) = &results.cut_trace {
            for sample in &trace.samples {
                if let Some(slot) = index_of
                    .get(&sample.toolpath_id)
                    .and_then(|index| seconds.get_mut(*index))
                    .and_then(|moves| moves.get_mut(sample.move_index))
                {
                    *slot += sample.segment_time_s;
                }
            }
        }
        let mut ends = Vec::with_capacity(sim.total_moves());
        let mut clock = 0.0_f64;
        for (boundary, moves) in sim.boundaries().iter().zip(&seconds) {
            let measured: f64 = moves.iter().sum();
            let stated = self.stated_seconds(boundary.id).unwrap_or(measured);
            let even = stated / moves.len().max(1) as f64;
            for own in moves {
                clock += if measured > 0.0 {
                    own * stated / measured
                } else {
                    even
                };
                ends.push(clock as f32);
            }
        }
        Some(RunTime {
            total_s: clock,
            ends,
        })
    }

    pub(super) fn time_bulk(&self) -> Found<Bulk> {
        let time = self.run_time().ok_or("No simulation is done")?;
        let mut bulk = Bulk::new(json!({ "total_s": time.total_s }));
        bulk.f32("seconds", &time.ends);
        Ok(bulk)
    }

    /// The order of the run, with the marks of the Warnings tab.
    pub(super) fn sim_run(&mut self) -> Found<SimRun> {
        let time = self.run_time().ok_or("No simulation is done")?;
        let end_of = |moves: usize| {
            moves
                .checked_sub(1)
                .and_then(|last| time.ends.get(last).or(time.ends.last()))
                .copied()
                .unwrap_or(0.0)
        };
        let max_feed = self.controller.state().session().machine().max_feed_mm_min;
        let parts = self.controller.state_mut().split_mut();
        let issues = parts.simulation.issues(parts.gui, max_feed);
        let state = self.controller.state();
        let sim = &state.simulation;
        let session = state.session();
        let results = sim.results.as_ref().ok_or("No simulation is done")?;
        let spans = sim
            .boundaries()
            .iter()
            .map(|boundary| RunSpan {
                toolpath_id: boundary.id.raw(),
                setup_id: session
                    .setup_of_toolpath_id(boundary.id)
                    .and_then(|index| session.list_setups().get(index))
                    .map_or(0, |setup| setup.id.raw()),
                start_move: boundary.start_move,
                end_move: boundary.end_move,
                start_s: end_of(boundary.start_move),
                end_s: end_of(boundary.end_move),
            })
            .collect();
        let marks = issues
            .iter()
            .filter_map(|issue| {
                Some(RunMark {
                    kind: mark_word(issue.kind)?,
                    toolpath_id: issue.toolpath_id?.raw(),
                    move_index: issue.move_index,
                    s: end_of(issue.move_index),
                    label: issue.label.clone(),
                })
            })
            .collect();
        Ok(SimRun {
            key: super::views::arc_key(&results.mesh),
            total_moves: sim.total_moves(),
            total_s: time.total_s,
            spans,
            marks,
        })
    }

    /// The playhead at the end: the run holds this stock, so nothing is
    /// cut again to show it.
    fn end_of_run(&self, total: usize) -> Found<Answered> {
        let state = self.controller.state();
        let session = state.session();
        let last = state.simulation.boundaries().last();
        let setup = last
            .and_then(|boundary| session.setup_of_toolpath_id(boundary.id))
            .and_then(|index| session.list_setups().get(index))
            .ok_or("The simulated toolpath is in no setup")?;
        let meta = json!({
            "move": total,
            "waiting": false,
            "tool": Value::Null,
            "setup_id": setup.id.raw(),
        });
        Ok(self.stock_job(self.end_source(Fineness::View)?, setup, meta))
    }

    /// Move the playhead and give the stock there. With `moving` the mesh is
    /// the fast top surface that the desktop shows while it plays. With `waiting` in the
    /// meta the start stock is not built yet, and the browser asks again.
    pub(super) fn playback(&mut self, to: usize, moving: bool) -> Found<Answered> {
        if !self.controller.state().simulation.has_results() {
            return Err("No simulation is done".to_owned());
        }
        let total = self.controller.state().simulation.total_moves();
        let to = to.min(total);
        {
            let playback = &mut self.controller.state_mut().simulation.playback;
            playback.playing = moving;
            // The throttle of the desktop frame loop. Here the browser
            // paces the requests.
            playback.last_mesh_upload_at = None;
            playback.scrub_drag_active = false;
            playback.current_move = to;
        }
        if to == total {
            return self.end_of_run(to);
        }
        self.host_live_mesh = Some(if moving {
            Fineness::Moving
        } else {
            Fineness::View
        });
        let waiting = self.update_live_sim(None);
        self.update_sim_tool_position(None);
        self.controller.state_mut().simulation.playback.playing = false;
        let state = self.controller.state();
        let sim = &state.simulation;
        let playback = &sim.playback;
        let toolpath = sim.cursor_to_local_toolpath_move(to).map(|(_, id, _)| id);
        let setup_id = toolpath
            .and_then(|id| state.session().setup_of_toolpath_id(id))
            .and_then(|index| state.session().list_setups().get(index))
            .map(|setup| setup.id.raw());
        let tool = playback.tool_position.map(|[x, y, z]| {
            json!({
                "x": x, "y": y, "z": z,
                "radius": playback.tool_radius,
                "kind": playback.tool_type_label,
                "stickout": playback.tool_stickout,
                "cutting_length": playback.tool_cutting_length,
                "deflection_mm": playback.tool_deflection_mm,
                "toolpath_id": toolpath.map(|id| id.raw()),
            })
        });
        let shown = playback
            .display_mesh
            .as_ref()
            .filter(|_| !waiting && playback.display_mesh_move == Some(to));
        let meta = json!({
            "move": to,
            "waiting": shown.is_none(),
            "tool": tool,
            "setup_id": setup_id,
        });
        Ok(Answered::Ready(match shown {
            Some(mesh) => {
                let colors = solid_sim_colors(mesh, &state.session().stock_material_palette());
                stock_bulk(mesh, &colors, meta)
            }
            None => Bulk::new(meta),
        }))
    }
}
