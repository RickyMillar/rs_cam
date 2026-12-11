//! The scenes of the run book images, in the program frame of each setup:
//! the setup on the bed, and the stock after each tool segment.

use geo::TriangulateEarcut;

use super::frame::{ProgramFrame, ZeroHeight};
use super::render::{
    Camera, LabelKind, Scene, SceneLabel, SceneLine, SceneMesh, bbox_of, colour, render,
};
use super::{RunBookData, RunBookRequest};
use crate::compute::simulate::SimCheckpointMesh;
use crate::geo::{BoundingBox3, P3};
use crate::mesh::TriangleMesh;
use crate::session::{ProjectSession, SetupData};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The height of an image as a fraction of its width.
const IMAGE_ASPECT: f64 = 0.58;
/// The opacity of the stock box in the setup image.
const STOCK_ALPHA: f64 = 0.30;
/// The bed margin around the scene, as a fraction of the larger stock side.
/// A drawing choice: the machine profile states no table size.
const BED_MARGIN_FRACTION: f64 = 0.10;
/// The bed grid pitch (mm). A drawing choice, so the eye can read scale.
const BED_GRID_MM: f64 = 50.0;
/// The bed sits this far (mm) under the stock bottom, so the two planes do
/// not fight in the depth test. A drawing offset.
const BED_DROP_MM: f64 = 0.15;
/// The length of each triad arm, as a fraction of the larger stock side.
const TRIAD_FRACTION: f64 = 0.24;

/// What one setup needs for its images, owned, so the render step reads no
/// session and runs on a worker (`PreparedRunBook::finish`).
pub(crate) struct SetupScene {
    /// The index of the page in `RunBookData::setups`.
    pub(crate) page: usize,
    pub(crate) frame: ProgramFrame,
    pub(crate) base: SetupBase,
    /// The part models of the setup (world frame).
    pub(crate) models: Vec<Arc<TriangleMesh>>,
    /// The simulation image of each segment.
    pub(crate) segments: Vec<SegmentScene>,
}

/// The owned inputs of one simulation image.
pub(crate) struct SegmentScene {
    /// The index of the segment in its page.
    pub(crate) segment: usize,
    /// The checkpoint after the last op of the segment.
    pub(crate) checkpoint: Arc<SimCheckpointMesh>,
    /// The mesh models the ops of the segment read: the ghost.
    pub(crate) ghost: Vec<Arc<TriangleMesh>>,
    pub(crate) caption: String,
}

/// Step (i) of the images: the owned inputs of every setup page. Cheap: it
/// clones `Arc`s and resolves the clamps; it renders nothing.
pub(super) fn prepare_scenes(
    session: &ProjectSession,
    request: &RunBookRequest<'_>,
    data: &RunBookData,
) -> Vec<SetupScene> {
    let mut out = Vec::with_capacity(data.setups.len());
    for (pi, page) in data.setups.iter().enumerate() {
        let setup = page
            .id
            .and_then(|id| session.list_setups().iter().find(|s| s.id == id));
        let frame = ProgramFrame::of_setup(session, setup);
        let base = setup_base(session, setup, &frame);
        let models = setup_models(session, setup)
            .into_iter()
            .filter_map(|m| m.mesh.clone())
            .collect();
        let mut segments = Vec::new();
        for (si, seg) in page.segments.iter().enumerate() {
            let Some(last) = seg.ops.last() else {
                continue;
            };
            let Some(checkpoint) = request
                .checkpoints
                .iter()
                .find(|c| request.boundary_ids.get(c.boundary_index) == Some(&last.id))
            else {
                continue;
            };
            // Kept grids (stage 2): a batch run keeps the stock at each
            // segment end (`SimReadsKind::kept_grids`). A dropped stock gets
            // no image, as a missing checkpoint gets none.
            if let Err(dropped) = checkpoint.held_stock() {
                tracing::warn!(target: "rs_cam_core::runbook", "{dropped}");
                continue;
            }
            // The ghost: the mesh models the ops of this segment cut.
            let mut ghost: Vec<Arc<TriangleMesh>> = Vec::new();
            for op in &seg.ops {
                let Some(tc) = session.toolpath_configs().get(op.index) else {
                    continue;
                };
                let Some(mesh) = session
                    .models()
                    .iter()
                    .find(|m| m.id == tc.model_id)
                    .and_then(|m| m.mesh.clone())
                else {
                    continue;
                };
                if !ghost.iter().any(|g| Arc::ptr_eq(g, &mesh)) {
                    ghost.push(mesh);
                }
            }
            segments.push(SegmentScene {
                segment: si,
                checkpoint: Arc::clone(checkpoint),
                ghost,
                caption: format!(
                    "{} {}: the stock after {} (simulation). Blue tint: the part surface of these \
                     ops where the stock is within one display cell of it, or below it.",
                    page.name, seg.letter, last.name
                ),
            });
        }
        out.push(SetupScene {
            page: pi,
            frame,
            base,
            models,
            segments,
        });
    }
    out
}

