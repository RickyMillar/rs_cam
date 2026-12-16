//! P6 — sentries for the Overlays registry.
//!
//! The registry's whole claim is that ONE list feeds the panel, the MCP
//! `set_ui_view` `overlays` map and the per-workspace defaults, so those
//! three cannot disagree about what exists, what it is called, or why it
//! cannot draw. These tests pin the parts of that claim a reader cannot
//! check by eye:
//!
//! - **completeness** — every render-consumed `show_*` flag declared on
//!   `ViewportState` has exactly one row. A flag with no row is a control
//!   nothing lists; the 2026-09-08 audit found nineteen of them.
//! - **upload triggers** — every row that names `OverlayMechanism::UploadTime`
//!   is carried in the composite `overlay_upload_key`. This is the
//!   tool-profile ghost's defect class: an upload-time flag whose upload
//!   nothing fires is a checkbox that does nothing until an unrelated event
//!   happens to fire one (audit §3.6).
//! - **honest refusals** — a disabled row's reason is never empty, and the
//!   MCP reply quotes the panel's own string.
//! - **exclusivity** — at most one scalar-field row is on per surface.
//! - **workspace defaults** — a switch applies them and a switch back
//!   restores what they displaced.
//!
//! Two of these read SOURCE rather than behaviour, on purpose. A field
//! census cannot find a missing upload trigger — only the trigger trace can
//! (audit §4.5) — and the trigger lives in a `pub(crate)` struct an
//! integration test cannot name.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::BTreeMap;

use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::overlays::registry::{
    self, OverlayMechanism, OverlaySurface, Precondition, ROWS,
};

fn source(relative: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// W7 (2026-10-30) split `toolpath_panel.rs` into the module root and the
/// children under `toolpath_panel/`. They are one module of the inspector, so
/// the reader takes the sub-folder too.
fn push_panel_children(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()));
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            push_panel_children(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The inspector's own source: every `.rs` file directly in
/// `src/ui/properties/`, concatenated.
///
/// P4 (2026-09-17) split `properties/mod.rs` into `mod.rs` plus seven panel
/// children beside it. The scans below read the inspector as one surface —
/// a positive anchor may live in any child, and a negative scan is only
/// honest over all of them — so the reader is the folder. `operations/` is
/// a sub-folder and is not read; it carries its own sentries.
fn inspector_source() -> String {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/properties");
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()))
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .collect();
    push_panel_children(&dir.join("toolpath_panel"), &mut paths);
    paths.sort();
    assert!(!paths.is_empty(), "no source under {}", dir.display());
    let mut out = String::new();
    for path in paths {
        out.push_str(
            &std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("read {}: {e}", path.display())),
        );
        out.push('\n');
    }
    out
}

/// Every `pub <name>: bool` declared inside `struct <struct_name> {` in
/// `state/viewport.rs`.
fn declared_bool_fields(struct_name: &str) -> Vec<String> {
    let text = source("src/state/viewport.rs");
    let head = format!("pub struct {struct_name} {{");
    let start = text
        .find(&head)
        .unwrap_or_else(|| panic!("`{head}` no longer exists in state/viewport.rs"))
        + head.len();
    let body = &text[start..];
    let end = body
        .find("\n}")
        .unwrap_or_else(|| panic!("`{struct_name}`'s body is unterminated"));
    body[..end]
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix("pub ")?;
            let (name, ty) = rest.split_once(':')?;
            (ty.trim().trim_end_matches(',') == "bool").then(|| name.trim().to_owned())
        })
        .collect()
}

// ── completeness ───────────────────────────────────────────────────────────

/// The load-bearing sentry. A `show_*` flag with no registry row is an
/// overlay the panel does not list and `set_ui_view` cannot reach.
#[test]
fn every_viewport_flag_has_exactly_one_registry_row() {
    let mut expected: Vec<String> = declared_bool_fields("ViewportState")
        .into_iter()
        .map(|name| format!("viewport.{name}"))
        .collect();
    expected.extend(
        declared_bool_fields("SpanKindFilter")
            .into_iter()
            .map(|name| format!("viewport.span_kind_filter.{name}")),
    );
    assert!(
        expected.len() > 20,
        "the field scan found only {} flags — the parser has drifted from \
         state/viewport.rs, so this whole test is vacuous",
        expected.len()
    );

    for flag in &expected {
        let rows: Vec<&str> = ROWS
            .iter()
            .filter(|row| row.flag == Some(flag.as_str()))
            .map(|row| row.id)
            .collect();
        assert_eq!(
            rows.len(),
            1,
            "`{flag}` is driven by {} registry rows ({rows:?}); it must be \
             exactly one — zero means no control lists it, two means two \
             homes for one state",
            rows.len()
        );
    }

    // And nothing in the other direction: a row naming a `show_*` field that
    // no longer exists would keep printing a checkbox over a field the panel
    // cannot write. Only the boolean rows are checked here — a colour choice
    // names an enum VALUE (`viewport.toolpath_color_mode.normal`), not a
    // field, and `a_radio_surface_always_holds_exactly_one_choice` is what
    // pins those.
    for row in ROWS {
        let Some(flag) = row.flag else { continue };
        let last = flag.rsplit('.').next().unwrap_or(flag);
        if !flag.starts_with("viewport.") || !last.starts_with("show_") {
            continue;
        }
        assert!(
            expected.iter().any(|f| f == flag),
            "row `{}` names `{flag}`, which state/viewport.rs no longer declares",
            row.id
        );
    }
}

#[test]
fn every_registry_id_is_unique_and_wire_safe() {
    let mut seen = BTreeMap::new();
    for row in ROWS {
        assert!(
            seen.insert(row.id, row.label).is_none(),
            "duplicate registry id `{}` — the id is the MCP wire name",
            row.id
        );
        assert!(
            !row.id.is_empty()
                && row
                    .id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "id `{}` is not a stable snake_case wire name",
            row.id
        );
        assert!(!row.label.is_empty(), "row `{}` has no label", row.id);
        assert!(!row.hover.is_empty(), "row `{}` has no hover text", row.id);
    }
}

/// A row with no flag is a row with NO RENDERER. R6 (operator ruling Q4,
/// 2026-10-30) deleted the last two (`planner_islands`,
/// `derived_rest_regions`), so the flagless set is empty: a new row needs
/// a renderer before it joins the registry.
#[test]
fn a_flagless_row_can_never_be_switched_on() {
    assert!(ROWS.len() > 30, "non-vacuity: this arm reads the registry");
    let flagless: Vec<&str> = ROWS
        .iter()
        .filter(|row| row.flag.is_none())
        .map(|row| row.id)
        .collect();
    assert!(
        flagless.is_empty(),
        "a row with no renderer joined the registry: {flagless:?}"
    );
}

// ── upload triggers ────────────────────────────────────────────────────────

