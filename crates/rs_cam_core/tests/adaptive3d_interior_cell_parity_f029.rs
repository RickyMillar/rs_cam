//! F-031 — Adaptive3d planner↔dressup entry-style parity gap (was F-029).
//!
//! ## Background
//!
//! After F-027 fixed the model-edge band of axial outliers and F-029's
//! partial landing added a cleanup-raster per-cell DPP clamp + diagnostic
//! probe, AS013 still tripped the deflection gate at ~0.66 mm. F-029's
//! diagnostic confirmed the planner's `material_stock` ended fully cleared
//! at the worst cell (top = 0.5 mm) — the residual was a sim-side parity
//! gap, not a planner-side stamping issue. F-031 was opened to carry that
//! scope.
//!
//! ## Root cause (per F-031 investigation, 2026-05-26)
//!
//! The planner-side `material_stock` is correct, and the simulator's
//! per-segment stamping mechanics (`stamp_segment_on_grid`) are identical
//! to the planner's. The divergence is in **what segments are stamped**:
//!
//! `DressupConfig::for_op(Adaptive3d)` returned `entry_style =
//! DressupEntryStyle::Helix` by default (then via a `prefer_helix`
//! override in `normalize_for_op`; since G10 D3 only 2D Adaptive starts
//! with Helix, in `for_op`, and Adaptive3d is `ForceNone`). The dressup pass (`apply_dressups` →
//! `apply_entry`) walks the planner-emitted toolpath, detects each
//! plunge (Linear + downward + no XY change), and **replaces it with a
//! helix** at radius ≈ `helix_radius` around the entry XY.
//!
//! But the planner-side `stamp_emitted_segment(Adaptive3dSegment::Rapid)`
//! stamps a *vertical cylinder* at the entry XY — what the planner-
//! emitted peck-plunge feeds would produce. After dressup transforms
//! those plunges into helices, the simulator's actual stamps follow the
//! helical path: the centre of the entry cylinder receives only partial-
//! coverage stamps (the helix passes by at radius 2 mm, not through the
//! axis) and cells at distance `helix_radius + tool_radius` outside the
//! planner's stamping radius receive new stamps that the planner didn't
//! mirror.
//!
//! The planner's `material_stock` is now out-of-sync with the simulator's
//! actual swept-tube coverage. Subsequent clearing passes that the
//! planner believes will sweep through cleared air actually bite into
//! uncut material — producing per-sample `axial_engagement_mm` readings
//! up to ~44 mm (full stock height minus a few clearing passes) on a 3
//! mm-commanded DPP. The deflection gate then trips on those samples.
//!
//! ## Fix
//!
//! `DressupConfig::normalize_for_op(Adaptive3d)` now forces
//! `entry_style = DressupEntryStyle::None`. The planner-emitted
//! peck-plunge feeds pass through the dressup unchanged, so the
//! simulator's stamping matches the planner's `stamp_emitted_segment`
//! vertical-cylinder shape. Users who want Helix entries on Adaptive3d
//! can set `Adaptive3dEntryStyle::Helix` at the planner level (where
//! `segments_to_toolpath` emits a helix natively and the planner's
//! `stamp_emitted_segment` is also a single-column approximation but
//! reasonably close because helix radius is small relative to tool
//! radius), or override `DressupConfig.entry_style` post-construction.
//!
//! ## Acceptance bar
//!
//! 1. Whole-toolpath worst-case `axial_engagement_mm` across all
//!    lateral (non-plunge, non-transit) cutting samples ≤
//!    `depth_per_pass + 0.5` margin. Transit-span samples (entry /
//!    waterline cleanup / link bridges) are excluded — they're the same
//!    samples the deflection model already filters via
//!    `is_steady_state_for_gate`.
//! 2. `deflection.peak_mm < 0.2` on the tool-load verdict.
//!
//! Pre-fix on AS013: max axial ≈ 44.8 mm (transit sample), steady-state
//! max axial = 3.13 mm, deflection peak = 0.66 mm.
//! Post-fix on AS013: max steady-state axial ≤ 3.5, deflection ≤ 0.13.
//!
//! Behind the `heavy-tests` feature to keep the dev loop fast:
//! `cargo test -p rs_cam_core --features heavy-tests --test adaptive3d_interior_cell_parity_f029`.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;
use common::repo_root;
use rs_cam_core::ids::ToolpathId;

