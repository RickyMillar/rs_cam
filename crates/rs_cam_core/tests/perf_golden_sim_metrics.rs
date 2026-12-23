//! Phase 0B correctness golden: per-toolpath simulation aggregates, pinned.
//!
//! `planning/perf_review_2026-08-19/PERF_REVIEW.md` §0B. This is the net that
//! lets the metric-neutral simulation fixes claim to be metric-neutral:
//!
//! - **S2** (tile max-top early-out) is an *exact* skip — `h(r) ≥ 0` means a
//!   tile whose maximum top is already at or below the stamp's minimum depth
//!   cannot lose material. If it is exact, every number in the golden holds.
//! - **S3** (row-band parallel stamping) claims **bit-identical** results,
//!   because per-cell mutation order is preserved and `ray_blend_above` with
//!   `f < 1` is non-commutative. If it is bit-identical, every number holds.
//! - **S1** (swept-volume stamping) is deliberately NOT metric-neutral: it
//!   changes `pre_fresh` per sample. This golden is the thing that gets
//!   re-baselined for S1, in its own commit, with the reason in the message.
//!
//! ```text
//! cargo test -p rs_cam_core --test perf_golden_sim_metrics
//! UPDATE_PERF_GOLDENS=1 cargo test -p rs_cam_core --test perf_golden_sim_metrics
//! ```
//!
//! # Re-baselines of the 2D golden
//!
//! **2026-09-10, G-RAMPCONTAIN** (`planning/ui_fix_2026-09-09/reports/J2.md`
//! §4b). A prism ramp entry now folds along the operation's own following cut
//! instead of drawing two blind straight legs, and this golden had pinned
//! what those legs were cutting.
//!
//! The 2D fixture runs Pocket to depth 6, then Zigzag to depth 3, then
//! Profile outside, all on ONE rectangle. The zigzag's passes sit 3 mm above
//! a floor the pocket already cut, so the zigzag machines AIR — and yet it
//! reported 541.63 mm³ of removal. That removal was entirely its ramp legs
//! reaching outside the pocket wall:
//!
//! | field | was | now |
//! |---|---:|---:|
//! | `[Zigzag].total_removed_volume_est_mm3` | 541.6327791214 | 0.0000000000 |
//! | `[Profile].total_removed_volume_est_mm3` | 8647.0986818420 | 9070.4652232276 |
//! | `project_total_removed_volume_est_mm3` | 30380.6961213737 | 30262.4298836380 |
//!
//! `541.63 − 423.37 = 118.26`, and that partitions the gouge: 423.37 mm³ lay
//! inside the Profile's own ring, so the Profile removes it now instead;
//! **118.27 mm³ lay outside even the Profile's ring and was stock the program
//! destroyed for nothing.** `[Zigzag].air_cut_pct_of_cutting_time` goes
//! 94.54 % → 100.00 %, which is the honest reading for an operation cutting
//! air, and `[Zigzag].per_kinematics[Helix].peak_chip_thickness_mm` goes
//! `Some(0.0055)` → `None` — NOT MEASURED rather than zero, because there is
//! no material left there to measure a chip in.
//!
//! The zigzag "stopping cutting" is therefore the fix working, not a
//! regression: it was never supposed to be cutting.
//!
//! **2026-09-25, full-depth entries** (`1e17c3a`, operator ruling
//! 2026-09-24; bisected). A helix or ramp entry now rapids to the material
//! top + the entry clearance and takes the whole depth at the helix pitch,
//! where before it fed a straight plunge down to the last 2 mm. Plunge time
//! becomes helix time on all three ops:
//!
//! | field | was | now |
//! |---|---:|---:|
//! | `[Pocket].per_kinematics[Plunge].cutting_runtime_s` | 10.80 | 0.39 |
//! | `[Pocket].per_kinematics[Helix].cutting_runtime_s` | 36.69 | 64.48 |
//! | `[Pocket].total_runtime_s` | 180.94 | 199.00 |
//! | `[Zigzag].per_kinematics[Helix].cutting_runtime_s` | 54.58 | 95.77 |
//! | `[Profile].total_runtime_s` | 37.45 | 40.41 |
//!
//! Removed volume does not move. The zigzag is a `Fresh` op on a rectangle
//! the pocket already cut, so its entry reads the stock top and its longer
//! helix is all air (`[Zigzag].air_cut_time_s` = its cutting time, as
//! before): the honest reading for a `Fresh` op, which does not know the
//! pocket ran.
//!
//! **2026-09-30, G-SIMMEM** (`planning/sim_memory_2026-09-30/RESULTS.md`).
//! The cut trace no longer carries one sample per 0.02 mm Z-drop stamping
//! slice: a Z-subdivided move keeps `⌈len/step⌉` samples
//! (`dexel_stock/sample_coalesce.rs`). The stamps and the stock are
//! unchanged. Sums (removed volume, runtimes) and the time-weighted averages
//! the modulator reads (`average_radial_woc_fraction`, engagement) move only
//! in the last bits; the counts and the per-sample classifications move:
//!
//! | field | was | now |
//! |---|---:|---:|
//! | 2D `total_sample_count` | 12921 | 7421 |
//! | 3D `total_sample_count` | 8065 | 1754 |
//! | 2D `project_air_cut_pct_of_total_runtime` | 44.87 | 44.58 |
//! | 3D `project_air_cut_pct_of_total_runtime` | 34.51 | 32.25 |
//! | `[Pocket].per_kinematics[Plunge].peak_radial_woc_fraction` | 1.0 | 0.136 |
//! | `[DropCutter].per_kinematics[Helix].average_arc_radians` | 1.312 | 1.486 |
//!
//! Air cut falls because a coalesced sample is air only when its step's
//! time-weighted radial engagement is under the 2 % threshold, not when one
//! 0.02 mm slice of it is. A plunge's radial reading is binary per slice
//! (1.0 = the slice removed material), so its per-sample peak is now the
//! engaged fraction of the step. The arc takes the step's maximum, the
//! reading the power and deflection gates peak on.
//!
//! **2026-09-30, G-TIERBURIAL** (`planning/tiered_finish_2026-09-30/RESULTS.md`,
//! part 3). The 3D arm only; the 2D golden did not move. `BallEndmill::
//! edge_drop` placed the contact on a sloped mesh edge at the mirrored,
//! downhill point, so the drop-cutter floor read low wherever a facet edge of
//! the tessellated hemisphere was the contact, and the drop-cutter path cut
//! below the model there. With the contact at the tangent point
//! (`tests/edge_drop_matches_the_sampled_profile_g_tierburial.rs`) the path
//! rides higher on those edges: the drop-cutter op removes less, and the
//! waterline op after it meets that material and removes more. The arc-fit
//! change of the same programme does not move this arm (measured with the
//! kernel fix held back). 31 fields moved; the ones that carry the cause:
//!
//! | field | was | now |
//! |---|---:|---:|
//! | `[DropCutter].total_removed_volume_est_mm3` | 1365.26 | 1352.68 |
//! | `[DropCutter].cutting_distance_mm` | 244.42 | 243.72 |
//! | `[DropCutter].low_engagement_time_s` | 0.0808 | 0.0543 |
//! | `[Waterline].total_removed_volume_est_mm3` | 2016.10 | 2027.38 |
//! | `[Waterline].air_cut_pct_of_total_runtime` | 33.63 | 32.97 |
//! | 3D `total_sample_count` | 1754 | 1755 |
//! | 3D `project_air_cut_pct_of_total_runtime` | 32.25 | 31.85 |
//!
//! **2026-10-02, G-FLUTETOP** (`cd7c75f4`; bisected against `198f04fa`).
//! The 3D arm only. The push cutter now adds the hull of one triangle's
//! vertex, facet and edge contacts as one interval. Before, the stretch
//! between a facet's contact point and its edge intervals read free, and the
//! waterline contour dipped into the faceted dome there. Measured on the
//! waterline op with `dressup::entry_audit::buried_fed_chords` (0.05 mm
//! samples): fed moves more than 0.01 mm under the drop-cutter surface
//! 92 → 32, more than 0.05 mm 45 → 19 (16 of the 19 lie on levels 4.0 and
//! 8.5, buried as before; 3 are fitted arcs or entries on levels
//! 1.0 and 2.5, at most 0.143 mm). Contour vertices on levels 1.0 / 2.5 / 5.5 /
//! 7.0 sat down to 0.135 / 0.038 / 0.039 / 0.012 mm under that surface; now
//! within 0.0001 mm of it, and none stands off it (no over-blocking). The
//! smoother loops fit into fewer, longer arcs. `cutting_distance_mm`
//! summed arc CHORDS at that bless, so it fell by 38 %; the arc length of
//! the fed moves is 414.4 → 414.2 mm. Since G-ARCFEED
//! `compute_stats_with_spans` sums the arc length (`move_length`).
//!
//! | field | was | now |
//! |---|---:|---:|
//! | `[Waterline].move_count` | 166 | 104 |
//! | `[Waterline].sample_count` | 1082 | 1051 |
//! | `[Waterline].cutting_distance_mm` (chords) | 385.45 | 240.52 |
//! | `[Waterline].total_removed_volume_est_mm3` | 2027.38 | 2025.68 |
//! | 3D `total_sample_count` | 1755 | 1724 |
//! | 3D `project_air_cut_pct_of_total_runtime` | 31.85 | 31.73 |
//!
//! # Why the aggregates and not a trace hash
//!
//! A hash over the whole trace would fail on any change at all, including
//! ones that move no measured quantity (a field reorder, a new `Option`
//! defaulting to `None`). What the review needs to know is whether the
//! *measurements* moved, so the golden records the measurements — under
//! explicit per-field tolerances, and with the air-cut percentage recorded
//! under **both** denominators, because there are two and they are not the
//! same number (`simulation_cut.rs`'s `AirCutRatios`).
//!
//! # Tolerances
//!
//! Counts (`sample_count`, `move_count`, `collision_count`,
//! `rapid_collision_count`, `holder_collision_count`) are compared EXACTLY —
//! an off-by-one in a count is never rounding.
//!
//! Everything float is compared with a RELATIVE tolerance. Quantities that
//! come out of a single arithmetic expression get [`TIGHT_REL`]; quantities
//! accumulated across tens of thousands of samples get [`LOOSE_REL`], because
//! float addition is not associative and any change to iteration order — the
//! thing S3 explicitly does — reassociates the sum.
//!
//! # Two arms, and why the second one exists
//!
//! The original fixture is **2.5D**: pocket + zigzag + profile on a polygon
//! model, one flat end mill. It exercises the stamp kernel hard, and it
//! contains no 3D finishing kinematics whatsoever — every cutting sample it
//! emits is `Linear` or `Plunge`. A net built only from that arm would pin
//! the straight-and-level path and let a bug in the arc or helix branch
//! (`dexel_stock/simulation.rs`'s `MoveType::ArcCW`/`ArcCCW` linearisation,
//! and `classify_cut_kinematics`'s XY+Z case) through in silence — and those
//! are exactly the branches S1 (swept-volume stamping), S2 (tile early-out)
//! and S3 (row-band parallel stamping) reshape.
//!
//! So there is a second arm: a **3D** fixture — synthetic hemisphere mesh,
//! ball-nose cutter, drop-cutter + waterline with arc fitting on — and both
//! arms record the per-kinematics block. The 3D arm's own test
//! [`three_d_arm_covers_arc_and_helix_kinematics`] asserts the `Arc` and
//! `Helix` classes are actually populated, so the arm cannot quietly decay
//! into another Linear-only fixture the day a generator stops emitting arcs.
//!
//! ```text
//! cargo test -p rs_cam_core --test perf_golden_sim_metrics
//! ```

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

