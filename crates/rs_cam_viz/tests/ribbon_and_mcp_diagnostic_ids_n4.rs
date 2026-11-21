//! N4 sentry: the inspector ribbon and the MCP route must report one
//! diagnostic id set for the same toolpath.
//!
//! The GUI ribbon calls `collect_diagnostics`
//! (`ui/properties/mod.rs` → `ui/properties/operations/mod.rs`). MCP
//! `get_toolpath_diagnostics` calls
//! `ProjectSession::diagnose_toolpath_with_trace`. An operator and an
//! agent must read the same findings.
//!
//! # What N4 found
//!
//! The two routes built their heights snapshot from different sources.
//! The ribbon resolves the toolpath's own `HeightsConfig`. The core
//! route called `ResolvedHeights::from_context`, which PROJECTS the
//! stock top and the safe Z into the five slots and drops every pin.
//! Three `heights_checks` predicates therefore could not fire at all on
//! the MCP route:
//!
//! * `geom.bottom_above_top_z`,
//! * `geom.feed_z_below_top_z`,
//! * `geom.clearance_z_below_retract_z`.
//!
//! A fourth, `geom.retract_z_below_feed_z`, fired only on a bad safe Z.
//! And `geom.depth_beyond_stock` missed a Top Z pinned below the stock
//! top. The GUI raised that caution; the MCP route stayed silent.
//!
//! The test the repo carried before N4
//! (`gui_and_mcp_diagnostic_ids_match`) could not see this. Both of its
//! arms called `diagnose_toolpath_inputs` with one input set, so the
//! assertion could not fail. This file calls the real ribbon function
//! instead.
//!
//! # N9 runtime-red extension
//!
//! N9 adds precondition and dangling-model fixtures for the former context
//! asymmetry. The ribbon arm calls `toolpath_panel_snapshot`, the same owned
//! entry + context assembly helper used by the production `draw` caller, and
//! the GUI collector requires both contexts. These arms therefore fail if
//! production assembly drops either context instead of merely proving that
//! the collector accepts manually built inputs.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use rs_cam_core::ToolpathId;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{HeightMode, HeightReference, HeightsConfig, ReferenceOffset};
use rs_cam_core::compute::stock_config::StockConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::diagnostics::Diagnostic;
use rs_cam_core::diagnostics::ids::{
    GEOM_BOTTOM_ABOVE_TOP_Z, GEOM_CLEARANCE_Z_BELOW_RETRACT_Z, GEOM_DEPTH_BEYOND_STOCK,
    GEOM_FEED_Z_BELOW_TOP_Z, GEOM_RETRACT_Z_BELOW_FEED_Z,
};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    AddToolpathArgs, Command, LoadedModel, ProjectSession, ProjectSessionBuilder, ToolpathConfig,
};
use rs_cam_viz::state::job::{ModelKind, ModelUnits};
use rs_cam_viz::state::runtime::GuiState;
use rs_cam_viz::ui::properties::{collect_diagnostics, toolpath_panel_snapshot};

const TOOL: usize = 1;
const MODEL_2D: usize = 4;
/// A drawing with one point: the item the drill pick names (P2.3c).
const MODEL_HOLE: usize = 5;
/// The point of [`MODEL_HOLE`].
const HOLE: [f64; 2] = [1.0, 2.0];
const STOCK_THICKNESS_MM: f64 = 18.0;

/// The four height ids the projection could not raise.
const HEIGHT_IDS: &[&str] = &[
    GEOM_BOTTOM_ABOVE_TOP_Z,
    GEOM_FEED_Z_BELOW_TOP_Z,
    GEOM_RETRACT_Z_BELOW_FEED_Z,
    GEOM_CLEARANCE_Z_BELOW_RETRACT_Z,
];

// ── fixture ─────────────────────────────────────────────────────────────

fn polygon_model(id: usize) -> LoadedModel {
    LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(id),
        path: PathBuf::from(format!("model_{id}.svg")),
        name: format!("2D {id}"),
        kind: Some(ModelKind::Svg),
        mesh: None,
        items: Arc::new(rs_cam_core::selection::ItemSet::from_polygons(vec![
            Polygon2::rectangle(-10.0, -10.0, 10.0, 10.0),
        ])),
        enriched_mesh: None,
        units: Some(ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    }
}

/// [`polygon_model`] with one point at [`HOLE`] after the rectangle.
fn hole_model(id: usize) -> LoadedModel {
    use rs_cam_core::selection::{Item, ItemSet, Shape, SourceRef};
    let mut model = polygon_model(id);
    let mut items: Vec<Item> = model.items.iter().cloned().collect();
    items.push(
        Item::new(
            SourceRef::ToolpathModel,
            None,
            Shape::Point(rs_cam_core::geo::P2::new(HOLE[0], HOLE[1])),
        )
        .expect("a point is a valid item"),
    );
    model.items = Arc::new(ItemSet::new(items));
    model
}

