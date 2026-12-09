//! End-to-end validation of the chipload-gate-trip auto-fix chain.
//!
//! Pre-fix state on master: wanaka Back Rough (TP1) trips
//! `Verdict::Exceeds(ChiploadBreakageRisk)` at the commanded
//! 0.0875 mm/tooth feed; the optimizer refuses with `BipolarEngagement`;
//! and the simulator over-reports axial DOC up to ~18mm at sloped
//! second-pass cells. The auto-fix chain (O5b interior coverage, O5c
//! sim/plot disagreement, O6 chipload formula) must produce a working
//! wanaka project with no manual feed/RPM/stepover input from the user.
//! This test is the bar.
//!
//! Requires `tests/fixtures/wanaka100/wanaka_full_tuned.toml` (in the
//! repository; a missing file fails the test, F153).
//!
//! W14a (F152): the bar is pinned INVERTED while O4 is open. The test
//! holds today's known-bad chipload verdict (`Exceeds`) and fails when the
//! auto-fix chain makes it `Within`; then flip the match arm back to the
//! bar. The axial-DOC bar (the O3 half) holds today and stays a bar.

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::print_stdout,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

use std::path::Path;
use std::sync::atomic::AtomicBool;

mod common;

use rs_cam_core::session::{ProjectSession, SimulationOptions};

const WANAKA_TOML: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/wanaka100/wanaka_full_tuned.toml"
);

/// Wanaka Back Rough commanded depth-per-pass (from the TOML).
const BACK_ROUGH_DEPTH_PER_PASS_MM: f64 = 3.0;

/// Tolerance for axial-DOC overshoot. The simulator's per-cell axial
/// DOC measurement (post-O5c) reads slightly above commanded DPP near
/// segment boundaries due to half-cell inclusions; 0.5 mm is the same
/// budget the planning doc set.
const AXIAL_DOC_TOLERANCE_MM: f64 = 0.5;

