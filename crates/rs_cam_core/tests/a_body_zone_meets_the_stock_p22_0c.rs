//! P22-0c-4 (`planning/feeds_contract_2026-11-03/phases/P22-0c-4.md`):
//! the contact kernel tests the shank, the holder and the shoe of the
//! mounted tool on the live stock.
//!
//! - A shank wider than the cutter meets the walls of a slot deeper than
//!   the flute (a fed `Shank` contact). A shank no wider than the cutter
//!   gives none in the same slot.
//! - A holder meets the unroughed stock around a deep pocket (a fed
//!   `Holder` contact).
//! - A plain end mill (shank no wider than the cutter) in a cleared pocket
//!   deeper than its flute gives no new finding. The same pocket with a
//!   shank 1 mm wider gives `Shank` contacts.
//! - A rapid whose shank passes through stock gives a rapid contact and a
//!   struck rapid (`project.rapid_collision`).
//! - Cut safety row 37: a core contact whose peak lies between two samples
//!   of the kernel is a finding, and one move and the same move in 0.1 mm
//!   parts read the same peak, for a descent and for a rising move.
//!
//! Red before P22-0c-4: the kernel gave no probe for these zones, so each
//! finding arm had no contact.
//!
//! `cargo test -p rs_cam_core -q --test a_body_zone_meets_the_stock_p22_0c`

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::compute::tool_config::{
    CentreCutting, NON_CENTRE_CUTTING_TOL_MM, NonCentreCuttingGeometry, ToolConfig, ToolFact,
    ToolId, ToolType,
};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::machine::head::HeadBand;
use rs_cam_core::stock::collision::{ContactMotion, NonCentreCuttingDescent};
use rs_cam_core::stock::contact::{ContactRule, WalkChecks, WalkFindings, ZoneProbe, zone_contact};
use rs_cam_core::stock::radial_profile::LUT_SAMPLES;
use rs_cam_core::tool::MillingCutter;
use rs_cam_core::tool::body::{ContactKind, Zone};
use rs_cam_core::toolpath::Toolpath;

const CELL_MM: f64 = 0.5;

/// A centre-cutting end mill of `diameter`, flute `flute`, shank `shank`
/// and stickout `stickout` (mm).
fn end_mill(diameter: f64, flute: f64, shank: f64, stickout: f64) -> ToolConfig {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.diameter = diameter;
    tool.set_cutting_length(ToolFact::Stated(flute));
    tool.set_shank_diameter(ToolFact::Stated(shank));
    tool.set_stickout(ToolFact::Stated(stickout));
    tool.set_flute_count(ToolFact::Stated(2));
    tool
}

/// One step of a hand-made toolpath.
#[derive(Clone, Copy)]
enum Step {
    Feed(P3),
    Rapid(P3),
}

/// A slot along X from `-half_len` to `half_len` at Y 0, cut in zigzag
/// layers from `first_z` down to `last_z` by `step` (mm), from a rapid
/// over the start.
fn slot(half_len: f64, first_z: f64, last_z: f64, step: f64, clear_z: f64) -> Vec<Step> {
    let mut steps = vec![
        Step::Rapid(P3::new(-half_len, 0.0, clear_z)),
        Step::Rapid(P3::new(-half_len, 0.0, first_z + step)),
    ];
    let mut z = first_z;
    let mut at_start = true;
    while z >= last_z - 1e-9 {
        let x_from = if at_start { -half_len } else { half_len };
        steps.push(Step::Feed(P3::new(x_from, 0.0, z)));
        steps.push(Step::Feed(P3::new(-x_from, 0.0, z)));
        at_start = !at_start;
        z -= step;
    }
    steps
}

/// The walk findings of `steps` over a fresh block `[-half, half]^2 x [0,
/// top]`, with the tool mounted with `bands` at its holder face.
fn walk(
    tool: &ToolConfig,
    bands: Vec<HeadBand>,
    half: f64,
    top: f64,
    steps: &[Step],
) -> WalkFindings {
    walk_with(tool, bands, half, top, steps, None)
}