use rs_cam_core::compute::tool_config::ToolFact;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::HeightMode;
use rs_cam_core::compute::config::{
    ArcFitParams, BoundaryConfig, DressupConfig, HeightsConfig, RestAnalysisConfig, StockSource,
};
use rs_cam_core::compute::operation_configs::{
    DropCutterConfig, PocketConfig, PocketPattern, ProfileConfig, WaterlineConfig, ZigzagConfig,
};
use rs_cam_core::compute::stock_config::StockConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::gcode::CoolantMode;
use rs_cam_core::geo::P2;
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::ops::profile::ProfileSide;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    LoadedModel, ProjectEvidence, ProjectSession, ProjectSessionBuilder, SimulationOptions,
    ToolpathConfig,
};
use rs_cam_core::stock::simulation_cut::{AirCutRatios, CutKinematics, KinematicsSummary};
use rs_cam_core::trace::debug_trace::ToolpathDebugOptions;
use serde::{Deserialize, Serialize};

/// Single-expression quantities: identical unless the arithmetic changed.
const TIGHT_REL: f64 = 1e-9;
/// Quantities summed across every sample in the trace. Reassociation of a
/// 10⁴-term float sum moves the last few ULPs; 1e-3 relative is far below
/// any change a human would call a metric change, and far above float noise.
const LOOSE_REL: f64 = 1e-3;

