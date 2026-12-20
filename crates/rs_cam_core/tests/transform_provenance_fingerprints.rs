//! C1 — refactor-invariance harness for the transform provenance contract.
//!
//! The C1 wave replaces f375045's `SemanticLinkCarrier` convention (semantic
//! move links ride the span vector through each transform's private
//! `MoveRemap`) with a compile-enforced typestate: a transform hands back a
//! `Transformed<Unreconciled>` and the only route to the toolpath inside is
//! `.reconcile(&mut ReconcileSet)`.
//!
//! That is a **refactor**: the shipped toolpath must not move by one byte,
//! and every index-carrying channel must land on exactly the same indices it
//! landed on before. This file pins both halves:
//!
//! 1. **Geometry** — FNV-1a over the `Debug` rendering of the move list
//!    (`finish_resolution_policy_pr3.rs`'s pattern; NOT `DefaultHasher`,
//!    whose algorithm is explicitly unstable across toolchains).
//! 2. **Channel landing sites** — the post-pipeline `(label, move_start,
//!    move_end)` of every semantic item. This is the direct oracle for the
//!    carrier retirement: if the typestate's provenance disagrees with what
//!    the carrier spans used to produce, these change.
//!
//! Three configurations, each running a different mix of transforms:
//!
//! | Fixture | Transforms exercised |
//! |---------|----------------------|
//! | `three_pass` | barriered TSP + ramp entry + dogbones + leads + link moves + arc fit + segment merge |
//! | `arc_raster` | same pipeline over collinear/arc-shaped runs (arc fit + segment merge actually fire) |
//! | `face_full_chain` | real `face` op → full dressups → boundary clip → entry-descent split |
//!
//! Every constant below was ORIGINALLY captured at HEAD 4787421, BEFORE any
//! C1 edit. Two re-pins have happened since; each names its own mechanism.
//!
//! ## Pin lineage
//!
//! | Wave | Commit | What moved | Which pins |
//! |------|--------|-----------|------------|
//! | C1 capture | `4787421` | — (original capture) | all five |
//! | PR-6 (H2.2 / Checkpoint F1) | `96717b0` | arc-fit's run key gained `intent`, so four dressup-inserted `LeadOut` segments stopped being swallowed into an `Unknown`-labelled arc — LABEL only | `arc_raster` |
//! | W8 / F23-impl (Checkpoints F2+F3, ruled 2026-08-06) | `f86a38c` | the closing retract now lifts from the lead-out ARC endpoint instead of the stale cut endpoint — XY of N rapids per fixture | **all five** |
//! | Full-depth entries (operator ruling 2026-09-24) | this branch | a ramp or helix takes the full material depth from 0.5 mm above the material; the air above is a straight move; move counts and the six face descent splits hold except where the deeper ramp laps more; the link sites move and still tile the path | **all** |
//! | P6.0c lead side (2026-10-21) | this branch | an open pass with no stated side gets a lead only under a surface probe: `three_pass` and `arc_raster` now run under a flat-floor probe (`FlatFloor`, lifts nothing); the Face rows take no lead, so stage 3 splits no descent | **all** |
//!
//! `f86a38c`'s move went un-re-pinned for eight days: that lane re-pinned
//! `crease_own_region_pr6b` in its own preceding commit (`3f2e84e`) but did not
//! re-run this suite, and TD2's closing green claim over the core tests hit the
//! first-failing-binary trap, so the red was never surfaced. Re-pinned under TD3
//! intake row **G-XFP** on 2026-08-14 with the archaeology recorded in
//! `planning/review_2026-08-08/ORCHESTRATION_LOG.md` §3.1.
//!
//! **The link sites did not move under the first two re-pins.** That was the
//! load-bearing half: `f86a38c` is a geometry fix, and the semantic-channel
//! landing sites this file exists to guard were byte-identical across it. Only
//! the geometry hashes moved, and every move COUNT (23 / 40 / 74 / 97 / 103) and
//! the stage-3 `split_count` (6) held.
//!
//! **The third re-pin (2026-09-09, G-ISOCLIPRAPID) DOES move the face counts and
//! its link sites**, and that is the correct outcome, not a regression: the fix
//! INSERTS a move — a pure vertical lift before each lead-in's pre-position
//! traverse — so the face chain goes 74 / 97 / 103 to 80 / 103 / 109 and every
//! landing site slides by the number of lifts ahead of it. What the assertion
//! still guards is what it always guarded: the four sites tile the whole path
//! contiguously, and `split_count` is unchanged at 6. The arc-raster and
//! three-pass fixtures carry no lead-in and did not move at all.