/// Every upload-time row names a trigger, and the trigger really exists.
///
/// `overlay_upload_key` is `pub(crate)`, so this reads `app.rs` as source.
/// That is the point: a field census cannot find a missing trigger, because
/// the flag has a writer AND a reader and still does nothing (audit §4.5).
#[test]
fn every_upload_time_row_is_carried_in_the_upload_key() {
    let app_rs = source("src/app.rs");
    let key_start = app_rs
        .find("pub(crate) fn overlay_upload_key")
        .expect("app.rs no longer builds an `overlay_upload_key`");
    let key_body = &app_rs[key_start..];
    let key_end = key_body.find("\n}").expect("unterminated function");
    let key_body = &key_body[..key_end];

    let mut upload_rows = 0;
    for row in ROWS {
        let OverlayMechanism::UploadTime(trigger) = row.mechanism else {
            continue;
        };
        upload_rows += 1;
        assert!(
            !trigger.trim().is_empty(),
            "upload-time row `{}` names no trigger",
            row.id
        );
        let Some(flag) = row.flag else {
            panic!("upload-time row `{}` has no flag", row.id);
        };
        // The key reads a field, and a row can name something INSIDE that
        // field: `viewport.span_kind_filter.show_entry` is carried by
        // `state.viewport.span_kind_filter`, and the three
        // `simulation.stock_viz_mode.*` choices by
        // `state.simulation.stock_viz_mode`. So accept the whole path, or —
        // for a path of three or more segments — its parent. Never a
        // shallower prefix than that: `state.viewport` alone would match
        // anything.
        let mut candidates = vec![format!("state.{flag}")];
        if flag.split('.').count() >= 3
            && let Some((parent, _)) = flag.rsplit_once('.')
        {
            candidates.push(format!("state.{parent}"));
        }
        assert!(
            candidates.iter().any(|needle| key_body.contains(needle)),
            "row `{}` is upload-time but none of {candidates:?} appears in \
             `overlay_upload_key` — that is the tool-profile ghost defect: \
             the flag has a writer and a reader and still never reaches the \
             screen until some unrelated event fires an upload",
            row.id
        );
    }
    assert!(
        upload_rows >= 12,
        "only {upload_rows} upload-time rows found — the mechanism labels \
         have drifted and this test is vacuous"
    );
}

// ── honest refusals ────────────────────────────────────────────────────────

#[test]
fn every_disabled_reason_is_a_non_empty_sentence() {
    let mut state = AppState::new();
    let mut disabled_seen = 0;
    for workspace in [
        Workspace::Setup,
        Workspace::Toolpaths,
        Workspace::Simulation,
        Workspace::Readiness,
    ] {
        state.workspace = workspace;
        for row in ROWS {
            if let Precondition::Disabled { reason, .. } = row.precondition(&state) {
                disabled_seen += 1;
                assert!(
                    reason.trim().len() > 4,
                    "row `{}` in {workspace:?} is disabled with the unhelpful \
                     reason {reason:?}",
                    row.id
                );
            }
        }
    }
    assert!(
        disabled_seen > 20,
        "only {disabled_seen} disabled rows across four workspaces on an \
         empty project — the preconditions are not being exercised"
    );
}

/// The two gates the design keeps HARD render as disabled rows with a
/// reason, rather than as a checkbox that does nothing.
#[test]
fn the_two_hard_gates_are_disabled_rows_with_reasons() {
    let mut state = AppState::new();
    state.workspace = Workspace::Simulation;
    let model = registry::row("model").unwrap();
    let reason = model
        .precondition(&state)
        .reason()
        .expect("the model row must be disabled in Simulation")
        .to_owned();
    assert!(
        reason.contains("simulated stock"),
        "the model row's Simulation reason should say what replaced it, got {reason:?}"
    );

    // The tier map's setup clause is the other one. With no planner preview
    // the row is disabled for the earlier reason, which is what an empty
    // project can observe; the setup-mismatch arm is exercised by the
    // planner fixtures.
    state.workspace = Workspace::Toolpaths;
    let tier = registry::row("tier_map").unwrap();
    let reason = tier
        .precondition(&state)
        .reason()
        .expect("no preview means no tier map")
        .to_owned();
    assert!(
        reason.contains("preview"),
        "the tier map's reason should name the preview, got {reason:?}"
    );
}

/// P5: the `curves` row gates what `show_polygons` draws: the 2D curves and,
/// on a STEP model, the edge item lines (R5a: not the highlight and not the
/// hover ring). A STEP-only project makes the row ready; a project with
/// neither names both.
#[test]
fn the_curves_row_is_ready_on_a_step_only_project() {
    let curves = registry::row("curves").unwrap();
    let empty = AppState::new();
    let reason = curves
        .precondition(&empty)
        .reason()
        .expect("an empty project has no curves and no STEP edges")
        .to_owned();
    assert!(
        reason.contains("2D curves") && reason.contains("STEP edges"),
        "the reason names both things the row draws, got {reason:?}"
    );

    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/gui_step/stepped_block.step");
    let model = rs_cam_core::io::load_model_file(
        &path,
        rs_cam_core::ids::ModelId::from_raw(0),
        rs_cam_core::compute::stock_config::ModelKind::Step,
        rs_cam_core::compute::stock_config::ModelUnits::Millimeters,
        Default::default(),
    )
    .expect("the STEP fixture loads");
    assert!(
        !model.items.has_drawing() && model.items.has_model_edges(),
        "fixture: a STEP model with edges and no 2D curves"
    );
    let mut builder = rs_cam_core::session::ProjectSessionBuilder::new();
    let _ = builder.add_model(model);
    let mut state = AppState::new();
    state.replace_session(builder.build());
    assert!(
        curves.precondition(&state).is_ready(),
        "a STEP-only project draws its edge lines and rings under this row"
    );
}

// ── the MCP surface ────────────────────────────────────────────────────────

#[test]
fn set_ui_view_refuses_an_unknown_overlay_id() {
    let mut state = AppState::new();
    let requested = BTreeMap::from([("no_such_overlay".to_owned(), true)]);
    let report = registry::apply_overlays(&mut state, &requested);
    assert!(report.applied.is_empty());
    let reason = report
        .refused
        .get("no_such_overlay")
        .expect("an unknown id is refused, not dropped");
    assert!(
        reason.contains("no_such_overlay"),
        "the refusal should name the id, got {reason:?}"
    );
}

#[test]
fn set_ui_view_refuses_a_not_ready_id_with_the_panels_own_reason() {
    let mut state = AppState::new();
    state.workspace = Workspace::Toolpaths;
    let panel_reason = registry::row("tier_map")
        .unwrap()
        .precondition(&state)
        .reason()
        .expect("no planner preview on an empty project")
        .to_owned();

    let requested = BTreeMap::from([("tier_map".to_owned(), true)]);
    let report = registry::apply_overlays(&mut state, &requested);
    assert_eq!(
        report.refused.get("tier_map"),
        Some(&panel_reason),
        "the MCP refusal must quote the string the panel prints, or the two \
         surfaces disagree about why"
    );
    assert!(
        !state.viewport.show_tier_preview,
        "a refused overlay must not be switched on anyway"
    );
}

