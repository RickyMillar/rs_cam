//! TEMPORARY instrument of the seed-ring fix (2026-12-20). Copy it into
//! `crates/rs_cam_core/tests/`, run it, delete it. It is not a gate.
//! For each of the 7 scallop golden arms it writes the
//! tool tip and the drop-cutter tip height of every move target to
//! `$SEEDRING_SURFACE_DIR/<op>__<arm>.surface.tsv`, and it prints the count
//! of fed chords under the drop-cutter surface (`buried_fed_chords`).
//!
//! G-SEEDEDGE (option A) also moves the 5 `unified_finish` golden arms
//! (their bands are scallop regions with holes). The second test reads the
//! after move dumps of those arms from `$SEEDRING_MOVES_DIR`
//! (`unified_finish__<arm>.moves.tsv`) and writes the same surface rows
//! with the registry Unified Finish tool on the cap mesh.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stderr,
    reason = "temporary test instrument"
)]

mod common;

use std::fmt::Write as _;
use std::sync::atomic::AtomicBool;

use common::op_fixtures::{
    CaseSpec, Fixture, Frame, Prior, cap_model, case_session, run_prior, tool_for,
};
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::{
    BoundaryConfig, BoundaryContainment, BoundarySource, StockSource,
};
use rs_cam_core::compute::cutter::build_cutter;
use rs_cam_core::dressup::entry_audit::buried_fed_chords;
use rs_cam_core::dressup::{EntrySurfaceProbe, OffMeshEntry};
use rs_cam_core::ids::ModelId;
use rs_cam_core::mesh::SpatialIndex;
use rs_cam_core::selection::Selection;
use rs_cam_core::session::{AddModelArgs, Command, SetBoundaryConfigArgs};
use rs_cam_core::surface::dropcutter::point_drop_cutter;
use rs_cam_core::toolpath::MoveType;

const REGION_RECT: [f64; 4] = [-12.0, -10.0, 5.0, 9.0];