use rs_cam_core::{
    compute::catalog::{OperationTransformCapabilities, OperationType},
    compute::config::{
        ArcFitParams, DogboneParams, DressupConfig, DressupEntryStyle, LeadParams,
        LinkDressupParams, SegmentMergeParams,
    },
    compute::execute::apply_dressups,
    dressup::optimize_entry_descents_annotated,
    geo::P3,
    geometry::boundary::clip_annotated_to_boundary_set,
    polygon::Polygon2,
    toolpath::Toolpath,
    trace::semantic_trace::{
        ToolpathSemanticKind, ToolpathSemanticRecorder, ToolpathSemanticTrace,
    },
    trace::toolpath_spans::{AnnotatedToolpath, Span, SpanKind},
    trace::transform_provenance::ReconcileSet,
};

mod common;

use common::meshes::FlatFloor;

// ── Fingerprints ─────────────────────────────────────────────────────────

/// Byte-level fingerprint of an emitted toolpath: move count plus a hash of
/// the `Debug` rendering (which round-trips every f64 exactly).
///
/// K4 (feeds contract P3): the hash reads `MoveIntent::EntryApproach` as
/// `EntryPlunge`, the intent of the air lead before P3. The retag moves no
/// coordinate, feed or other intent, so the pins below stay the pre-P3
/// values and still hold every other byte. The sentry
/// `an_air_lead_is_an_approach_not_a_plunge_k4` holds the new intent.
fn fingerprint(tp: &Toolpath) -> (usize, u64) {
    let moves: Vec<rs_cam_core::toolpath::Move> = tp
        .moves
        .iter()
        .map(|m| {
            let mut m = m.clone();
            if m.intent == rs_cam_core::toolpath::MoveIntent::EntryApproach {
                m.intent = rs_cam_core::toolpath::MoveIntent::EntryPlunge;
            }
            m
        })
        .collect();
    // FNV-1a, not `DefaultHasher`: the pinned constants must survive a
    // toolchain bump, and `DefaultHasher`'s algorithm is explicitly unstable.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in format!("{moves:?}").bytes() {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (tp.moves.len(), h)
}

/// Where every semantic item ended up: `(label, move_start, move_end)`, with
/// `move_end` INCLUSIVE as stored. `None` = the item was unlinked by the
/// deleted-move policy.
fn link_sites(trace: &ToolpathSemanticTrace) -> Vec<(String, Option<(usize, usize)>)> {
    let mut sites: Vec<(String, Option<(usize, usize)>)> = trace
        .items
        .iter()
        .map(|item| (item.label.clone(), item.move_start.zip(item.move_end)))
        .collect();
    sites.sort();
    sites
}

fn expect_sites(pairs: &[(&str, Option<(usize, usize)>)]) -> Vec<(String, Option<(usize, usize)>)> {
    let mut v: Vec<(String, Option<(usize, usize)>)> = pairs
        .iter()
        .map(|(label, link)| ((*label).to_owned(), *link))
        .collect();
    v.sort();
    v
}

// ── Fixtures ─────────────────────────────────────────────────────────────

/// 3-pass synthetic toolpath: 3 cutting strokes at descending Z separated by
/// retract → reposition → plunge, with an Operation span, per-pass DepthPass
/// spans and `RapidOrderBarrier` boundaries (so the BARRIERED TSP arm runs).
///
/// Same shape as `dressup_span_invariants.rs`'s fixture — deliberately, so a
/// change that trips one trips the other.
fn three_pass() -> AnnotatedToolpath {
    let mut tp = Toolpath::new();
    let mut pass_starts = Vec::new();
    let z_levels = [-3.0, -6.0, -9.0];
    for (idx, &z) in z_levels.iter().enumerate() {
        if idx == 0 {
            tp.rapid_to(P3::new(0.0, 0.0, 10.0));
        } else {
            tp.rapid_to(P3::new(0.0, 0.0, 10.0));
            tp.rapid_to(P3::new(2.0 + idx as f64, 0.0, 10.0));
        }
        pass_starts.push(tp.moves.len());
        tp.feed_to(P3::new(2.0 + idx as f64, 0.0, z), 500.0);
        tp.feed_to(P3::new(20.0 + idx as f64, 0.0, z), 1000.0);
        tp.rapid_to(P3::new(20.0 + idx as f64, 0.0, 10.0));
    }
    let n = tp.moves.len();
    let mut spans = vec![Span::new(0, n, SpanKind::Operation)];
    for (i, &start) in pass_starts.iter().enumerate() {
        let end = pass_starts.get(i + 1).copied().unwrap_or(n);
        spans.push(Span::new(start, end, SpanKind::DepthPass));
        if start > 0 {
            spans.push(Span::boundary(start, SpanKind::RapidOrderBarrier));
        }
    }
    AnnotatedToolpath::with_spans(tp, spans)
}