/// Switching a row OFF needs no precondition: hiding something that cannot
/// draw is harmless, and refusing it would make an agent's "clean slate"
/// call fail on an empty project.
#[test]
fn switching_an_overlay_off_is_applied_even_when_it_cannot_draw() {
    let mut state = AppState::new();
    // O4: the app starts in Setup; this test is about Toolpaths.
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    // Reach is ON by default and cannot DRAW on an empty project (no
    // selection, so no map), which is exactly the case that must still
    // accept an "off".
    assert!(state.viewport.show_reach_map, "fixture precondition");
    assert!(
        !registry::row("reach_map")
            .unwrap()
            .precondition(&state)
            .is_ready()
    );
    let requested = BTreeMap::from([("reach_map".to_owned(), false)]);
    let report = registry::apply_overlays(&mut state, &requested);
    assert_eq!(report.applied.get("reach_map"), Some(&false));
    assert!(report.refused.is_empty());
    assert!(!state.viewport.show_reach_map);
}

/// FOLLOW_UPS §1: the model look replaces the D4 face edges row. The row,
/// its flag and its preference entry are gone (no legacy). The dock control
/// and `set_ui_view display_mode` both write through ONE function,
/// `registry::set_display_mode`, so the two doors set one state and refuse
/// with one reason.
#[test]
fn the_dock_and_the_wire_set_one_display_mode() {
    use rs_cam_core::settings::DisplayMode;
    assert!(
        registry::row("model_edges").is_none(),
        "the edge row is gone"
    );
    assert!(!registry::PREFERENCE_OVERLAYS.contains(&"model_edges"));

    let mut state = AppState::new();
    state.workspace = Workspace::Toolpaths;
    assert_eq!(state.viewport.display_mode, DisplayMode::ShadedWithEdges);

    // An empty project: refused with the reason the dock prints.
    let reason = registry::display_mode_refusal(&state).expect("no 3D model");
    assert_eq!(
        registry::set_display_mode(&mut state, DisplayMode::Wireframe),
        Err(reason)
    );
    assert_eq!(state.viewport.display_mode, DisplayMode::ShadedWithEdges);

    // A project with a mesh model: the write applies.
    let mut builder = rs_cam_core::session::ProjectSessionBuilder::new();
    let _ = builder.add_model(rs_cam_core::session::LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        name: "flat.stl".to_owned(),
        mesh: Some(std::sync::Arc::new(rs_cam_core::mesh::make_test_flat(10.0))),
        items: Default::default(),
        path: std::path::PathBuf::from("flat.stl"),
        kind: Some(rs_cam_core::compute::stock_config::ModelKind::Stl),
        units: Some(rs_cam_core::compute::stock_config::ModelUnits::Millimeters),
        enriched_mesh: None,
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    });
    state.replace_session(builder.build());
    assert_eq!(registry::display_mode_refusal(&state), None);
    assert_eq!(
        registry::set_display_mode(&mut state, DisplayMode::Wireframe),
        Ok(())
    );
    assert_eq!(state.viewport.display_mode, DisplayMode::Wireframe);

    // The model off, Simulation and Readiness refuse and keep the look.
    state.viewport.show_model = false;
    assert_eq!(
        registry::set_display_mode(&mut state, DisplayMode::Shaded),
        Err("the model is off")
    );
    state.viewport.show_model = true;
    for workspace in [Workspace::Simulation, Workspace::Readiness] {
        state.workspace = workspace;
        assert!(registry::set_display_mode(&mut state, DisplayMode::Shaded).is_err());
    }
    assert_eq!(state.viewport.display_mode, DisplayMode::Wireframe);

    // The two doors call the one write: the dock control and the MCP
    // handler. Each anchor is a call, not a comment.
    let dock = source("src/ui/overlays/panel.rs");
    let wire = source("src/app/mcp/view.rs");
    for (name, text) in [("the dock control", &dock), ("set_ui_view", &wire)] {
        assert!(
            text.contains("registry::set_display_mode(self.controller.state_mut(), mode)")
                || text.contains("registry::set_display_mode(state, mode)"),
            "{name} no longer writes the look through registry::set_display_mode"
        );
    }
    assert!(
        !dock.contains("viewport.display_mode =") && !wire.contains("viewport.display_mode ="),
        "a door writes the look past set_display_mode"
    );
}

/// "Off" has no meaning for a member of a radio group, so it is refused
/// rather than silently ignored — the agent asked for something the surface
/// cannot express.
#[test]
fn switching_a_colour_choice_off_is_refused() {
    let mut state = AppState::new();
    let requested = BTreeMap::from([("move_colour_palette".to_owned(), false)]);
    let report = registry::apply_overlays(&mut state, &requested);
    assert!(report.applied.is_empty());
    let reason = report.refused.get("move_colour_palette").unwrap();
    assert!(
        reason.contains("moves"),
        "the refusal should name the surface, got {reason:?}"
    );
}

#[test]
fn every_overlay_is_refused_in_the_readiness_workspace() {
    let mut state = AppState::new();
    state.workspace = Workspace::Readiness;
    let requested = BTreeMap::from([("grid".to_owned(), true), ("rapids".to_owned(), false)]);
    let report = registry::apply_overlays(&mut state, &requested);
    assert!(report.applied.is_empty());
    assert_eq!(report.refused.len(), 2);
    for reason in report.refused.values() {
        assert!(
            reason.contains("no viewport"),
            "Readiness refusals should say the workspace renders no viewport, \
             got {reason:?}"
        );
    }
}

// ── exclusivity ────────────────────────────────────────────────────────────

fn surface_on_count(state: &AppState, surface: OverlaySurface) -> usize {
    ROWS.iter()
        .filter(|row| row.surface == surface && (row.get)(state))
        .count()
}

#[test]
fn the_constructed_state_already_satisfies_per_surface_exclusivity() {
    let state = AppState::new();
    for surface in OverlaySurface::EXCLUSIVE {
        assert!(
            surface_on_count(&state, surface) <= 1,
            "{surface:?} starts with {} colour sources on",
            surface_on_count(&state, surface)
        );
    }
}

/// The operator's ruling on the model surface (2026-09-08): the reach map is
/// the always-on answer — "show the reach map when ANY finishing op is
/// selected" — and the rest heatmap is the diagnostic switched on to inspect
/// rest regions. So Reach owns the Toolpaths default and the rest heatmap is
/// off in every workspace. Reversing this pair silently would take a shipped
/// answer off the screen.
#[test]
fn reach_owns_the_model_surface_default_and_the_rest_heatmap_is_off() {
    let reach = registry::row("reach_map").unwrap();
    let rest = registry::row("rest_heatmap").unwrap();
    assert_eq!(reach.surface, OverlaySurface::Model);
    assert_eq!(rest.surface, OverlaySurface::Model);

    assert_eq!((reach.default_for)(Workspace::Toolpaths), Some(true));
    assert_eq!((rest.default_for)(Workspace::Toolpaths), Some(false));

    // O4: the app starts in Setup, where Reach is off; the Toolpaths
    // entry shows it.
    let mut state = AppState::new();
    assert!(!state.viewport.show_reach_map, "Setup: Reach is off");
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    assert!(state.viewport.show_reach_map, "the Toolpaths entry agrees");
    assert!(!state.viewport.show_rest_heatmap);

    // And the pair still cannot both be on, in any workspace.
    let mut state = state;
    for workspace in [
        Workspace::Setup,
        Workspace::Toolpaths,
        Workspace::Simulation,
    ] {
        registry::switch_workspace(&mut state, workspace);
        assert!(surface_on_count(&state, OverlaySurface::Model) <= 1);
    }
}

