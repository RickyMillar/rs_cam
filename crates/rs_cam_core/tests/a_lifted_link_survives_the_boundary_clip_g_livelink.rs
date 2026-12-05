//! G-LIVELINK Part A — a lifted link between two islands survives the
//! boundary clip.
//!
//! # The defect
//!
//! The link kernel (`finish::surface_link`) lets a LIFTED link leave the
//! op's territory (`airborne_links_may_leave_territory: true`): the link
//! clears its ceiling along the whole hop, so it cuts nothing. The
//! boundary clip after the dressups (`geometry::boundary::clip_walk`, the
//! straight fed arm) clipped every fed move alike. It cut each such link
//! at the region edge and put a retract to the safe plane, a rapid and a
//! plunge in its place. On a real job (R1 ball, rest scallop over thin tier
//! regions) the kernel accepted 10 820 links and the G-code had 6 085
//! retracts.
//!
//! # The fixture
//!
//! The G-OPGOLDEN mesh fixture (`common::op_fixtures`): a spherical cap on
//! a 30 mm plate, a default 3D Rough as the prior (it leaves stock on every
//! cell). The case op is a Scallop on `FromRemainingStock` with a
//! 40 mm hookup and lead arcs off (as on the job), inside a `Selection`
//! boundary of two islands with a gap from x = -8 to x = 8.
//!
//! # The claims
//!
//! 1. Population: a fed `Linking` move stands over the gap.
//! 2. No rapid travels over the gap (no retract between the islands).
//! 3. Every cutting move ends inside an island.
//!
//! Red proof, measured 2026-11-27 with the exemption switched off: the
//! claim 1 assertion failed. A stage dump of the same run showed the clip
//! cut the traverse at x = -8 (retract to z = 13), rapided over the gap
//! and plunged at x = 8.
//!
//! ```text
//! cargo test -p rs_cam_core -q --test a_lifted_link_survives_the_boundary_clip_g_livelink
//! ```

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::op_fixtures::{CaseSpec, Fixture, Frame, Prior, case_session, simulate};
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::{
    BoundaryConfig, BoundaryContainment, BoundarySource, StockSource,
};
use rs_cam_core::geo::P3;
use rs_cam_core::ids::ModelId;
use rs_cam_core::selection::Selection;
use rs_cam_core::session::{
    AddModelArgs, Command, ProjectSession, SetBoundaryConfigArgs, SetDressupConfigArgs,
};
use rs_cam_core::toolpath::{MoveIntent, MoveType, Toolpath};

/// Island A `[x0, y0, x1, y1]` (mm).
const ISLAND_A: [f64; 4] = [-14.0, 9.0, -8.0, 14.0];
/// Island B `[x0, y0, x1, y1]` (mm). The gap is `-8 < x < 8`.
const ISLAND_B: [f64; 4] = [8.0, 9.0, 14.0, 14.0];
/// The half width (mm) of the gap between the islands.
const GAP_HALF_MM: f64 = 8.0;
/// The float noise (mm) of a position.
const EPS_MM: f64 = 1e-6;

fn scallop() -> OperationConfig {
    let mut op = rs_cam_core::compute::fixture_values::fixture_op(OperationType::Scallop);
    let OperationConfig::Scallop(cfg) = &mut op else {
        unreachable!("a Scallop config")
    };
    // Over the gap, so the junction between the islands is a candidate.
    cfg.intra_pass_hookup_mm = 40.0;
    op
}