/// Serpentine raster whose rows are dense polylines around a circular arc —
/// gives `fit_arcs` and `merge_linear_runs` something to actually collapse,
/// so the N-to-1 provenance path is exercised (not just insertions).
/// The 3D Rough's transform capabilities with the dressup segment merge
/// kept. These fixtures are synthetic paths, not planner output, and they
/// pin the full dressup chain, the merge stage included. Since G-PLANSIMGAP
/// (2026-09-26) the 3D Rough planner applies the merge itself, and the chain
/// skips the stage for that operation (`planner_applies_segment_merge`).
/// With the stage skipped, `arc_raster_full_dressups_fingerprint` read
/// (148, ...) in place of (72, ...): the merge no longer ran.
fn full_chain_capabilities() -> OperationTransformCapabilities {
    OperationTransformCapabilities {
        planner_applies_segment_merge: false,
        ..OperationType::Adaptive3d.capabilities().transform
    }
}

fn arc_raster() -> AnnotatedToolpath {
    let mut tp = Toolpath::new();
    let mut region_starts = Vec::new();
    for row in 0..4 {
        let y0 = row as f64 * 4.0;
        let z = -1.0 - row as f64;
        tp.rapid_to(P3::new(0.0, y0, 10.0));
        region_starts.push(tp.moves.len());
        tp.feed_to(P3::new(0.0, y0, z), 400.0);
        // 24-segment half circle of radius 8 centred at (10, y0).
        for step in 0..=24 {
            let theta = std::f64::consts::PI * (step as f64) / 24.0;
            tp.feed_to(
                P3::new(10.0 - 8.0 * theta.cos(), y0 + 8.0 * theta.sin(), z),
                1200.0,
            );
        }
        // Long straight run split into many tiny collinear segments.
        for step in 1..=20 {
            tp.feed_to(P3::new(18.0 + step as f64 * 0.2, y0, z), 1200.0);
        }
        tp.rapid_to(P3::new(22.0, y0, 10.0));
    }
    let n = tp.moves.len();
    let mut spans = vec![Span::new(0, n, SpanKind::Operation)];
    for (i, &start) in region_starts.iter().enumerate() {
        let end = region_starts.get(i + 1).copied().unwrap_or(n);
        spans.push(Span::new(start, end, SpanKind::Region).with_label(format!("row-{i}")));
    }
    AnnotatedToolpath::with_spans(tp, spans)
}

/// Real `face` op output — a generated (not hand-built) toolpath, so the
/// harness is not purely synthetic.
fn face_fixture() -> AnnotatedToolpath {
    // D3: the Face runner's output through the session door (the deleted
    // `face_toolpath` took the same dials).
    let raw = common::op_fixtures::dressup_face(2.0);
    let n = raw.moves.len();
    AnnotatedToolpath::with_spans(raw, vec![Span::new(0, n, SpanKind::Operation)])
}

/// Everything the pipeline can do, so a provenance regression in any step
/// shows up.
fn full_dressups() -> DressupConfig {
    DressupConfig {
        entry_style: DressupEntryStyle::Ramp,
        ramp_angle: rs_cam_core::feeds::entry_rule::EntryAngle::Stated(15.0),
        dogbone: Some(DogboneParams { angle: 90.0 }),
        lead_in_out: Some(LeadParams {
            radius: 1.5,
            ..LeadParams::default()
        }),
        link_moves: Some(LinkDressupParams {
            max_distance: Some(50.0),
            ..LinkDressupParams::default()
        }),
        arc_fitting: Some(ArcFitParams { tolerance: 0.05 }),
        segment_merge: Some(SegmentMergeParams { tolerance: 0.02 }),
        optimize_rapid_order: true,
        ..DressupConfig::default()
    }
}