/// The one cross-group exclusion: Reach and the rest heatmap both colour the
/// model surface, so switching one on clears the other.
#[test]
fn enabling_reach_clears_the_rest_heatmap_and_the_reverse() {
    let mut state = AppState::new();
    let reach = registry::row("reach_map").unwrap();
    let rest = registry::row("rest_heatmap").unwrap();

    registry::set_overlay(&mut state, rest, true);
    registry::set_overlay(&mut state, reach, true);
    assert!(state.viewport.show_reach_map);
    assert!(
        !state.viewport.show_rest_heatmap,
        "Reach must clear the rest heatmap — both shade the model surface"
    );

    registry::set_overlay(&mut state, rest, true);
    assert!(state.viewport.show_rest_heatmap);
    assert!(!state.viewport.show_reach_map, "and the reverse");
    assert_eq!(surface_on_count(&state, OverlaySurface::Model), 1);
}

#[test]
fn a_radio_surface_always_holds_exactly_one_choice() {
    let mut state = AppState::new();
    for surface in [OverlaySurface::Stock, OverlaySurface::Moves] {
        let members: Vec<_> = ROWS.iter().filter(|row| row.surface == surface).collect();
        assert!(members.len() >= 3, "{surface:?} lost its members");
        for row in &members {
            registry::set_overlay(&mut state, row, true);
            assert_eq!(
                surface_on_count(&state, surface),
                1,
                "{surface:?} holds {} choices after switching `{}` on",
                surface_on_count(&state, surface),
                row.id
            );
        }
    }
}

/// A territory row stacks: the tier map is not on the model surface, so it
/// survives a Reach or rest-heatmap change. The shipped rest-plus-tier pair
/// must keep working.
#[test]
fn a_territory_overlay_stacks_with_a_scalar_field() {
    let mut state = AppState::new();
    let tier = registry::row("tier_map").unwrap();
    let rest = registry::row("rest_heatmap").unwrap();
    registry::set_overlay(&mut state, tier, true);
    registry::set_overlay(&mut state, rest, true);
    assert!(state.viewport.show_tier_preview);
    assert!(state.viewport.show_rest_heatmap);
}

// ── per-workspace defaults ─────────────────────────────────────────────────

/// The app opens an empty project in Setup (operator ruling O4), so the
/// constructed state must equal that column of the default table.
/// Otherwise the first frame contradicts the table and every default test
/// below starts from a state the design does not describe.
#[test]
fn the_constructed_state_equals_the_start_default_column() {
    let state = AppState::new();
    let start = registry::workspace_at_open(&rs_cam_core::session::ProjectSession::new_empty());
    assert_eq!(
        start,
        Workspace::Setup,
        "O4: an empty project starts in Setup"
    );
    assert_eq!(state.workspace, start);
    assert_eq!(state.overlays.defaults_applied_for, None);
    for row in ROWS {
        let Some(default) = (row.default_for)(start) else {
            continue;
        };
        assert_eq!(
            (row.get)(&state),
            default,
            "`{}` starts at {} but the Setup column says {default}",
            row.id,
            (row.get)(&state)
        );
    }
    assert_eq!(registry::non_default_count(&state), 0);
    // Not vacuous: the Setup column differs from the Toolpaths column, so
    // a constructed state on the old Toolpaths column fails the loop above.
    let differ = ROWS
        .iter()
        .filter(|row| {
            (row.default_for)(Workspace::Setup).is_some()
                && (row.default_for)(Workspace::Setup) != (row.default_for)(Workspace::Toolpaths)
        })
        .count();
    assert!(
        differ > 0,
        "the Setup and Toolpaths columns are equal; the start check is vacuous"
    );
}

#[test]
fn a_workspace_switch_applies_that_workspaces_defaults() {
    let mut state = AppState::new();
    registry::switch_workspace(&mut state, Workspace::Simulation);
    assert_eq!(state.workspace, Workspace::Simulation);
    for row in ROWS {
        let Some(default) = (row.default_for)(Workspace::Simulation) else {
            continue;
        };
        assert_eq!(
            (row.get)(&state),
            default,
            "`{}` did not take its Simulation default",
            row.id
        );
    }
    // The concrete promises of the table, spelled out so a silent table edit
    // has to justify itself here.
    assert!(state.viewport.show_sim_stock, "the simulated stock shows");
    assert!(state.viewport.show_collisions, "collisions show");
    assert!(!state.viewport.show_grid, "the grid hides");
    assert!(!state.viewport.show_stock_solid, "the solid block hides");
    assert!(
        state.viewport.show_alignment_pins,
        "pins stay on, so pin-drill review keeps working"
    );
    assert!(
        !state.viewport.show_reach_map,
        "the reach map draws in Toolpaths only"
    );
}

#[test]
fn switching_back_restores_what_the_defaults_displaced() {
    let mut state = AppState::new();
    // An operator override the Simulation column does NOT name: it must
    // survive the round trip untouched.
    state.viewport.show_tool_profile_preview = true;
    // And one it does name: displaced on the way in, restored on the way
    // out.
    assert!(state.viewport.show_grid);

    registry::switch_workspace(&mut state, Workspace::Simulation);
    assert!(!state.viewport.show_grid);
    assert!(
        state.viewport.show_tool_profile_preview,
        "the Simulation column names no default for the ghost, so it must be \
         left alone"
    );

    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    assert!(
        state.viewport.show_grid,
        "the grid must come back when the workspace that hid it is left"
    );
    assert!(state.viewport.show_tool_profile_preview);
    assert!(state.overlays.displaced.is_empty() || state.workspace == Workspace::Toolpaths);
}

/// The Readiness workspace renders no viewport, so it names no defaults and
/// must not disturb the overlays on the way through.
#[test]
fn the_readiness_workspace_disturbs_no_overlay() {
    let mut state = AppState::new();
    let before: Vec<bool> = ROWS.iter().map(|row| (row.get)(&state)).collect();
    registry::switch_workspace(&mut state, Workspace::Readiness);
    let after: Vec<bool> = ROWS.iter().map(|row| (row.get)(&state)).collect();
    assert_eq!(before, after);
}

/// A default write goes through `set_overlay`, so it can never leave a
/// surface with two colour sources on.
#[test]
fn workspace_defaults_cannot_break_exclusivity() {
    let mut state = AppState::new();
    for workspace in [
        Workspace::Setup,
        Workspace::Simulation,
        Workspace::Toolpaths,
        Workspace::Readiness,
    ] {
        registry::switch_workspace(&mut state, workspace);
        for surface in OverlaySurface::EXCLUSIVE {
            assert!(
                surface_on_count(&state, surface) <= 1,
                "{surface:?} holds two colour sources in {workspace:?}"
            );
        }
    }
}

// ── the retired homes ──────────────────────────────────────────────────────