/// Simulation cell size for the 2.5D arm. Pinned, not defaulted — every
/// engagement and air-cut number in the golden moves with it.
const SIM_RESOLUTION_MM: f64 = 1.0;

/// Simulation cell size for the 3D arm. Finer than the 2.5D arm because the
/// fixture is smaller and because a ball tip against a curved surface needs a
/// cell well under the tip radius before radial engagement is measurable at
/// all (`PERP_COVERAGE_GATE`'s `cell ≲ √(2·R_tip·d − d²)` condition).
const SIM_RESOLUTION_3D_MM: f64 = 0.5;

// ── The golden record ───────────────────────────────────────────────────

/// One `CutKinematics` class's row of the per-toolpath `per_kinematics` map.
///
/// This block is the whole reason the 3D arm exists: it is the only place the
/// trace says *which kind of motion* produced a measurement, so it is the only
/// place a golden can prove an arc or a helix was measured rather than
/// silently skipped.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct KinematicsAggregate {
    /// `CutKinematics` rendered with `Debug` — `"Linear"`, `"Arc"`, …
    kind: String,
    // Exact.
    sample_count: usize,
    // Accumulated → LOOSE_REL.
    cutting_runtime_s: f64,
    average_radial_woc_fraction: f64,
    /// `None` means **not measured** — no sample in this class carried an
    /// arc. The None-ness is compared exactly; only the value is toleranced.
    average_arc_radians: Option<f64>,
    // Per-sample maxima → TIGHT_REL.
    peak_radial_woc_fraction: f64,
    peak_axial_doc_mm: f64,
    peak_plunge_descent_mm: f64,
    peak_chip_thickness_mm: Option<f64>,
}