/// Step (ii) of the images: render the scenes into `data`. It reads no
/// session. A set `cancel` stops it between two images; the caller reads
/// the flag.
pub(super) fn render_scenes(
    scenes: &[SetupScene],
    width: u32,
    data: &mut RunBookData,
    cancel: &AtomicBool,
) {
    let width = width.max(64);
    let height = (f64::from(width) * IMAGE_ASPECT).round() as u32;
    for scene in scenes {
        let Some(page) = data.setups.get_mut(scene.page) else {
            continue;
        };
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        page.overview = Some(setup_figure(scene, width, height));
        page.top_view = Some(super::svg::top_view(&scene.base));
        for seg_scene in &scene.segments {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            if let Some(seg) = page.segments.get_mut(seg_scene.segment) {
                seg.sim = sim_figure(scene, seg_scene, width, height);
            }
        }
    }
}

/// One clamp outline in the program frame: (name, rings, top z).
pub(crate) type ClampOutline = (String, Vec<Vec<[f64; 2]>>, f64);

/// The parts every image of a setup shares: the bed, the clamps, the pins
/// and the zero triad, with the frame box that fits the camera.
pub(crate) struct SetupBase {
    pub(crate) stock: BoundingBox3,
    pub(crate) zero: ZeroHeight,
    pub(crate) bed: SceneMesh,
    pub(crate) bed_lines: Vec<SceneLine>,
    pub(crate) clamps: SceneMesh,
    pub(crate) clamp_labels: Vec<SceneLabel>,
    /// The clamp outlines in the program frame: (name, outline, top z).
    pub(crate) clamp_outlines: Vec<ClampOutline>,
    /// The pins in the program frame: (label, x, y, diameter).
    pub(crate) pins: Vec<(String, f64, f64, f64)>,
    pub(crate) fit: BoundingBox3,
    pub(crate) triad_len: f64,
}

