//! G-RINGCAP: an inward offset cascade never turns a ring inside out, and it
//! ends within its ring cap
//! (`planning/territory_finish_2026-12-20/ringcap_diagnosis_2026-12-20.md`).
//!
//! The defect. `OffsetRingSet::offset` gives a hole-free group to cavalier
//! `parallel_offset`. When the raw offset of a closed loop has no
//! self-intersection, cavalier tests only its vertex 0 against the offset
//! distance (`slices_from_raw_offset`, `cavalier_contours-0.7.0`
//! `src/polyline/internal/pline_offset.rs` lines 720-738), and then keeps the
//! whole loop. On a small CCW loop with concave arcs, vertex 0 can sit on a
//! join arc at exactly the offset distance while the rest of the loop is
//! inverted. `RingGroup::offset` keeps that CW loop as a boundary. The next
//! positive offset of a CW loop goes OUTWARD, so the loop grows by one
//! stepover on each ring and the scallop cascade runs to its cap. The
//! refusal then counts the area of the grown loop as "uncut interior"
//! (85 731 mm² on a region of 378 mm² in `f_r2_r15_r1`).
//!
//! The sentry replays the cascade of region 20 of op 50 in `g_r15_r1_r05`
//! (the wide wanaka sweep, 2026-12-19): the 204 region vertices (on the
//! 0.1 mm grid of the tier map, moved to near the origin) and the nine
//! stepovers that the shipped policy chose for its first nine rings. Ring 8
//! comes out CW today. The test is RED until the owner drops an inverted
//! ring (`polygon.rs`, `RingGroup::offset`).

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use rs_cam_core::finish::scallop::{
    CurvaturePolicy, PolygonReduce, RingReducer, ScallopStepoverPolicy, StepoverGeometry,
    ring_stepover_with_policy, scallop_generation_resolution,
};
use rs_cam_core::geo::P2;
use rs_cam_core::interrupt::NeverCancel;
use rs_cam_core::polygon::{FlattenPolicy, OffsetRingSet, Polygon2};
use rs_cam_core::session::ProjectSession;
use rs_cam_core::surface::slope::SlopeMap;
use rs_cam_core::tool::MillingCutter;

#[path = "common/ringcap_region.rs"]
mod ringcap_region;
use ringcap_region::replay_region;

/// The stepover (mm) of each of the first nine rings of that region under
/// `ScallopStepoverPolicy::SHIPPED`, from the evidence probe at HEAD
/// 6fa1df688. Full precision: a rounded list does not reproduce the defect.
const SHIPPED_STEPS_MM: [f64; 9] = [
    0.36771860764194797,
    0.4185080851146705,
    0.4219769627291725,
    0.32920246391392516,
    0.31568811929659685,
    0.31568811929659685,
    0.31568811929659685,
    0.31890354207887184,
    0.31890354207887184,
];

/// The chord tolerance of op 50 (`tolerance = 0.05` in the variant).
const CHORD_TOLERANCE_MM: f64 = 0.05;

/// The ring cap of the scallop cascade (`research.rs`, `max_rings`), here
/// with the region's own extent and the smallest replayed step. The
/// production cap uses the whole mesh extent and the flat-ground stepover,
/// so it is larger than this one.
fn ring_cap(region: &Polygon2, min_step: f64) -> usize {
    let (mut lo, mut hi) = (P2::new(f64::MAX, f64::MAX), P2::new(f64::MIN, f64::MIN));
    for p in &region.exterior {
        lo = P2::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = P2::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    let extent = (hi.x - lo.x).max(hi.y - lo.y);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a positive extent over a positive step, a small count"
    )]
    let cap = ((extent / min_step) * 0.5).ceil() as usize + 10;
    cap
}