/// Record three generation-time semantic items over disjoint thirds of the
/// input, then hand the recorder to the pipeline as the link channel — the
/// exact wiring `ProjectSession::generate_toolpath` uses.
fn seed_items(recorder: &ToolpathSemanticRecorder, tp: &Toolpath) {
    let n = tp.moves.len();
    let root = recorder.root_context();
    let thirds = [
        ("head", 0, n / 3),
        ("body", n / 3, (2 * n) / 3),
        ("tail", (2 * n) / 3, n),
    ];
    for (label, start, end) in thirds {
        let scope = root.start_item(ToolpathSemanticKind::Region, label);
        scope.bind_to_toolpath(tp, start, end);
    }
    // A whole-path item: must survive every transform (an Operation-shaped
    // claim is the one thing a permutation cannot scatter).
    let whole = root.start_item(ToolpathSemanticKind::Pass, "whole");
    whole.bind_to_toolpath(tp, 0, n);
}

// ── Config 1: synthetic three-pass, full dressups ────────────────────────

#[test]
fn three_pass_full_dressups_fingerprint() {
    let input = three_pass();
    let recorder = ToolpathSemanticRecorder::new("three_pass", "Face");
    seed_items(&recorder, &input.toolpath);

    // P6.0c: an open pass with no stated side gets a lead only under a
    // surface probe. A flat floor far below the passes keeps the lead step
    // in this harness and lifts nothing.
    let floor = FlatFloor::at(-50.0);
    let out = apply_dressups(
        input,
        rs_cam_core::compute::execute::DressupContext {
            material: &rs_cam_core::material::Material::default(),
            ramp_feed_rate_mm_min: None,
            entry_feed: None,
            cfg: &full_dressups(),
            nominal_feed_rate: 1000.0,
            // P29-8 8c: the dressup door feeds its entry at the op plunge
            // rate: here the feed of its plunge moves (`three_pass`).
            plunge_rate_mm_min: 500.0,
            tool_diameter: 6.0,
            safe_z: /* safe_z */ 30.0,
            stock_top: /* stock_top */ 0.0,
            prior_stock: None,
            link_kinematics: None,
            op_cutting_ceiling: None,
            feed_opt_stock: None,
            cutter: None,
            entry_surface: Some(floor.probe()),
            transform_capabilities: full_chain_capabilities(),
            // K4: a synthetic context; every dressup entry step may run.
            entry: rs_cam_core::compute::catalog::EntryContract::ANY_DRESSUP_FROM_ROLE,
            debug_ctx: None,
            semantic_ctx: None,
            entry_containment: None,
        },
        &mut ReconcileSet::new(Some(&recorder), None),
    );

    // RE-PINNED 2026-08-14 (TD3 / G-XFP), mechanism `f86a38c` (W8 / F23-impl,
    // Checkpoints F2+F3 ruled 2026-08-06 — "the closing retract must lift from
    // where the tool IS"). Was `(23, 14_756_822_782_673_573_601)`.
    //
    // Mechanism: move count unchanged at 23; exactly THREE moves differ, the
    // closing rapid of each of the three passes (indices 4, 13, 22). Each was
    // emitted by the fixture at the cut endpoint and is now lifted from the
    // lead-out arc's own endpoint — XY only, Z and intent untouched:
    //
    //     move  4  [20.0, 0.0, 10.0] -> [21.5, 1.5, 10.0]
    //     move 13  [21.0, 0.0, 10.0] -> [22.5, 1.5, 10.0]
    //     move 22  [22.0, 0.0, 10.0] -> [23.5, 1.5, 10.0]
    //
    // The +(1.5, 1.5) is `full_dressups()`'s `lead_radius`. Link sites below
    // are UNCHANGED.
    // P6.0c: the lead step runs only under the probe; it does run here.
    assert!(
        out.toolpath
            .moves
            .iter()
            .any(|m| m.intent == rs_cam_core::toolpath::MoveIntent::LeadIn),
        "non-vacuity: the three_pass chain emits a lead-in"
    );
    // RE-PINNED 2026-10-21 (P6.0c): the fixture runs under a flat-floor probe, so the lead step still runs. Was `(27, 11_349_734_258_744_810_814)`.
    assert_eq!(
        fingerprint(&out.toolpath),
        // RE-PINNED 2026-11-13 (P29-8 8c): the air leads run at the op plunge
        // rate (500, the feed of the plunge moves), not half the first linear
        // feed (250). Only feeds moved. Was `(41, 14_029_208_319_767_395_834)`.
        (41, 9_885_381_240_452_128_106),
        "three_pass geometry moved; re-pinned 2026-09-25 for the full-depth entry helix and ramp (operator ruling 2026-09-24), re-pinned 2026-08-14 for the lead-out retract \
         lift (f86a38c), previously re-pinned by PR-6, originally captured at \
         HEAD 4787421 before C1"
    );
    assert_eq!(
        link_sites(&recorder.finish()),
        // RE-PINNED 2026-10-21 (P6.0c, the flat-floor probe): the sites still tile 0..=40. Was head (0, 4), body (5, 17), tail (18, 26), whole (0, 26).
        expect_sites(&[
            ("head", Some((0, 4))),
            ("body", Some((5, 23))),
            ("tail", Some((24, 40))),
            ("whole", Some((0, 40))),
        ]),
        "three_pass semantic link landing sites moved; re-pinned 2026-09-25 for the full-depth entry helix and ramp (operator ruling 2026-09-24), captured at HEAD 4787421 before C1"
    );
}