/// [`walk`] under `rule` (`None`: the shipped rule).
fn walk_with(
    tool: &ToolConfig,
    bands: Vec<HeadBand>,
    half: f64,
    top: f64,
    steps: &[Step],
    rule: Option<ContactRule>,
) -> WalkFindings {
    let def = rs_cam_core::compute::cutter::build_cutter(tool).expect("a valid tool");
    // The stamp of the simulation: a core cuts no wood. On a tool with no
    // core it is the table of the cutter.
    let lut = rs_cam_core::tool::body::cut_table(&def, LUT_SAMPLES);
    let mut stock = TriDexelStock::from_bounds(
        &BoundingBox3 {
            min: P3::new(-half, -half, 0.0),
            max: P3::new(half, half, top),
        },
        CELL_MM,
    );
    let mut tp = Toolpath::new();
    for step in steps {
        match *step {
            Step::Feed(p) => tp.feed_to(p, 1000.0),
            Step::Rapid(p) => tp.rapid_to(p),
        }
    }
    let mounted = def.body().mounted(bands);
    let mut check = match rule {
        Some(rule) => WalkChecks::mounted_with_rule(&def, &mounted, rule),
        None => WalkChecks::mounted(&def, &mounted),
    };
    let never = || false;
    stock
        .simulate_toolpath_with_lut_metrics_rapid_checked(
            &tp,
            &lut,
            &def,
            def.radius(),
            StockCutDirection::FromTop,
            ToolpathId::from_raw(0),
            18_000,
            2,
            5000.0,
            0.25,
            None,
            &[],
            &[],
            true,
            &never,
            Some(&mut check),
        )
        .expect("the walk completes");
    check.into_findings()
}

fn zone_contacts(found: &WalkFindings, zone: ContactKind, motion: ContactMotion) -> usize {
    found
        .body
        .iter()
        .filter(|c| c.zone == zone && c.motion == motion)
        .count()
}

/// A 3 mm cutter with a 6 mm shank and a 6 mm flute cuts a slot 12 mm
/// deep in 1 mm layers. Below 6 mm the shank meets the slot walls the
/// cutter left; above it the shank is in air. A 3 mm shank gives none.
#[test]
fn a_shank_wider_than_the_cutter_meets_standing_wood() {
    let top = 20.0;
    let steps = slot(8.0, top - 1.0, top - 12.0, 1.0, top + 5.0);
    let found = walk(
        &end_mill(3.0, 6.0, 6.0, 30.0),
        Vec::new(),
        20.0,
        top,
        &steps,
    );
    let shank = zone_contacts(&found, ContactKind::Shank, ContactMotion::Fed);
    assert!(
        shank > 0,
        "the shank meets the slot walls: {:?}",
        found.body
    );
    for c in &found.body {
        assert!(
            c.position.z < top - 6.0 + 1e-6,
            "a contact only below the flute depth: {c:?}"
        );
        assert!(c.material_over_tip_mm > c.zone_bottom_mm, "{c:?}");
        assert_eq!(c.name, None, "a tool zone has no part name");
    }
    assert!(
        found.flute.is_empty(),
        "the flutes cut the slot floor 1 mm at a time: {:?}",
        found.flute
    );

    let plain = walk(
        &end_mill(3.0, 6.0, 3.0, 30.0),
        Vec::new(),
        20.0,
        top,
        &steps,
    );
    assert!(
        plain.body.is_empty(),
        "a shank no wider than the cutter gives no contact: {:?}",
        plain.body
    );
}