fn add_two_islands(session: &mut ProjectSession, index: usize) {
    let r = |b: [f64; 4]| common::op_fixtures::rectangle(b[0], b[1], b[2], b[3]);
    let model = common::session::polygon_model(vec![r(ISLAND_A), r(ISLAND_B)], "two_islands");
    let model_id = session
        .apply(Command::AddModel(AddModelArgs {
            model: Box::new(model),
        }))
        .expect("add the islands")
        .created
        .expect("the add reports the model id");
    let _ = session
        .apply(Command::SetBoundaryConfig(SetBoundaryConfigArgs {
            index,
            boundary: BoundaryConfig {
                enabled: true,
                source: BoundarySource::Selection {
                    selection: Selection::closed_shapes_of(ModelId::from_raw(model_id)),
                    holes: false,
                },
                containment: BoundaryContainment::Center,
                offset: 0.0,
            },
        }))
        .expect("set the boundary");
}

/// The case op through the session door: generate the prior, simulate,
/// generate the op (dressups, boundary clip, entry split).
fn two_island_scallop() -> Toolpath {
    let cancel = AtomicBool::new(false);
    let (mut session, index) = case_session(CaseSpec {
        name: "two_island_scallop",
        op: scallop(),
        prior: Prior::RestPrior,
        stock_source: StockSource::FromRemainingStock,
        frame: Frame::TopUp,
        fixture: Fixture::Standard,
        tool: None,
    });
    add_two_islands(&mut session, index);
    // Lead arcs off, as on the job of the evidence.
    let mut dressups = session.toolpath_configs()[index].dressups.clone();
    dressups.lead_in_out = None;
    let _ = session
        .apply(Command::SetDressupConfig(SetDressupConfigArgs {
            index,
            dressups: Box::new(dressups),
        }))
        .expect("set the dressups");
    for p in 0..index {
        let _ = session
            .generate_toolpath(p, &cancel)
            .expect("the prior op generates");
    }
    simulate(&mut session);
    session
        .generate_toolpath(index, &cancel)
        .expect("the op generates")
        .toolpath()
        .clone()
}

fn in_gap(p: P3) -> bool {
    p.x.abs() < GAP_HALF_MM - EPS_MM
}

fn in_island(p: P3) -> bool {
    [ISLAND_A, ISLAND_B].iter().any(|b| {
        p.x >= b[0] - EPS_MM && p.x <= b[2] + EPS_MM && p.y >= b[1] - EPS_MM && p.y <= b[3] + EPS_MM
    })
}

#[test]
fn a_lifted_link_between_two_islands_survives_the_boundary_clip() {
    let tp = two_island_scallop();

    // Claim 1: population.
    let links_over_gap = tp
        .moves
        .iter()
        .filter(|m| {
            m.move_type != MoveType::Rapid && m.intent == MoveIntent::Linking && in_gap(m.target)
        })
        .count();
    assert!(
        links_over_gap > 0,
        "no fed link stands over the gap, so the lifted link between the islands did not \
         survive (or the fixture made none): {} moves",
        tp.moves.len()
    );

    // Claim 2: no rapid over the gap.
    let mut prev: Option<P3> = None;
    let mut rapids_over_gap = Vec::new();
    for m in &tp.moves {
        if m.move_type == MoveType::Rapid
            && let Some(a) = prev
        {
            let b = m.target;
            let crosses = (a.x < 0.0) != (b.x < 0.0);
            if in_gap(b) || in_gap(a) || crosses {
                rapids_over_gap.push((a, b, m.intent));
            }
        }
        prev = Some(m.target);
    }
    assert!(
        rapids_over_gap.is_empty(),
        "{} rapids travel between the islands (a retract in place of the lifted link); first \
         {:?}",
        rapids_over_gap.len(),
        rapids_over_gap.first()
    );

    // Claim 3: every cutting move ends inside an island.
    let cuts: Vec<P3> = tp
        .moves
        .iter()
        .filter(|m| m.intent == MoveIntent::FinishingCut)
        .map(|m| m.target)
        .collect();
    assert!(!cuts.is_empty(), "the op made no cut");
    let outside: Vec<&P3> = cuts.iter().filter(|p| !in_island(**p)).collect();
    assert!(
        outside.is_empty(),
        "{} cuts end outside the islands; first {:?}",
        outside.len(),
        outside.first()
    );
}