/// The sentry. The cascade offsets the region inward by the shipped steps,
/// then by the last step until the region is used up. Each ring must stay
/// CCW (an inward offset of a CCW loop cannot turn it CW), no ring may grow,
/// and the cascade must end within its cap.
#[test]
fn an_inward_offset_cascade_never_inverts_a_ring_and_ends_within_its_cap() {
    let region = replay_region();
    assert!(
        region.signed_area() > 0.0,
        "non-vacuity: the replayed region is CCW, got {} mm²",
        region.signed_area()
    );
    let flatten = FlattenPolicy::from_chord_tolerance(CHORD_TOLERANCE_MM);
    let min_step = SHIPPED_STEPS_MM
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    let last_step = SHIPPED_STEPS_MM[SHIPPED_STEPS_MM.len() - 1];
    let cap = ring_cap(&region, min_step);

    let mut set = OffsetRingSet::from_polygon(&region);
    let mut area = region.area();
    for ring in 0..cap {
        let step = SHIPPED_STEPS_MM.get(ring).copied().unwrap_or(last_step);
        set = set.offset(step);
        let polys: Vec<Polygon2> = set
            .to_polygons(flatten)
            .into_iter()
            .filter(|p| p.exterior.len() >= 3)
            .collect();
        if polys.is_empty() {
            return;
        }
        for (k, p) in polys.iter().enumerate() {
            assert!(
                p.signed_area() > 0.0,
                "ring {ring} (step {step} mm): group {k} of {} is CW ({} mm²). An inward \
                 offset of a CCW loop gave an inverted loop, and the next offset grows it",
                polys.len(),
                p.signed_area()
            );
        }
        let next_area: f64 = polys.iter().map(Polygon2::area).sum();
        assert!(
            next_area < area,
            "ring {ring} (step {step} mm): the rings grow from {area} to {next_area} mm²"
        );
        area = next_area;
    }
    panic!("the cascade did not end within its cap of {cap} rings; {area} mm² stay");
}

/// The control: the same region at a constant step (the flat-ground
/// stepover of the R0.5 ball at h = 0.05, as the probe printed it) ends
/// inside its cap with every ring CCW. The defect needs the exact shipped
/// step sequence, not only the shape.
#[test]
fn the_same_region_at_a_constant_step_ends_within_its_cap() {
    let region = replay_region();
    let flatten = FlattenPolicy::from_chord_tolerance(CHORD_TOLERANCE_MM);
    let step = rs_cam_core::finish::scallop_math::stepover_from_scallop_flat(0.5, 0.05);
    let cap = ring_cap(&region, step);
    let mut set = OffsetRingSet::from_polygon(&region);
    for ring in 0..cap {
        set = set.offset(step);
        let polys = set.to_polygons(flatten);
        if polys.is_empty() {
            return;
        }
        assert!(
            polys.iter().all(|p| p.signed_area() > 0.0),
            "ring {ring}: a constant step inverted a ring"
        );
    }
    panic!("the constant-step cascade did not end within its cap of {cap} rings");
}

