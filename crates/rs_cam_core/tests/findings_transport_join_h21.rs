//! H2.1 / R7 sentry — there is exactly ONE join from `GenerationFindings`
//! onto `ToolpathStats`, and it carries every field.
//!
//! Background (`planning/review_2026-08-04/TECH_DEBT_2_RESEARCH_AND_FIX_PLAN.md`
//! §H2, and `FINDINGS_PIPELINE_CENSUS.md` in the same directory): the core
//! session path and the GUI compute worker each used to hand-copy this
//! mapping field by field. Neither copy had a compile-time guard against a
//! new finding, and the worker's was patched **five separate times** — the
//! last comment in it read "this is the fifth field to need these lines",
//! and the worst instance (`generate_via_core` narrowing its return to
//! `(toolpath, spans)`) dropped every annotated side-channel at once. A
//! finding that reaches the session path and not the worker is invisible in
//! exactly the product the operator uses.
//!
//! `compute::stats::stats_with_findings` is now that single join. Its
//! structural guard is a destructure with no `..`, so a new
//! `GenerationFindings` field is `E0027` there until someone routes it —
//! the same mechanism the CLI's `ToolpathDiagnostic::from_core` uses to hold
//! its wire honest.
//!
//! Three things are pinned here:
//!
//! (a) every one of the findings survives the join, asserted through
//!     an EXHAUSTIVE destructure of the result — so a new `ToolpathStats`
//!     field fails this sentry as well as the join;
//! (b) the join changes nothing about the move-derived half: it is
//!     `compute_stats_with_spans` plus findings, never a second opinion on
//!     move count, distances, or retract trips;
//! (c) default findings produce the X-19 "not measured" state — `None` and
//!     empty, never a fabricated `Some(0.0)`.
//!
//! Report-only channels throughout: no gate consumes any of these and no
//! verdict moves on them.

use rs_cam_core::compute::catalog::{ItemUse, OperationType};
use rs_cam_core::compute::config::BoundaryContainment;
use rs_cam_core::compute::execute::{BuriedFaceRefusal, BuriedUnder, GenerationFindings};
use rs_cam_core::compute::model_gouge::ModelGougeFinding;
use rs_cam_core::compute::tool_config::NonCentreCuttingRefusal;
use rs_cam_core::compute::toolpath_stats::{
    BandHeightClip, BoundaryClipDroppedFinding, BuriedCurveFinding, ClaimsReferenceFinding,
    ClippedBandFinding, DerivedStepoverFinding, DroppedBandFinding, HeightClip,
    InertClaimsDialFinding, MaxDepthSource, MaxDepthStepsFinding, MeasuredBands,
    ObstacleRemovedCutFinding, RestLevelsFallback, RestLevelsFinding, RoughLeftStockFinding,
    SelectionNoteFinding, TabNote, TabPlacementFinding, TipFloatFinding, ToolpathStats,
    WaterlineLadderFinding, ZeroRemovalFinding,
};
use rs_cam_core::compute::{compute_stats_with_spans, stats_with_findings};
use rs_cam_core::finish::finish_planner::FinishBand;
use rs_cam_core::finish::pencil::PencilLinkReport;
use rs_cam_core::finish::ramp_finish::RampReachClamp;
use rs_cam_core::finish::unified_finish::{
    ClaimsReference, ClaimsReferenceResolution, MonotoneCellTotals, RelinkTotals,
};
use rs_cam_core::geo::P3;
use rs_cam_core::geometry::region_mask::RegionCapReport;
use rs_cam_core::measurement::{MeasurementDomain, MeasurementProvenance, MeasurementStage};
use rs_cam_core::selection::{ItemKind, ItemRef, MatchKey, NoteCause, SelectionNote, SourceRef};
use rs_cam_core::toolpath::Toolpath;

/// A hand-traced move list with a known move count, cutting distance, rapid
/// distance and retract-trip total, so the move-derived half of the join can
/// be asserted by inspection rather than re-derived.
///
/// idx 0 feed (0,0,0) · 1 feed (1,0,0) · 2 rapid (3,0,0) · 3 feed (4,0,0)
/// → 4 moves, 2 mm cutting, 2 mm rapid, one retract trip.
fn traced_toolpath() -> Toolpath {
    let mut tp = Toolpath::new();
    tp.feed_to(P3::new(0.0, 0.0, 0.0), 500.0);
    tp.feed_to(P3::new(1.0, 0.0, 0.0), 500.0);
    tp.rapid_to(P3::new(3.0, 0.0, 0.0));
    tp.feed_to(P3::new(4.0, 0.0, 0.0), 500.0);
    tp
}