/// `Show ▼` and the `Shaded ▼` render-mode menu are gone, and their function
/// is in the registry. A source sentry, because their absence is the
/// migration's whole point: a second home would reintroduce the two-writers
/// defect the audit found for the per-toolpath cut / rapid state.
#[test]
fn the_retired_controls_have_no_second_home() {
    let toolbar = source("src/ui/viewport_overlay.rs");
    assert!(
        !toolbar.contains("\"Show ▼\""),
        "the `Show ▼` popover is back beside the Overlays panel"
    );
    assert!(
        !toolbar.contains("RenderMode"),
        "the render-mode menu is back — its Wireframe arm drew nothing"
    );
    // GUI fix plan Stage 6 P6: the dock is the one bar (§2.5). `More`, the
    // All viewport options catalogue and their state are gone; the
    // "Guides" menu holds the guide rows.
    let toolbar_code: String = toolbar
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        toolbar_code.contains("fn guides_menu(")
            && !toolbar_code.contains("catalogue")
            && !toolbar_code.contains("more_open"),
        "the dock opens a second option surface again (More or the catalogue)"
    );

    let viewport_state = source("src/state/viewport.rs");
    assert!(
        !viewport_state.contains("enum RenderMode"),
        "`RenderMode` is back; the model is a plain visibility row now"
    );

    let properties = inspector_source();
    assert!(
        !properties.contains("\"Cut\")"),
        "the duplicate per-toolpath Cut checkbox is back in the properties panel"
    );
    // Stage 7 P0 (S7-L9): the per-toolpath move filters have one home,
    // `toolpath_panel::move_visibility_items`. The toolpath card menu and
    // the Simulation row menu both call it.
    let toolpath_panel = source("src/ui/toolpath_panel.rs");
    assert!(
        toolpath_panel.contains("fn move_visibility_items<")
            && toolpath_panel.contains("view.extend(move_visibility_items("),
        "the toolpath card menu no longer uses the one move-filter home"
    );
    assert!(
        source("src/ui/sim_op_list.rs").contains("toolpath_panel::move_visibility_items("),
        "the Simulation row menu no longer uses the one move-filter home"
    );
}

// ── F5 / F3 (P5.1, 2026-09-08) ─────────────────────────────────────────────

/// The moves family is ON in Toolpaths and OFF in Setup and Simulation.
///
/// # Why by name, when `the_constructed_state_equals_the_toolpaths_default_column`
/// already covers every row
///
/// Because a live look reported these two OFF in Toolpaths and asked for the
/// default to be fixed, and the investigation found the default was already
/// `Some(true)`: the `Overlays (2)` badge in the same screenshot is
/// `non_default_count`, which counts rows that DIFFER from the workspace
/// default — and exactly the two unchecked rows were counted. So the live
/// state was an override (very likely a previous session hiding the moves to
/// see the reach shading under them, which is F4), not a wrong default.
///
/// That is worth one named test rather than a note in a report. The generic
/// sentry would still pass if someone "fixed" this by flipping
/// `moves_default`'s Toolpaths arm to `false` and moving `AppState::new`'s
/// initialiser to match — both halves would agree, and the operator would
/// lose the moves. This test names the answer the design gives.
#[test]
fn the_moves_family_is_on_in_toolpaths_and_off_elsewhere() {
    for id in ["cutting_moves", "rapids", "entry_markers"] {
        let row = registry::row(id).unwrap_or_else(|| panic!("`{id}` has no row"));
        assert_eq!(
            (row.default_for)(Workspace::Toolpaths),
            Some(true),
            "UX 6.4 puts `{id}` ON in Toolpaths"
        );
        assert_eq!(
            (row.default_for)(Workspace::Simulation),
            Some(false),
            "Simulation starts with `{id}` hidden so playback is decluttered"
        );
        assert_eq!(
            (row.default_for)(Workspace::Setup),
            Some(false),
            "UX 6.4 puts `{id}` OFF in Setup"
        );
    }

    // And a workspace round trip through Setup restores them, which is the
    // path the live look most plausibly took.
    let mut state = AppState::new();
    // O4: the app starts in Setup; this test is about Toolpaths.
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    assert!(state.viewport.show_cutting && state.viewport.show_rapids);
    registry::switch_workspace(&mut state, Workspace::Setup);
    assert!(
        !state.viewport.show_cutting && !state.viewport.show_rapids,
        "Setup's column hides the moves"
    );
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    assert!(
        state.viewport.show_cutting && state.viewport.show_rapids,
        "returning to Toolpaths must bring the moves back"
    );
    assert_eq!(registry::non_default_count(&state), 0);
}

/// F3 — a toolpath selection in a `set_ui_view` call is in force, DERIVED
/// STATE INCLUDED, before that same call's `overlays` map is judged.
///
/// The defect: `set_ui_view(toolpath_index: 13, overlays: {reach_map: true})`
/// in one call was refused with the reach row's own "select a finishing
/// operation", while the identical overlays map in a SECOND call applied. The
/// selection write itself was already synchronous; what was not was the
/// per-selection artefact the reach row's precondition actually reads
/// (`gui.reach_overlay`, which `AppController::process_reach_overlay`
/// refreshes on the frame pump — after the request returns).
///
/// A SOURCE sentry, for the same reason the two above it are: the ordering is
/// the claim, `mcp_set_ui_view` is 200 lines of `&mut self` on the App, and
/// an integration test cannot construct one. What can be checked, and is
/// exactly what broke, is that the reach pump sits between the selection
/// write and `apply_overlays`.
#[test]
fn a_selection_is_pumped_before_the_same_calls_overlays_map() {
    // P4 (2026-09-17) moved the handler into `app/mcp/view.rs`, where it is
    // the last item, so the body runs to the end of that file.
    let mcp = source("src/app/mcp/view.rs");
    let marker = "fn mcp_set_ui_view";
    let start = mcp
        .find(marker)
        .unwrap_or_else(|| panic!("`{marker}` no longer exists in app/mcp/view.rs"));
    let body = &mcp[start..];

    let select = body
        .find("set_focus(Selection::Toolpath(tp_id))")
        .expect("mcp_set_ui_view no longer writes the toolpath selection");
    let pump = body.find("process_reach_overlay()").expect(
        "mcp_set_ui_view no longer pumps the reach overlay — a `toolpath_index` \
             plus `overlays: {reach_map: true}` in ONE call will be refused again \
             (F3, 2026-09-08)",
    );
    let apply = body
        .find("registry::apply_overlays")
        .expect("mcp_set_ui_view no longer applies the overlays map");

    assert!(
        select < pump,
        "the reach pump must run AFTER the selection write, or it refreshes \
         against the previous selection"
    );
    assert!(
        pump < apply,
        "the reach pump must run BEFORE apply_overlays, or the overlay \
         precondition is judged against stale derived state"
    );
}