// ── Config 2: arc/collinear raster, full dressups ────────────────────────

#[test]
fn arc_raster_full_dressups_fingerprint() {
    let input = arc_raster();
    let recorder = ToolpathSemanticRecorder::new("arc_raster", "Adaptive3d");
    seed_items(&recorder, &input.toolpath);

    // P6.0c: an open pass with no stated side gets a lead only under a
    // surface probe. A flat floor far below the passes keeps the lead step
    // in this harness and lifts nothing.
    let floor = FlatFloor::at(-50.0);
    let out = apply_dressups(
        input,
        rs_cam_core::compute::execute::DressupContext {
            material: &rs_cam_core::material::Material::default(),
            ramp_feed_rate_mm_min: None,
            entry_feed: None,
            cfg: &full_dressups(),
            nominal_feed_rate: 1200.0,
            // P29-8 8c: the dressup door feeds its entry at the op plunge
            // rate: here the feed of its plunge moves (`arc_raster`).
            plunge_rate_mm_min: 400.0,
            tool_diameter: 6.0,
            safe_z: /* safe_z */ 30.0,
            stock_top: /* stock_top */ 0.0,
            prior_stock: None,
            link_kinematics: None,
            op_cutting_ceiling: None,
            feed_opt_stock: None,
            cutter: None,
            entry_surface: Some(floor.probe()),
            transform_capabilities: full_chain_capabilities(),
            // K4: a synthetic context; every dressup entry step may run.
            entry: rs_cam_core::compute::catalog::EntryContract::ANY_DRESSUP_FROM_ROLE,
            debug_ctx: None,
            semantic_ctx: None,
            entry_containment: None,
        },
        &mut ReconcileSet::new(Some(&recorder), None),
    );

    // RE-PINNED by PR-6 (H2.2 / Checkpoint F1), build `60316ec` + the arcfit
    // intent-key change. Was `(40, 9_877_459_821_106_430_315)`.
    //
    // Mechanism: the move COUNT is unchanged at 40 and no coordinate moved —
    // the hash is over the `Debug` rendering, which includes `Move::intent`,
    // and four moves changed LABEL only. `arc_raster`'s cut body is built with
    // `Toolpath::feed_to` (intent `Unknown`); with `intent` now in arc-fit's
    // run key the four dressup-inserted `LeadOut` segments are no longer
    // swallowed into an `Unknown`-labelled arc. Intent histogram, before →
    // after: `Unknown` 24 → 20, `LeadOut` 0 → 4; everything else identical.
    // This is exactly the relabelling H2.2 exists to stop, and it costs zero
    // arcs (8 before, 8 after) and zero moves.
    //
    // The other four pinned constants in this file did NOT move at PR-6:
    // `three_pass` and all three `face_full_chain` stages were byte-identical.
    //
    // RE-PINNED AGAIN 2026-08-14 (TD3 / G-XFP), mechanism `f86a38c` (W8 /
    // F23-impl, Checkpoints F2+F3 ruled 2026-08-06 — the lead-out retract lift).
    // Was `(40, 5_428_414_886_474_768_522)`.
    //
    // Mechanism: move count still 40; exactly FOUR moves differ, the closing
    // rapid of each of the four raster rows (indices 9, 19, 29, 39), lifted from
    // the lead-out arc endpoint instead of the stale cut endpoint — XY only:
    //
    //     move  9  [22.0,  0.0, 10.0] -> [23.5,  1.5, 10.0]
    //     move 19  [22.0,  4.0, 10.0] -> [23.5,  5.5, 10.0]
    //     move 29  [22.0,  8.0, 10.0] -> [23.5,  9.5, 10.0]
    //     move 39  [22.0, 12.0, 10.0] -> [23.5, 13.5, 10.0]
    //
    // Link sites below were UNCHANGED under the first two re-pins. The THIRD
    // one moves them, by a shift that is itself the measurement — see below.
    //
    // THIRD RE-PIN, 2026-09-10 (J2, G-RAMPCONTAIN): (40, 1344905273783580007)
    // -> (48, 10027966985113258553). A prism ramp now folds along the
    // operation's own following cut instead of drawing two blind straight
    // legs, and this fixture's following cut is an ARC raster, so each of the
    // four entries rides the arc and `fit_arcs` collapses it: EntryRamp 8 ->
    // 16, arcs 8 -> 16, eight added moves. The sibling pin in
    // `arcfit_intent_key_cost_f1` carries the same fingerprint and the seam
    // census beside it. The two fixtures in that file whose following cut is
    // STRAIGHT are byte-identical under the same change.
    //
    // FOURTH RE-PIN, 2026-09-30 (G-TIERBURIAL, the arc fitter holds its
    // tolerance in 3D, `tests/an_arc_fit_holds_its_source_in_3d_g_tierburial.rs`):
    // (72, 16066745990077881327) -> (74, 16089843138892888458). The rows at
    // y0 = 8 and y0 = 12 turn on a 24-chord half circle whose fitted centre
    // sat a hair off the chord, and the fitter emitted it as
    // `ArcCCW { i: 8, j: ~1e-13 }` to (18, y0): the MIRRORED half circle,
    // 11.3 mm off the path at its far side. The fitter now requires the
    // source's own sweep to equal the emitted one, so each of those rows
    // fits `ArcCW` over the first 23 chords and keeps the last chord
    // linear: +1 move per row, arcs unchanged (21). Rows 0 and 4 are
    // byte-identical.
    // P6.0c: the lead step runs only under the probe; it does run here.
    assert!(
        out.toolpath
            .moves
            .iter()
            .any(|m| m.intent == rs_cam_core::toolpath::MoveIntent::LeadIn),
        "non-vacuity: the arc_raster chain emits a lead-in"
    );
    // RE-PINNED 2026-10-21 (P6.0c): the fixture runs under a flat-floor probe, so the lead step still runs. Was `(74, 16_089_843_138_892_888_458)`.
    assert_eq!(
        fingerprint(&out.toolpath),
        // RE-PINNED 2026-11-13 (P29-8 8c): the air leads run at the op plunge
        // rate (400, the feed of the plunge moves), not half the first linear
        // feed (200). Only feeds moved. Was `(62, 15_416_015_386_050_228_380)`.
        (62, 11_149_036_718_235_479_600),
        "arc_raster geometry moved; re-pinned 2026-09-25 for the full-depth entry helix and ramp (operator ruling 2026-09-24), re-pinned 2026-09-10 for the G-RAMPCONTAIN \
         ramp fold, 2026-08-14 for the lead-out retract lift (f86a38c), before \
         that by PR-6 (arcfit intent key), originally captured at HEAD 4787421 \
         before C1"
    );
    // RE-PINNED 2026-09-10 (J2, G-RAMPCONTAIN). The ramp fold adds two moves
    // at each of this fixture's four entries, and the landing sites shift by
    // exactly the number of added moves that precede each one:
    //
    //     head   (0, 16) -> (0, 20)     +0 start, +4 end   (2 entries before its end)
    //     body  (16, 27) -> (20, 33)    +4 start, +6 end   (a third entry inside it)
    //     tail  (27, 39) -> (33, 47)    +6 start, +8 end   (the fourth)
    //     whole  (0, 39) -> (0, 47)     +0 start, +8 end   (all four)
    //
    // Nothing here is a re-pin of convenience: a 1 -> K entry expansion MUST
    // carry the spans after it forward by K - 1, and this arithmetic is the
    // provenance remap being right. A shift that did NOT accumulate in
    // entry order would be the defect.
    //
    // RE-PINNED 2026-09-30 (G-TIERBURIAL, the fourth fingerprint re-pin
    // above). The rows at y0 = 8 and y0 = 12 each gain one move (the last
    // chord of the half circle stays linear); rows 0 and 4 do not. The
    // sites shift by the moves added before each end:
    //
    //     head   (0, 30) -> (0, 30)     +0 start, +0 end   (rows 0 and 4)
    //     body  (30, 51) -> (30, 52)    +0 start, +1 end   (the y0 = 8 row)
    //     tail  (51, 71) -> (52, 73)    +1 start, +2 end   (the y0 = 12 row)
    //     whole  (0, 71) -> (0, 73)     +0 start, +2 end   (both)
    assert_eq!(
        link_sites(&recorder.finish()),
        // RE-PINNED 2026-10-21 (P6.0c, the flat-floor probe): the sites still tile 0..=61. Was head (0, 30), body (30, 52), tail (52, 73), whole (0, 73).
        expect_sites(&[
            ("head", Some((0, 26))),
            ("body", Some((26, 44))),
            ("tail", Some((44, 61))),
            ("whole", Some((0, 61))),
        ]),
        "arc_raster semantic link landing sites moved; re-pinned 2026-09-30 for the 3D arc-fit sweep check (G-TIERBURIAL), 2026-09-25 for the full-depth entry helix and ramp (operator ruling 2026-09-24), captured at HEAD 4787421 before C1"
    );
}