fn setup_base(
    session: &ProjectSession,
    setup: Option<&SetupData>,
    frame: &ProgramFrame,
) -> SetupBase {
    let stock = frame.stock_box();
    let zero = ZeroHeight::of(&stock);
    let side = (stock.max.x - stock.min.x).max(stock.max.y - stock.min.y);
    let triad_len = TRIAD_FRACTION * side;

    // Clamps: the resolved outline of each enabled obstacle.
    let mut clamps = SceneMesh::new(1.0);
    let mut clamp_labels = Vec::new();
    let mut clamp_outlines = Vec::new();
    if let Some(setup) = setup
        && let Ok(set) =
            crate::compute::obstacle::ObstacleSet::resolve(&setup.obstacles, session.models())
    {
        for ob in set.obstacles() {
            let bottom = frame
                .emission_to_program(P3::new(0.0, 0.0, ob.outline_bottom_z))
                .z;
            let top = frame
                .emission_to_program(P3::new(0.0, 0.0, ob.outline_top_z))
                .z;
            let mut rings: Vec<Vec<[f64; 2]>> = Vec::new();
            for poly in &ob.outline {
                let ring: Vec<[f64; 2]> = poly
                    .exterior
                    .iter()
                    .map(|p| {
                        let q = frame.emission_to_program(P3::new(p.x, p.y, 0.0));
                        [q.x, q.y]
                    })
                    .collect();
                push_prism(&mut clamps, &ring, bottom, top, colour::CLAMP);
                rings.push(ring);
            }
            if let Some(b) = bbox_of(rings.iter().flatten().map(|p| P3::new(p[0], p[1], top))) {
                clamp_labels.push(SceneLabel {
                    at: P3::new(0.5 * (b.min.x + b.max.x), 0.5 * (b.min.y + b.max.y), top),
                    text: ob.name.clone(),
                    kind: LabelKind::Part,
                });
            }
            clamp_outlines.push((ob.name.clone(), rings, top));
        }
    }

    let pins: Vec<(String, f64, f64, f64)> = session
        .stock_config()
        .alignment_pins
        .iter()
        .enumerate()
        .map(|(i, pin)| {
            let q = frame.stock_rel_to_program(P3::new(pin.at.x(), pin.at.y(), 0.0));
            (format!("D{}", i + 1), q.x, q.y, pin.diameter)
        })
        .collect();

    // The frame box: the stock, the clamps, the zero and the triad tips.
    let mut points: Vec<P3> = vec![stock.min, stock.max, P3::new(0.0, 0.0, 0.0)];
    points.push(P3::new(triad_len, 0.0, 0.0));
    points.push(P3::new(0.0, triad_len, 0.0));
    points.push(P3::new(0.0, 0.0, triad_len));
    if let Some(b) = clamps.bbox() {
        points.push(b.min);
        points.push(b.max);
    }
    let scene_box = bbox_of(points.into_iter()).unwrap_or(stock);
    let margin = BED_MARGIN_FRACTION * side;
    let bed_z = stock.min.z - BED_DROP_MM;
    let (bx0, by0) = (scene_box.min.x - margin, scene_box.min.y - margin);
    let (bx1, by1) = (scene_box.max.x + margin, scene_box.max.y + margin);
    let mut bed = SceneMesh::new(1.0);
    bed.push_quad(
        P3::new(bx0, by0, bed_z),
        P3::new(bx1, by0, bed_z),
        P3::new(bx1, by1, bed_z),
        P3::new(bx0, by1, bed_z),
        colour::BED,
    );
    let mut bed_lines = Vec::new();
    let grid_line = |a: P3, b: P3| SceneLine {
        a,
        b,
        color: colour::BED_GRID,
        width_px: 1.0,
        on_top: false,
    };
    // Grid lines on the multiples of the pitch, in the program frame, so
    // one line passes through X 0 and one through Y 0.
    let mut x = (bx0 / BED_GRID_MM).ceil() * BED_GRID_MM;
    while x <= bx1 {
        bed_lines.push(grid_line(P3::new(x, by0, bed_z), P3::new(x, by1, bed_z)));
        x += BED_GRID_MM;
    }
    let mut y = (by0 / BED_GRID_MM).ceil() * BED_GRID_MM;
    while y <= by1 {
        bed_lines.push(grid_line(P3::new(bx0, y, bed_z), P3::new(bx1, y, bed_z)));
        y += BED_GRID_MM;
    }
    let fit = BoundingBox3 {
        min: P3::new(bx0, by0, bed_z.min(scene_box.min.z)),
        max: P3::new(bx1, by1, scene_box.max.z),
    };
    SetupBase {
        stock,
        zero,
        bed,
        bed_lines,
        clamps,
        clamp_labels,
        clamp_outlines,
        pins,
        fit,
        triad_len,
    }
}

/// Add a vertical prism of `ring` from `bottom` to `top`.
fn push_prism(mesh: &mut SceneMesh, ring: &[[f64; 2]], bottom: f64, top: f64, color: [f32; 3]) {
    let n = ring.len();
    if n < 3 {
        return;
    }
    for i in 0..n {
        let (Some(a), Some(b)) = (ring.get(i), ring.get((i + 1) % n)) else {
            continue;
        };
        mesh.push_quad(
            P3::new(a[0], a[1], bottom),
            P3::new(b[0], b[1], bottom),
            P3::new(b[0], b[1], top),
            P3::new(a[0], a[1], top),
            color,
        );
    }
    let poly = geo::Polygon::new(
        geo::LineString::from(ring.iter().map(|p| (p[0], p[1])).collect::<Vec<_>>()),
        Vec::new(),
    );
    for tri in poly.earcut_triangles() {
        let [a, b, c] = tri.to_array();
        for z in [bottom, top] {
            mesh.push_tri(
                P3::new(a.x, a.y, z),
                P3::new(b.x, b.y, z),
                P3::new(c.x, c.y, z),
                color,
            );
        }
    }
}