/// A 6 mm end mill (flute 25, stickout 30) in a 30 mm holder clears a
/// pocket 34 mm deep in 2 mm layers. Below 30 mm the holder face meets the
/// unroughed stock around the pocket.
#[test]
fn a_holder_meets_the_unroughed_stock_in_a_deep_pocket() {
    let top = 40.0;
    let steps = slot(5.0, top - 2.0, top - 34.0, 2.0, top + 5.0);
    let tool = end_mill(6.0, 25.0, 6.0, 30.0);
    let found = walk(
        &tool,
        vec![HeadBand::holder_at_face(30.0, 30.0)],
        30.0,
        top,
        &steps,
    );
    let holder = zone_contacts(&found, ContactKind::Holder, ContactMotion::Fed);
    assert!(holder > 0, "the holder meets the stock: {:?}", found.body);
    for c in found.body.iter().filter(|c| c.zone == ContactKind::Holder) {
        assert!(c.position.z < top - 30.0 + 1e-6, "{c:?}");
        assert_eq!(c.name.as_deref(), Some("Holder"));
        assert!((c.zone_bottom_mm - 30.0).abs() < 1e-9, "{c:?}");
    }
    assert_eq!(
        zone_contacts(&found, ContactKind::Shank, ContactMotion::Fed),
        0,
        "the shank is no wider than the cutter (shadow rule)"
    );
    assert!(found.flute.is_empty(), "{:?}", found.flute);

    // The same pocket with no holder band: no contact at all.
    let bare = walk(&tool, Vec::new(), 30.0, top, &steps);
    assert!(bare.body.is_empty(), "{:?}", bare.body);
}

/// A plain end mill (6 mm, shank 6 mm, flute 25, stickout 45) clears a
/// pocket 34 mm deep, deeper than its flute. No new finding: no body
/// contact, no flute contact, no struck rapid. The same pocket with a
/// 7 mm shank gives `Shank` contacts (the arm can fail).
#[test]
fn a_plain_end_mill_in_a_cleared_pocket_gives_no_new_finding() {
    let top = 40.0;
    let steps = slot(5.0, top - 2.0, top - 34.0, 2.0, top + 5.0);
    let found = walk(
        &end_mill(6.0, 25.0, 6.0, 45.0),
        Vec::new(),
        30.0,
        top,
        &steps,
    );
    assert!(found.body.is_empty(), "{:?}", found.body);
    assert!(found.flute.is_empty(), "{:?}", found.flute);
    assert!(found.rapids.is_empty(), "{:?}", found.rapids);

    let wide = walk(
        &end_mill(6.0, 25.0, 7.0, 45.0),
        Vec::new(),
        30.0,
        top,
        &steps,
    );
    assert!(
        zone_contacts(&wide, ContactKind::Shank, ContactMotion::Fed) > 0,
        "a shank 1 mm wider than the cutter meets the pocket walls"
    );
}

/// After the 12 mm slot of the first test, a rapid goes down into the slot
/// and along it, 0.5 mm over its floor. The cutter envelope is in the cut
/// slot; the 6 mm shank meets the walls above the flute.
#[test]
fn a_rapid_whose_shank_passes_through_stock_gives_a_finding() {
    let top = 20.0;
    let floor = top - 10.0;
    let mut steps = slot(8.0, top - 1.0, floor, 1.0, top + 5.0);
    let last = match steps.last() {
        Some(Step::Feed(p) | Step::Rapid(p)) => *p,
        None => unreachable!("the slot has steps"),
    };
    steps.push(Step::Rapid(P3::new(last.x, 0.0, top + 5.0)));
    steps.push(Step::Rapid(P3::new(-6.0, 0.0, top + 5.0)));
    steps.push(Step::Rapid(P3::new(-6.0, 0.0, floor + 0.5)));
    steps.push(Step::Rapid(P3::new(6.0, 0.0, floor + 0.5)));
    let rapid_moves = steps.len() - 2..steps.len();

    let found = walk(
        &end_mill(3.0, 6.0, 6.0, 30.0),
        Vec::new(),
        20.0,
        top,
        &steps,
    );
    let rapid_shank: Vec<_> = found
        .body
        .iter()
        .filter(|c| c.zone == ContactKind::Shank && c.motion == ContactMotion::Rapid)
        .collect();
    assert!(
        !rapid_shank.is_empty(),
        "the shank of the rapid meets the slot walls: {:?}",
        found.body
    );
    for c in &rapid_shank {
        assert!(rapid_moves.contains(&c.move_index), "{c:?}");
        assert!(
            found.rapids.iter().any(|r| r.move_index == c.move_index),
            "a rapid contact is a struck rapid: {:?}",
            found.rapids
        );
    }
    // The rapid straight up out of the slot is exempt.
    let up = steps.len() - 4;
    assert!(
        !found.body.iter().any(|c| c.move_index == up),
        "{:?}",
        found.body
    );
}