/// P6 (2026-09-08) — the 3D viewport cannot be squeezed to nothing.
///
/// `screenshot_gui` at the window's own 1400 x 900 returned a frame with **no
/// 3D viewport**: the operation list and the inspector filled it. Three
/// things combined. The workspace side panels are `resizable` with no
/// ceiling, and egui remembers a resizable panel's width across frames and
/// does not shrink it when the window does. The docked Overlays column then
/// took `exact_size(PANEL_WIDTH)` out of whatever was left. And the viewport
/// handed `ui.available_size()` straight to `allocate_exact_size`, so the
/// remainder could reach zero with nothing to stop it.
///
/// A source sentry, like the two above it: the layout is `&mut self` on the
/// App behind an eframe run loop, and what broke is the ARITHMETIC, which is
/// readable.
#[test]
fn the_viewport_keeps_a_minimum_width() {
    let app = source("src/app.rs");
    assert!(
        app.contains("const SIDE_PANEL_MAX_WIDTH"),
        "the workspace side panels have no ceiling again; a pair dragged wide \
         on a big monitor survives into a 1400x900 capture"
    );
    // Package G (sim-cut-metrics, 2026-09-23): one `side_panel` helper
    // builds every workspace side panel and carries the ceiling once.
    // The six workspaces call it: setup, toolpaths and simulation, two
    // each. `every_side_panel_fits_its_width_g_panelfit` pins the rest.
    let helper_start = app
        .find("pub fn side_panel(")
        .expect("the side_panel helper is gone from app.rs");
    let helper = &app[helper_start..];
    assert!(
        helper.contains(".max_size(SIDE_PANEL_MAX_WIDTH)"),
        "the side_panel helper no longer carries the ceiling"
    );
    let calls = app.matches("side_panel(").count();
    assert_eq!(
        calls, 7,
        "every left/right workspace panel must go through side_panel — setup, \
         toolpaths and simulation, two each, plus the definition; found {calls}"
    );

    let panel = source("src/ui/overlays/panel.rs");
    assert!(
        panel.contains("pub const MIN_VIEWPORT_WIDTH"),
        "the viewport floor is gone"
    );
    // The viewport redesign removed the docked Overlays column, which was the
    // thing that took width from the 3D view. The dock and its row
    // renderer float over the view. Neither may carve a column out of it
    // again.
    let dock = source("src/ui/viewport_overlay.rs");
    for (name, text) in [("the row renderer", &panel), ("the dock", &dock)] {
        let code: String = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for column in ["Panel::left(", "Panel::right(", "exact_size("] {
            assert!(
                !code.contains(column),
                "{name} takes width from the 3D view again (`{column}`); it \
                 must float over the viewport and leave its floor alone"
            );
        }
    }
    assert!(
        dock.contains("egui::Area::new(egui::Id::new(DOCK_AREA_ID))"),
        "the dock is no longer a floating area over the viewport"
    );

    let viewport = source("src/app/viewport.rs");
    assert!(
        !viewport.contains("ui.allocate_exact_size(ui.available_size()"),
        "the viewport is handing `available_size` straight to \
         `allocate_exact_size` again — that is the call that returned zero"
    );
    assert!(
        viewport.contains("MIN_VIEWPORT_WIDTH"),
        "the viewport no longer floors its own allocation"
    );
    // The dock is placed on the FLOORED rect, after the allocation, so a
    // narrow window cannot put it outside the view.
    assert!(
        viewport.contains("viewport_overlay::draw(ui, state, events, rect)"),
        "the dock no longer floats over the floored viewport rect"
    );
    assert!(
        !viewport.contains("draw_docked"),
        "a docked Overlays column is back; it took width from the 3D view"
    );
}

/// P5.3 — the FOURTH surface quotes the shared notes too, and no surface
/// writes its own description of the area base.
///
/// The panel legend took `area_basis_note()`; the inspector's "Show reach
/// map" line did not, and went on printing "unreachable 51.7 % of MEASURED
/// area" beside a legend saying "of 3D surface area, rim-eroded 3.0 mm". Two
/// surfaces, one quantity, two descriptions — the exact drift the shared
/// notes exist to stop, surviving in the one place nobody re-read.
#[test]
fn every_reach_surface_quotes_the_shared_area_and_bias_notes() {
    let inspector = inspector_source();
    let legend = source("src/ui/overlays/legend_rail.rs");

    for (name, text) in [("inspector", &inspector), ("legend rail", &legend)] {
        assert!(
            text.contains("area_basis_note"),
            "the {name} no longer quotes `ReachMap::area_basis_note` — it is \
             describing the area base in its own words again"
        );
        assert!(
            text.contains("over_statement_note"),
            "the {name} no longer quotes `ReachMap::over_statement_note` — the \
             direction of the bias is being paraphrased again, and it was \
             paraphrased BACKWARDS once already"
        );
    }

    // And no surface in the crate rolls its own denominator sentence.
    for (file, text) in [
        ("ui/properties/", &inspector),
        ("overlays/legend_rail.rs", &legend),
        ("app/mcp.rs", &source("src/app/mcp.rs")),
        ("app/mcp/view.rs", &source("src/app/mcp/view.rs")),
    ] {
        for line in text.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with("///") {
                continue;
            }
            assert!(
                !trimmed.contains("of MEASURED area"),
                "{file} writes its own area base again: {trimmed}"
            );
        }
    }
}

/// P5.3 — the live viewport dims the toolpath moves while the reach overlay
/// is drawing, and does it at DRAW TIME.
///
/// With cutting moves on — the Toolpaths default — the palette-coloured lines
/// dominated the shading in the live view, exactly as they did in the
/// offscreen composite before F4. The rule is now the same in both. What is
/// NOT the same is the ribbon half: the offscreen renderer draws tubes and
/// can thin them, the viewport draws `PrimitiveTopology::LineList` at one
/// pixel with no width control in wgpu, so only the colour factor transfers.
///
/// It must stay a draw-time treatment. Dimming by moving a registry flag
/// would leave the Overlays panel showing Cutting moves OFF and take the
/// switch out of the operator's hands.
#[test]
fn the_live_viewport_dims_moves_under_the_reach_overlay() {
    let render = source("src/render/mod.rs");
    assert!(
        render.contains("pub const MOVE_DIM_UNDER_REACH"),
        "the live dim factor is gone"
    );
    assert!(
        render.contains("line_dim_bind_group"),
        "the second, dimmed line bind group is gone — a uniform cannot be \
         rewritten inside a render pass, so the dim needs its own"
    );
    assert!(
        render.contains("in.color * uniforms.dim"),
        "the line shader no longer applies the dim factor"
    );
    // The dim's condition must be the reach draw's own, so the two cannot
    // disagree about whether shading is on screen.
    assert!(
        render.contains(
            "self.show_reach_overlay\n                    && resources.reach_overlay_data.is_some()"
        ) || render.contains("self.show_reach_overlay && resources.reach_overlay_data.is_some()"),
        "the move dim is no longer gated on the same condition as the reach \
         draw itself"
    );
    // Draw-time, not a visibility toggle.
    let registry_src = source("src/ui/overlays/registry.rs");
    assert!(
        !registry_src.contains("show_reach_map")
            || registry_src.contains("s.viewport.show_cutting = on"),
        "sanity: the registry still owns the move flags"
    );
    assert!(
        !render.contains("show_cutting = false"),
        "the renderer is writing a visibility flag to dim the moves; that \
         would flip the Overlays panel row and steal the operator's switch"
    );
    let legend = source("src/ui/overlays/legend_rail.rs");
    assert!(
        legend.contains("moves dimmed while reach map is on"),
        "the legend no longer says the moves are being dimmed, so a ticked \
         Cutting moves row beside faint lines reads as a contradiction"
    );
}