/// The session door on the real case. `f_r2_r15_r1` op 50 (tier 2, R1 ball)
/// holds the region class of the diagnosis: region index 23, 377.6 mm² with
/// one hole, which did not collapse and stopped the cascade at its ring cap
/// (352 rings, "85731 mm² of the interior would stay uncut"). The test loads
/// the operator project, generates the op through
/// `ProjectSession::generate_toolpath` (the door of the CLI and the GUI
/// worker), and asserts that the generation ends with a result and no
/// ring-cap refusal.
///
/// The door generates one op and runs no simulation, so the project is a
/// copy of `wide_finish_sweep_2026-12-19/variants/f/f_r2_r15_r1.toml` with
/// op 50 on `stock_source = "fresh"` and `max_depth_of_cut = "off"` (the
/// copy of the diagnosis). Run it in the release profile (35 s; the dev
/// profile takes over 15 min): `RS_CAM_RINGCAP_PROJECT=<copy>
/// RS_CAM_RINGCAP_TOOLPATH=50 cargo test --release -p rs_cam_core --test
/// a_scallop_cascade_ends_within_its_ring_cap_g_ringcap -- --ignored
/// the_real_tier_region_generates_through_the_session_door`.
#[test]
#[ignore = "evidence: reads an operator project named by RS_CAM_RINGCAP_PROJECT"]
fn the_real_tier_region_generates_through_the_session_door() {
    let project = PathBuf::from(std::env::var("RS_CAM_RINGCAP_PROJECT").expect("project path"));
    let toolpath: usize = std::env::var("RS_CAM_RINGCAP_TOOLPATH")
        .expect("toolpath id")
        .parse()
        .expect("an id");
    let mut session = ProjectSession::load(&project).expect("load");
    let id = rs_cam_core::ids::ToolpathId::from_raw(toolpath);
    let (index, _) = session
        .find_toolpath_config_by_id(id)
        .expect("the project holds the toolpath");
    let cancel = AtomicBool::new(false);
    match session.generate_toolpath(index, &cancel) {
        Ok(result) => assert!(
            !result.annotated().toolpath.moves.is_empty(),
            "non-vacuity: op {toolpath} generates moves"
        ),
        Err(error) => panic!("op {toolpath} refused at the session door: {error}"),
    }
}

// ---------------------------------------------------------------------------
// The evidence probe: the shipped cascade on one planned tier region of an
// operator project, ring by ring.
// ---------------------------------------------------------------------------

/// One polygon as points: the exterior and each hole.
type PolyPoints = (Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>);

/// One cascade iteration, as the probe records it.
#[derive(serde::Serialize)]
struct IterRow {
    iteration: usize,
    polygons: usize,
    area_mm2: f64,
    stepover: f64,
    sample_min: f64,
    sample_p50: f64,
    sample_max: f64,
    /// The sample that sets the minimum: where, its slope (deg), its
    /// curvature (1/mm, scallop sign: + convex), and the stepover of the
    /// slope term alone at that point.
    arg_x: f64,
    arg_y: f64,
    arg_slope_deg: f64,
    arg_curvature: f64,
    arg_slope_only: f64,
    /// Per polygon: the signed area of the exterior (+ CCW) and of each hole.
    signed: Vec<(f64, Vec<f64>)>,
    /// The polygons of this iteration (only for the first 14).
    polys: Option<Vec<PolyPoints>>,
    /// The arc-domain ring set of this iteration (`Debug`, first 14 only).
    arc_debug: Option<String>,
    /// The distances this iteration offsets by.
    distances: Vec<f64>,
}

fn pts(ring: &[P2]) -> Vec<[f64; 2]> {
    ring.iter().map(|p| [p.x, p.y]).collect()
}

#[derive(serde::Serialize)]
struct Outcome {
    label: String,
    collapsed: bool,
    iterations: usize,
    left_mm2: f64,
}

/// The arg-min sample of one ring, by the SAME sampling and law as
/// `ring_stepover_with_policy` under `SHIPPED` (every `len / 20`-th vertex).
fn arg_min_sample(
    ring: &[P2],
    slope: &SlopeMap,
    cusp_r: f64,
    h: f64,
) -> Option<(P2, f64, f64, f64)> {
    let step = 1.max(ring.len() / 20);
    let mut best: Option<(P2, f64, f64, f64)> = None;
    for pt in ring.iter().step_by(step) {
        let angle = slope.angle_at_world(pt.x, pt.y).unwrap_or(0.0);
        let curv = -slope.curvature_at_world(pt.x, pt.y).unwrap_or(0.0);
        let so = rs_cam_core::finish::scallop_math::variable_stepover(cusp_r, h, angle, curv);
        if so > 0.01 && best.is_none_or(|b| so < b.3) {
            best = Some((*pt, angle, curv, so));
        }
    }
    best
}