// ── Config 3: real face op → dressups → clip → descent split ─────────────

#[test]
fn face_full_chain_fingerprint() {
    let input = face_fixture();
    let recorder = ToolpathSemanticRecorder::new("face", "Face");
    seed_items(&recorder, &input.toolpath);

    // Stage 1 — dressups.
    let mut current = apply_dressups(
        input,
        rs_cam_core::compute::execute::DressupContext {
            material: &rs_cam_core::material::Material::default(),
            ramp_feed_rate_mm_min: None,
            entry_feed: None,
            cfg: &full_dressups(),
            nominal_feed_rate: 1500.0,
            // P29-8 8c: the dressup door feeds its entry at the op plunge
            // rate: here the plunge rate of `op_fixtures::dressup_face`.
            plunge_rate_mm_min: 500.0,
            tool_diameter: 6.0,
            safe_z: /* safe_z */ 30.0,
            stock_top: /* stock_top */ 0.0,
            prior_stock: None,
            link_kinematics: None,
            op_cutting_ceiling: None,
            feed_opt_stock: None,
            cutter: None,
            entry_surface: None,
            transform_capabilities: OperationType::Face.capabilities().transform,
            entry: OperationType::Face.registry_entry().entry,
            debug_ctx: None,
            semantic_ctx: None,
            entry_containment: None,
        },
        &mut ReconcileSet::new(Some(&recorder), None),
    );
    // RE-PINNED 2026-09-09 (G-ISOCLIPRAPID), mechanism: the lead-in's
    // pre-position rapid now goes to the operation's retract plane instead of
    // the height the move before the plunge stopped at, and it LIFTS before it
    // traverses. Was `(74, 8_357_027_825_945_903_145)`.
    //
    // Mechanism, verified move by move on this fixture: SIX `Retract` rapids
    // are inserted — indices 2, 14, 26, 38, 50, 62, one per faced row that has
    // a lead-in — each a pure vertical lift `[3.0, y, 2.0]` -> `[3.0, y, 30.0]`
    // from where the generator's descent left the tool; and the six `LeadIn`
    // pre-position rapids that follow them move from Z 2.0 to Z 30.0, XY
    // unchanged. Nothing else differs, and the move count goes 74 -> 80.
    //
    // RE-PINNED 2026-08-14 (TD3 / G-XFP), mechanism `f86a38c` (W8 / F23-impl,
    // Checkpoints F2+F3, the lead-out retract lift). Was
    // `(74, 9_692_869_450_022_244_402)`.
    //
    // Mechanism: move count unchanged at 74; exactly SEVEN moves differ —
    // indices 10, 21, 32, 43, 54, 65, 73, the closing `Retract` rapid of each
    // faced row, `[37.0, y, 30.0]` -> `[38.5, y + 1.5, 30.0]`. XY only; the
    // `Retract` intent and the 30.0 safe-Z are untouched.
    // RE-PINNED 2026-10-21 (P6.0c): Face rows are open 2.5D passes with no stated side and no probe, so they take no lead. Was `(80, 767_530_421_739_535_607)`.
    assert_eq!(
        fingerprint(&current.toolpath),
        // RE-PINNED 2026-11-13 (P29-8 8c): the air leads run at the op plunge
        // rate (500), not half the first linear feed (250). Only feeds moved.
        // Was `(49, 13_542_266_753_643_846_094)`.
        (49, 5_097_663_182_501_875_082),
        "face stage-1 (dressups) geometry moved; re-pinned 2026-09-25 for the full-depth entry helix and ramp (operator ruling 2026-09-24), re-pinned 2026-08-14 for the \
         lead-out retract lift (f86a38c), originally captured at HEAD 4787421 \
         before C1"
    );

    // Stage 2 — boundary clip against a rectangle that actually cuts the
    // path (inset from the faced area, so moves leave and re-enter).
    let boundary = Polygon2::rectangle(2.0, 2.0, 34.0, 26.0);
    // G-BOUNDARYPLUNGE: `None` keeps the re-entry at the crossing move's cut
    // feed, so the pinned fingerprint below still describes the same motion.
    current = clip_annotated_to_boundary_set(
        rs_cam_core::geometry::boundary::Reentering::none_for_tests(current),
        &[boundary],
        30.0,
        None,
    )
    .reconcile(&mut ReconcileSet::new(Some(&recorder), None))
    .plunges_with_no_operation_for_tests();
    // RE-PINNED 2026-09-21: interval boundary clipping now retains the
    // in-boundary portions of seven inside→outside Face row feeds, adding
    // seven safe emitted moves. Was `(103, 10_899_331_192_678_125_387)`.
    // RE-PINNED 2026-10-21 (P6.0c): stage 1 has no Face lead, so the clip sees 49 moves. Was `(110, 6_464_368_178_452_633_664)`.
    assert_eq!(
        fingerprint(&current.toolpath),
        // RE-PINNED 2026-11-13 (P29-8 8c): stage 1 feeds its air leads at the
        // op plunge rate. Was `(66, 15_944_127_856_327_971_097)`.
        (66, 18_241_979_882_462_495_001),
        "face stage-2 (boundary clip) geometry moved; re-pinned 2026-09-25 for the full-depth entry helix and ramp (operator ruling 2026-09-24), re-pinned 2026-09-21 for \
         interval boundary clipping retaining in-boundary portions of seven \
         inside-to-outside Face row feeds, originally captured at HEAD 4787421 \
         before C1"
    );

    // Stage 3 — entry-descent split (no dexel stock: the fresh-stock top is
    // the ceiling, which is what the session passes for a first op).
    //
    // B2: the cutter is a FLAT endmill with a 3.0 mm search radius, so the
    // profile-aware descent target reduces to the flat-disc target these
    // constants were pinned against. They must not move.
    let (transformed, split_count) = optimize_entry_descents_annotated(
        current,
        None,
        0.0,
        3.0,
        &rs_cam_core::tool::FlatEndmill::new(6.0, 25.0),
        None,
    );
    current = transformed
        .reconcile(&mut ReconcileSet::new(Some(&recorder), None))
        .into_inner();
    // RE-PINNED 2026-09-21: stage 2 grows 103 -> 110 because interval clipping
    // retains seven inside→outside Face row feeds. The unchanged six descent
    // splits then grow stage 3 from 110 -> 116. Was
    // `(6, (109, 2_717_567_159_789_683_815))`.
    // RE-PINNED 2026-10-21 (P6.0c): the six splits were the six lead-in plunges from safe Z; with no Face lead there is no descent to split. Was `(6, (116, 11_850_581_506_010_120_143))`.
    assert_eq!(
        (split_count, fingerprint(&current.toolpath)),
        // RE-PINNED 2026-11-13 (P29-8 8c): stage 2 moved by the air-lead feed
        // only. Was `(0, (66, 15_944_127_856_327_971_097))`.
        (0, (66, 18_241_979_882_462_495_001)),
        "face stage-3 (entry-descent split) geometry moved; re-pinned 2026-09-25 for the full-depth entry helix and ramp (operator ruling 2026-09-24), the six descent \
         splits hold; re-pinned 2026-09-21 for \
         interval clipping retaining seven inside-to-outside Face row feeds, then the \
         unchanged six descent splits, originally captured at HEAD 4787421 before C1"
    );

    assert_eq!(
        link_sites(&recorder.finish()),
        // RE-PINNED 2026-09-21: seven retained Face row feeds plus the six
        // existing entry splits remap the sites; the four still tile 0..=115
        // contiguously with no gap or overlap. Was `head (0, 34)`,
        // `body (35, 79)`, `tail (80, 108)`, `whole (0, 108)`.
        // RE-PINNED 2026-10-21 (P6.0c, no Face lead): the four still tile 0..=65. Was head (0, 37), body (38, 84), tail (85, 115), whole (0, 115).
        expect_sites(&[
            ("head", Some((0, 20))),
            ("body", Some((21, 44))),
            ("tail", Some((45, 65))),
            ("whole", Some((0, 65))),
        ]),
        "face full-chain semantic link landing sites moved; re-pinned 2026-09-25 for the full-depth entry helix and ramp (operator ruling 2026-09-24), the sites still tile \
         0..=115 contiguously; re-pinned 2026-09-21 for \
         seven retained Face row feeds plus the six existing entry splits, which remap the \
         sites while preserving their contiguous 0..=115 tiling; originally captured at HEAD \
         4787421 before C1"
    );
}