/// The zero triad: three arms with a dark halo, drawn over everything.
fn triad(scene: &mut Scene, len: f64, zero: ZeroHeight) {
    let o = P3::new(0.0, 0.0, 0.0);
    let arms = [
        (
            P3::new(len, 0.0, 0.0),
            colour::AXIS_X,
            "X+",
            LabelKind::AxisX,
        ),
        (
            P3::new(0.0, len, 0.0),
            colour::AXIS_Y,
            "Y+",
            LabelKind::AxisY,
        ),
        (
            P3::new(0.0, 0.0, len),
            colour::AXIS_Z,
            "Z+",
            LabelKind::AxisZ,
        ),
    ];
    for (tip, color, text, kind) in arms {
        for (width, c) in [(9.0, colour::HALO), (5.0, color)] {
            scene.lines.push(SceneLine {
                a: o,
                b: tip,
                color: c,
                width_px: width,
                on_top: true,
            });
            // The arrow head: two short strokes back from the tip.
            let back = 0.18;
            let (side_a, side_b) = if tip.z > 0.0 {
                (
                    P3::new(back * len * 0.45, 0.0, tip.z * (1.0 - back)),
                    P3::new(-back * len * 0.45, 0.0, tip.z * (1.0 - back)),
                )
            } else {
                let along = P3::new(tip.x * (1.0 - back), tip.y * (1.0 - back), 0.0);
                let perp = P3::new(-tip.y * back * 0.45, tip.x * back * 0.45, 0.0);
                (
                    P3::new(along.x + perp.x, along.y + perp.y, 0.0),
                    P3::new(along.x - perp.x, along.y - perp.y, 0.0),
                )
            };
            for side in [side_a, side_b] {
                scene.lines.push(SceneLine {
                    a: tip,
                    b: side,
                    color: c,
                    width_px: width,
                    on_top: true,
                });
            }
        }
        let label_at = P3::new(tip.x * 1.16, tip.y * 1.16, tip.z * 1.16);
        scene.labels.push(SceneLabel {
            at: label_at,
            text: text.to_owned(),
            kind,
        });
    }
    // The zero point: a white dot in a dark ring.
    for (width, c) in [(16.0, colour::HALO), (10.0, colour::ZERO)] {
        scene.lines.push(SceneLine {
            a: o,
            b: o,
            color: c,
            width_px: width,
            on_top: true,
        });
    }
    scene.labels.push(SceneLabel {
        at: o,
        text: format!("X0 Y0 | {}", zero.short()),
        kind: LabelKind::Zero,
    });
}

fn base_scene(base: &SetupBase) -> Scene {
    let mut scene = Scene::default();
    scene.meshes.push(SceneMesh {
        vertices: base.bed.vertices.clone(),
        colors: base.bed.colors.clone(),
        tris: base.bed.tris.clone(),
        alpha: 1.0,
    });
    scene.lines.extend(base.bed_lines.iter().map(|l| SceneLine {
        a: l.a,
        b: l.b,
        color: l.color,
        width_px: l.width_px,
        on_top: l.on_top,
    }));
    scene.meshes.push(SceneMesh {
        vertices: base.clamps.vertices.clone(),
        colors: base.clamps.colors.clone(),
        tris: base.clamps.tris.clone(),
        alpha: 1.0,
    });
    scene
}

/// The pins: a dark post from the bed to the stock top.
fn pins(scene: &mut Scene, base: &SetupBase) {
    // The top view names each dowel with its coordinates; the 3D view draws
    // the post only, so the labels do not crowd the zero.
    for (_, x, y, _) in &base.pins {
        scene.lines.push(SceneLine {
            a: P3::new(*x, *y, base.stock.min.z),
            b: P3::new(*x, *y, base.stock.max.z),
            color: colour::PIN,
            width_px: 3.0,
            on_top: false,
        });
    }
}