fn toolpath(
    name: &str,
    model_id: usize,
    op: OperationConfig,
    heights: HeightsConfig,
) -> ToolpathConfig {
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0), // assigned by session.add_toolpath
        name: name.to_owned(),
        enabled: true,
        operation: op,
        dressups: Default::default(),
        heights,
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(TOOL)),
        model_id: rs_cam_core::ids::ModelId::from_raw(model_id),
        pre_gcode: None,
        post_gcode: None,
        boundary: Default::default(),
        boundary_inherit: true,
        stock_source: Default::default(),
        coolant: Default::default(),
        debug_options: Default::default(),
        feeds_provenance: Default::default(),
        rest_analysis: Default::default(),
        planner_origin: None,
    }
}

fn pocket(depth: f64) -> OperationConfig {
    let mut op = OperationConfig::Pocket(Default::default());
    if let OperationConfig::Pocket(cfg) = &mut op {
        cfg.floor = rs_cam_core::compute::floor::Floor::top(depth);
    }
    op
}

fn pinned(reference: HeightReference, offset: f64) -> HeightMode {
    HeightMode::FromReference(ReferenceOffset { reference, offset })
}

/// One tool, one 2D model, an 18 mm board, one setup.
fn session() -> ProjectSession {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(TOOL), ToolType::EndMill);
    tool.diameter = 6.0;
    let stock = StockConfig {
        z: Some(STOCK_THICKNESS_MM),
        auto_from_model: false,
        ..StockConfig::default()
    };
    ProjectSessionBuilder::new()
        .tool(tool)
        .model(polygon_model(MODEL_2D))
        .model(hole_model(MODEL_HOLE))
        .stock(stock)
        .build()
}

/// Add one operation and return its index.
fn add_operation(session: &mut ProjectSession, config: ToolpathConfig) -> usize {
    session
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(config),
        }))
        .expect("the session accepts the operation")
        .created
        .expect("the AddToolpath row reports the new toolpath index")
}

/// Add one Pocket and return its index.
fn add_pocket(session: &mut ProjectSession, depth: f64, heights: HeightsConfig) -> usize {
    add_operation(
        session,
        toolpath("Pocket", MODEL_2D, pocket(depth), heights),
    )
}

/// A drill with no hole source. The model has no point and no circle, so
/// the selection refuses (`Empty`) and so does the precondition check.
fn drill_without_holes() -> OperationConfig {
    OperationConfig::Drill(Default::default())
}

/// A drill with one picked hole: the point of [`MODEL_HOLE`]. The pick is a
/// hole source.
fn drill_with_a_pick() -> OperationConfig {
    use rs_cam_core::selection::{ItemKind, MatchKey, Selection, SourceRef};
    let mut op = OperationConfig::Drill(Default::default());
    if let OperationConfig::Drill(cfg) = &mut op {
        cfg.selection = Selection::from_picks(vec![MatchKey {
            source: SourceRef::ToolpathModel,
            kind: ItemKind::Point,
            layer: None,
            anchor: HOLE,
            measure: 0.0,
            brep: None,
            z: None,
        }]);
    }
    op
}

// ── the two surfaces ────────────────────────────────────────────────────

/// The ribbon arm. This is the function `ui/properties/mod.rs` calls to
/// fill the inspector's diagnostics ribbon, with the inputs that panel
/// hands it. `feeds_result` is the value the Feeds tab caches on the
/// entry; `feeds_result_for_toolpath` is the same calculator call with
/// the session's own material, machine and spindle strategy.
fn ribbon_diagnostics(session: &ProjectSession, idx: usize) -> Vec<Diagnostic> {
    let tc = &session.toolpath_configs()[idx];
    let tool = session
        .tools()
        .iter()
        .find(|t| Some(t.id) == tc.tool_id)
        .cloned()
        .expect("the tool is in the session");
    let height_ctx = session.toolpath_heights(tc).expect("the heights resolve");
    let stale_defaults = rs_cam_core::compute::validate::validate_one_toolpath(
        tc,
        Some(&tool),
        &session.stock_config().material,
        session.machine(),
        session.stock_config().bbox().min.z,
        &session.setup_context_of_toolpath(tc.id),
    );
    let load_report = session.build_tool_load_report(None);
    let load_verdict = load_report
        .per_toolpath
        .iter()
        .find(|v| v.toolpath_id == tc.id);
    let mut snapshot = toolpath_panel_snapshot(tc.id, session, &GuiState::default())
        .expect("the toolpath resolves for the properties panel");
    snapshot.entry.feeds_result = session.feeds_result_for_toolpath(tc, &tool);
    collect_diagnostics(
        &snapshot.entry,
        Some(&tool),
        &stale_defaults,
        Some(&height_ctx),
        &snapshot.preconditions,
        &snapshot.model_refs,
        snapshot.suggest_warnings.as_deref(),
        load_verdict,
        None,
        None,
    )
}