/// Ruling Q2, the case the in-move rule exists for. A pocket is cleared
/// to Z10 for X >= -2 in a 20 mm block; a 6 mm cutter with a 6 mm flute
/// then ramps in one move from (-8, 0, 15) over uncut wood down to
/// (20, 0, 10.5) over the pocket. The flutes cut the uncut wood behind the
/// tip on the way down (each column came under the cutter while the tip
/// was at most 6 mm under its top). The pre-move rule reads that wood as
/// standing and reports the flute top; the in-move rule reads the cut and
/// reports nothing. The shipped rule is the pre-move rule (the fixture
/// count found no case; `stock::contact::SHIPPED_RULE`).
#[test]
fn the_in_move_rule_removes_a_ramps_own_cut_q2() {
    let top = 20.0;
    let mut steps = vec![Step::Rapid(P3::new(1.0, -6.0, top + 5.0))];
    let mut z = top - 2.0;
    while z >= 10.0 - 1e-9 {
        let mut y = -6.0;
        let mut forward = true;
        while y <= 6.0 + 1e-9 {
            let (a, b) = if forward { (1.0, 25.0) } else { (25.0, 1.0) };
            steps.push(Step::Feed(P3::new(a, y, z)));
            steps.push(Step::Feed(P3::new(b, y, z)));
            forward = !forward;
            y += 2.0;
        }
        steps.push(Step::Rapid(P3::new(1.0, -6.0, z)));
        z -= 2.0;
    }
    steps.push(Step::Rapid(P3::new(1.0, -6.0, top + 5.0)));
    steps.push(Step::Rapid(P3::new(-8.0, 0.0, top + 5.0)));
    steps.push(Step::Feed(P3::new(-8.0, 0.0, 15.0)));
    steps.push(Step::Feed(P3::new(20.0, 0.0, 10.5)));
    // `steps` holds the first rapid as move 0, so its last index is the
    // ramp's move index.
    let ramp = steps.len() - 1;

    let tool = end_mill(6.0, 6.0, 6.0, 30.0);
    let pre = walk_with(
        &tool,
        Vec::new(),
        30.0,
        top,
        &steps,
        Some(ContactRule::PreMove),
    );
    assert!(
        pre.flute.iter().any(|f| f.move_index == ramp),
        "the pre-move rule reads the cut wood as standing: {:?}",
        pre.flute
    );
    let inm = walk_with(
        &tool,
        Vec::new(),
        30.0,
        top,
        &steps,
        Some(ContactRule::InMove),
    );
    assert!(
        inm.flute.is_empty(),
        "the in-move rule reads the ramp's own cut: {:?}",
        inm.flute
    );
    // The other moves give the same answer under both rules.
    let others = |f: &WalkFindings| {
        f.flute
            .iter()
            .filter(|x| x.move_index != ramp)
            .map(|x| x.move_index)
            .collect::<Vec<_>>()
    };
    assert_eq!(others(&pre), others(&inm));
    assert!(pre.body.is_empty() && inm.body.is_empty());
}

/// The core diameter and the blade protrusion (mm) of the row 37 tool, an
/// 18 mm bit (the tool of `a_split_descent_strikes_like_one_move_g_simcore`).
const CORE_MM: f64 = 8.0;
const PROTRUSION_MM: f64 = 1.0;