fn provenance() -> MeasurementProvenance {
    MeasurementProvenance::new(
        MeasurementDomain::ProjectedXyArea,
        MeasurementStage::PolygonExtraction,
    )
}

/// Every field set to a value distinguishable from its default, so a field
/// silently dropped by the join reads as `None` / empty / zero rather than
/// coincidentally matching.
fn every_finding_recorded() -> GenerationFindings {
    GenerationFindings {
        truncated_core_mm2: Some(11.0),
        untouched_material_mm2: Some(12.0),
        reached_uncut_estimate_mm2: Some(13.0),
        dropped_band: Some(DroppedBandFinding {
            band: FinishBand::MidSteep,
            region_count: 2,
            area_mm2: 14.0,
            clip: BandHeightClip {
                clip: HeightClip::BottomZ,
                clip_z_mm: -1.5,
                planned_levels: 5,
                resolved_levels: 0,
                requested_top_z_mm: 0.0,
                requested_bottom_z_mm: -2.5,
                delivered_top_z_mm: -1.5,
                delivered_bottom_z_mm: -1.5,
            },
            bands_measured: MeasuredBands {
                very_steep: true,
                mid_steep: true,
                shallow: false,
            },
            provenance: provenance(),
        }),
        clipped_band: Some(ClippedBandFinding {
            band: FinishBand::Shallow,
            region_count: 1,
            area_mm2: 15.0,
            clip: BandHeightClip {
                clip: HeightClip::TopZ,
                clip_z_mm: -2.5,
                planned_levels: 6,
                resolved_levels: 4,
                requested_top_z_mm: 0.0,
                requested_bottom_z_mm: -3.0,
                delivered_top_z_mm: -0.5,
                delivered_bottom_z_mm: -2.5,
            },
            max_lost_height_mm: 0.5,
            bands_measured: MeasuredBands {
                very_steep: true,
                mid_steep: false,
                shallow: true,
            },
            provenance: provenance(),
        }),
        tip_float: Some(TipFloatFinding {
            centreline_points: 100,
            floating_points: 7,
            max_float_mm: 0.25,
        }),
        derived_stepovers: vec![
            DerivedStepoverFinding {
                site: "UnifiedFinish crease/pencil claims",
                stepover_mm: 0.20,
                reference_depth_mm: 0.5,
                reference_depth_basis: "cusp",
                envelope_rule_mm: 0.60,
                slope_derate: None,
            },
            DerivedStepoverFinding {
                site: "generic rest analysis routing",
                stepover_mm: 0.35,
                reference_depth_mm: 0.5,
                reference_depth_basis: "cusp",
                envelope_rule_mm: 0.60,
                slope_derate: None,
            },
        ],
        ramp_reach_clamp: Some(RampReachClamp {
            clamped_points: 3,
            ramp_points: 40,
            max_lift_mm: 0.8,
            requested_bottom_z_mm: -4.0,
            holdable_bottom_z_mm: -3.2,
            lifted_area_mm2: Some(16.0),
            core_ring_skips: Vec::new(),
        }),
        claims_reference: Some(ClaimsReferenceFinding {
            resolution: ClaimsReferenceResolution::ExplicitSelfProbeOverridingPrior,
            territory_clip_requested: true,
        }),
        zero_removal: Some(ZeroRemovalFinding {
            deepest_engagement_mm: 0.004,
            sampled_positions: 250,
            cutting_distance_mm: 900.0,
            floor_mm: 0.01,
        }),
        // W6.5. Recorded by the curve runner on a remaining stock.
        buried_curve: Some(BuriedCurveFinding {
            deepest_engagement_mm: 2.1,
            commanded_depth_mm: 1.0,
            sampled_positions: 120,
            floor_mm: 0.01,
        }),
        // P1, P2.3a. Recorded by the prologue when the selection view of
        // an op leaves open paths out: one selection note per layer.
        selection_note: Some(SelectionNoteFinding {
            op: "Pocket",
            notes: vec![SelectionNote {
                kind: ItemKind::Path,
                layer: Some("TEXT".to_owned()),
                count: 2,
                first: ItemRef::new(MatchKey {
                    source: SourceRef::ToolpathModel,
                    kind: ItemKind::Path,
                    layer: Some("TEXT".to_owned()),
                    anchor: [12.0, 40.5],
                    measure: 86.2,
                    brep: None,
                    z: None,
                }),
                item_use: ItemUse::Regions,
                cause: NoteCause::KindNotServed,
            }],
        }),
        // G-HEADERWARN. Recorded by the session at the obstacle step.
        obstacle_removed_cut: Some(ObstacleRemovedCutFinding {
            obstacles: vec!["Clamp".to_owned()],
            length_mm: 14.0,
            first: [10.0, -7.0, -2.0],
            holes: vec![[12.0, 0.0]],
        }),
        // P5. Recorded by the Profile adapter for a loop whose tabs did
        // not follow the side rule.
        tab_placement: Some(TabPlacementFinding {
            op: "Profile",
            notes: vec![TabNote::EvenSpacing {
                loop_index: 1,
                centre: [20.0, -5.0],
                count: 3,
            }],
        }),
        // Checkpoint C (Q1 / D-2). `Some(2)` rather than `Some(0)` on
        // purpose: this fixture's job is to make a dropped field read as its
        // default, and `Some(0)` is itself a meaningful measured value here.
        offset_library_failures: Some(2),
        // Checkpoint C (Q2). Recorded by the boundary clip, which runs after
        // the adapter returns — the join must carry it anyway.
        boundary_clip_dropped: Some(BoundaryClipDroppedFinding {
            containment: BoundaryContainment::Inside,
            tool_diameter_mm: 6.0,
            source_region_count: 3,
        }),
        // R3 / R4. Recorded by the waterline adapter once per ladder build.
        waterline_ladder: Some(WaterlineLadderFinding {
            requested_top_z_mm: 23.0,
            requested_bottom_z_mm: 0.0,
            stock_bottom_z_mm: 0.0,
            z_step_mm: 1.0,
            planned_levels: 24,
            nudged_levels: 2,
            dropped_below_stock: 1,
            delivered_levels: 23,
            // W4: the through-cut web and its counts travel with it.
            web: Some(rs_cam_core::compute::toolpath_stats::WaterlineWeb {
                z_mm: 0.5,
                source: rs_cam_core::compute::toolpath_stats::WebSource::EarlierFloor,
            }),
            outer_rings_skipped: 3,
            part_unheld: true,
        }),
        // F4. Recorded from the operation's CONFIG rather than from anything
        // measured, and the join must carry it like any other finding.
        inert_claims_dial: Some(InertClaimsDialFinding {
            min_rest_depth_mm: 0.05,
            default_min_rest_depth_mm: 0.02,
            min_rest_depth_inert: true,
            claims_reference: ClaimsReference::MachinedStock,
            claims_reference_inert: true,
            pencil_claims: false,
        }),
        // F3. A truncating extraction, so a dropped channel reads as `None`
        // rather than coincidentally matching a clean one.
        region_cap: Some(RegionCapReport {
            total_before_cap: 312,
            kept: 64,
            cap: 64,
        }),
        // Phase O. A pass that ran and DECLINED, so a dropped channel reads
        // as `None` rather than coincidentally matching a healthy zero.
        relink: Some(RelinkTotals {
            fragments: 9,
            surface_links: 3,
            at_depth_links: 2,
            clearance_hops: 1,
            rotated_loops: 1,
            retract_links: 5,
            too_far: 2,
            off_surface: 1,
            slower_than_retract: 1,
            outside_boundary: 1,
            ceiling_above_safe_z: 1,
        }),
        // C2. A decomposition that RAN and fell back on one region, so a
        // dropped channel reads as `None` rather than coincidentally
        // matching a healthy zero.
        monotone_cells: Some(MonotoneCellTotals {
            regions: 3,
            regions_rotated: 1,
            cells_emitted: 179,
            membership_fallbacks: 1,
            empty_fallbacks: 0,
        }),
        // G-LINKVISIBLE. A pencil link stage that RAN and declined, so a
        // dropped channel reads as `None` rather than coincidentally
        // matching a healthy zero. Its own slot, never mapped onto
        // `RelinkTotals` — `hop_too_far` has no counterpart there.
        pencil_link: Some(PencilLinkReport {
            junctions: 11,
            linked_at_depth: 3,
            linked_via_hop: 2,
            too_far: 3,
            hop_too_far: 1,
            off_surface: 1,
            ceiling_refused: 1,
            slower_than_retract: 0,
        }),
        // G-RESTLEVELS. A clip that FELL BACK, so a dropped channel reads
        // as `None` rather than coincidentally matching a clean one.
        rest_levels: Some(RestLevelsFinding {
            planned_levels: 41,
            skipped_levels: 37,
            clipped_levels: 2,
            fallback: Some(RestLevelsFallback::RegionCap {
                total_before_cap: 65,
            }),
        }),
        // P37. Every counter differs, so a swapped field reads wrong.
        rough_left_stock: Some(RoughLeftStockFinding {
            left: rs_cam_core::adaptive3d::LeftStock {
                places: vec![rs_cam_core::adaptive3d::LeftPlace {
                    lo: [10.0, 30.0],
                    hi: [14.0, 38.0],
                    area_mm2: 21.5,
                    tallest_mm: 9.0,
                    at: [12.0, 34.0],
                    why: rs_cam_core::adaptive3d::PlaceWhy::ShortForecast,
                }],
                places_total: 6,
                places_area_mm2: 61.5,
                unrecorded_places: 8,
                unrecorded_area_mm2: 12.5,
                strips_read: true,
                short_forecast: 3,
                no_field: 2,
                dropped_cut_groups: 7,
                standing_pieces: 4,
                standing_area_mm2: 61.5,
                tallest_mm: 9.0,
                tallest_at: [12.0, 34.0, 25.5],
                held_off_centres: 0,
                held_off_area_mm2: 0.0,
                held_off_tallest_mm: 0.0,
                held_off_at: [0.0; 3],
                start_wedges: vec![rs_cam_core::adaptive3d::StartWedge {
                    at: [70.25, 40.5, 24.75],
                    height_mm: 2.25,
                    length_mm: 18.5,
                    volume_mm3: 64.75,
                }],
            },
            regions_published: false,
        }),
        // UX-7b. A guard that FOUND a gouge, so a dropped channel reads as
        // `None` rather than coincidentally matching a clean one.
        // G-MAXDEPTH (B2b). Every field differs, so a swapped field reads wrong.
        max_depth_steps: Some(MaxDepthStepsFinding::Planned {
            depth_mm: 1.25,
            source: MaxDepthSource::Auto {
                row: "the vendor row".to_owned(),
            },
            areas: 3,
            runs: 5,
            highest_level: 2,
            fed_length_mm: 87.5,
            thickest_mm: 3.75,
        }),
        model_gouge: Some(ModelGougeFinding {
            rule: OperationType::Pocket.capabilities().model_gouge,
            judged: 40,
            gouging: 3,
            deepest_mm: 5.0,
            at: [7.0, 30.0, 25.0],
            surface_z: 30.0,
            move_index: 12,
            depth_top_z: Some(32.0),
            below_surface_mm: 5.0,
            at_wall: false,
        }),
        // K6 (G-CENTRECUT). An entry plunge, so a dropped channel reads as
        // `None`.
        non_centre_cutting_plunge: Some(NonCentreCuttingRefusal {
            descent: rs_cam_core::compute::tool_config::CoreDescent::Entry,
            at: P3::new(1.0, 2.0, -3.0),
            depth_mm: 3.5,
            max_plunge_depth_mm: 0.5,
        }),
        // K6 (UX-1c). A buried face, the same rule.
        buried_face: Some(BuriedFaceRefusal {
            op: "Chamfer",
            buried_mm: 12.0,
            under: BuriedUnder::StockTop,
        }),
        // K5: a report that ran (empty rows), so a dropped channel reads as
        // `None`.
        feasibility: Some(rs_cam_core::compute::feasibility::FeasibilityReport::default()),
    }
}