fn ids_of(diags: &[Diagnostic]) -> HashSet<String> {
    diags.iter().map(|d| d.id.0.clone()).collect()
}

/// The MCP arm. `get_toolpath_diagnostics` calls this method.
fn mcp_ids(session: &ProjectSession, idx: usize) -> HashSet<String> {
    let diags = session
        .diagnose_toolpath_with_trace(idx, None)
        .expect("the toolpath exists");
    ids_of(&diags)
}

fn ribbon_ids(session: &ProjectSession, idx: usize) -> HashSet<String> {
    ids_of(&ribbon_diagnostics(session, idx))
}

// ── arm 1: the baseline ─────────────────────────────────────────────────

/// A 6 mm Pocket with Auto heights on an 18 mm board. Both surfaces
/// report the same ids, and neither raises a height finding.
///
/// Auto resolves `feed_z` to `safe_z - 2`, and `safe_z` is floored at
/// `stock_top + SAFE_Z_CLEARANCE_MM`, so the approach plane stays above
/// the board. This arm is green before and after the N4 fix.
#[test]
fn the_two_surfaces_agree_on_a_pocket_with_auto_heights() {
    let mut session = session();
    let idx = add_pocket(&mut session, 6.0, HeightsConfig::default());

    let ribbon = ribbon_ids(&session, idx);
    let mcp = mcp_ids(&session, idx);

    assert!(
        !ribbon.contains(rs_cam_core::diagnostics::ids::REF_MODEL_MISSING),
        "a resolved model must raise no missing-model finding on the ribbon; it reported {ribbon:?}"
    );
    assert!(
        !mcp.contains(rs_cam_core::diagnostics::ids::REF_MODEL_MISSING),
        "a resolved model must raise no missing-model finding on the MCP route; it reported {mcp:?}"
    );
    for id in HEIGHT_IDS {
        assert!(
            !ribbon.contains(*id),
            "Auto heights must raise no {id} on the ribbon; it reported {ribbon:?}"
        );
        assert!(
            !mcp.contains(*id),
            "Auto heights must raise no {id} on the MCP route; it reported {mcp:?}"
        );
    }
    assert_eq!(
        ribbon, mcp,
        "the ribbon and the MCP route disagree on a Pocket with Auto heights\n\
         ribbon: {ribbon:?}\nMCP: {mcp:?}"
    );
}

// ── arm 2: a pinned Top Z deepens the cut ───────────────────────────────

/// A 15 mm Pocket with Top Z pinned 5 mm below the stock top cuts 2 mm
/// through an 18 mm board. The generators cut `top_z - depth`, so both
/// surfaces must carry `geom.depth_beyond_stock`.
///
/// This arm is RED before the N4 fix: the MCP set lacks the id, because
/// `ResolvedHeights::from_context` reports the stock top as `top_z` and
/// drops the pin.
#[test]
fn a_pinned_top_z_reaches_both_surfaces() {
    let mut session = session();
    let heights = HeightsConfig {
        top_z: pinned(HeightReference::StockTop, -5.0),
        ..HeightsConfig::default()
    };
    let idx = add_pocket(&mut session, 15.0, heights);

    let ribbon = ribbon_ids(&session, idx);
    // Non-vacuity: assert the ribbon carries the caution BEFORE the
    // equality below, so two empty sets cannot pass this test.
    assert!(
        ribbon.contains(GEOM_DEPTH_BEYOND_STOCK),
        "the ribbon must caution on a 15 mm cut under a Top Z pinned 5 mm \
         down; it reported {ribbon:?}"
    );

    let mcp = mcp_ids(&session, idx);
    assert!(
        mcp.contains(GEOM_DEPTH_BEYOND_STOCK),
        "the MCP route must carry the same caution; it reported {mcp:?}"
    );
    assert_eq!(
        ribbon, mcp,
        "the ribbon and the MCP route disagree on a pinned Top Z\n\
         ribbon: {ribbon:?}\nMCP: {mcp:?}"
    );
}

// ── arm 3: a pinned Retract Z below a pinned Feed Z ──────────────────────