/// The shipped cascade loop (`generate_scallop_rings_with_cancel`, offset
/// branch, arc cascade) without the 3D lift: the lift does not move a ring.
/// `drop_inverted` models the proposed fix: a CW ring leaves the cascade
/// (its set is seeded again from its CCW rings, so the arcs of that one
/// set are lost; every other set keeps its arcs).
#[expect(clippy::too_many_arguments, reason = "probe: each input is separate")]
fn emulate(
    region: &Polygon2,
    slope: &SlopeMap,
    cusp_r: f64,
    h: f64,
    flatten: FlattenPolicy,
    policy: ScallopStepoverPolicy,
    max_iter: usize,
    drop_inverted: bool,
    mut rows: Option<&mut Vec<IterRow>>,
) -> (bool, usize, f64) {
    let flat = rs_cam_core::finish::scallop_math::stepover_from_scallop_flat(cusp_r, h);
    let clamp = |so: f64| {
        let so = if so.is_finite() { so } else { flat };
        so.max(cusp_r * 0.05).min(cusp_r * 3.0)
    };
    let mut sets = vec![OffsetRingSet::from_polygon(region)];
    let mut current = vec![region.clone()];
    for iteration in 0..max_iter {
        let decisions: Vec<_> = current
            .iter()
            .map(|p| ring_stepover_with_policy(&p.exterior, slope, cusp_r, h, policy))
            .collect();
        let ring_so = decisions
            .iter()
            .map(|d| d.selected)
            .fold(f64::INFINITY, f64::min);
        let stepover = clamp(ring_so);
        let groups: usize = sets.iter().map(OffsetRingSet::group_count).sum();
        let distances: Vec<f64> = (0..groups.max(1))
            .map(|i| match policy.across_polygons {
                PolygonReduce::MinAcross => stepover,
                PolygonReduce::PerPolygon => {
                    decisions.get(i).map_or(stepover, |d| clamp(d.selected))
                }
            })
            .collect();
        if let Some(rows) = rows.as_deref_mut() {
            let (mut ax, mut ay, mut aa, mut ac, mut aso) =
                (f64::NAN, f64::NAN, f64::NAN, f64::NAN, f64::NAN);
            let mut best = f64::INFINITY;
            for p in &current {
                if let Some((pt, a, c, so)) = arg_min_sample(&p.exterior, slope, cusp_r, h)
                    && so < best
                {
                    best = so;
                    ax = pt.x;
                    ay = pt.y;
                    aa = a.to_degrees();
                    ac = c;
                    aso = rs_cam_core::finish::scallop_math::variable_stepover(cusp_r, h, a, 0.0);
                }
            }
            rows.push(IterRow {
                iteration,
                polygons: current.len(),
                area_mm2: current.iter().map(|p| p.area().max(0.0)).sum(),
                stepover,
                sample_min: decisions
                    .iter()
                    .map(|d| d.sample_min)
                    .fold(f64::INFINITY, f64::min),
                sample_p50: decisions
                    .iter()
                    .map(|d| d.sample_p50)
                    .fold(f64::INFINITY, f64::min),
                sample_max: decisions
                    .iter()
                    .map(|d| d.sample_max)
                    .fold(f64::NEG_INFINITY, f64::max),
                arg_x: ax,
                arg_y: ay,
                arg_slope_deg: aa,
                arg_curvature: ac,
                arg_slope_only: aso,
                signed: current
                    .iter()
                    .map(|p| {
                        let holes = p
                            .holes
                            .iter()
                            .map(|h| Polygon2::new(h.clone()).signed_area())
                            .collect();
                        (p.signed_area(), holes)
                    })
                    .collect(),
                polys: (iteration < 14).then(|| {
                    current
                        .iter()
                        .map(|p| (pts(&p.exterior), p.holes.iter().map(|h| pts(h)).collect()))
                        .collect()
                }),
                arc_debug: (iteration < 14).then(|| format!("{sets:?}")),
                distances: distances.clone(),
            });
        }
        let mut next_sets = Vec::new();
        let mut polys: Vec<Polygon2> = Vec::new();
        let mut first = 0usize;
        for set in &sets {
            let n = set.group_count();
            let own: Vec<f64> = (first..first + n)
                .map(|i| distances.get(i).copied().unwrap_or(stepover))
                .collect();
            first += n;
            if own.is_empty() {
                continue;
            }
            let next = set.offset_per_group(&own);
            let out: Vec<Polygon2> = next.to_polygons(flatten);
            if drop_inverted && out.iter().any(|p| p.signed_area() < 0.0) {
                for p in out
                    .into_iter()
                    .filter(|p| p.exterior.len() >= 3 && p.signed_area() > 0.0)
                {
                    next_sets.push(OffsetRingSet::from_polygon(&p));
                    polys.push(p);
                }
            } else {
                polys.extend(out.into_iter().filter(|p| p.exterior.len() >= 3));
                next_sets.push(next);
            }
        }
        sets = next_sets;
        if polys.is_empty() {
            return (true, iteration, 0.0);
        }
        current = polys;
    }
    (
        false,
        max_iter,
        current.iter().map(|p| p.area().max(0.0)).sum(),
    )
}