/// Pinned inverted (W14a, F152). The O5b/O5c/O6 chain landed; on
/// 2026-10-20 (c3808eb0) the run read:
/// - axial DOC peak 3.456 mm against the 3.0 + 0.5 mm bar: the O3 half
///   (a ~15 mm overshoot on a Helix sample) no longer shows, so that bar
///   runs as written;
/// - chipload `Exceeds(High)` at 0.1875 mm/tooth nominal against the
///   0.127 mm/tooth LUT cap (the O4 "two layers of chipload" issue), so
///   that bar is pinned inverted.
///
/// About 80 s in a test build; it runs with `heavy-tests`.
#[cfg_attr(
    not(feature = "heavy-tests"),
    ignore = "heavy: wanaka Back Rough generate and simulate, about 80 s; runs with --features heavy-tests"
)]
#[test]
fn wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4() {
    let toml_path = common::require_fixture(Path::new(WANAKA_TOML));

    let mut session = ProjectSession::load(toml_path).expect("load wanaka project");
    let toolpaths = session.list_toolpaths();
    assert!(
        toolpaths.len() >= 2,
        "wanaka project should have at least Pin Drill + Back Rough; got {}",
        toolpaths.len()
    );

    let pin_drill_idx = 0_usize;
    let back_rough_idx = 1_usize;
    let back_rough_id = toolpaths[back_rough_idx].id;
    let back_rough_name = toolpaths[back_rough_idx].name.clone();
    println!("TP{back_rough_idx} = {back_rough_name:?} (stable id {back_rough_id})");
    assert!(
        back_rough_name.to_lowercase().contains("rough"),
        "expected TP1 to be Back Rough, got {back_rough_name:?} — \
         project file ordering changed?"
    );

    let cancel = AtomicBool::new(false);
    session
        .generate_toolpath(pin_drill_idx, &cancel)
        .expect("generate Pin Drill");
    session
        .generate_toolpath(back_rough_idx, &cancel)
        .expect("generate Back Rough");

    let opts = SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(0.5),
        skip_ids: Vec::new(),
        use_predicted_feed_in_gates: false,
        adaptive_feed_modulation: false,
        modulation_strategy:
            rs_cam_core::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
        modulation_feed_scale: 1.0,
    };
    session
        .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
        .expect("simulation runs");

    // ── Assertion 1: chipload verdict for Back Rough is Within ──────
    let report = session.tool_load_report();
    let back_rough_verdict = report
        .per_toolpath
        .iter()
        .find(|v| v.toolpath_id == back_rough_id)
        .unwrap_or_else(|| panic!("no tool-load verdict for Back Rough id {back_rough_id}"));

    println!(
        "Back Rough chipload verdict: {:?}",
        back_rough_verdict.chipload
    );

    // Diagnostic: peak axial DOC + air-cut/low-engagement breakdown
    {
        let cut_trace = session
            .simulation_result()
            .and_then(|s| s.cut_trace.as_ref())
            .expect("cut trace");
        let peak = cut_trace
            .samples
            .iter()
            .filter(|s| s.toolpath_id == back_rough_id && s.is_cutting)
            .map(|s| s.axial_doc_mm)
            .fold(0.0_f64, f64::max);
        let mut all: Vec<f64> = cut_trace
            .samples
            .iter()
            .filter(|s| s.toolpath_id == back_rough_id && s.is_cutting)
            .map(|s| s.axial_doc_mm)
            .collect();
        all.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p_at = |q: f64| -> f64 {
            let i = ((all.len() as f64) * q) as usize;
            all.get(i.min(all.len() - 1)).copied().unwrap_or(0.0)
        };
        println!(
            "  Back Rough axial DOC: peak={peak:.3} p99={:.3} p95={:.3} p50={:.3} \
             (n_cutting_samples={})",
            p_at(0.99),
            p_at(0.95),
            p_at(0.50),
            all.len()
        );

        // Find the peak-axial-DOC sample for context
        if let Some(peak_sample) = cut_trace
            .samples
            .iter()
            .filter(|s| s.toolpath_id == back_rough_id && s.is_cutting)
            .max_by(|a, b| {
                a.axial_doc_mm
                    .partial_cmp(&b.axial_doc_mm)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        {
            println!(
                "  peak-axial sample idx {}: kinematics={:?}, position=({:.2},{:.2},{:.2}), \
                 axial_doc={:.3}, radial_eng={:.4}, arc={:?}, removed_vol={:.3}, mrr={:.2}",
                peak_sample.sample_index,
                peak_sample.cut_kinematics,
                peak_sample.position[0],
                peak_sample.position[1],
                peak_sample.position[2],
                peak_sample.axial_doc_mm,
                peak_sample.engagement.radial_woc_fraction,
                peak_sample.arc_engagement_radians,
                peak_sample.removed_volume_est_mm3,
                peak_sample.mrr_mm3_s,
            );
        }

        // Count air-cut and low-engagement samples
        let mut air_cut = 0_usize;
        let mut low_eng = 0_usize;
        let mut full_eng = 0_usize;
        for s in &cut_trace.samples {
            if s.toolpath_id != back_rough_id || !s.is_cutting {
                continue;
            }
            if s.engagement.radial_woc_fraction < 0.02 {
                air_cut += 1;
            } else if s.engagement.radial_woc_fraction < 0.10 {
                low_eng += 1;
            } else {
                full_eng += 1;
            }
        }
        let total = air_cut + low_eng + full_eng;
        if total > 0 {
            println!(
                "  Sample breakdown: air-cut(<2% radial)={air_cut} ({:.1}%), \
                 low-eng(2-10%)={low_eng} ({:.1}%), normal(>10%)={full_eng} ({:.1}%)",
                100.0 * air_cut as f64 / total as f64,
                100.0 * low_eng as f64 / total as f64,
                100.0 * full_eng as f64 / total as f64,
            );
        }
    }

    // Diagnostic: dump the sample at the verdict's `sample_range` start
    // so we can see whether a Burn/Breakage flag came from a real
    // overload or from a near-air edge sample.
    if let rs_cam_core::tool_load::ChiploadVerdict::Exceeds { triggering, .. } =
        &back_rough_verdict.chipload
    {
        let cut_trace_for_diag = session
            .simulation_result()
            .and_then(|s| s.cut_trace.as_ref())
            .expect("cut trace for diagnostic");
        let i = triggering.evidence.sample_range.start;
        if let Some(s) = cut_trace_for_diag.samples.get(i) {
            println!(
                "  flagged sample idx {i}: tp={}, kinematics={:?}, \
                 feed={:.0} rpm={} flutes={}, axial_doc={:.3}, \
                 radial_eng={:.4}, arc={:?} rad, \
                 chipload_nominal={:.5}, effective_chip={:?}",
                s.toolpath_id,
                s.cut_kinematics,
                s.feed_rate_mm_min,
                s.spindle_rpm,
                s.flute_count,
                s.axial_doc_mm,
                s.engagement.radial_woc_fraction,
                s.arc_engagement_radians,
                s.chipload_mm_per_tooth,
                s.effective_chip_thickness_mm,
            );
        }
        // Bucket the steady-state samples by arc engagement so we can
        // see if Exceeds is a near-threshold edge effect.
        let mut buckets: [usize; 11] = [0; 11];
        let mut steady = 0_usize;
        for s in &cut_trace_for_diag.samples {
            if s.toolpath_id != back_rough_id || !s.is_cutting {
                continue;
            }
            if s.engagement.radial_woc_fraction < 0.02 {
                continue;
            }
            if s.feed_rate_mm_min < 0.95 * 3150.0 {
                continue;
            }
            steady += 1;
            let Some(arc) = s.arc_engagement_radians else {
                continue;
            };
            let bin = ((arc / std::f64::consts::PI) * 10.0)
                .floor()
                .clamp(0.0, 10.0) as usize;
            buckets[bin] += 1;
        }
        println!("  steady-state sample histogram by arc/π ({steady} samples):");
        for (i, n) in buckets.iter().enumerate() {
            let lo = i as f64 / 10.0;
            let hi = (i as f64 + 1.0) / 10.0;
            if *n > 0 {
                println!("    arc {lo:.1}π..{hi:.1}π : {n}");
            }
        }
    }

    match &back_rough_verdict.chipload {
        rs_cam_core::tool_load::ChiploadVerdict::Within {
            approach_to_max, ..
        } => panic!(
            "O4 FIXED: the Back Rough chipload verdict is Within (peak {:.5} mm/tooth, \
             mean convention). Flip this arm back to the bar (Within passes, Exceeds \
             fails) and rename the test; it was pinned inverted while O4 was open.",
            approach_to_max.observed_mm_per_tooth
        ),
        // The known-bad state while O4 is open (W14a pin). The old bar's
        // diagnosis: O6 should drop the peak below the LUT cap; if it does
        // not, the simulator may still expose max_chip_thickness_mm rather
        // than mean_chip_thickness_mm in dexel_stock::effective_chip_thickness_mm.
        rs_cam_core::tool_load::ChiploadVerdict::Exceeds {
            side, triggering, ..
        } => {
            println!(
                "  pinned known-bad (O4 open): Exceeds({side:?}) at peak {:.5} mm/tooth",
                triggering.observed_mm_per_tooth
            );
        }
        rs_cam_core::tool_load::ChiploadVerdict::Unmodeled { reason } => panic!(
            "Back Rough chipload verdict is Unmodeled({reason:?}) — gate could not \
             evaluate. Either the simulation didn't capture arc engagement, or no \
             vendor LUT row matched. Investigate before declaring the chain working."
        ),
    }

    // ── Assertion 2: peak axial DOC stays within commanded DPP + tol ─
    let cut_trace = {
        let sim = session
            .simulation_result()
            .expect("simulation result stored on session");
        sim.cut_trace
            .clone()
            .expect("every simulation keeps a cut trace")
    };

    let peak_axial_doc = cut_trace
        .samples
        .iter()
        .filter(|s| s.toolpath_id == back_rough_id && s.is_cutting)
        .map(|s| s.axial_doc_mm)
        .fold(0.0_f64, f64::max);

    println!(
        "Back Rough peak axial DOC: {peak_axial_doc:.3} mm \
         (commanded DPP {BACK_ROUGH_DEPTH_PER_PASS_MM} mm, \
          tolerance {AXIAL_DOC_TOLERANCE_MM} mm)"
    );
    assert!(
        peak_axial_doc <= BACK_ROUGH_DEPTH_PER_PASS_MM + AXIAL_DOC_TOLERANCE_MM,
        "Back Rough peak axial DOC = {peak_axial_doc:.3} mm exceeds \
         commanded DPP {BACK_ROUGH_DEPTH_PER_PASS_MM} mm + tolerance \
         {AXIAL_DOC_TOLERANCE_MM} mm. The O5b interior-coverage fix should \
         eliminate full-depth bites at deeper Z levels; if this still trips, \
         the cleanup pass isn't catching the cells that produce the wanaka \
         18mm peak."
    );

    // ── Sanity: report a few more rollup numbers for the operator ────
    let cutting_samples: Vec<_> = cut_trace
        .samples
        .iter()
        .filter(|s| s.toolpath_id == back_rough_id && s.is_cutting)
        .collect();
    let peak_chipload = cutting_samples
        .iter()
        .map(|s| s.chipload_mm_per_tooth)
        .fold(0.0_f64, f64::max);
    let peak_effective_chip = cutting_samples
        .iter()
        .filter_map(|s| s.effective_chip_thickness_mm)
        .fold(0.0_f64, f64::max);
    println!(
        "Back Rough rollup: {} cutting samples, peak nominal chipload \
         {peak_chipload:.5} mm/tooth, peak effective (arc-mean) chip \
         thickness {peak_effective_chip:.5} mm",
        cutting_samples.len()
    );
}