/// Retract Z pinned 5 mm above the stock top, Feed Z pinned 10 mm above
/// it. The retract plane then sits below the approach plane, which
/// `heights_checks` reports as `geom.retract_z_below_feed_z`.
///
/// Both pins reference the stock top, so the finding does not depend on
/// the post's safe Z. Clearance Z stays Auto at `retract + 10`, above
/// the retract plane, and `feed_z` stays above `top_z`, so this arm adds
/// exactly one id.
///
/// This arm is RED before the N4 fix: the MCP route reads `retract_z` as
/// the safe Z and `feed_z` as the stock top, so the comparison cannot
/// fire.
#[test]
fn a_retract_pinned_below_the_feed_plane_reaches_both_surfaces() {
    let mut session = session();
    let heights = HeightsConfig {
        retract_z: pinned(HeightReference::StockTop, 5.0),
        feed_z: pinned(HeightReference::StockTop, 10.0),
        ..HeightsConfig::default()
    };
    let idx = add_pocket(&mut session, 6.0, heights);

    let ribbon = ribbon_ids(&session, idx);
    // Non-vacuity, as in arm 2.
    assert!(
        ribbon.contains(GEOM_RETRACT_Z_BELOW_FEED_Z),
        "the ribbon must report a retract plane below the feed plane; it \
         reported {ribbon:?}"
    );

    let mcp = mcp_ids(&session, idx);
    assert!(
        mcp.contains(GEOM_RETRACT_Z_BELOW_FEED_Z),
        "the MCP route must report the same finding; it reported {mcp:?}"
    );
    assert_eq!(
        ribbon, mcp,
        "the ribbon and the MCP route disagree on pinned retract and feed \
         planes\nribbon: {ribbon:?}\nMCP: {mcp:?}"
    );
}

// ── N9: ribbon/session context parity ──────────────────────────────────

#[test]
fn a_drill_without_holes_reaches_both_surfaces() {
    let mut session = session();
    let idx = add_operation(
        &mut session,
        toolpath(
            "Drill",
            MODEL_2D,
            drill_without_holes(),
            HeightsConfig::default(),
        ),
    );

    let ribbon = ribbon_ids(&session, idx);
    assert!(
        ribbon.contains(rs_cam_core::diagnostics::ids::PRECOND_DRILL_NO_HOLES),
        "the ribbon must report the missing hole source; it reported {ribbon:?}"
    );

    let mcp = mcp_ids(&session, idx);
    assert!(
        mcp.contains(rs_cam_core::diagnostics::ids::PRECOND_DRILL_NO_HOLES),
        "the MCP route must report the missing hole source; it reported {mcp:?}"
    );
    assert_eq!(
        ribbon, mcp,
        "the ribbon and MCP route disagree on a drill without holes\n\
         ribbon: {ribbon:?}\nMCP: {mcp:?}"
    );
}

#[test]
fn a_drill_with_a_pick_clears_the_precondition_on_both_surfaces() {
    let mut session = session();
    let idx = add_operation(
        &mut session,
        toolpath(
            "Drill",
            MODEL_HOLE,
            drill_with_a_pick(),
            HeightsConfig::default(),
        ),
    );

    let ribbon = ribbon_ids(&session, idx);
    let mcp = mcp_ids(&session, idx);
    assert!(
        !ribbon.contains(rs_cam_core::diagnostics::ids::PRECOND_DRILL_NO_HOLES),
        "the ribbon must clear the hole-source finding; it reported {ribbon:?}"
    );
    assert!(
        !mcp.contains(rs_cam_core::diagnostics::ids::PRECOND_DRILL_NO_HOLES),
        "the MCP route must clear the hole-source finding; it reported {mcp:?}"
    );
    assert_eq!(ribbon, mcp, "the surfaces disagree on a drill with a pick");
}

#[test]
fn a_pocket_with_a_dangling_model_reaches_both_surfaces() {
    let mut session = session();
    let idx = add_operation(
        &mut session,
        toolpath("Pocket", 999, pocket(6.0), HeightsConfig::default()),
    );

    let ribbon = ribbon_ids(&session, idx);
    assert!(
        ribbon.contains(rs_cam_core::diagnostics::ids::REF_MODEL_MISSING),
        "the ribbon must report the dangling model reference; it reported {ribbon:?}"
    );

    let mcp = mcp_ids(&session, idx);
    assert!(
        mcp.contains(rs_cam_core::diagnostics::ids::REF_MODEL_MISSING),
        "the MCP route must report the dangling model reference; it reported {mcp:?}"
    );
    assert_eq!(
        ribbon, mcp,
        "the ribbon and MCP route disagree on a dangling model reference\n\
         ribbon: {ribbon:?}\nMCP: {mcp:?}"
    );
}