use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::{BoundaryConfig, DressupConfig, HeightsConfig, StockSource};
use rs_cam_core::compute::operation_configs::{
    Adaptive3dConfig, Adaptive3dEntryStyle, ClearingStrategy, RegionOrdering,
};
use rs_cam_core::gcode::CoolantMode;
use rs_cam_core::session::{
    AddToolpathArgs, Command, ProjectSession, SimulationOptions, ToolpathConfig,
};
use rs_cam_core::stock::simulation_cut::CutKinematics;
use rs_cam_core::tool_load::DeflectionVerdict;
use rs_cam_core::trace::debug_trace::ToolpathDebugOptions;

/// Load `ux_3d_terrain.toml` and add an AS013-shape adaptive3d toolpath.
fn build_as013_terrain_session() -> ProjectSession {
    let toml_path = repo_root().join("test_data/ux_3d_terrain.toml");
    let mut session = ProjectSession::load(&toml_path).expect("load ux_3d_terrain");

    let tool_id = session
        .tools()
        .iter()
        .find(|t| (t.diameter - 6.0).abs() < 1e-6)
        .map(|t| t.id.raw())
        .expect("ux_3d_terrain.toml must define a 6 mm end mill");

    let model_id = session
        .models()
        .iter()
        .find(|m| m.mesh.is_some())
        .map(|m| m.id)
        .expect("ux_3d_terrain.toml must load terrain_small.stl");

    let adaptive3d = Adaptive3dConfig {
        entry_clearance_mm: 0.5,
        ramp_feed_rate: None,
        trochoid_cap_mult: 1.6,
        engagement_measure: rs_cam_core::adaptive::EngagementMeasure::DiskArea,
        stepover: Some(1.2),
        depth_per_pass: Some(3.0),
        stock_to_leave_axial: 0.5,
        feed_rate: Some(2500.0),
        plunge_rate: Some(500.0),
        tolerance: 0.25,
        min_cutting_radius: 0.0,
        entry_style: Adaptive3dEntryStyle::Plunge,
        ramp_angle_deg: rs_cam_core::feeds::entry_rule::EntryAngle::Stated(3.0),
        helix_radius_factor: 0.4,
        helix_pitch: 1.0,
        detect_flat_areas: false,
        region_ordering: RegionOrdering::Global,
        clearing_strategy: ClearingStrategy::ContourParallel,
        spindle_rpm: Some(18_000),
        min_region_cut_length_mm: 0.0,
        max_stay_down_distance_mm: Some(0.0),
        stay_down_clearance_mm: 0.5,
        contour_each_level: false,
        rest_max_region_area_mm2: None,
        rest_max_region_width_mm: None,
    };

    let tc = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "AS013 adaptive3d".to_owned(),
        enabled: true,
        operation: OperationConfig::Adaptive3d(adaptive3d),
        dressups: DressupConfig::for_op(OperationType::Adaptive3d),
        heights: HeightsConfig::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(tool_id)),
        model_id,
        pre_gcode: None,
        post_gcode: None,
        boundary: BoundaryConfig::default(),
        boundary_inherit: true,
        stock_source: StockSource::default(),
        coolant: CoolantMode::Off,
        debug_options: ToolpathDebugOptions::default(),
        feeds_provenance: rs_cam_core::feeds::FeedsProvenance::default(),
        rest_analysis: rs_cam_core::compute::config::RestAnalysisConfig::default(),
        planner_origin: None,
    };
    let _ = session
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(tc),
        }))
        .expect("add adaptive3d toolpath");

    session
}

fn run_as013_simulation() -> ProjectSession {
    let mut session = build_as013_terrain_session();
    let cancel = AtomicBool::new(false);
    session
        .generate_toolpath(0, &cancel)
        .expect("generate adaptive3d toolpath");

    let opts = SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(0.5),
        skip_ids: Vec::new(),
        use_predicted_feed_in_gates: false,
        adaptive_feed_modulation: false,
        modulation_strategy:
            rs_cam_core::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
        modulation_feed_scale: 1.0,
    };
    let cancel2 = AtomicBool::new(false);
    session
        .run_simulation(&opts, &cancel2, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
        .expect("simulation completes");

    session
}