/// File ▸ Preferences ▸ Display: a `[display.overlays]` value replaces the
/// per-workspace default in every viewport workspace, the dock count reads
/// the same answer, and a row that the window does not offer keeps its
/// workspace default.
#[test]
fn a_preference_overlay_value_is_the_default_of_every_viewport_workspace() {
    let mut state = AppState::new();
    let mut settings = rs_cam_core::settings::AppSettings::default();
    settings.display.overlays.insert("grid".to_owned(), false);
    settings
        .display
        .overlays
        .insert("height_planes".to_owned(), true);
    // Not a preference overlay: a scalar-field colour row.
    settings
        .display
        .overlays
        .insert("rest_heatmap".to_owned(), true);
    state.apply_startup_settings(settings);

    let grid = registry::row("grid").unwrap();
    let planes = registry::row("height_planes").unwrap();
    let rest = registry::row("rest_heatmap").unwrap();
    assert!(registry::is_preference_overlay(grid));
    assert!(!registry::is_preference_overlay(rest));

    assert!(!(grid.get)(&state), "the start workspace shows the value");
    assert_eq!(registry::non_default_count(&state), 0);
    for workspace in [
        Workspace::Simulation,
        Workspace::Setup,
        Workspace::Toolpaths,
    ] {
        registry::switch_workspace(&mut state, workspace);
        assert!(!(grid.get)(&state), "{workspace:?}: grid off");
        assert!((planes.get)(&state), "{workspace:?}: height planes on");
        assert_eq!(
            registry::effective_default(&state, rest, workspace),
            (rest.default_for)(workspace),
            "{workspace:?}: a colour row keeps its workspace default"
        );
        assert_eq!(registry::non_default_count(&state), 0, "{workspace:?}");
    }
    assert_eq!(
        registry::effective_default(&state, grid, Workspace::Readiness),
        None,
        "Readiness has no viewport"
    );
}

/// Live look round 3 (operator): the height planes row is off in every
/// viewport workspace; the planes show while the Heights tab is open
/// (`state::viewport::height_planes_drawn`, its `--lib` test), and the row
/// pins them. The row reports the stored flag only.
#[test]
fn the_height_planes_row_is_off_by_default_and_shows_with_the_heights_tab() {
    let row = registry::row("height_planes").unwrap();
    for workspace in [
        Workspace::Setup,
        Workspace::Toolpaths,
        Workspace::Simulation,
    ] {
        assert_eq!((row.default_for)(workspace), Some(false), "{workspace:?}");
    }
    assert_eq!((row.default_for)(Workspace::Readiness), None);
    assert!(
        row.hover
            .contains("Shown while the Heights tab is open; switch on to keep them."),
        "the hover names the tab rule: {}",
        row.hover
    );
    let mut state = AppState::new();
    assert!(!(row.get)(&state), "the constructed state has it off");
    // The tab is no flag: the row still reads off with the tab open.
    let id = rs_cam_viz::state::toolpath::ToolpathId::from_raw(1);
    let _ = state.set_focus(rs_cam_viz::state::selection::Selection::Toolpath(id));
    state.workspace = Workspace::Toolpaths;
    state.gui.active_toolpath_tab = Some((id, rs_cam_viz::ui::properties::ToolpathTab::Heights));
    assert!(rs_cam_viz::state::viewport::height_planes_drawn(&state));
    assert!(!(row.get)(&state), "the row reports the stored flag");
    // The MCP pin: the overlays map writes the flag.
    let on = BTreeMap::from([("height_planes".to_owned(), true)]);
    let report = registry::apply_overlays(&mut state, &on);
    assert_eq!(report.applied.get("height_planes"), Some(&true));
    state.gui.active_toolpath_tab = None;
    assert!(rs_cam_viz::state::viewport::height_planes_drawn(&state));
}

/// DOCK_DECLUTTER (answer 2): the dock's Stock control is one three-way
/// choice over `stock_box` and `stock_solid`, written through ONE function
/// with the rows' own setter; the MCP overlay ids keep working.
#[test]
fn the_stock_control_owns_the_two_stock_rows() {
    use rs_cam_viz::state::overlays::StockDisplay;
    let mut state = AppState::new();
    state.workspace = Workspace::Toolpaths;
    let read = |s: &AppState| (s.viewport.show_stock, s.viewport.show_stock_solid);
    for (mode, flags) in [
        (StockDisplay::Solid, (false, true)),
        (StockDisplay::Box, (true, false)),
        (StockDisplay::Off, (false, false)),
    ] {
        assert_eq!(registry::stock_display_refusal(&state, mode), None);
        assert_eq!(registry::set_stock_display(&mut state, mode), Ok(()));
        assert_eq!(read(&state), flags, "{mode:?}");
        assert_eq!(registry::stock_display(&state), mode);
    }
    // The control reads a state the overlay ids made, Solid first.
    let both = BTreeMap::from([
        ("stock_box".to_owned(), true),
        ("stock_solid".to_owned(), true),
    ]);
    let report = registry::apply_overlays(&mut state, &both);
    assert!(report.refused.is_empty());
    assert_eq!(registry::stock_display(&state), StockDisplay::Solid);
    // The dock source writes the stock through the one function.
    let panel = source("src/ui/overlays/panel.rs");
    assert!(panel.contains("registry::set_stock_display(state, mode)"));
}

// ── L11: a workspace keeps the operator's value ────────────────────────────

/// Lead ruling L11 (operator O1, 2026-12-16: Reach stays on and "should be
/// easy to disable"): a row that the operator changed in a workspace keeps
/// the operator's value on a workspace round trip. Reach is ON by default
/// in Toolpaths; the operator hides it (and the grid and the rapids) through
/// the door of the legend and the dock (`toggle_overlay`). A switch OFF
/// needs no precondition, so the reach row itself serves here.
#[test]
fn a_workspace_keeps_the_operators_value() {
    let mut state = AppState::new();
    // O4: the app starts in Setup; this test is about Toolpaths.
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    let reach = registry::row("reach_map").unwrap();
    let grid = registry::row("grid").unwrap();
    let rapids = registry::row("rapids").unwrap();
    assert!((reach.get)(&state), "Reach starts on in Toolpaths");
    for row in [reach, grid, rapids] {
        registry::toggle_overlay(&mut state, row);
        assert!(!(row.get)(&state), "`{}` hides", row.id);
    }
    assert_eq!(registry::non_default_count(&state), 3);

    for _ in 0..2 {
        registry::switch_workspace(&mut state, Workspace::Simulation);
        registry::switch_workspace(&mut state, Workspace::Toolpaths);
        for row in [reach, grid, rapids] {
            assert!(
                !(row.get)(&state),
                "`{}` keeps the operator's value on the round trip",
                row.id
            );
        }
        // A kept value IS a changed value: the count stays true to the
        // screen.
        assert_eq!(registry::non_default_count(&state), 3);
    }
}