fn stock_edges(scene: &mut Scene, b: &BoundingBox3) {
    let c = |i: usize| {
        P3::new(
            if i & 1 == 0 { b.min.x } else { b.max.x },
            if i & 2 == 0 { b.min.y } else { b.max.y },
            if i & 4 == 0 { b.min.z } else { b.max.z },
        )
    };
    let edges = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (a, z) in edges {
        scene.lines.push(SceneLine {
            a: c(a),
            b: c(z),
            color: colour::STOCK_EDGE,
            width_px: 2.0,
            on_top: false,
        });
    }
}

/// The models of the setup that have a mesh, less the obstacle models.
fn setup_models<'a>(
    session: &'a ProjectSession,
    setup: Option<&SetupData>,
) -> Vec<&'a crate::session::LoadedModel> {
    let obstacle_models: Vec<crate::ids::ModelId> = setup
        .map(|s| {
            s.obstacles
                .iter()
                .flat_map(|o| o.geometry.model_ids())
                .collect()
        })
        .unwrap_or_default();
    session
        .models()
        .iter()
        .filter(|m| m.mesh.is_some())
        .filter(|m| !obstacle_models.contains(&m.id))
        .filter(|m| setup.is_none_or(|s| s.model_ids.is_empty() || s.model_ids.contains(&m.id)))
        .collect()
}

/// One part model in the program frame, as a scene mesh.
fn model_mesh(mesh: &TriangleMesh, frame: &ProgramFrame, color: [f32; 3], alpha: f64) -> SceneMesh {
    let mut sm = SceneMesh::new(alpha);
    sm.vertices = mesh
        .vertices
        .iter()
        .map(|v| {
            let p = frame.world_to_program(*v);
            [p.x, p.y, p.z]
        })
        .collect();
    sm.colors = vec![color; sm.vertices.len()];
    sm.tris = mesh.triangles.clone();
    sm
}

fn setup_figure(prepared: &SetupScene, width: u32, height: u32) -> super::Figure {
    let base = &prepared.base;
    let mut scene = base_scene(base);
    for mesh in &prepared.models {
        scene
            .meshes
            .push(model_mesh(mesh, &prepared.frame, colour::MODEL, 1.0));
    }
    let mut stock = SceneMesh::new(STOCK_ALPHA);
    stock.push_box(base.stock.min, base.stock.max, colour::STOCK);
    scene.meshes.push(stock);
    stock_edges(&mut scene, &base.stock);
    pins(&mut scene, base);
    scene
        .labels
        .extend(base.clamp_labels.iter().map(|l| SceneLabel {
            at: l.at,
            text: l.text.clone(),
            kind: l.kind,
        }));
    triad(&mut scene, base.triad_len, base.zero);
    let camera = Camera::fitted(&base.fit, width, height);
    render(
        &scene,
        &camera,
        format!(
            "The setup on the bed, in the program frame. Stock {:.1} x {:.1} x {:.1} mm (clear box), \
             part model (blue), clamps (orange), dowels (dark posts). The machine profile states \
             no table size, so the bed is drawn only around the stock. The grid is {BED_GRID_MM:.0} mm.",
            base.stock.max.x - base.stock.min.x,
            base.stock.max.y - base.stock.min.y,
            base.stock.max.z - base.stock.min.z,
        ),
    )
}

/// The image width over the grid cells: about this many cells per pixel of
/// the image, so a small image builds a small mesh.
const CELLS_PER_PIXEL: f64 = 1.0;

/// The opacity of the part ghost in a simulation image.
const GHOST_ALPHA: f64 = 0.35;