/// The slack (mm) between two reads of one peak: two `f32` spacings of a
/// top of 20 mm (`2 x 20 x f32::EPSILON`), the float slack of the kernel.
const PEAK_SLACK_MM: f64 = 2.0 * 20.0 * f32::EPSILON as f64;

fn core_tool() -> ToolConfig {
    let mut tool = end_mill(18.0, 30.0, 12.0, 45.0);
    tool.set_centre_cutting(ToolFact::Stated(CentreCutting::No(
        NonCentreCuttingGeometry {
            centre_core_diameter_mm: CORE_MM,
            blade_protrusion_mm: PROTRUSION_MM,
        },
    )));
    tool
}

/// The end of each of `parts` equal moves from `start` along +X by `travel`
/// mm at `slope` (up is positive).
fn part_ends(start: P3, travel: f64, slope: f64, parts: usize) -> Vec<P3> {
    (1..=parts)
        .map(|k| {
            let along = travel * k as f64 / parts as f64;
            P3::new(start.x + along, start.y, start.z + slope * along)
        })
        .collect()
}

/// The core contacts of the feed of [`part_ends`] over a fresh block of top
/// `top`. A rapid sets the tip at `start`, so only the feed can give a
/// contact.
fn core_contacts(
    start: P3,
    travel: f64,
    slope: f64,
    parts: usize,
    top: f64,
) -> Vec<NonCentreCuttingDescent> {
    let mut steps = vec![
        Step::Rapid(P3::new(start.x, start.y, top + 5.0)),
        Step::Rapid(start),
    ];
    steps.extend(
        part_ends(start, travel, slope, parts)
            .into_iter()
            .map(Step::Feed),
    );
    walk(&core_tool(), Vec::new(), 30.0, top, &steps).core
}

/// The highest contact that the kernel reads on the feed of [`part_ends`]
/// (mm over the tip), or `None`. The wood ends at X 4: no column is ahead of
/// the core at the start, so no blade cuts one of them before the core. Each
/// part thus reads the same stock as the one move. (In the walk the stamp of
/// each part cuts a cell as soon as its first sub-sample meets the blade, so
/// the wood of a split walk is a little lower.)
fn kernel_peak(start: P3, travel: f64, slope: f64, parts: usize, top: f64) -> Option<f64> {
    let def = rs_cam_core::compute::cutter::build_cutter(&core_tool()).expect("a valid tool");
    let zones = rs_cam_core::tool::body::body_of(&def).zones();
    let probe = zones
        .iter()
        .find_map(|zone| match zone {
            Zone::Contact(contact) if contact.kind == ContactKind::Core => {
                ZoneProbe::of(contact, &def, ContactRule::PreMove, ContactMotion::Fed)
            }
            Zone::Contact(_) | Zone::Cutting(_) => None,
        })
        .expect("a core probe");
    let stock = TriDexelStock::from_bounds(
        &BoundingBox3 {
            min: P3::new(-30.0, -30.0, 0.0),
            max: P3::new(4.0, 30.0, top),
        },
        CELL_MM,
    );
    let mut from = start;
    let mut best: Option<f64> = None;
    for to in part_ends(start, travel, slope, parts) {
        if let Some((over, _)) = zone_contact(&probe, &stock, from, to) {
            best = Some(best.map_or(over, |b| b.max(over)));
        }
        from = to;
    }
    best
}