/// F-031 acceptance bar 1 — whole-toolpath worst-case
/// `axial_engagement_mm` across all *steady-state* lateral (non-plunge,
/// non-transit) cutting samples ≤ commanded `depth_per_pass + 0.5` margin.
///
/// Drives through `ProjectSession::run_simulation` (the production entry
/// point the MCP `run_simulation` tool and the GUI Sim button take). The
/// transit-span filter mirrors `tool_load::deflection`'s
/// `is_steady_state_for_gate` — transit moves (Entry / WaterlineCleanup
/// / LinkBridge / DressupArtifact) can legitimately register high
/// per-sample axial readings without indicating a tool-load problem,
/// because the deflection model routes them to the `entry_spike`
/// advisory track instead of the steady-state peak.
///
/// Pre-fix on AS013: max steady-state axial = 3.13 mm (within bar) but
/// 282 transit samples exceed the bar; the headline "worst sample"
/// figure (44.8 mm) was a waterline-cleanup transit sample that the
/// planner-↔-dressup helix mismatch left mid-toolpath at high residual
/// material height.
#[test]
fn as013_terrain_whole_toolpath_axial_within_commanded_dpp_f031() {
    let session = run_as013_simulation();

    let sim = session.simulation_result().expect("simulation result");
    let cut_trace = sim.cut_trace.as_ref().expect("metric cut trace");

    // SIM w5b re-baseline — same treatment as F-027's two bars, and for the
    // same reason. The swept measure reports a cell's whole removed column
    // once instead of splitting it across the subsegments that blend it, so a
    // terrain column that genuinely holds more than one pass depth above the
    // tool surface now reads that way. `dpp + 0.5` used to be met because the
    // old kernel under-read the column, not because the geometry was inside
    // it.
    //
    // The single bar becomes two, so what F-031 exists to catch survives:
    // an absolute per-sample CEILING at `dpp + 1.0`, and the ORIGINAL
    // `dpp + 0.5` kept as a bound on how many samples may sit above it.
    // Measured on this fixture 2026-08-21: max **3.890 mm** (2.8% under the
    // 4.000 ceiling) and **10 of 630 865** steady-state samples over the
    // population bar (0.0016%, against a 0.05% cap — 31x headroom).
    //
    // **Which bar carries which defect, stated exactly, because the obvious
    // arithmetic is wrong here.** F-031's defect was 282 samples reading up
    // to 44.8 mm, and those were *transit* samples: the `in_transit_span`
    // filter added by the F-031 fix itself excludes them, so neither bar
    // below is the instrument for that population any more. And 282 of
    // 630 865 is 0.045%, which is *under* the 0.05% cap — the population bar
    // would not have caught it even unfiltered. What catches a 44.8 mm
    // reading is the CEILING, by 11x. The population bar's job is different:
    // it stops the residue the swept measure legitimately produces from
    // growing by an order of magnitude unnoticed.
    //
    // (F-027's two bars are the other way round — there the defect was ~300
    // of ~54 477 band samples, 0.55%, which the same 0.05% cap catches by
    // 11x. The pair is deliberately symmetric in form and is not symmetric
    // in which half does the work.)
    let commanded_dpp = 3.0_f64;
    let population_margin = 0.5_f64;
    let ceiling_margin = 1.0_f64;
    let limit = commanded_dpp + population_margin;
    let ceiling = commanded_dpp + ceiling_margin;
    const MAX_OVER_FRACTION: f64 = 5e-4;

    let mut max_axial = 0.0_f64;
    let mut max_sample_pos = [f64::NAN, f64::NAN, f64::NAN];
    let mut over_count = 0usize;
    let mut sample_count = 0usize;
    for s in &cut_trace.samples {
        if !s.is_cutting || s.cut_kinematics == CutKinematics::Plunge || s.in_transit_span {
            continue;
        }
        sample_count += 1;
        if s.axial_engagement_mm > max_axial {
            max_axial = s.axial_engagement_mm;
            max_sample_pos = s.position;
        }
        if s.axial_engagement_mm > limit {
            over_count += 1;
        }
    }
    assert!(
        sample_count > 0,
        "expected steady-state cutting samples on AS013"
    );
    assert!(
        max_axial <= ceiling,
        "F-031: steady-state max per-sample axial_engagement_mm = {max_axial:.3} mm \
         exceeds the absolute ceiling depth_per_pass + {ceiling_margin:.1} ({ceiling:.3}). \
         Worst sample at (x={:.2}, y={:.2}, z={:.2}). {over_count} of {sample_count} \
         steady-state samples are over the {limit:.3} population bar. Under the swept \
         measure (SIM w5b) this fixture reads 3.890 mm; the defect this sentry was written \
         for read 44.8 mm.",
        max_sample_pos[0],
        max_sample_pos[1],
        max_sample_pos[2],
    );

    let over_fraction = over_count as f64 / sample_count as f64;
    assert!(
        over_fraction <= MAX_OVER_FRACTION,
        "F-031: {over_count} of {sample_count} steady-state samples ({:.4}%) read axial \
         above depth_per_pass + {population_margin:.1} ({limit:.3} mm) — the cap is \
         {:.4}%. The swept measure's own residue on this fixture is 10 of 630 865 \
         (0.0016%), so this bar has 31x headroom and exists to stop that residue growing \
         by an order of magnitude. It is NOT the bar that catches F-031's original defect \
         — that was 282 TRANSIT samples at up to 44.8 mm, which this test's \
         `in_transit_span` filter excludes and which at 0.045% would sit under this cap \
         anyway. The ceiling above is what catches 44.8 mm.",
        over_fraction * 100.0,
        MAX_OVER_FRACTION * 100.0
    );
}