/// (a) Every recorded finding reaches `ToolpathStats`.
///
/// The destructure below is load-bearing and deliberately has no `..`: a new
/// `ToolpathStats` field fails this sentry until someone states whether the
/// join owes it a value. That is the same contract
/// `stats_with_findings` enforces on the other side, restated where a
/// reader of the channel will see it.
#[test]
fn every_recorded_finding_survives_the_single_join() {
    let tp = traced_toolpath();
    let findings = every_finding_recorded();

    let stats = stats_with_findings(&tp, None, findings.clone(), None, None, None);

    let ToolpathStats {
        // Move-derived — pinned separately by
        // `the_join_leaves_the_move_derived_half_alone`.
        move_count: _,
        cutting_distance: _,
        rapid_distance: _,
        retract_trips: _,
        // Generation-owned: every one of these must have come across.
        truncated_core_mm2,
        untouched_material_mm2,
        reached_uncut_estimate_mm2,
        dropped_band,
        tip_float,
        derived_stepovers,
        clipped_band,
        ramp_reach_clamp,
        claims_reference,
        zero_removal,
        buried_curve,
        selection_note,
        obstacle_removed_cut,
        tab_placement,
        offset_library_failures,
        boundary_clip_dropped,
        waterline_ladder,
        inert_claims_dial,
        region_cap,
        relink,
        pencil_link,
        monotone_cells,
        rest_levels,
        rough_left_stock,
        max_depth_steps,
        model_gouge,
        non_centre_cutting_plunge,
        buried_face,
        feasibility,
        // NOT a finding: S-4's snapshot provenance arrives as the join's
        // fourth PARAMETER, because only the caller knows which
        // machined-stock snapshot the generator was handed. This arm passes
        // `None`, so the assertion below is that the join does not
        // manufacture one.
        stock_snapshot,
        // G-RESTRES: the same caller-owned rule as `stock_snapshot`.
        source_stock: _,
        // The fresh twin's time: caller-owned, the same rule.
        planned_cycle_time_s: _,
    } = stats;
    assert_eq!(
        stock_snapshot, None,
        "a join told nothing about the stock must not invent a stamp"
    );

    assert_eq!(truncated_core_mm2, findings.truncated_core_mm2);
    assert_eq!(untouched_material_mm2, findings.untouched_material_mm2);
    assert_eq!(
        reached_uncut_estimate_mm2,
        findings.reached_uncut_estimate_mm2
    );
    assert_eq!(
        dropped_band.as_deref().copied(),
        findings.dropped_band,
        "the boxing on the stats side must not change the value"
    );
    assert_eq!(tip_float, findings.tip_float);
    assert_eq!(
        derived_stepovers, findings.derived_stepovers,
        "a Vec channel: both derivations must survive, in firing order"
    );
    assert_eq!(clipped_band.as_deref().copied(), findings.clipped_band);
    assert_eq!(
        ramp_reach_clamp.as_deref().cloned(),
        findings.ramp_reach_clamp
    );
    assert_eq!(claims_reference, findings.claims_reference);
    assert_eq!(zero_removal, findings.zero_removal);
    assert_eq!(buried_curve, findings.buried_curve);
    assert_eq!(selection_note, findings.selection_note);
    assert_eq!(obstacle_removed_cut, findings.obstacle_removed_cut);
    assert_eq!(tab_placement, findings.tab_placement);
    assert_eq!(offset_library_failures, findings.offset_library_failures);
    assert_eq!(boundary_clip_dropped, findings.boundary_clip_dropped);
    assert_eq!(waterline_ladder, findings.waterline_ladder);
    assert_eq!(inert_claims_dial, findings.inert_claims_dial);
    assert_eq!(region_cap, findings.region_cap);
    assert_eq!(relink, findings.relink);
    assert_eq!(pencil_link, findings.pencil_link);
    assert_eq!(monotone_cells, findings.monotone_cells);
    assert_eq!(rest_levels, findings.rest_levels);
    assert_eq!(rough_left_stock, findings.rough_left_stock);
    assert_eq!(max_depth_steps, findings.max_depth_steps);
    assert_eq!(model_gouge, findings.model_gouge);
    assert_eq!(
        non_centre_cutting_plunge,
        findings.non_centre_cutting_plunge
    );
    assert_eq!(buried_face, findings.buried_face);
    assert_eq!(feasibility, findings.feasibility);
}