#[test]
#[ignore = "evidence: reads an operator project named by RS_CAM_RINGCAP_PROJECT"]
fn probe_the_ring_cascade_of_a_planned_tier_region() {
    let project = PathBuf::from(std::env::var("RS_CAM_RINGCAP_PROJECT").expect("project path"));
    let toolpath: usize = std::env::var("RS_CAM_RINGCAP_TOOLPATH")
        .expect("toolpath id")
        .parse()
        .expect("an id");
    let out = PathBuf::from(std::env::var("RS_CAM_RINGCAP_OUT").expect("output dir"));
    let only: Option<usize> = std::env::var("RS_CAM_RINGCAP_REGION")
        .ok()
        .and_then(|s| s.parse().ok());
    std::fs::create_dir_all(&out).expect("out dir");

    let session = ProjectSession::load(&project).expect("load");
    let id = rs_cam_core::ids::ToolpathId::from_raw(toolpath);
    let cancel = AtomicBool::new(false);
    let polys = session
        .planned_tier_boundary_polys(id, &cancel)
        .expect("resolve")
        .expect("a planned boundary");
    let (_, tc) = session.find_toolpath_config_by_id(id).expect("op");
    let rs_cam_core::compute::catalog::OperationConfig::Scallop(cfg) = &tc.operation else {
        panic!("a scallop op");
    };
    let setup = session.setup_context_of_toolpath(id);
    let model = session
        .models()
        .iter()
        .find(|m| m.id == tc.model_id)
        .expect("model");
    let mut mesh = model.mesh.clone().expect("mesh");
    let info = session.setup_transform_info(setup.face_up, setup.z_rotation);
    if info.needs_transform() {
        mesh = rs_cam_core::maps::geom_cache::cached_transform(&mesh, &info);
    }
    let index = rs_cam_core::maps::geom_cache::cached_auto_index(&mesh);
    let tool = session
        .tools()
        .iter()
        .find(|t| Some(t.id) == tc.tool_id)
        .expect("tool");
    let cutter = rs_cam_core::compute::cutter::build_cutter(tool).expect("cutter");
    let resolution = scallop_generation_resolution(&cutter, cfg.tolerance);
    let surface = rs_cam_core::maps::finish_surface_cache::cached_finish_surface(
        &mesh,
        &index,
        &cutter,
        resolution,
        &NeverCancel,
    )
    .expect("surface");
    let slope = &surface.slope_map;
    let cusp_r = cutter.cusp_radius_mm();
    let h = cfg.scallop_height;
    let tool_radius = cutter.envelope_radius_mm();
    let bbox = &mesh.bbox;
    let ext = ((bbox.max.x + tool_radius) - (bbox.min.x - tool_radius))
        .max((bbox.max.y + tool_radius) - (bbox.min.y - tool_radius));
    let flat =
        rs_cam_core::finish::scallop_math::stepover_from_scallop_flat(cusp_r, h).max(cusp_r * 0.05);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the production cap formula on a positive ratio"
    )]
    let max_rings = ((ext / flat) * 0.5).ceil() as usize + 10;
    let shipped = ScallopStepoverPolicy::SHIPPED;
    let flatten = {
        let base = FlattenPolicy::from_chord_tolerance(cfg.tolerance);
        match shipped
            .sample_bound
            .max_segment_mm(cusp_r, h, cfg.tolerance)
        {
            Some(mm) => base.with_max_segment(mm),
            None => base,
        }
    };

    let mut header = serde_json::json!({
        "regions": polys.len(),
        "cusp_r": cusp_r,
        "scallop_height": h,
        "flat_stepover": flat,
        "clamp_floor": cusp_r * 0.05,
        "max_extent": ext,
        "max_rings": max_rings,
        "cell_mm": surface.heightmap.cell_size,
    });
    let mut per_region = Vec::new();
    for (i, region) in polys.iter().enumerate() {
        if only.is_some_and(|o| o != i) {
            continue;
        }
        let run = |drop: bool| {
            emulate(
                region,
                slope,
                cusp_r,
                h,
                flatten,
                shipped,
                max_rings + 1,
                drop,
                None,
            )
        };
        let (collapsed, iters, left) = run(false);
        let (fix_collapsed, fix_iters, fix_left) = run(true);
        per_region.push(serde_json::json!({
            "region": i,
            "area_mm2": region.area(),
            "holes": region.holes.len(),
            "exterior_len": region.exterior.len(),
            "collapsed_within_cap": collapsed,
            "iterations": iters,
            "left_mm2": left,
            "drop_inverted": {
                "collapsed_within_cap": fix_collapsed,
                "iterations": fix_iters,
                "left_mm2": fix_left,
            },
        }));
    }
    header["per_region"] = serde_json::Value::Array(per_region);

    if let Some(r) = only {
        let region = &polys[r];
        let mut rows = Vec::new();
        let _ = emulate(
            region,
            slope,
            cusp_r,
            h,
            flatten,
            shipped,
            max_rings + 1,
            false,
            Some(&mut rows),
        );
        std::fs::write(
            out.join(format!("rows_region{r}.json")),
            serde_json::to_string(&rows).expect("json"),
        )
        .expect("write rows");
        let arms: Vec<(&str, ScallopStepoverPolicy, bool)> = vec![
            ("shipped", shipped, false),
            ("shipped, drop inverted", shipped, true),
            (
                "curvature |k|<=1/R",
                ScallopStepoverPolicy {
                    curvature: CurvaturePolicy::ToolLimited,
                    ..shipped
                },
                false,
            ),
            (
                "per polygon",
                ScallopStepoverPolicy {
                    across_polygons: PolygonReduce::PerPolygon,
                    ..shipped
                },
                false,
            ),
            (
                "p10",
                ScallopStepoverPolicy {
                    reducer: RingReducer::P10,
                    ..shipped
                },
                false,
            ),
            (
                "cos law + |k|<=1/R",
                ScallopStepoverPolicy {
                    geometry: StepoverGeometry::CosineSlope,
                    curvature: CurvaturePolicy::ToolLimited,
                    ..shipped
                },
                false,
            ),
        ];
        let mut outcomes = Vec::new();
        for (label, pol, drop) in arms {
            let (collapsed, iterations, left) = emulate(
                region,
                slope,
                cusp_r,
                h,
                flatten,
                pol,
                20 * max_rings,
                drop,
                None,
            );
            outcomes.push(Outcome {
                label: label.to_owned(),
                collapsed,
                iterations,
                left_mm2: left,
            });
        }
        header["arms"] = serde_json::to_value(&outcomes).expect("json");
    }
    std::fs::write(
        out.join("summary.json"),
        serde_json::to_string_pretty(&header).expect("json"),
    )
    .expect("write summary");
}