#[test]
fn seedring_scallop_arms_against_the_surface() {
    let dir = std::env::var("SEEDRING_SURFACE_DIR").expect("set SEEDRING_SURFACE_DIR");
    let model = cap_model();
    let mesh = model.mesh.clone().unwrap();
    let index = SpatialIndex::build_auto(&mesh);
    let cutter = build_cutter(&tool_for(OperationType::Scallop)).unwrap();
    let probe = EntrySurfaceProbe {
        mesh: &mesh,
        index: &index,
        cutter: &cutter,
        stock_to_leave: 0.0,
        off_mesh: OffMeshEntry::PlungeFallback,
        rest_stock: None,
    };
    // (arm, continuous flip, iso field, rest, regions)
    let arms = [
        ("fresh", false, false, false, false),
        ("rest", false, false, true, false),
        ("continuous_flipped", true, false, false, false),
        ("iso_field", false, true, false, false),
        ("iso_field_rest", false, true, true, false),
        ("regions", false, false, false, true),
        ("regions_rest", false, false, true, true),
    ];
    for (arm, flip, iso, rest, regions) in arms {
        let mut op = OperationConfig::new_default(OperationType::Scallop);
        let OperationConfig::Scallop(cfg) = &mut op else {
            unreachable!("scallop")
        };
        if flip {
            cfg.continuous = !cfg.continuous;
        }
        if iso {
            cfg.iso_field = true;
        }
        let tol = cfg.tolerance;
        let key = format!("scallop/{arm}");
        let (mut session, idx) = case_session(CaseSpec {
            name: &key,
            op,
            prior: if rest { Prior::RestPrior } else { Prior::None },
            stock_source: if rest {
                StockSource::FromRemainingStock
            } else {
                StockSource::Fresh
            },
            frame: Frame::TopUp,
            fixture: Fixture::Standard,
            tool: None,
        });
        if regions {
            let [x0, y0, x1, y1] = REGION_RECT;
            let m = common::session::polygon_model(
                vec![common::op_fixtures::rectangle(x0, y0, x1, y1)],
                "opgolden_regions",
            );
            let id = session
                .apply(Command::AddModel(AddModelArgs { model: Box::new(m) }))
                .unwrap()
                .created
                .unwrap();
            let _ = session
                .apply(Command::SetBoundaryConfig(SetBoundaryConfigArgs {
                    index: idx,
                    boundary: BoundaryConfig {
                        enabled: true,
                        source: BoundarySource::Selection {
                            selection: Selection::closed_shapes_of(ModelId::from_raw(id)),
                            holes: false,
                        },
                        containment: BoundaryContainment::Center,
                        offset: 0.0,
                    },
                }))
                .unwrap();
        }
        if rest {
            run_prior(&mut session);
        }
        let cancel = AtomicBool::new(false);
        let result = session.generate_toolpath(idx, &cancel).unwrap();
        let tp = result.toolpath();
        let mut out = String::from("idx\tx\ty\tz\tdrop_z\tfed\n");
        for (i, m) in tp.moves.iter().enumerate() {
            let cl = point_drop_cutter(m.target.x, m.target.y, &mesh, &index, &cutter);
            let fed = !matches!(m.move_type, MoveType::Rapid);
            let drop = if cl.contacted { cl.z } else { f64::NEG_INFINITY };
            writeln!(
                out,
                "{i}\t{:.6}\t{:.6}\t{:.6}\t{drop:.6}\t{}",
                m.target.x,
                m.target.y,
                m.target.z,
                u8::from(fed)
            )
            .unwrap();
        }
        std::fs::write(format!("{dir}/scallop__{arm}.surface.tsv"), out).unwrap();
        let strict = buried_fed_chords(tp, &probe, 0.05, 0.001, |_| true);
        let op_tol = buried_fed_chords(tp, &probe, 0.05, tol, |_| true);
        let worst = strict
            .iter()
            .map(|r| r.max_burial_mm)
            .fold(0.0_f64, f64::max);
        eprintln!(
            "{key}: {} moves; buried chords over 0.001 mm: {} (worst {worst:.4} mm); \
             over op tol {tol} mm: {}",
            tp.moves.len(),
            strict.len(),
            op_tol.len()
        );
    }
}

#[test]
fn seededge_unified_arms_against_the_surface() {
    let dir = std::env::var("SEEDRING_SURFACE_DIR").expect("set SEEDRING_SURFACE_DIR");
    let moves_dir = std::env::var("SEEDRING_MOVES_DIR").expect("set SEEDRING_MOVES_DIR");
    let model = cap_model();
    let mesh = model.mesh.clone().unwrap();
    let index = SpatialIndex::build_auto(&mesh);
    let cutter = build_cutter(&tool_for(OperationType::UnifiedFinish)).unwrap();
    for arm in ["claims", "claims_rest_clip", "fresh", "no_c2_no_hookup", "rest"] {
        let text =
            std::fs::read_to_string(format!("{moves_dir}/unified_finish__{arm}.moves.tsv"))
                .unwrap();
        let mut out = String::from("idx\tx\ty\tz\tdrop_z\tfed\n");
        for (i, line) in text.lines().skip(1).enumerate() {
            let f: Vec<&str> = line.split('\t').collect();
            let xyz: Vec<f64> = f[1]
                .trim_matches(|c| c == '[' || c == ']')
                .split(',')
                .map(|v| v.trim().parse().unwrap())
                .collect();
            let fed = !f[2].starts_with("Rapid");
            let cl = point_drop_cutter(xyz[0], xyz[1], &mesh, &index, &cutter);
            let drop = if cl.contacted { cl.z } else { f64::NEG_INFINITY };
            writeln!(
                out,
                "{i}\t{:.6}\t{:.6}\t{:.6}\t{drop:.6}\t{}",
                xyz[0],
                xyz[1],
                xyz[2],
                u8::from(fed)
            )
            .unwrap();
        }
        std::fs::write(format!("{dir}/unified_finish__{arm}.surface.tsv"), out).unwrap();
        eprintln!("unified_finish/{arm}: surface rows written");
    }
}