/// (b) The join is `compute_stats_with_spans` PLUS findings — it does not
/// re-measure the move list, and it does not lose the retract-trip channel
/// that helper computes.
///
/// This is what lets the GUI worker and the core session path share it: both
/// used to derive the move-derived half themselves (the session through
/// `Toolpath::total_cutting_distance`, the worker through this helper), and
/// the two agree because `MoveType` has exactly four variants — `Rapid` plus
/// the three the session's helper counts.
#[test]
fn the_join_leaves_the_move_derived_half_alone() {
    let tp = traced_toolpath();
    let moves_only = compute_stats_with_spans(&tp, None);
    let joined = stats_with_findings(&tp, None, every_finding_recorded(), None, None, None);

    assert_eq!(joined.move_count, moves_only.move_count);
    assert_eq!(joined.move_count, 4);
    assert!((joined.cutting_distance - moves_only.cutting_distance).abs() < 1e-12);
    assert!((joined.cutting_distance - 2.0).abs() < 1e-12);
    assert!((joined.rapid_distance - moves_only.rapid_distance).abs() < 1e-12);
    assert!((joined.rapid_distance - 2.0).abs() < 1e-12);
    assert_eq!(joined.retract_trips, moves_only.retract_trips);
    assert_eq!(
        joined.retract_trips.map(|t| t.total),
        Some(1),
        "one contiguous rapid run — the channel must survive the join"
    );
}