fn kinematics_aggregates(
    per_kinematics: &std::collections::BTreeMap<CutKinematics, KinematicsSummary>,
) -> Vec<KinematicsAggregate> {
    per_kinematics
        .iter()
        .map(|(kind, s)| KinematicsAggregate {
            kind: format!("{kind:?}"),
            sample_count: s.sample_count,
            cutting_runtime_s: s.cutting_runtime_s,
            average_radial_woc_fraction: s.average_radial_woc_fraction,
            average_arc_radians: s.average_arc_radians,
            peak_radial_woc_fraction: s.peak_radial_woc_fraction,
            peak_axial_doc_mm: s.peak_axial_doc_mm,
            peak_plunge_descent_mm: s.peak_plunge_descent_mm,
            peak_chip_thickness_mm: s.peak_chip_thickness_mm,
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ToolpathAggregate {
    name: String,
    op_kind: String,
    // Exact.
    sample_count: usize,
    move_count: usize,
    /// `null` = the holder check FAILED, so no count exists (CMP-14). A
    /// measured clear toolpath is `0`, and the two are different claims,
    /// so the golden pins the `Option` rather than a coerced number.
    collision_count: Option<usize>,
    rapid_collision_count: usize,
    metrics_not_applicable: bool,
    // Accumulated across samples → LOOSE_REL.
    cutting_distance_mm: f64,
    rapid_distance_mm: f64,
    total_runtime_s: f64,
    cutting_runtime_s: f64,
    rapid_runtime_s: f64,
    air_cut_time_s: f64,
    low_engagement_time_s: f64,
    total_removed_volume_est_mm3: f64,
    average_engagement: f64,
    average_mrr_mm3_s: f64,
    // Derived from the above in one expression → TIGHT_REL against the
    // recomputation, LOOSE_REL against the golden (their inputs are loose).
    air_cut_pct_of_total_runtime: f64,
    air_cut_pct_of_cutting_time: f64,
    // Per-sample maxima: a max is order-independent, so these are TIGHT.
    peak_chipload_mm_per_tooth: f64,
    peak_axial_doc_mm: f64,
    peak_plunge_descent_mm: f64,
    /// Axis-aware breakdown. `#[serde(default)]` so a pre-3D-arm golden JSON
    /// still parses — and then fails loudly on the length comparison rather
    /// than on a deserialisation error, which is the more informative failure.
    #[serde(default)]
    per_kinematics: Vec<KinematicsAggregate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProjectAggregate {
    resolution_mm: f64,
    // Exact.
    toolpath_count: usize,
    total_sample_count: usize,
    project_collision_count: usize,
    project_rapid_collision_count: usize,
    holder_collision_total: usize,
    triage_safety_count: usize,
    triage_action_count: usize,
    // Loose.
    project_air_cut_pct_of_total_runtime: f64,
    project_air_cut_pct_of_cutting_time: f64,
    project_average_engagement: f64,
    project_total_removed_volume_est_mm3: f64,
    per_toolpath: Vec<ToolpathAggregate>,
}

fn golden_path(stem: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(format!("{stem}.json"))
}

// ── The fixtures ────────────────────────────────────────────────────────

/// Three 2.5D operations over one rectangular region, on one 6 mm end mill.
///
/// Nothing here is loaded from disk and nothing is random: the polygon is a
/// literal, the tool is built field by field, and every operation dial is
/// spelled out. A default that moves must not silently move the golden.
fn fixture_session_2d() -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new();

    // 2D ops cut at negative Z (`project_2d_stock_z_frame`), so `origin_z`
    // is negative and the stock top lands on the world z = 0 plane.
    builder = builder.stock(StockConfig {
        x: 100.0,
        y: 80.0,
        z: Some(12.0),
        origin_x: -10.0,
        origin_y: -10.0,
        origin_z: -12.0,
        auto_from_model: false,
        ..StockConfig::default()
    });

    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.diameter = 6.0;
    tool.set_cutting_length(ToolFact::Stated(25.0));
    tool.set_shank_diameter(ToolFact::Stated(6.35));
    tool.set_stickout(ToolFact::Stated(45.0));
    tool.set_flute_count(ToolFact::Stated(2));
    tool.name = "End Mill 6mm".to_owned();
    let tool_idx = builder.add_tool(tool);
    let tool_id = builder.tools()[tool_idx].id.raw();

    let poly = Polygon2::new(vec![
        P2::new(5.0, 5.0),
        P2::new(75.0, 5.0),
        P2::new(75.0, 55.0),
        P2::new(5.0, 55.0),
    ]);
    let model_id = builder.add_model(LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        name: "perf_rect".to_owned(),
        mesh: None,
        items: Arc::new(rs_cam_core::selection::ItemSet::from_polygons(vec![poly])),
        path: PathBuf::from("synthetic://perf_rect.svg"),
        kind: None,
        units: None,
        enriched_mesh: None,
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    });

    let ops: Vec<(&str, OperationConfig)> = vec![
        (
            "Pocket",
            OperationConfig::Pocket(PocketConfig {
                ramp_feed_rate: None,
                stepover: Some(3.0),
                floor: rs_cam_core::compute::floor::Floor::top(6.0),
                depth_per_pass: Some(3.0),
                feed_rate: Some(1000.0),
                plunge_rate: Some(400.0),
                climb: true,
                pattern: PocketPattern::Contour,
                angle: 0.0,
                finishing_passes: 0,
                spindle_rpm: Some(18_000),
                region_ordering: rs_cam_core::compute::operation_configs::RegionOrdering::ByArea,
                selection: rs_cam_core::selection::Selection::drawing(),
                open_paths: rs_cam_core::compute::operation_configs::OpenPaths::Skip,
                cut_past_open_sides: false,
            }),
        ),
        (
            "Zigzag",
            OperationConfig::Zigzag(ZigzagConfig {
                ramp_feed_rate: None,
                stepover: Some(3.0),
                floor: rs_cam_core::compute::floor::Floor::top(3.0),
                depth_per_pass: Some(3.0),
                feed_rate: Some(1000.0),
                plunge_rate: Some(400.0),
                angle: 45.0,
                spindle_rpm: Some(18_000),
                region_ordering: rs_cam_core::compute::operation_configs::RegionOrdering::ByArea,
                selection: rs_cam_core::selection::Selection::drawing(),
            }),
        ),
        (
            "Profile",
            OperationConfig::Profile(ProfileConfig {
                ramp_feed_rate: None,
                side: ProfileSide::Outside,
                floor: rs_cam_core::compute::floor::Floor::top(6.0),
                depth_per_pass: Some(3.0),
                feed_rate: Some(1000.0),
                plunge_rate: Some(400.0),
                climb: true,
                tab_count: 0,
                tab_width: 6.0,
                tab_height: 2.0,
                tab_points: Vec::new(),
                finishing_passes: 0,
                compensation: rs_cam_core::compute::operation_configs::CompensationType::InComputer,
                spindle_rpm: Some(18_000),
                region_ordering: rs_cam_core::compute::operation_configs::RegionOrdering::ByArea,
                selection: rs_cam_core::selection::Selection::drawing(),
                stock_to_leave_radial: None,
            }),
        ),
    ];

    for (name, op) in ops {
        let _ = builder
            .add_toolpath(0, toolpath_config(name, op, tool_id, model_id.raw()))
            .expect("add toolpath");
    }
    builder.build()
}

/// The 20-field `ToolpathConfig` literal, once, shared by both arms.
fn toolpath_config(
    name: &str,
    op: OperationConfig,
    tool_id: usize,
    model_id: usize,
) -> ToolpathConfig {
    let op_type = op.op_type();
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: name.to_owned(),
        enabled: true,
        operation: op,
        dressups: DressupConfig::for_op(op_type),
        heights: HeightsConfig::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(tool_id)),
        model_id: rs_cam_core::ids::ModelId::from_raw(model_id),
        pre_gcode: None,
        post_gcode: None,
        boundary: BoundaryConfig::default(),
        boundary_inherit: true,
        stock_source: StockSource::default(),
        coolant: CoolantMode::Off,
        debug_options: ToolpathDebugOptions::default(),
        feeds_provenance: rs_cam_core::feeds::FeedsProvenance::default(),
        rest_analysis: RestAnalysisConfig::default(),
        planner_origin: None,
    }
}

/// Radius of the synthetic hemisphere the 3D arm finishes.
const HEMI_RADIUS_MM: f64 = 10.0;
/// Half-extent of the stock around it (2 mm of flat margin per side).
const HEMI_STOCK_HALF_MM: f64 = HEMI_RADIUS_MM + 2.0;