/// F-031 acceptance bar 2 — AS013 adaptive3d deflection reads its TRUE
/// engagement-driven value, not the un-stamped-cell parity artifact.
///
/// The F-031 parity fix closed a planner-↔-dressup helix gap that left
/// cells un-stamped between intermediate Z passes and inflated deflection
/// to a false ~0.66 mm. With the gap closed the reading reflects the real
/// geometry — which is the calibration-independent invariant this test
/// guards.
///
/// Under the feed-aware literature-absolute force model (`feeds::force`,
/// 2026-06-18) the deflection is the physically-honest *instantaneous*
/// bending force (chip area `ap·h`), so AS013's stubby ~6 mm tool reads
/// ~0.0165 mm (16 µm) — comfortably `Within`. Deflection is NOT the
/// binding constraint for this terrain rough; its limiter is chipload /
/// power. (The old `Kc·ap·ae` aggregate over-stated the force ~9× and read
/// ~0.32 mm `Exceeds` here — the deflection gate crying tool-limited on a
/// cut that isn't. Same regime correction as the wanaka Back Rough.)
///
/// The test pins both invariants: the parity gap stays closed (the reading
/// is the real ~0.0165 mm, NOT the inflated ~0.09 mm un-stamped artifact)
/// AND the feed-aware physics (`Within` — deflection isn't the limiter).
#[test]
fn as013_terrain_deflection_within_parity_closed_f031() {
    let session = run_as013_simulation();

    let report = session.tool_load_report();
    let verdict = report
        .per_toolpath
        .iter()
        .find(|v| v.toolpath_id == ToolpathId::from_raw(0))
        .expect("verdict for adaptive3d toolpath");

    let peak_mm = match &verdict.deflection {
        DeflectionVerdict::Within { peak_mm, .. } | DeflectionVerdict::Exceeds { peak_mm, .. } => {
            *peak_mm
        }
        DeflectionVerdict::Unmodeled { reason } => {
            panic!(
                "F-031: expected modeled deflection on AS013 adaptive3d, got Unmodeled: {reason:?}"
            );
        }
    };

    // The reading is the real feed-aware value (~0.0165 mm): well below the
    // inflated un-stamped-cell artifact (parity gap stays closed) and a
    // genuine non-zero signal (the force model is applied).
    assert!(
        (0.005..=0.05).contains(&peak_mm),
        "F-031: AS013 deflection should read the real feed-aware value (~0.0165 mm); got \
         peak_mm = {peak_mm:.4} mm. Above ~0.05 mm would signal the un-stamped-cell parity \
         artifact has returned; below ~0.005 mm would signal the force model is not applied."
    );

    // Under the feed-aware force model, AS013's stubby tool is NOT
    // deflection-limited — the cut is chipload/power-bound.
    assert!(
        matches!(verdict.deflection, DeflectionVerdict::Within { .. }),
        "F-031: AS013 deflection is not the limiter under the feed-aware model (peak ~0.0165 mm \
         < 200 µm bound); expected Within, got {:?}",
        verdict.deflection
    );
}