fn sim_figure(
    prepared: &SetupScene,
    seg: &SegmentScene,
    width: u32,
    height: u32,
) -> Option<super::Figure> {
    let (frame, base) = (&prepared.frame, &prepared.base);
    let checkpoint = &seg.checkpoint;
    // `prepare_scenes` keeps only a segment whose stock is held.
    let grid = &checkpoint.held_stock().ok()?.z_grid;
    let cells = grid.cols.max(grid.rows) as f64;
    let stride = (cells / (f64::from(width) * CELLS_PER_PIXEL))
        .ceil()
        .max(1.0) as u32;
    // One cell of the display mesh (mm): the depth the ghost moves toward
    // the eye. A stock surface nearer than this to the part cannot be told
    // from it on this mesh.
    let display_cell = grid.cell_size * f64::from(stride);
    let mesh = checkpoint.build_mesh_at_stride(stride).ok()?;
    let mut scene = base_scene(base);
    let n = mesh.vertices.len() / 3;
    let mut sm = SceneMesh::new(1.0);
    sm.vertices.reserve(n);
    for [x, y, z] in mesh.vertices.as_chunks::<3>().0 {
        let p = frame.stock_rel_to_program(P3::new(f64::from(*x), f64::from(*y), f64::from(*z)));
        sm.vertices.push([p.x, p.y, p.z]);
    }
    sm.colors = mesh.colors.as_chunks::<3>().0.to_vec();
    if sm.colors.len() < sm.vertices.len() {
        sm.colors = vec![colour::STOCK; sm.vertices.len()];
    }
    sm.tris = mesh.indices.as_chunks::<3>().0.to_vec();
    drop(mesh);
    scene.meshes.push(sm);
    let camera = Camera::fitted(&base.fit, width, height);
    // The part ghost: the model, moved toward the eye by one display cell.
    // The view is orthographic, so the move changes the depth only, not
    // the pixel. The stock hides the ghost where it stands more than one
    // cell above the part; the ghost shows where the cut reached the part.
    for model in &seg.ghost {
        let mut ghost = model_mesh(model, frame, colour::GHOST, GHOST_ALPHA);
        for v in &mut ghost.vertices {
            let q = camera.toward_eye(P3::new(v[0], v[1], v[2]), display_cell);
            *v = [q.x, q.y, q.z];
        }
        scene.meshes.push(ghost);
    }
    triad(&mut scene, base.triad_len, base.zero);
    Some(render(&scene, &camera, seg.caption.clone()))
}

#[cfg(test)]
pub(crate) fn test_triad_scene(len: f64) -> Scene {
    let mut scene = Scene::default();
    triad(&mut scene, len, ZeroHeight::StockTop);
    scene
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::super::render::{Camera, render};
    use super::test_triad_scene;
    use crate::geo::{BoundingBox3, P3};

    /// The zero triad is drawn where the camera projects the zero: the
    /// pixel at the projected origin is the white zero dot, the pixel at
    /// the projected middle of the X arm is red, and the image is not
    /// empty.
    #[test]
    fn the_run_book_zero_triad_is_where_the_camera_puts_it_runbook() {
        let len = 30.0;
        let scene = test_triad_scene(len);
        let frame = BoundingBox3 {
            min: P3::new(-10.0, -10.0, -5.0),
            max: P3::new(100.0, 80.0, 20.0),
        };
        let camera = Camera::fitted(&frame, 400, 250);
        let fig = render(&scene, &camera, String::new());
        let img = image::load_from_memory(&fig.png).expect("a PNG").to_rgb8();
        assert_eq!((img.width(), img.height()), (400, 250));
        let at = |p: P3| {
            let (x, y, _) = camera.project(p);
            *img.get_pixel(x.floor() as u32, y.floor() as u32)
        };
        let zero = at(P3::new(0.0, 0.0, 0.0));
        assert!(zero.0.iter().all(|c| *c >= 250), "zero dot: {zero:?}");
        // The dark ring of the dot, under it (no arm points down).
        let (zx, zy, _) = camera.project(P3::new(0.0, 0.0, 0.0));
        let ring = *img.get_pixel(zx.floor() as u32, (zy + 6.5).floor() as u32);
        assert!(ring.0.iter().all(|c| *c < 60), "zero ring: {ring:?}");
        let x_arm = at(P3::new(0.5 * len, 0.0, 0.0));
        assert!(
            x_arm.0[0] > 150 && x_arm.0[1] < 110 && x_arm.0[2] < 110,
            "X arm: {x_arm:?}"
        );
        let far = at(P3::new(90.0, 75.0, 0.0));
        assert!(far.0.iter().all(|c| *c > 230), "background: {far:?}");
        // The labels sit at the projected points too.
        assert!(fig.labels.iter().any(|l| l.text == "X+"));
    }
}