/// The highest contact of `hits` (mm over the tip).
fn peak(hits: &[NonCentreCuttingDescent]) -> f64 {
    hits.iter()
        .map(|hit| hit.material_over_tip_mm)
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Row 37, the descent. The kernel reads the tip each 1 mm. The feed starts
/// at X 0.2, so the samples are at X `k + 0.2`. The columns are at multiples
/// of 0.5 mm, so a column on the centre line leaves the 4 mm core at a
/// multiple of 0.5 mm. The highest column at a sample leaves 0.3 mm later:
/// it stands `7.7 x slope` over the tip there, and `8 x slope` when it
/// leaves. At a slope of 0.13 that is 1.001 mm and 1.04 mm; the limit with
/// its slack is 1.02 mm.
#[test]
fn a_core_peak_between_two_samples_of_a_descent_is_a_finding_row37() {
    let (top, slope, travel) = (20.0, -0.13, 14.0);
    let at_sample = (CORE_MM - 0.3) * -slope;
    let at_peak = CORE_MM * -slope;
    let limit = PROTRUSION_MM + NON_CENTRE_CUTTING_TOL_MM;
    assert!(at_sample < limit && limit < at_peak, "the fixture");

    let start = P3::new(0.2, 0.0, top);
    let one = core_contacts(start, travel, slope, 1, top);
    assert_eq!(one.len(), 1, "one move, one contact: {one:?}");
    assert!(
        (peak(&one) - at_peak).abs() < PEAK_SLACK_MM,
        "the peak is {at_peak} mm: {one:?}"
    );
    // The record names the place of the peak: a column leaves there.
    for hit in &one {
        let column = (hit.position.x - CORE_MM / 2.0) / CELL_MM;
        assert!((column - column.round()).abs() < 1e-6, "{hit:?}");
        let z = top + slope * (hit.position.x - start.x);
        assert!((hit.position.z - z).abs() < 1e-9, "{hit:?}");
    }
    let split = core_contacts(start, travel, slope, 140, top);
    assert!(!split.is_empty(), "0.1 mm parts give the finding too");

    // From X 0.7 the wood at X 4 leaves the core at X 8, 7.3 mm from the
    // start: in the first half of a step, so a disc of the core radius at
    // the middle of the step does not hold it. The sample before it reads
    // 7.0 x 0.145 = 1.015 mm, under the 1.02 mm limit.
    let start = P3::new(0.7, 0.0, top);
    let slope = -0.145;
    let expected = 7.3 * -slope;
    let one = kernel_peak(start, 8.0, slope, 1, top).expect("one move strikes");
    let split = kernel_peak(start, 8.0, slope, 80, top).expect("the parts strike");
    assert!((one - expected).abs() < 1e-9, "{one}, not {expected}");
    assert!((split - one).abs() < 1e-9, "one {one}, split {split}");
}

/// Row 37, the rising move. The tip starts 1.05 mm in the wood and goes up
/// at a slope of 0.1. The core pushes most at the start; one sample later
/// (1 mm) the contact is 0.95 mm, under the limit.
#[test]
fn a_core_peak_before_the_first_sample_of_a_rise_is_a_finding_row37() {
    let (top, slope, travel) = (20.0, 0.1, 3.0);
    let at_peak = 1.05;
    let limit = PROTRUSION_MM + NON_CENTRE_CUTTING_TOL_MM;
    assert!(at_peak - slope < limit && limit < at_peak, "the fixture");

    let start = P3::new(0.2, 0.0, top - at_peak);
    let one = core_contacts(start, travel, slope, 1, top);
    assert_eq!(one.len(), 1, "one move, one contact: {one:?}");
    assert!((peak(&one) - at_peak).abs() < PEAK_SLACK_MM, "{one:?}");
    for hit in &one {
        assert_eq!(hit.position, start, "the peak is at the start");
    }
    let split = core_contacts(start, travel, slope, 30, top);
    assert!(!split.is_empty(), "0.1 mm parts give the finding too");

    let one = kernel_peak(start, travel, slope, 1, top).expect("one move strikes");
    let split = kernel_peak(start, travel, slope, 30, top).expect("the parts strike");
    assert!((one - at_peak).abs() < 1e-9, "{one}, not {at_peak}");
    assert!((split - one).abs() < 1e-9, "one {one}, split {split}");
}