/// Two 3D finishing operations over a synthetic hemisphere, on one 6 mm
/// ball-nose cutter.
///
/// The point of this arm is the *kinematics*, not the shape:
///
/// * **drop cutter** rakes the dome in XY while Z tracks the surface, so
///   almost every cutting move changes X/Y **and** Z —
///   `classify_cut_kinematics` calls that `Helix`, and it is the class the
///   2.5D arm never produces.
/// * **waterline** cuts constant-Z contours around a dome, i.e. near-perfect
///   circles, and `arc_fitting` is turned on explicitly so the emitter
///   actually issues `MoveType::ArcCW`/`ArcCCW` — the branch that runs the
///   arc lineariser and stamps through `CutKinematics::Arc`.
///
/// Surface operations carry no depth dial, so waterline's Z band has to be
/// pinned by hand (`HeightMode::Manual`); left on `Auto` the band collapses
/// to zero height and the op emits nothing.
fn fixture_session_3d() -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new();

    // The dome's base sits on z = 0 and its apex at z = HEMI_RADIUS_MM, so
    // the stock is exactly as tall as the dome and its top plane touches the
    // apex. Nothing is auto-derived: `auto_from_model` off.
    builder = builder.stock(StockConfig {
        x: 2.0 * HEMI_STOCK_HALF_MM,
        y: 2.0 * HEMI_STOCK_HALF_MM,
        z: Some(HEMI_RADIUS_MM),
        origin_x: -HEMI_STOCK_HALF_MM,
        origin_y: -HEMI_STOCK_HALF_MM,
        origin_z: 0.0,
        auto_from_model: false,
        ..StockConfig::default()
    });

    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::BallNose);
    tool.diameter = 6.0;
    tool.set_cutting_length(ToolFact::Stated(25.0));
    tool.set_shank_diameter(ToolFact::Stated(6.35));
    tool.set_stickout(ToolFact::Stated(45.0));
    tool.set_flute_count(ToolFact::Stated(2));
    tool.name = "Ball Nose 6mm".to_owned();
    let tool_idx = builder.add_tool(tool);
    let tool_id = builder.tools()[tool_idx].id.raw();

    // 8 divisions → 32 vertices per ring, 8 rings: 992 triangles. Small
    // enough to simulate twice per test run, curved enough that the
    // waterline contours fit arcs.
    let model_id = builder.add_model(LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        name: "perf_hemisphere".to_owned(),
        mesh: Some(Arc::new(rs_cam_core::mesh::make_test_hemisphere(
            HEMI_RADIUS_MM,
            8,
        ))),
        items: Default::default(),
        path: PathBuf::from("synthetic://perf_hemisphere.stl"),
        kind: None,
        units: None,
        enriched_mesh: None,
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    });

    let drop_cutter = OperationConfig::DropCutter(DropCutterConfig {
        ramp_feed_rate: None,
        stepover: Some(1.5),
        feed_rate: Some(1000.0),
        plunge_rate: Some(400.0),
        min_z: 0.0,
        slope_from: 0.0,
        slope_to: 90.0,
        spindle_rpm: Some(18_000),
        scallop_height: None,
        hookup_mm: 0.0,
    });
    let waterline = OperationConfig::Waterline(WaterlineConfig {
        ramp_feed_rate: None,
        z_step: Some(1.5),
        sampling: 0.4,
        feed_rate: Some(1000.0),
        plunge_rate: Some(400.0),
        helical: false,
        legacy_continuous: None,
        spindle_rpm: Some(18_000),
        hookup_mm: 0.0,
        climb: true,
    });

    let mut dc = toolpath_config("DropCutter", drop_cutter, tool_id, model_id.raw());
    dc.dressups.arc_fitting = Some(ArcFitParams::default());
    let _ = builder.add_toolpath(0, dc).expect("add drop cutter");

    let mut wl = toolpath_config("Waterline", waterline, tool_id, model_id.raw());
    wl.dressups.arc_fitting = Some(ArcFitParams::default());
    wl.heights = HeightsConfig {
        top_z: HeightMode::Manual(HEMI_RADIUS_MM),
        bottom_z: HeightMode::Manual(0.0),
        ..HeightsConfig::default()
    };
    let _ = builder.add_toolpath(0, wl).expect("add waterline");
    builder.build()
}

/// Every simulation dial spelled out. `adaptive_feed_modulation` defaults to
/// `true` and would put a feed-modulation pass between the toolpath and the
/// numbers; the golden measures the sim, so it is off.
fn sim_options(resolution: f64) -> SimulationOptions {
    SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(resolution),
        skip_ids: Vec::new(),
        use_predicted_feed_in_gates: false,
        adaptive_feed_modulation: false,
        modulation_strategy:
            rs_cam_core::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
        modulation_feed_scale: 1.0,
    }
}