/// (c) A generation that recorded nothing reports NOT MEASURED, not zero
/// (`MEASUREMENT_DOMAINS.md` X-19). The join must not manufacture a
/// `Some(0.0)` on the way through — that is the exact reading a ratio would
/// be built on.
#[test]
fn an_unrecorded_generation_still_reads_as_not_measured() {
    let tp = traced_toolpath();
    let stats = stats_with_findings(&tp, None, GenerationFindings::default(), None, None, None);

    assert_eq!(stats.truncated_core_mm2, None);
    assert_eq!(stats.untouched_material_mm2, None);
    assert_eq!(stats.reached_uncut_estimate_mm2, None);
    assert!(stats.dropped_band.is_none());
    assert!(stats.clipped_band.is_none());
    assert_eq!(stats.tip_float, None);
    assert!(
        stats.derived_stepovers.is_empty(),
        "the documented Vec exception: empty means nothing derived"
    );
    assert!(stats.ramp_reach_clamp.is_none());
    assert_eq!(stats.claims_reference, None);
    assert_eq!(stats.zero_removal, None);
    assert_eq!(stats.buried_curve, None);
    assert_eq!(stats.selection_note, None);
    assert_eq!(stats.obstacle_removed_cut, None);
    assert_eq!(stats.tab_placement, None);
    assert_eq!(
        stats.offset_library_failures, None,
        "an operation that ran no reporting offset has measured nothing — \
         `Some(0)` here would claim every offset was clean"
    );
    assert_eq!(stats.boundary_clip_dropped, None);
    assert_eq!(
        stats.waterline_ladder, None,
        "R3 / R4: an operation that built no waterline ladder measured nothing"
    );
    assert_eq!(
        stats.inert_claims_dial, None,
        "F4: a generation that recorded nothing must not claim a dial is inert"
    );
    assert_eq!(
        stats.region_cap, None,
        "F3: a generation that ran no rest-region extraction has measured \
         nothing — `Some` here would claim the cap was checked and clean"
    );
    assert_eq!(
        stats.relink, None,
        "Phase O: a generation that ran no intra-region relink has measured \
         nothing — `Some(default)` here would claim every junction was \
         considered and none declined"
    );
    assert_eq!(
        stats.rest_levels, None,
        "G-RESTLEVELS: a generation that read no machined stock tested no level"
    );
    assert_eq!(
        stats.rough_left_stock, None,
        "P37: a move list does not hold the regions a planner did not plan"
    );
    assert_eq!(
        stats.max_depth_steps, None,
        "G-MAXDEPTH: a move list does not hold the extra cuts a stage did not plan"
    );
    assert_eq!(
        stats.model_gouge, None,
        "UX-7b: a move list carries no model mesh, so nothing was measured"
    );
    assert_eq!(
        stats.pencil_link, None,
        "G-LINKVISIBLE: a generation that ran no pencil emitter has measured \
         nothing — `Some(default)` here would claim every junction was \
         considered and none linked"
    );
    assert_eq!(
        stats.monotone_cells, None,
        "C2: a generation that ran no monotone decomposition has measured \
         nothing — `Some(default)` here would claim every shallow region was \
         decomposed and none fell back"
    );
    assert!(
        stats.retract_trips.is_some(),
        "retract trips are computed after generation from the move list, so \
         they are measured even when no finding was recorded"
    );
}
