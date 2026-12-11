//! G-RESOLUTION (operator ruling 2026-11-25): a check that cannot measure a
//! feature at the simulation cell says so on its row, in the one text shape
//! of `limits::resolution`, and the note changes no state.
//!
//! The claims:
//!
//! 1. Each body row of a gate that reads the engagement arc (chip, power,
//!    deflection, depth, rubbing) carries the engaged-width note text.
//! 2. The depth row also carries the engaged-depth note text.
//! 3. No row of another group carries a note of the body group.
//! 4. The notes move no check state, no tone and no face: the rows with
//!    and without the notes are equal except for the detail.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::ids::ToolpathId;
use rs_cam_core::limits::resolution::{GroupResolution, Measure, depth_note, width_note};
use rs_cam_core::limits::{CheckRow, CutGroup, LimitId, Subject, rows_of_verdict};
use rs_cam_core::tool::VBitEndmill;
use rs_cam_core::tool_load::UnmodeledReason;
use rs_cam_core::tool_load::verdict::{
    ChiploadVerdict, DeflectionVerdict, DepthVerdict, GroupVerdicts, PowerVerdict,
    ToolpathLoadVerdict,
};

const CELL_MM: f64 = 0.2;

fn verdict(resolution: GroupResolution) -> ToolpathLoadVerdict {
    let mut groups = GroupVerdicts::headline_only_for_tests(CutGroup::Body);
    groups.resolution = rs_cam_core::limits::ByGroup::from_fn(|g| {
        if g == CutGroup::Body {
            resolution
        } else {
            GroupResolution::default()
        }
    });
    ToolpathLoadVerdict {
        toolpath_id: ToolpathId::from_raw(0),
        groups,
        chipload: ChiploadVerdict::Unmodeled {
            reason: UnmodeledReason::NoVendorData,
        },
        power: PowerVerdict::Unmodeled {
            reason: UnmodeledReason::SimulationRequired,
        },
        deflection: DeflectionVerdict::Unmodeled {
            reason: UnmodeledReason::SimulationRequired,
        },
        depth: DepthVerdict::Unmodeled {
            reason: UnmodeledReason::SimulationRequired,
        },
        drill_gates: None,
        modulation_summary: None,
        feed_explanation: None,
        kinematic_utilization: None,
        material_split: None,
        cut_force: None,
        rubbing: rs_cam_core::tool_load::rubbing::RubbingVerdict::Unmodeled {
            reason: UnmodeledReason::SimulationRequired,
        },
        vendor_depth: rs_cam_core::tool_load::vendor_depth::VendorDepthVerdict::Unmodeled {
            reason: rs_cam_core::tool_load::UnmodeledReason::SimulationRequired,
        },
    }
}

fn group_of(row: &CheckRow) -> Option<CutGroup> {
    match row.subject() {
        Subject::Group { group, .. } => Some(*group),
        Subject::Planned { .. }
        | Subject::StatedCut { .. }
        | Subject::Stated
        | Subject::MeasuredPoint
        | Subject::Rpm => None,
    }
}

#[test]
fn a_measure_below_the_cell_says_so_on_its_row_and_moves_no_state() {
    let vbit = VBitEndmill::new(3.175, 20.0, 0.0, 12.0).expect("a valid V-bit");
    let width = width_note(Measure::EngagementWidth, [0.5, 3.0], Some(CELL_MM))
        .expect("a 0.5 mm width is below the 0.2 mm cell's resolving power");
    let depth = depth_note(&vbit, Some(CELL_MM)).expect("a pointed 20 degree V");
    let width_text = width.text();
    let depth_text = depth.text();
    let with = rows_of_verdict(&verdict(GroupResolution {
        width: Some(width),
        depth: Some(depth),
    }));
    let without = rows_of_verdict(&verdict(GroupResolution::default()));
    assert_eq!(with.len(), without.len(), "the notes add no row");

    let arc_limits = [
        LimitId::ChipMax,
        LimitId::ChipMin,
        LimitId::SpindlePower,
        LimitId::ToolDeflection,
        LimitId::ForceBudget,
        LimitId::RubbingFloor,
    ];
    let mut seen = Vec::new();
    for (a, b) in with.iter().zip(without.iter()) {
        // Claim 4.
        assert_eq!(
            a.check(),
            b.check(),
            "{}: the note moved the check",
            a.face()
        );
        assert_eq!(a.tone(), b.tone(), "{}: the note moved the tone", a.face());
        assert_eq!(a.face(), b.face(), "the note moved the face");
        assert_eq!(
            a.caveats(),
            b.caveats(),
            "{}: the note moved a caveat",
            a.face()
        );
        let limit = a.check().limit;
        let body = group_of(a) == Some(CutGroup::Body);
        let has_width = a.detail().contains(&width_text);
        let has_depth = a.detail().contains(&depth_text);
        if body && arc_limits.contains(&limit) {
            // Claims 1 and 2.
            assert!(has_width, "{}: no width note: {}", a.face(), a.detail());
            assert_eq!(
                has_depth,
                limit == LimitId::ForceBudget,
                "{}: the depth note belongs to the depth row only: {}",
                a.face(),
                a.detail()
            );
            seen.push(limit);
        } else {
            // Claim 3.
            assert!(
                !has_width && !has_depth,
                "{}: a note off its row: {}",
                a.face(),
                a.detail()
            );
        }
    }
    // Non-vacuity: every gate row of the body group was seen.
    for limit in [
        LimitId::SpindlePower,
        LimitId::ToolDeflection,
        LimitId::ForceBudget,
        LimitId::RubbingFloor,
    ] {
        assert!(seen.contains(&limit), "no body row of {limit:?}");
    }
}