fn measure(mut session: ProjectSession, resolution: f64) -> ProjectAggregate {
    let cancel = AtomicBool::new(false);
    for i in 0..session.toolpath_count() {
        session
            .generate_toolpath(i, &cancel)
            .expect("generation must succeed");
    }
    session
        .run_simulation(
            &sim_options(resolution),
            &cancel,
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("simulation completes");

    let holder_collisions = session.holder_collision_counts(&cancel);
    // Collisions actually FOUND. A failed check contributes nothing here
    // and is reported by `ProjectDiagnostics::collision_checks_failed`
    // instead — a sum cannot say "not checked" (CMP-14).
    let holder_collision_total: usize = holder_collisions
        .iter()
        .map(|(_, check)| check.collisions())
        .sum();

    let sim = session.simulation_result().expect("simulation result");
    let evidence = ProjectEvidence::from_simulation_with_holder_collisions(sim, holder_collisions);
    let diagnostics = session.diagnostics_with_evidence(&evidence);
    let triage = session.simulation_triage_with_diagnostics(&evidence, &diagnostics);

    let trace = sim
        .cut_trace
        .as_ref()
        .expect("every simulation keeps a cut trace");

    let per_toolpath = diagnostics
        .per_toolpath
        .iter()
        .map(|d| {
            let summary = trace
                .toolpath_summaries
                .iter()
                .find(|s| s.toolpath_id == d.toolpath_id);
            ToolpathAggregate {
                name: d.name.clone(),
                op_kind: d.op_kind.clone(),
                sample_count: summary.map_or(0, |s| s.sample_count),
                move_count: d.move_count,
                collision_count: d.collision_count,
                rapid_collision_count: d.rapid_collision_count,
                metrics_not_applicable: summary.is_some_and(|s| s.metrics_not_applicable),
                cutting_distance_mm: d.cutting_distance_mm,
                rapid_distance_mm: d.rapid_distance_mm,
                total_runtime_s: summary.map_or(0.0, |s| s.total_runtime_s),
                cutting_runtime_s: summary.map_or(0.0, |s| s.cutting_runtime_s),
                rapid_runtime_s: summary.map_or(0.0, |s| s.rapid_runtime_s),
                air_cut_time_s: summary.map_or(0.0, |s| s.air_cut_time_s),
                low_engagement_time_s: summary.map_or(0.0, |s| s.low_engagement_time_s),
                total_removed_volume_est_mm3: summary
                    .map_or(0.0, |s| s.total_removed_volume_est_mm3),
                average_engagement: summary.map_or(0.0, |s| s.average_engagement),
                average_mrr_mm3_s: summary.map_or(0.0, |s| s.average_mrr_mm3_s),
                air_cut_pct_of_total_runtime: summary
                    .map_or(0.0, AirCutRatios::air_cut_pct_of_total_runtime),
                air_cut_pct_of_cutting_time: summary
                    .map_or(0.0, AirCutRatios::air_cut_pct_of_cutting_time),
                peak_chipload_mm_per_tooth: summary.map_or(0.0, |s| s.peak_chipload_mm_per_tooth),
                peak_axial_doc_mm: summary.map_or(0.0, |s| s.peak_axial_doc_mm),
                peak_plunge_descent_mm: summary.map_or(0.0, |s| s.peak_plunge_descent_mm),
                per_kinematics: summary
                    .map(|s| kinematics_aggregates(&s.per_kinematics))
                    .unwrap_or_default(),
            }
        })
        .collect();

    ProjectAggregate {
        resolution_mm: resolution,
        toolpath_count: trace.summary.toolpath_count,
        total_sample_count: trace.summary.sample_count,
        project_collision_count: diagnostics.collision_count,
        project_rapid_collision_count: diagnostics.rapid_collision_count,
        holder_collision_total,
        triage_safety_count: triage.safety.len(),
        triage_action_count: triage.actions.len(),
        // U2: `None` means no cut trace. This fixture always captures one.
        project_air_cut_pct_of_total_runtime: diagnostics
            .air_cut_pct_of_total_runtime
            .expect("U2: the golden run captures a cut trace"),
        project_air_cut_pct_of_cutting_time: diagnostics
            .air_cut_pct_of_cutting_time
            .expect("U2: the golden run captures a cut trace"),
        project_average_engagement: diagnostics
            .average_engagement
            .expect("U2: the golden run captures a cut trace"),
        project_total_removed_volume_est_mm3: trace.summary.total_removed_volume_est_mm3,
        per_toolpath,
    }
}

// ── Comparison ──────────────────────────────────────────────────────────

fn close(actual: f64, expected: f64, rel: f64, what: &str, failures: &mut Vec<String>) {
    if actual == expected {
        return;
    }
    if actual.is_nan() != expected.is_nan() {
        failures.push(format!(
            "{what}: NaN mismatch — got {actual}, golden {expected}"
        ));
        return;
    }
    let scale = expected.abs().max(actual.abs()).max(1e-12);
    let err = (actual - expected).abs() / scale;
    if err > rel {
        failures.push(format!(
            "{what}: got {actual:.10}, golden {expected:.10} (rel err {err:.3e} > {rel:.0e})"
        ));
    }
}

fn exact<T: PartialEq + std::fmt::Debug + Copy>(
    actual: T,
    expected: T,
    what: &str,
    failures: &mut Vec<String>,
) {
    if actual != expected {
        failures.push(format!(
            "{what}: got {actual:?}, golden {expected:?} (exact)"
        ));
    }
}

fn compare(actual: &ProjectAggregate, golden: &ProjectAggregate) -> Vec<String> {
    let mut f = Vec::new();

    exact(
        actual.resolution_mm,
        golden.resolution_mm,
        "resolution_mm",
        &mut f,
    );
    exact(
        actual.toolpath_count,
        golden.toolpath_count,
        "toolpath_count",
        &mut f,
    );
    exact(
        actual.total_sample_count,
        golden.total_sample_count,
        "total_sample_count",
        &mut f,
    );
    exact(
        actual.project_collision_count,
        golden.project_collision_count,
        "project_collision_count",
        &mut f,
    );
    exact(
        actual.project_rapid_collision_count,
        golden.project_rapid_collision_count,
        "project_rapid_collision_count",
        &mut f,
    );
    exact(
        actual.holder_collision_total,
        golden.holder_collision_total,
        "holder_collision_total",
        &mut f,
    );
    exact(
        actual.triage_safety_count,
        golden.triage_safety_count,
        "triage_safety_count",
        &mut f,
    );
    exact(
        actual.triage_action_count,
        golden.triage_action_count,
        "triage_action_count",
        &mut f,
    );

    close(
        actual.project_air_cut_pct_of_total_runtime,
        golden.project_air_cut_pct_of_total_runtime,
        LOOSE_REL,
        "project_air_cut_pct_of_total_runtime",
        &mut f,
    );
    close(
        actual.project_air_cut_pct_of_cutting_time,
        golden.project_air_cut_pct_of_cutting_time,
        LOOSE_REL,
        "project_air_cut_pct_of_cutting_time",
        &mut f,
    );
    close(
        actual.project_average_engagement,
        golden.project_average_engagement,
        LOOSE_REL,
        "project_average_engagement",
        &mut f,
    );
    close(
        actual.project_total_removed_volume_est_mm3,
        golden.project_total_removed_volume_est_mm3,
        LOOSE_REL,
        "project_total_removed_volume_est_mm3",
        &mut f,
    );

    if actual.per_toolpath.len() != golden.per_toolpath.len() {
        f.push(format!(
            "per_toolpath length: got {}, golden {}",
            actual.per_toolpath.len(),
            golden.per_toolpath.len()
        ));
        return f;
    }

    for (a, g) in actual.per_toolpath.iter().zip(golden.per_toolpath.iter()) {
        let tag = format!("[{}]", g.name);
        exact(
            a.name.as_str(),
            g.name.as_str(),
            &format!("{tag}.name"),
            &mut f,
        );
        exact(
            a.op_kind.as_str(),
            g.op_kind.as_str(),
            &format!("{tag}.op_kind"),
            &mut f,
        );
        exact(
            a.sample_count,
            g.sample_count,
            &format!("{tag}.sample_count"),
            &mut f,
        );
        exact(
            a.move_count,
            g.move_count,
            &format!("{tag}.move_count"),
            &mut f,
        );
        exact(
            a.collision_count,
            g.collision_count,
            &format!("{tag}.collision_count"),
            &mut f,
        );
        exact(
            a.rapid_collision_count,
            g.rapid_collision_count,
            &format!("{tag}.rapid_collision_count"),
            &mut f,
        );
        exact(
            a.metrics_not_applicable,
            g.metrics_not_applicable,
            &format!("{tag}.metrics_not_applicable"),
            &mut f,
        );

        for (av, gv, name) in [
            (
                a.cutting_distance_mm,
                g.cutting_distance_mm,
                "cutting_distance_mm",
            ),
            (
                a.rapid_distance_mm,
                g.rapid_distance_mm,
                "rapid_distance_mm",
            ),
            (a.total_runtime_s, g.total_runtime_s, "total_runtime_s"),
            (
                a.cutting_runtime_s,
                g.cutting_runtime_s,
                "cutting_runtime_s",
            ),
            (a.rapid_runtime_s, g.rapid_runtime_s, "rapid_runtime_s"),
            (a.air_cut_time_s, g.air_cut_time_s, "air_cut_time_s"),
            (
                a.low_engagement_time_s,
                g.low_engagement_time_s,
                "low_engagement_time_s",
            ),
            (
                a.total_removed_volume_est_mm3,
                g.total_removed_volume_est_mm3,
                "total_removed_volume_est_mm3",
            ),
            (
                a.average_engagement,
                g.average_engagement,
                "average_engagement",
            ),
            (
                a.average_mrr_mm3_s,
                g.average_mrr_mm3_s,
                "average_mrr_mm3_s",
            ),
            (
                a.air_cut_pct_of_total_runtime,
                g.air_cut_pct_of_total_runtime,
                "air_cut_pct_of_total_runtime",
            ),
            (
                a.air_cut_pct_of_cutting_time,
                g.air_cut_pct_of_cutting_time,
                "air_cut_pct_of_cutting_time",
            ),
        ] {
            close(av, gv, LOOSE_REL, &format!("{tag}.{name}"), &mut f);
        }

        // Maxima are order-independent reductions — a reassociation cannot
        // move them, so a change here is a real change.
        for (av, gv, name) in [
            (
                a.peak_chipload_mm_per_tooth,
                g.peak_chipload_mm_per_tooth,
                "peak_chipload_mm_per_tooth",
            ),
            (
                a.peak_axial_doc_mm,
                g.peak_axial_doc_mm,
                "peak_axial_doc_mm",
            ),
            (
                a.peak_plunge_descent_mm,
                g.peak_plunge_descent_mm,
                "peak_plunge_descent_mm",
            ),
        ] {
            close(av, gv, TIGHT_REL, &format!("{tag}.{name}"), &mut f);
        }

        compare_kinematics(&a.per_kinematics, &g.per_kinematics, &tag, &mut f);
    }

    f
}

/// `None` on a `KinematicsSummary` field means **not measured** (the class
/// carried no sample reporting that quantity), which is a different statement
/// from "measured zero". So the None-ness is compared EXACTLY and only the
/// contained value gets a tolerance.
fn close_opt(
    actual: Option<f64>,
    expected: Option<f64>,
    rel: f64,
    what: &str,
    failures: &mut Vec<String>,
) {
    match (actual, expected) {
        (None, None) => {}
        (Some(a), Some(g)) => close(a, g, rel, what, failures),
        (a, g) => failures.push(format!(
            "{what}: measured-ness changed — got {a:?}, golden {g:?} \
             (None means NOT MEASURED, not zero)"
        )),
    }
}

fn compare_kinematics(
    actual: &[KinematicsAggregate],
    golden: &[KinematicsAggregate],
    tag: &str,
    f: &mut Vec<String>,
) {
    if actual.len() != golden.len() {
        let a_kinds: Vec<&str> = actual.iter().map(|k| k.kind.as_str()).collect();
        let g_kinds: Vec<&str> = golden.iter().map(|k| k.kind.as_str()).collect();
        f.push(format!(
            "{tag}.per_kinematics: got {a_kinds:?}, golden {g_kinds:?} \
             (a class appearing or disappearing is a real change)"
        ));
        return;
    }
    for (a, g) in actual.iter().zip(golden.iter()) {
        let kt = format!("{tag}.per_kinematics[{}]", g.kind);
        exact(a.kind.as_str(), g.kind.as_str(), &format!("{kt}.kind"), f);
        exact(
            a.sample_count,
            g.sample_count,
            &format!("{kt}.sample_count"),
            f,
        );
        for (av, gv, name) in [
            (
                a.cutting_runtime_s,
                g.cutting_runtime_s,
                "cutting_runtime_s",
            ),
            (
                a.average_radial_woc_fraction,
                g.average_radial_woc_fraction,
                "average_radial_woc_fraction",
            ),
        ] {
            close(av, gv, LOOSE_REL, &format!("{kt}.{name}"), f);
        }
        close_opt(
            a.average_arc_radians,
            g.average_arc_radians,
            LOOSE_REL,
            &format!("{kt}.average_arc_radians"),
            f,
        );
        for (av, gv, name) in [
            (
                a.peak_radial_woc_fraction,
                g.peak_radial_woc_fraction,
                "peak_radial_woc_fraction",
            ),
            (
                a.peak_axial_doc_mm,
                g.peak_axial_doc_mm,
                "peak_axial_doc_mm",
            ),
            (
                a.peak_plunge_descent_mm,
                g.peak_plunge_descent_mm,
                "peak_plunge_descent_mm",
            ),
        ] {
            close(av, gv, TIGHT_REL, &format!("{kt}.{name}"), f);
        }
        close_opt(
            a.peak_chip_thickness_mm,
            g.peak_chip_thickness_mm,
            TIGHT_REL,
            &format!("{kt}.peak_chip_thickness_mm"),
            f,
        );
    }
}

// ── Tests ───────────────────────────────────────────────────────────────

fn check_against_golden(actual: &ProjectAggregate, stem: &str) {
    let path = golden_path(stem);

    if std::env::var("UPDATE_PERF_GOLDENS").is_ok_and(|v| v != "0" && !v.is_empty()) {
        let json = serde_json::to_string_pretty(actual).expect("serialize aggregate");
        std::fs::create_dir_all(path.parent().expect("fixtures dir has a parent"))
            .expect("create fixtures dir");
        std::fs::write(&path, format!("{json}\n")).expect("write golden");
        eprintln!("UPDATE_PERF_GOLDENS: wrote {}", path.display());
        return;
    }

    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "golden {} unreadable ({e}); regenerate with \
             UPDATE_PERF_GOLDENS=1 cargo test -p rs_cam_core --test perf_golden_sim_metrics",
            path.display()
        )
    });
    let golden: ProjectAggregate = serde_json::from_str(&raw).expect("parse golden JSON");

    let failures = compare(actual, &golden);
    assert!(
        failures.is_empty(),
        "simulation metrics moved against the Phase 0 golden `{stem}` \
         ({} field(s)).\n{}\n\n\
         If this is a DELIBERATE re-baseline (e.g. PERF_REVIEW S1 swept-volume \
         stamping), regenerate with UPDATE_PERF_GOLDENS=1 and say so in the \
         commit message.",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn sim_metrics_match_golden() {
    check_against_golden(
        &measure(fixture_session_2d(), SIM_RESOLUTION_MM),
        "perf_golden_sim_metrics",
    );
}

#[test]
fn sim_metrics_3d_match_golden() {
    check_against_golden(
        &measure(fixture_session_3d(), SIM_RESOLUTION_3D_MM),
        "perf_golden_sim_metrics_3d",
    );
}

/// The golden is only worth anything if the fixture actually cuts. A
/// simulation that removed nothing would pin a page of zeros and pass
/// forever — the vacuity failure `gate_population_vacuity_xvac` exists for,
/// applied to a golden instead of a gate.
fn assert_not_vacuous(a: &ProjectAggregate, toolpaths: usize, min_samples: usize, min_mm3: f64) {
    assert_eq!(
        a.per_toolpath.len(),
        toolpaths,
        "fixture must carry {toolpaths} toolpaths"
    );
    assert!(
        a.total_sample_count > min_samples,
        "fixture produced only {} cut samples — too few to detect a metric change",
        a.total_sample_count
    );
    assert!(
        a.project_total_removed_volume_est_mm3 > min_mm3,
        "fixture removed only {:.3} mm³ — the golden would be pinning air",
        a.project_total_removed_volume_est_mm3
    );
    for tp in &a.per_toolpath {
        assert!(
            tp.sample_count > 0,
            "[{}] produced no cut samples; it contributes nothing to the golden",
            tp.name
        );
        assert!(
            tp.cutting_distance_mm > 0.0,
            "[{}] emitted no cutting distance",
            tp.name
        );
    }
}

#[test]
fn golden_fixture_is_not_vacuous() {
    assert_not_vacuous(
        &measure(fixture_session_2d(), SIM_RESOLUTION_MM),
        3,
        500,
        100.0,
    );
}

#[test]
fn golden_3d_fixture_is_not_vacuous() {
    assert_not_vacuous(
        &measure(fixture_session_3d(), SIM_RESOLUTION_3D_MM),
        2,
        500,
        50.0,
    );
}

/// The reason the 3D arm exists, asserted rather than assumed.
///
/// A golden that pinned only `Linear` samples would sit there green while a
/// bug in the arc lineariser or in the XY+Z stamp path shipped. This test
/// fails the day the fixture stops producing arcs or helical cuts — which is
/// the day the golden above stops covering S1/S2/S3's arc and helix
/// branches, whether or not any pinned number moved.
#[test]
fn three_d_arm_covers_arc_and_helix_kinematics() {
    let a = measure(fixture_session_3d(), SIM_RESOLUTION_3D_MM);

    let mut totals: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for tp in &a.per_toolpath {
        for k in &tp.per_kinematics {
            *totals.entry(k.kind.as_str()).or_default() += k.sample_count;
        }
    }
    eprintln!("3D arm per-kinematics sample counts: {totals:?}");

    for want in ["Arc", "Helix"] {
        let n = totals.get(want).copied().unwrap_or(0);
        assert!(
            n > 0,
            "3D golden arm produced no `{want}` cutting samples ({totals:?}). \
             The arm exists precisely to cover that stamp branch; a golden \
             without it pins only straight-and-level motion."
        );
    }
}