/// L11: the kept values of Toolpaths do not leak into Simulation. Every row
/// that Toolpaths names a default for is set away from it (an "on" only
/// where its precondition holds, as the dock does); Simulation then shows
/// its own default column, and the return to Toolpaths shows the
/// operator's values again.
#[test]
fn a_kept_value_does_not_leak_into_another_workspace() {
    let mut state = AppState::new();
    // O4: the app starts in Setup; this test is about Toolpaths.
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    for row in ROWS {
        let Some(default) = (row.default_for)(Workspace::Toolpaths) else {
            continue;
        };
        if row.radio || (!default && !row.precondition(&state).is_ready()) {
            continue;
        }
        registry::set_overlay(&mut state, row, !default);
    }
    let operator: Vec<bool> = ROWS.iter().map(|row| (row.get)(&state)).collect();
    assert!(registry::non_default_count(&state) > 0);

    registry::switch_workspace(&mut state, Workspace::Simulation);
    for row in ROWS {
        let Some(default) = registry::effective_default(&state, row, Workspace::Simulation) else {
            continue;
        };
        assert_eq!(
            (row.get)(&state),
            default,
            "`{}` shows its Simulation default, not the kept Toolpaths value",
            row.id
        );
    }
    assert_eq!(registry::non_default_count(&state), 0);

    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    let back: Vec<bool> = ROWS.iter().map(|row| (row.get)(&state)).collect();
    assert_eq!(
        back, operator,
        "Toolpaths shows the operator's values again"
    );
}

/// L11: a row that the operator did not change takes its default on each
/// entry, and an exit REPLACES the kept record: a row that the operator
/// puts back to its default is not held at the old value.
#[test]
fn a_row_the_operator_did_not_change_takes_its_default_on_each_entry() {
    let mut state = AppState::new();
    // O4: the app starts in Setup; this test is about Toolpaths.
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    let reach = registry::row("reach_map").unwrap();
    let grid = registry::row("grid").unwrap();
    let rapids = registry::row("rapids").unwrap();
    let cutting = registry::row("cutting_moves").unwrap();
    registry::toggle_overlay(&mut state, reach);

    for workspace in [
        Workspace::Simulation,
        Workspace::Setup,
        Workspace::Toolpaths,
        Workspace::Simulation,
        Workspace::Toolpaths,
    ] {
        registry::switch_workspace(&mut state, workspace);
        for row in [grid, rapids, cutting] {
            assert_eq!(
                Some((row.get)(&state)),
                (row.default_for)(workspace),
                "`{}` takes its {workspace:?} default",
                row.id
            );
        }
    }
    assert!(!(reach.get)(&state), "the changed row keeps its value");

    // The operator puts the grid off, then on again: the record follows.
    registry::set_overlay(&mut state, grid, false);
    registry::switch_workspace(&mut state, Workspace::Simulation);
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    assert!(!(grid.get)(&state));
    registry::set_overlay(&mut state, grid, true);
    registry::switch_workspace(&mut state, Workspace::Simulation);
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    assert!((grid.get)(&state), "the new exit replaced the old record");
    assert_eq!(registry::non_default_count(&state), 1, "Reach only");
}

/// A toolpath focus whose run holds a rest grid: the rest heatmap row is
/// Ready (`registry::rest_grid_info`).
fn focus_with_rest_grid(state: &mut AppState) {
    use rs_cam_core::maps::grid::GridSpec;
    use rs_cam_core::surface::rest_field::RestGrid;
    use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;
    use rs_cam_viz::state::runtime::{ToolpathRun, ToolpathRuntime};
    use rs_cam_viz::state::toolpath::{ToolpathId, ToolpathResult};
    use std::sync::Arc;
    let id = ToolpathId::from_raw(1);
    let _ = state.set_focus(rs_cam_viz::state::selection::Selection::Toolpath(id));
    let mut annotated = AnnotatedToolpath::new(rs_cam_core::toolpath::Toolpath::new());
    annotated.produced.rest_grid = Some(Arc::new(RestGrid {
        grid: GridSpec {
            nx: 2,
            ny: 2,
            origin_x: 0.0,
            origin_y: 0.0,
            cell_mm: 1.0,
        },
        rest: vec![0.5; 4],
        surface_z: vec![0.0; 4],
        threshold: 0.3,
    }));
    let mut rt = ToolpathRuntime::new(true);
    rt.run = ToolpathRun::Done(ToolpathResult {
        annotated: Arc::new(annotated),
        stats: Default::default(),
        debug_trace: None,
        semantic_trace: None,
        debug_trace_path: None,
        drill_op: None,
        lineage: Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
    });
    state.gui.toolpath_rt.insert(id, rt);
}

/// L11: `kept` never breaks the exclusivity of a surface. The kept values
/// go through `set_overlay`, so a kept rest heatmap clears the Reach that
/// the Toolpaths default switched on. A kept "on" whose precondition does
/// not hold now is skipped and stays in the record.
#[test]
fn a_kept_value_never_breaks_exclusivity() {
    let reach = registry::row("reach_map").unwrap();
    let rest = registry::row("rest_heatmap").unwrap();

    // The operator's choice: the rest heatmap in place of Reach.
    let mut state = AppState::new();
    // O4: the app starts in Setup; this test is about Toolpaths.
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    focus_with_rest_grid(&mut state);
    assert!(rest.precondition(&state).is_ready());
    registry::toggle_overlay(&mut state, rest);
    assert!((rest.get)(&state) && !(reach.get)(&state));
    registry::switch_workspace(&mut state, Workspace::Simulation);
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    assert!((rest.get)(&state), "the kept rest heatmap is back");
    assert_eq!(surface_on_count(&state, OverlaySurface::Model), 1);

    // A record that holds the rest heatmap only: the entry default puts
    // Reach on, and the kept value must clear it.
    let mut state = AppState::new();
    focus_with_rest_grid(&mut state);
    registry::switch_workspace(&mut state, Workspace::Simulation);
    state.overlays.kept = vec![(Workspace::Toolpaths, vec![("rest_heatmap", true)])];
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    assert!((rest.get)(&state) && !(reach.get)(&state));
    for surface in OverlaySurface::EXCLUSIVE {
        assert!(surface_on_count(&state, surface) <= 1, "{surface:?}");
    }

    // No rest grid now: the kept value is skipped and stays in the record.
    let mut state = AppState::new();
    registry::switch_workspace(&mut state, Workspace::Simulation);
    state.overlays.kept = vec![(Workspace::Toolpaths, vec![("rest_heatmap", true)])];
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    assert!(!(rest.get)(&state), "a refused kept value is skipped");
    assert_eq!(surface_on_count(&state, OverlaySurface::Model), 1);
    assert!(
        state
            .overlays
            .kept
            .iter()
            .any(|(ws, values)| *ws == Workspace::Toolpaths
                && values.contains(&("rest_heatmap", true))),
        "the skipped value stays in `kept`"
    );
}
