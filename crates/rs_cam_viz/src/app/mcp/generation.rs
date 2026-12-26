//! The MCP generation surface: add and generate a toolpath, apply feeds,
//! and plan or preview the multi-tool finishing ladder.
//!
//! Split out of `app/mcp.rs` (P4). Every item is a verbatim move; the
//! handlers stay reachable as `RsCamApp::mcp_*` because an inherent
//! `impl` compiles in any module of the crate.

use std::path::Path;

use rs_cam_mcp::server::json_str;

use crate::app::RsCamApp;
use crate::mcp_bridge::{McpResponse, ProgressUpdate, mutation_error_json};
use crate::state::selection::Selection;

use super::simulation::build_per_depth_pass_summary;
use super::{MultitoolDials, tier_feeds, tier_strategies};

/// The `basis.force_line` object of `get_suggest_rationale` (plan B6 §6).
///
/// The line comes from `Material::force_line`; `point` is the line at the
/// mean chip of the shipped cut (`CutterOpProfile::shipped_force_point`). On a refusal every
/// number is null and `refused` names the variant. `basic_specific_gravity`
/// is the printed FPL Table 5-5a `Gb` of a species with no Table 5-3a row;
/// it is null otherwise.
pub(super) fn force_line_json(
    material: &rs_cam_core::material::Material,
    point: Option<rs_cam_core::material::force_line::ForceAtPoint>,
) -> serde_json::Value {
    let result = material.force_line();
    let (headline, detail) = rs_cam_core::material::force_line::card_lines(&result);
    let line = result.as_ref().ok();
    let point = point.filter(|_| line.is_some());
    serde_json::json!({
        "headline": headline,
        "detail": detail,
        "source_id": line.map(|l| l.source_id()),
        "form": line.map(|l| l.form_id()),
        "ks_n_per_mm2": line.map(|l| l.ks_n_per_mm2()),
        "f_edge_n_per_mm": line.map(|l| l.f_edge_n_per_mm()),
        "grain_factor": line.map(|l| l.grain_factor()),
        "chip_range_mm": line.map(|l| {
            let (lo, hi) = l.chip_range_mm();
            [lo, hi]
        }),
        "specific_gravity": line.and_then(|l| l.specific_gravity()),
        "basic_specific_gravity": line.and_then(|l| l.basic_specific_gravity()),
        "density_kg_m3": line.and_then(|l| l.density_kg_m3()),
        "density_source": line.and_then(|l| l.density_source_text()),
        "evaluated_at": point.map(|p| serde_json::json!({
            "mean_chip_mm": p.mean_chip_mm,
            "chip_regime": p.chip_regime.wire_id(),
        })),
        "refused": result.as_ref().err().map(|r| r.variant_id()),
    })
}

/// The `basis` object of `get_suggest_rationale`: the support of the recipe
/// the profile ships, as the Feeds card states it. `Null` when Suggest
/// refused (no calculator result).
///
/// - Extrapolation P1 step 4: the support arm's card text. An off-size row
///   states its G1 claim (the scale, the rule, the range and the spread) in
///   `detail`, as the Feeds card does.
/// - Extrapolation P2 step 4: a capped hardness transfer lives on the
///   matched row, not on the support arm; `hardness` carries its card text,
///   so MCP states the cap as the card does.
/// - A3 (G3): a family transfer is a support arm (`FamilyTransferred`), so
///   its claim is in `headline` and `detail` too, joined with the size claim
///   when there is one. B5 (G6): a drill claim is a support arm
///   (`DrillTransferred`) in the same way.
/// - G6 ramp: `ramp.source` is the claim that does not use θ; `headline`,
///   `detail`, `arm` and `value_mm_min` come from the `RampFeed` record of
///   the funnel, which holds the number, the arm (the G6 chip, the G10
///   plunge slope, or no entry feed) and θ. A drill files no record, so
///   they are null.
/// - G10: `plunge.source` is the plunge basis (the claim or the named repo
///   rule); `plunge.value_mm_min` is the plunge that ships;
///   `plunge.re_derived` is the funnel's `PlungeReDerived` record
///   ({from_mm_min, to_mm_min, binding}), or null when the plunge did not
///   move. `entry` is one {headline, detail, caution} per entry note of the
///   `RampFeed` record, in card order (empty when there is no record).
/// - B6: `force_line` is the material's one force line (plan §6), evaluated
///   at the mean chip of the cut Suggest ships; on a refusal every number is
///   null and `refused` names the variant.
/// - P23b: `rpm` also holds the speeds an apply writes: `rpm`,
///   `feed_mm_min`, `plunge_mm_min`, `ramp_feed_mm_min`, and the feed terms
///   `chip_load_mm`, `flutes`, `radial_lift`; they need no power figure.
///   P23d: `slot_ring_feed_mm_min`, the feed of the first ring of each level
///   of a contour Pocket (the op feed over the lift); null on other ops.
/// - P21c: `rpm` is the Suggest RPM; under `constant_chip` it carries
///   `binding` and `limits` ({limit, label, rpm}; a `null` rpm is a limit
///   that admits every RPM of the spindle).
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "projection: only the named variant(s) carry this (named: SuggestWarning::RampFeed); projection: only the named variant(s) carry this (named: SuggestWarning::PlungeReDerived)"
)]
pub fn suggest_basis_json(
    profile: &rs_cam_core::feeds::profile::CutterOpProfile<'_>,
) -> serde_json::Value {
    use rs_cam_core::feeds::suggest::SuggestWarning;

    let Some(feeds) = profile.feeds.as_ref() else {
        return serde_json::Value::Null;
    };
    let ramp_warning = profile.warnings.iter().find_map(|w| match w {
        SuggestWarning::RampFeed { record, notes, .. } => Some((record, notes)),
        _ => None,
    });
    let ramp_record = ramp_warning.map(|(record, _)| record);
    let re_derived = profile.warnings.iter().find_map(|w| match w {
        SuggestWarning::PlungeReDerived {
            from_mm_min,
            to_mm_min,
            binding,
        } => Some(serde_json::json!({
            "from_mm_min": from_mm_min,
            "to_mm_min": to_mm_min,
            // The variant name, as the FM1 `plunge_binding` column prints
            // it: "Rule", "TipCap", "PrintedStraight" or "Feed".
            "binding": format!("{binding:?}"),
        })),
        _ => None,
    });
    let entry: Vec<serde_json::Value> = ramp_warning
        .map(|(_, notes)| {
            notes
                .as_slice()
                .iter()
                .map(|note| {
                    serde_json::json!({
                        "headline": note.headline,
                        "detail": note.detail,
                        "caution": note.caution,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let (headline, detail) = feeds.support.card_text();
    let hardness = feeds
        .matched_lut_row
        .as_ref()
        .and_then(|row| row.hardness_basis.card_text())
        .map(|(headline, detail)| serde_json::json!({ "headline": headline, "detail": detail }));
    // P16 item 8: the vendor band (the Q3 tie is a band of two). One core
    // record; the CLI `suggest` record's `profile.vendor_band` is the same.
    let vendor_band = feeds
        .vendor_band()
        .map(rs_cam_core::feeds::vendor_lookup::VendorBand::to_json);
    let (ramp_source_headline, ramp_source_detail) = feeds.ramp.card_text();
    let (ramp_headline, ramp_detail) = ramp_record.map(|record| record.card_text()).unzip();
    let (plunge_headline, plunge_detail) = feeds.plunge.card_text();
    // The cut Suggest ships, else the input operation (P14, review M9: the
    // core doors the GUI card and the CLI read).
    let shipped_operation = profile.shipped_operation();
    let force_line = force_line_json(profile.material, profile.shipped_force_point());
    let shipped_power = profile
        .shipped_power()
        .map_or(serde_json::Value::Null, |figure| {
            rs_cam_core::feeds::operating_point::shipped_power_json(&figure)
        });
    // P21c: the Suggest RPM, with the constant-chip choice when one exists.
    // P23b: the same object holds the speeds that an apply writes
    // (`CutterOpProfile::suggested_speeds`, the record the CLI prints), so
    // the RPM and the feed are printed together on every op, with or
    // without a power figure.
    let mut rpm = feeds.rpm_choice.as_ref().map_or_else(
        || serde_json::json!({ "value": feeds.rpm }),
        rs_cam_core::feeds::RpmChoice::to_json,
    );
    if let Some(fields) = rpm.as_object_mut() {
        // Row 15b: where the RPM comes from (the CLI `rpm_basis`).
        let _ = fields.insert(
            "basis".to_owned(),
            serde_json::json!(feeds.bases.rpm.text_with_inputs()),
        );
    }
    if let (Some(fields), Some(speeds)) = (rpm.as_object_mut(), profile.suggested_speeds()) {
        let _ = fields.insert("rpm".to_owned(), serde_json::json!(speeds.rpm));
        let _ = fields.insert(
            "feed_mm_min".to_owned(),
            serde_json::json!(speeds.feed_mm_min),
        );
        let _ = fields.insert(
            "plunge_mm_min".to_owned(),
            serde_json::json!(speeds.plunge_mm_min),
        );
        let _ = fields.insert(
            "ramp_feed_mm_min".to_owned(),
            serde_json::json!(speeds.ramp_feed_mm_min),
        );
        let _ = fields.insert(
            "chip_load_mm".to_owned(),
            serde_json::json!(speeds.chip_load_mm),
        );
        let _ = fields.insert("flutes".to_owned(), serde_json::json!(speeds.flutes));
        let _ = fields.insert(
            "radial_lift".to_owned(),
            serde_json::json!(speeds.radial_lift),
        );
        let _ = fields.insert(
            "slot_ring_feed_mm_min".to_owned(),
            serde_json::json!(speeds.slot_ring_feed_mm_min),
        );
    }
    serde_json::json!({
        "headline": headline,
        "detail": detail,
        "hardness": hardness,
        "vendor_band": vendor_band,
        "rpm": rpm,
        "force_line": force_line,
        // P14 (review M9): the power at the shipped cut, the CLI
        // `suggest` record's `shipped_power` object.
        "shipped_power": shipped_power,
        // P11c (D13 item 6): the machine class and how the rigidity values
        // (the depth caps, the slot cap, the adaptive width) are known. The
        // CLI `suggest` record prints the same two texts.
        "machine": {
            "class": profile.machine.class.label(),
            "rigidity_basis": profile.machine.rigidity_basis().text(),
        },
        "plunge": {
            "source": {
                "headline": plunge_headline,
                "detail": plunge_detail,
            },
            "value_mm_min": shipped_operation.plunge_rate(),
            "re_derived": re_derived,
        },
        "entry": entry,
        "ramp": {
            "source": {
                "headline": ramp_source_headline,
                "detail": ramp_source_detail,
            },
            "headline": ramp_headline,
            "detail": ramp_detail,
            "arm": ramp_record.map(|record| record.arm_name()),
            "value_mm_min": ramp_record.and_then(|record| record.value()),
        },
    })
}

impl RsCamApp {
    /// v3.2 (2026-06-04): Combined-Suggest rationale for the toolpath
    /// at `index`. Returns a [`rs_cam_core::feeds::rationale::SuggestRationale`]
    /// payload as JSON describing every pass the orchestrator ran and
    /// why each parameter landed where it did (DPP back-off,
    /// chipload-target feed lift, runtime-stepover floor, etc.).
    ///
    /// Shares the GUI feeds modal's invocation via
    /// `ProjectSession::cutter_op_profile` (T10 dedup) so the agent and
    /// the operator see the same surface. Does *not* mutate the
    /// project — the agent decides whether to follow up with
    /// `set_toolpath_param`.
    pub(super) fn mcp_get_suggest_rationale(&self, index: usize) -> String {
        let state = self.controller.state();
        let Some(tc) = state.session().toolpath_config_at(index) else {
            return json_str(serde_json::json!({
                "error": format!("Toolpath index {index} not found")
            }));
        };
        let Some(profile) = state.session().cutter_op_profile(tc) else {
            return json_str(serde_json::json!({
                "error": match tc.tool_id {
                    Some(tool_id) => format!("Tool {tool_id} for toolpath {} not found", tc.id),
                    None => format!(
                        "Toolpath {} has no tool. Set one with `set_toolpath_tool`.",
                        tc.id
                    ),
                }
            }));
        };
        match profile.feasibility {
            Ok(()) => {
                let rationale = rs_cam_core::feeds::rationale::SuggestRationale::from_warnings(
                    &profile.warnings,
                );
                let mut basis = suggest_basis_json(&profile);
                // P21c (A3): the share of the fed time of the generated
                // toolpath at the commanded feed. A report, no cap; `null`
                // before generation or with no machine kinematics.
                if let Some(rpm) = basis.get_mut("rpm").and_then(|v| v.as_object_mut()) {
                    let share = state.session().reached_feed_share_at(index);
                    let _ = rpm.insert(
                        "reached_feed_share".to_owned(),
                        share.map_or(serde_json::Value::Null, |s| {
                            serde_json::json!({
                                "share": s.share(),
                                "fed_time_s": s.fed_time_s,
                                "at_feed_time_s": s.at_feed_time_s,
                            })
                        }),
                    );
                }
                json_str(serde_json::json!({
                    "toolpath_id": tc.id,
                    "toolpath_name": tc.name,
                    "basis": basis,
                    "rationale": serde_json::to_value(&rationale).unwrap_or_default(),
                    // P29-10: the RPM rows of the one door, beside
                    // `basis.rpm.limits`.
                    "limit_rows": rpm_limit_rows_json(state.session(), index),
                }))
            }
            Err(e) => json_str(serde_json::json!({
                "toolpath_id": tc.id,
                "toolpath_name": tc.name,
                "error": format!("Suggest refused: {e}"),
            })),
        }
    }

    /// Strategy advisor (`STRATEGY_ADVISOR_2026-06-17`): plan each candidate
    /// clearing strategy for the Adaptive3d toolpath at `index` at its
    /// load-limited params and recommend the one with the minimum
    /// acceleration-aware wall-clock. Returns chosen strategy, the binding
    /// regime as the *why*, every candidate ranked by wall-clock, and the
    /// speed margin. Heavy (plans one toolpath per candidate) and runs
    /// synchronously, so the GUI is unresponsive while it computes. Does not
    /// mutate the project.
    /// Start the strategy advisor as a `Job`, and hold the caller's
    /// oneshot until the lane answers (WP14a).
    ///
    /// Step (i) runs here, on the frame loop: it resolves the generation
    /// inputs and captures every other session read, so a refusal still
    /// appears at submit time with core's own wording. Step (ii) — the
    /// candidate planning, simulation and modulation, which is tens of
    /// seconds — runs on the `Job` lane holding no session, so the GUI
    /// stays usable.
    pub(super) fn mcp_recommend_clearing_strategy(
        &mut self,
        index: usize,
        response_tx: tokio::sync::oneshot::Sender<McpResponse>,
    ) {
        // §22 ruling 3: a FRESH flag per submit. The lane maps "cancel this
        // job" onto it.
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started = self.controller.state_mut().start_job(
            rs_cam_core::session::Job::RecommendClearingStrategy(
                rs_cam_core::session::RecommendClearingStrategyArgs { index },
            ),
            &cancel,
        );
        let handle = match started {
            Ok(handle) => handle,
            Err(e) => {
                let _ = response_tx.send(McpResponse {
                    result: Ok(json_str(serde_json::json!({
                        "error": format!("{e}"),
                    }))),
                });
                return;
            }
        };
        self.controller.submit_mcp_job(
            handle,
            cancel,
            crate::mcp_bridge::McpJobRender::StrategyRecommendation { index },
            response_tx,
        );
    }

    pub(super) fn mcp_get_tool_load_report(&self) -> String {
        let state = self.controller.state();
        // The cut trace is held in viz simulation state, not in
        // `session.simulation`. Pull it from there so chipload/power can be
        // evaluated against the active simulation run. S7-L12: only while
        // the core holds the run on screen; else the answer after Reset.
        let current_trace = state.simulation.current_cut_trace_arc(state.session());
        let sim_trace = current_trace.map(std::sync::Arc::as_ref);
        // The session memo, so this answer and the GUI panels read one
        // report (GUI/MCP number parity).
        let report = state.simulation.current_load_report(state.session());

        // Per-DepthPass MRR/feed/engagement histogram (S2.5). Keyed by
        // toolpath raw id, then a list of one entry per `SpanKind::DepthPass`
        // span, in span order (pass 0, pass 1, …). Lets agents distinguish
        // the high-DOC first pass from the steady-state passes for any
        // multi-pass operation without re-grouping the raw sample stream.
        let per_depth_pass = build_per_depth_pass_summary(state, sim_trace);

        // F5 — first-look summary so a single MCP read answers
        // "what's broken in this project?" without folding the
        // per-toolpath array.
        //
        // Roadmap F.11 — name resolver populates
        // `exceeds_breakdown[].toolpath_name` so agents don't need a
        // second `list_toolpaths()` round-trip to label each entry.
        let summary_value = serde_json::to_value(report.summary(|id| {
            state
                .session()
                .toolpath_configs()
                .iter()
                .find(|tc| tc.id == id)
                .map(|tc| tc.name.clone())
        }))
        .unwrap_or(serde_json::Value::Null);
        let load_value = serde_json::to_value(&report).unwrap_or(serde_json::Value::Null);
        json_str(serde_json::json!({
            "summary": summary_value,
            "load_report": load_value,
            "per_depth_pass": per_depth_pass,
            // P29-10: the verdict rows of the one door, beside
            // `load_report`.
            "limit_rows": load_report_limit_rows_json(state.session(), current_trace),
            // P30-1: the record of the feeds that an export emits now, one
            // per toolpath with a result (`ProjectSession::emitted_feeds`,
            // the record of the G-code header).
            "emitted_feeds": emitted_feeds_json(state.session()),
        }))
    }

    /// F3.1 — add a toolpath through the GUI's own path (PLAN.md §5).
    ///
    /// Calls `AppController::handle_add_toolpath`, the handler the Add
    /// menu item in `ui/toolpath_panel.rs` reaches through
    /// `AppEvent::AddToolpath`. That event's arm in
    /// `handle_internal_event` calls this handler and nothing else, so
    /// the two routes run one body; WP28 reads the handler directly
    /// because the arm returns `()` and the reply needs the command's
    /// `Effects`. None of that binding logic is reimplemented here: if
    /// the GUI path and a direct core add ever disagree, this tool shows
    /// the disagreement rather than hiding it.
    ///
    /// The handler returns `()` and reports a refusal ONLY by pushing a
    /// toast, so the refusal text is read back off the notification stack
    /// — the same stack `get_notifications` (F3.5) publishes, through the
    /// same `AppController::notifications` accessor.
    pub(super) fn mcp_add_toolpath_via_gui(
        &mut self,
        op_type: rs_cam_core::compute::catalog::OperationType,
        setup_index: Option<usize>,
        model_id: Option<usize>,
    ) -> String {
        // The GUI reads the target setup from the CURRENT SELECTION, so
        // honour `setup_index` the way a click does: select the setup,
        // then raise the event. Refuse an out-of-range index BEFORE
        // dispatching, so a typo never reaches the GUI path and never
        // produces a toast.
        if let Some(setup_index) = setup_index {
            let setups = self.controller.state().session().list_setups();
            let Some(setup) = setups.get(setup_index) else {
                let count = setups.len();
                return self.mcp_mutation_error(
                    format!("Error: setup index {setup_index} not found ({count} setups)"),
                    Some("setup_index"),
                );
            };
            let setup_id = setup.id;
            self.controller.set_focus(Selection::Setup(setup_id));
        }

        let before = self.mcp_diagnostic_snapshot();
        let ids_before: std::collections::HashSet<rs_cam_core::ToolpathId> = self
            .controller
            .state()
            .session()
            .toolpath_configs()
            .iter()
            .map(|tc| tc.id)
            .collect();
        let toasts_before = self.controller.notifications().len();

        // The Add menu's own handler, which `handle_internal_event`'s
        // `AppEvent::AddToolpath` arm calls and nothing else. It reports
        // the command's `Effects` so the reply can name the set the
        // setter dropped (WP28); the arm itself returns `()`.
        // Q7: `model_id` is the model the operator would select in the
        // Setup rail; the core rule takes it when it serves the op.
        let effects = self
            .controller
            .add_toolpath_with_model(op_type, model_id.map(rs_cam_core::ids::ModelId::from_wire));

        // Whatever this call put on the stack. The GUI add path pushes at
        // most one, but read the tail rather than assuming a count.
        let pushed: Vec<serde_json::Value> = self
            .controller
            .notifications()
            .iter()
            .enumerate()
            .skip(toasts_before)
            .map(|(i, n)| Self::notification_json(i, n))
            .collect();

        let created = self
            .controller
            .state()
            .session()
            .toolpath_configs()
            .iter()
            .enumerate()
            .find(|(_, tc)| !ids_before.contains(&tc.id))
            .map(|(index, tc)| {
                let session = self.controller.state().session();
                let tool_name = session
                    .tools()
                    .iter()
                    .find(|t| Some(t.id) == tc.tool_id)
                    .map(|t| t.name.clone());
                let model_name = session
                    .models()
                    .iter()
                    .find(|m| m.id == tc.model_id)
                    .map(|m| m.name.clone());
                let setup_index = session
                    .list_setups()
                    .iter()
                    .position(|s| s.toolpath_indices().contains(&index));
                // R2: the no-tool state, or null when the op has a tool.
                let no_tool = session.no_tool_state(index);
                serde_json::json!({
                    "index": index,
                    "id": tc.id.raw(),
                    "name": tc.name,
                    "operation": tc.operation.op_type().kind_str(),
                    "setup_index": setup_index,
                    "tool_id": tc.tool_id,
                    "tool_name": tool_name,
                    "no_tool": no_tool,
                    "model_id": tc.model_id,
                    "model_name": model_name,
                })
            });

        // The refusal text IS the toast. Nothing else carries it.
        let refusal = pushed
            .iter()
            .find(|n| n.get("severity").and_then(|s| s.as_str()) != Some("info"))
            .and_then(|n| n.get("message").and_then(|m| m.as_str()))
            .map(str::to_owned);

        match created {
            Some(created) => {
                // WP28: the set the `AddToolpath` command's setter
                // dropped. An append moves one revision, so this reads
                // the created index. `apply_quietly` already stamped it
                // on the view, and the operator route reads the same
                // answer. The old helper answered from a tag and named
                // EVERY toolpath.
                let stale: Vec<usize> = effects
                    .as_ref()
                    .map(|effects| effects.stale.iter().copied().collect())
                    .unwrap_or_default();
                let index = created.get("index").and_then(serde_json::Value::as_u64);
                self.mcp_mutation_result(
                    match index {
                        Some(i) => format!("Added toolpath at index {i} through the GUI add path."),
                        None => "Added toolpath through the GUI add path.".to_owned(),
                    },
                    serde_json::json!({
                        "created": created,
                        "refusal": serde_json::Value::Null,
                        "notifications": pushed,
                    }),
                    stale,
                    &before,
                )
            }
            None => {
                let summary = refusal.clone().unwrap_or_else(|| {
                    "The GUI add path created no toolpath and pushed no toast.".to_owned()
                });
                // Same refusal document every mutation uses, plus the two
                // fields that make this one diagnosable: nothing was
                // created, and here is exactly what the operator saw.
                let mut doc: serde_json::Value =
                    serde_json::from_str(&mutation_error_json(&summary, None))
                        .unwrap_or_else(|_| serde_json::json!({ "ok": false, "summary": summary }));
                if let Some(obj) = doc.as_object_mut() {
                    obj.insert("created".to_owned(), serde_json::Value::Null);
                    obj.insert(
                        "refusal".to_owned(),
                        refusal.map_or(serde_json::Value::Null, serde_json::Value::String),
                    );
                    obj.insert("notifications".to_owned(), serde_json::Value::Array(pushed));
                }
                json_str(doc)
            }
        }
    }

    /// Phase O — the machine-readable planner trigger. Validates, resolves the
    /// model, then hands off to the controller reconciler Phase U's dialog
    /// will share.
    pub(super) fn mcp_plan_multitool_finishing(
        &mut self,
        spec: &rs_cam_mcp::server::PlanMultitoolFinishingParam,
    ) -> String {
        let plan_spec = match self.multitool_plan_spec(
            spec.setup_index,
            spec.model_id,
            &spec.tool_ids,
            &MultitoolDials {
                cell_mm: spec.cell_mm,
                tolerance_mm: spec.tolerance_mm,
                margin_mm: spec.margin_mm,
                cusp_height_mm: spec.cusp_height_mm,
                coarseness: spec.coarseness,
                overlap_mm: spec.overlap_mm,
                max_regions_per_tier: spec.max_regions_per_tier,
                coarse_skips_fine_islands: spec.coarse_skips_fine_islands,
                monotone_cell_decomposition: spec.monotone_cell_decomposition,
                tier_strategies: spec.tier_strategies.clone(),
                tier_feeds: spec.tier_feeds.clone(),
            },
        ) {
            Ok(plan_spec) => plan_spec,
            Err(message) => return Self::mcp_plan_error(&message),
        };

        let outcome = match self.controller.apply_multitool_plan(&plan_spec) {
            Ok(outcome) => outcome,
            Err(e) => return Self::mcp_plan_error(&e),
        };

        let session = self.controller.state().session();
        let emitted: Vec<serde_json::Value> = outcome
            .toolpath_ids
            .iter()
            .filter_map(|id| {
                session
                    .find_toolpath_config_by_id(*id)
                    .map(|(index, tc)| (index, tc, *id))
            })
            .map(|(index, tc, id)| {
                serde_json::json!({
                    "index": index,
                    "id": id.raw(),
                    "name": tc.name,
                    "tier": tc.planner_origin.as_ref().map(|o| o.tier),
                    "tool_id": tc.tool_id,
                })
            })
            .collect();
        let replaced: Vec<usize> = outcome.replaced.iter().map(|id| id.raw()).collect();

        // Three-valued, and the wire says which: `null` = not measured (no
        // cached tier map for this ladder and these dials — planning builds
        // none), `[]` = measured and every band is inside the bound.
        let band_advisories: Option<Vec<String>> = outcome
            .band_advisories
            .as_ref()
            .map(|list| list.iter().map(ToString::to_string).collect());

        json_str(serde_json::json!({
            "ok": true,
            "plan_id": outcome.plan_id,
            "emitted": emitted,
            "replaced": replaced,
            "band_advisories": band_advisories,
            "note": "Nothing is generated yet — each tier resolves its islands lazily. Call \
                     generate_all with fixpoint on and a simulation_resolution_mm to run the \
                     whole coarse-to-fine rest-stock chain in one call. `band_advisories` \
                     is null when no tier map was cached for these dials — call \
                     preview_tier_map first to measure the overlap band; an empty list \
                     means measured and healthy.",
        }))
    }

    fn mcp_plan_error(message: &str) -> String {
        json_str(serde_json::json!({
            "ok": false,
            "error": format!("plan_multitool_finishing: {message}"),
        }))
    }

    fn mcp_preview_error(message: &str) -> String {
        json_str(serde_json::json!({
            "ok": false,
            "modified": false,
            "error": format!("preview_tier_map: {message}"),
        }))
    }

    /// The validation + dial resolution `plan_multitool_finishing` and
    /// `preview_tier_map` share.
    ///
    /// ONE site, because the two tools exist to describe the SAME job: an
    /// agent that previews at one set of defaults and plans at another is
    /// looking at a picture of a different job, and nothing on either surface
    /// would say so. The error strings carry no tool name — each caller
    /// prefixes its own.
    fn multitool_plan_spec(
        &self,
        setup_index: usize,
        model_id: Option<usize>,
        tool_ids: &[usize],
        dials: &MultitoolDials,
    ) -> Result<rs_cam_core::session::MultitoolPlanSpec, String> {
        let session = self.controller.state().session();

        if setup_index >= session.list_setups().len() {
            return Err(format!(
                "setup_index {setup_index} does not exist — the project has {} setup(s).",
                session.list_setups().len()
            ));
        }
        if tool_ids.is_empty() {
            return Err(
                "tool_ids is empty — the ladder needs at least one tool, coarsest first."
                    .to_owned(),
            );
        }
        let known: Vec<usize> = session.tools().iter().map(|t| t.id.raw()).collect();
        if let Some(missing) = tool_ids.iter().copied().find(|id| !known.contains(id)) {
            return Err(format!(
                "tool_id {missing} does not match any tool in this project (have {known:?}). \
                 These are library tool ids, not indices."
            ));
        }

        // The setup names no model of its own, so "the setup's model" is the
        // project's model when there is exactly one. Two is ambiguous and is
        // refused rather than resolved by position.
        let model_id = match model_id {
            Some(id) => {
                let Some(model) = session.models().iter().find(|m| m.id.raw() == id) else {
                    let available: Vec<usize> =
                        session.models().iter().map(|m| m.id.raw()).collect();
                    return Err(format!(
                        "model_id {id} does not exist — the project has {available:?}."
                    ));
                };
                model.id
            }
            None => match session.models() {
                [] => {
                    return Err(
                        "no model imported — the tier map is measured against one.".to_owned()
                    );
                }
                [only] => only.id,
                models => {
                    let available: Vec<usize> = models.iter().map(|m| m.id.raw()).collect();
                    return Err(format!(
                        "this project has {} models ({available:?}), so `model_id` is required \
                         — it is not guessed.",
                        models.len()
                    ));
                }
            },
        };

        // The remaining fields (raw close radius / min island area, rim
        // erosion) stay at their core derivation; `coarseness` is the one
        // knob the operator turns and it scales both.
        // The PLAN's island defaults (they carry the plan's hole fill), not
        // the bare `TierIslandParams` ones.
        let plan_defaults = rs_cam_core::session::MultitoolPlanSpec::default();
        let island_defaults = plan_defaults.islands;
        let islands = rs_cam_core::maps::tier_islands::TierIslandParams {
            coarseness: dials.coarseness.unwrap_or(island_defaults.coarseness),
            overlap_mm: dials.overlap_mm.unwrap_or(island_defaults.overlap_mm),
            max_regions_per_tier: dials
                .max_regions_per_tier
                .unwrap_or(island_defaults.max_regions_per_tier),
            ..island_defaults
        };

        // Unset dials fall back to the CORE's own defaults, never to numbers
        // copied here: a second copy is a second thing to drift.
        Ok(rs_cam_core::session::MultitoolPlanSpec {
            setup_index,
            model_id,
            tool_ids: tool_ids
                .iter()
                .map(|&id| rs_cam_core::ids::ToolId::from_wire(id))
                .collect(),
            cell_mm: dials.cell_mm.unwrap_or(plan_defaults.cell_mm),
            tolerance_mm: dials.tolerance_mm.unwrap_or(plan_defaults.tolerance_mm),
            margin_mm: dials.margin_mm.unwrap_or(plan_defaults.margin_mm),
            cusp_height_mm: dials.cusp_height_mm.unwrap_or(plan_defaults.cusp_height_mm),
            // Not a dial: the core plan default (`Formed` since 2026-12-06; the
            // field doc of `MultitoolPlanSpec::treatment` gives the
            // measurement). The GUI dialog seeds from the same default.
            treatment: plan_defaults.treatment,
            islands,
            coarse_skips_fine_islands: dials
                .coarse_skips_fine_islands
                .unwrap_or(plan_defaults.coarse_skips_fine_islands),
            // C2. Same `None` = the caller did not say = the CORE default
            // (off) rule as every dial above it.
            monotone_cell_decomposition: dials
                .monotone_cell_decomposition
                .unwrap_or(plan_defaults.monotone_cell_decomposition),
            tier_strategies: tier_strategies(dials.tier_strategies.as_deref()),
            tier_feeds: tier_feeds(dials.tier_feeds.as_deref()),
        })
    }

    /// Phase U item 2 — the agent-visible preview twin of the planner.
    ///
    /// A pure READ: it builds the tier map and its islands and reports them.
    /// Nothing is emitted, no parameter moves, no result is invalidated — the
    /// reply says `modified: false` and that is a statement about this
    /// function, not a hope. It takes `&self` so that stays true by type.
    /// Start the tier-map preview as a `Job`, and hold the caller's
    /// oneshot until the lane answers (WP14a).
    ///
    /// Step (i) runs here, on the frame loop: it resolves the dials, checks
    /// the SVG destination and captures the ladder and the geometry, so
    /// every refusal still appears at submit time. Step (ii) — the
    /// full-grid residual walk, tens of seconds per ladder tool — runs on
    /// the `Job` lane holding no session.
    ///
    /// The SVG write is NOT part of the job. It is a viz-side step the
    /// drain takes after the answer arrives.
    pub(super) fn mcp_preview_tier_map(
        &mut self,
        spec: &rs_cam_mcp::server::PreviewTierMapParam,
        response_tx: tokio::sync::oneshot::Sender<McpResponse>,
    ) {
        let plan_spec = match self.multitool_plan_spec(
            spec.setup_index,
            spec.model_id,
            &spec.tool_ids,
            &MultitoolDials {
                cell_mm: spec.cell_mm,
                tolerance_mm: spec.tolerance_mm,
                margin_mm: spec.margin_mm,
                cusp_height_mm: spec.cusp_height_mm,
                coarseness: spec.coarseness,
                overlap_mm: spec.overlap_mm,
                max_regions_per_tier: spec.max_regions_per_tier,
                // The skip dial moves tier 0's BOUNDARY, not the islands,
                // so the island preview does not change with it — but it
                // is threaded through (not swallowed) so the previewed
                // spec IS the planned spec, per the param's parity
                // contract and the dial-parity sentry.
                coarse_skips_fine_islands: spec.coarse_skips_fine_islands,
                // C2 is likewise an EMISSION dial — it changes what a
                // tier's shallow band emits, not the island map — and is
                // threaded through for the same dial-parity contract.
                monotone_cell_decomposition: spec.monotone_cell_decomposition,
                // Strategies do not move the island map; threaded (not
                // swallowed) for the dial-parity contract, same as the two
                // emission dials above.
                tier_strategies: spec.tier_strategies.clone(),
                // The feeds do not move the island map either; threaded
                // for the dial-parity contract. The preview does not
                // check them.
                tier_feeds: spec.tier_feeds.clone(),
            },
        ) {
            Ok(plan_spec) => plan_spec,
            Err(message) => {
                Self::send_preview_error(response_tx, &message);
                return;
            }
        };

        // Checked BEFORE the walk: a residual map is tens of seconds of work,
        // and finding out afterwards that the destination does not exist
        // spends all of it to produce an error.
        if let Some(path) = spec.svg_path.as_deref()
            && let Err(message) = Self::validate_svg_out_path(path)
        {
            Self::send_preview_error(response_tx, &message);
            return;
        }

        let setup_index = plan_spec.setup_index;
        let model_id = plan_spec.model_id;
        // §22 ruling 3: a FRESH flag per submit. The walk polls it at grid-row
        // granularity, so Cancel is honest for the whole of it.
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started = self.controller.state_mut().start_job(
            rs_cam_core::session::Job::PreviewTierMap(rs_cam_core::session::PreviewTierMapArgs {
                spec: Box::new(plan_spec),
            }),
            &cancel,
        );
        let handle = match started {
            Ok(handle) => handle,
            Err(e) => {
                Self::send_preview_error(response_tx, &e.to_string());
                return;
            }
        };
        self.controller.submit_mcp_job(
            handle,
            cancel,
            crate::mcp_bridge::McpJobRender::TierMapPreview {
                setup_index,
                model_id: model_id.raw(),
                svg_path: spec.svg_path.clone(),
            },
            response_tx,
        );
    }

    /// Answer a `preview_tier_map` refusal on the caller's own oneshot.
    fn send_preview_error(response_tx: tokio::sync::oneshot::Sender<McpResponse>, message: &str) {
        let _ = response_tx.send(McpResponse {
            result: Ok(Self::mcp_preview_error(message)),
        });
    }

    /// Refuse an SVG destination rather than creating a directory tree the
    /// operator did not ask for, or writing a `.svg` that is not one.
    fn validate_svg_out_path(path: &str) -> Result<(), String> {
        if path.is_empty() {
            return Err("svg_path is empty.".to_owned());
        }
        if !path.ends_with(".svg") {
            return Err(format!(
                "svg_path must end in `.svg` — got `{path}`. This writes an SVG, not a PNG or \
                 an HTML dump."
            ));
        }
        // A bare filename resolves against the GUI process's working
        // directory, which is rarely where the caller means.
        let Some(dir) = Path::new(path)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        else {
            return Err(format!(
                "svg_path `{path}` names no directory. Pass an absolute path — a bare \
                 filename lands in the GUI process's working directory."
            ));
        };
        if !dir.is_dir() {
            return Err(format!(
                "svg_path's directory `{}` does not exist. It is not created — pass a \
                 directory that is already there.",
                dir.display()
            ));
        }
        Ok(())
    }

    /// `apply_feeds` — the agent's entry to the one application funnel
    /// (Checkpoint I-5, 2026-08-12).
    ///
    /// A-3's census §2f recorded that the MCP surface had **no** apply tool at
    /// all: `get_suggest_rationale` is read-only and says so,
    /// `set_spindle_strategy` states it mutates nothing, and the only agent
    /// write was `set_toolpath_param` — a raw operator write that is neither
    /// feeds-validated nor invariant-funnelled. An agent therefore held the
    /// old modal's contract with none of the modal's preview. This gives it
    /// the properties panel's contract instead, and unlike a GUI button it
    /// must name its scope.
    ///
    /// A refused pairing returns a mutation **error** carrying the engine's
    /// own refusal text. It must never read as a successful no-op: an agent
    /// that cannot distinguish "applied" from "declined" will re-simulate and
    /// conclude the recommendation did nothing.
    pub(super) fn mcp_apply_feeds(
        &mut self,
        index: usize,
        pick: Option<rs_cam_mcp::server::PickParam>,
    ) -> String {
        let before = self.mcp_diagnostic_snapshot();
        // F166: the wire takes the enum, so no token is parsed here.
        let parsed = pick.map(rs_cam_core::feeds::envelope::PickRequest::from);
        let pick_token = pick.map_or("none", rs_cam_mcp::server::PickParam::token);
        let Some(toolpath_id) = self
            .controller
            .state()
            .session()
            .toolpath_configs()
            .get(index)
            .map(|tc| tc.id)
        else {
            return self.mcp_mutation_error(
                format!("Error: toolpath index {index} not found"),
                Some("index"),
            );
        };
        let effects = match self
            .controller
            .apply_feeds_recommendation(toolpath_id, parsed)
        {
            Ok(effects) => effects,
            Err(why) => {
                return self.mcp_mutation_error(
                    format!("Error: nothing applied to toolpath {index} — Suggest refused: {why}"),
                    Some("index"),
                );
            }
        };
        // F114: the funnel applies core's `Command::ApplyFeeds`, the row
        // the GUI and the CLI apply, so the agent writes the same values
        // (the drill peck included).
        // WP28: the funnel runs `ReplaceToolpathConfig` and stamps its
        // own `Effects::stale`, so the reply names the edited toolpath
        // AND the downstream results the stock chain dropped. The old
        // helper named the edited index alone (N15).
        let stale: Vec<usize> = effects.stale.iter().copied().collect();
        // D4: the apply accepts the rules with no source that the written
        // values read; the reply names them. K6: a pick outside the
        // envelope warns and names the binding limit.
        let warnings = &effects.feeds_warnings;
        let unsourced_rows: Vec<String> = warnings
            .iter()
            .filter_map(|w| {
                if let rs_cam_core::feeds::suggest::SuggestWarning::UnsourcedRowsAccepted { rows } =
                    w
                {
                    Some(rows.clone())
                } else {
                    None
                }
            })
            .flatten()
            .collect();
        let outside_envelope = warnings.iter().find_map(|w| {
            if let rs_cam_core::feeds::suggest::SuggestWarning::OutsideEnvelope {
                binding,
                ap_mm,
                ae_mm,
            } = w
            {
                // P29-10 10i (lead ruling 4): no margin from the placement;
                // the stated row with `check.binding` holds the number.
                Some(serde_json::json!({
                    "binding": binding.label(),
                    "ap_mm": ap_mm,
                    "ae_mm": ae_mm,
                }))
            } else {
                None
            }
        });
        let applied = self
            .controller
            .state()
            .session()
            .toolpath_configs()
            .get(index)
            .map(|tc| {
                serde_json::json!({
                    "pick": pick_token,
                    "changes_the_cut": parsed.is_some(),
                    "unsourced_rows": unsourced_rows,
                    "outside_envelope": outside_envelope,
                    "feed_rate": tc.operation.feed_rate(),
                    "plunge_rate": tc.operation.plunge_rate(),
                    "spindle_rpm": tc.operation.spindle_rpm(),
                    "stepover": tc.operation.stepover(),
                    "depth_per_pass": tc.operation.depth_per_pass(),
                    "ramp_feed_rate": tc.operation.ramp_feed_rate(),
                })
            })
            .unwrap_or(serde_json::Value::Null);
        let cut_note = if parsed.is_none() {
            "Cut geometry (DOC/WOC) unchanged."
        } else {
            "CHANGED THE CUT (DOC/WOC) — re-simulate before trusting any gate verdict."
        };
        self.mcp_mutation_result(
            format!(
                "Applied Feeds recommendation to toolpath {index} with pick '{pick_token}'. \
                 {cut_note} Regenerate to apply."
            ),
            applied,
            stale,
            &before,
        )
    }

    /// Feeds contract P5b (K8, ruling Q7): the lineage of the generated
    /// toolpath at `index` as JSON: the cut, the pick, the stored speeds
    /// with their stamps, the tool facts, the entry contract and entries,
    /// the findings and the rule outcomes, the step records (P13b).
    /// Read-only. A toolpath with no result answers its stored lineage
    /// (no entries, findings or rule rows); `run_state` names the state.
    pub(super) fn mcp_get_toolpath_lineage(&self, index: usize) -> String {
        json_str(crate::state::freshness::toolpath_lineage_reply(
            self.controller.state(),
            index,
        ))
    }

    /// Feeds contract P5 (K2b): the safe envelope of the toolpath at
    /// `index` as JSON. Read-only. The speeds grid is capped at
    /// `response::MAX_SAFE_ENVELOPE_GRID_POINTS`, and a cut grid says so.
    pub(super) fn mcp_get_safe_envelope(&self, index: usize) -> String {
        let state = self.controller.state();
        let Some(tc) = state.session().toolpath_config_at(index) else {
            return json_str(serde_json::json!({
                "error": format!("Toolpath index {index} not found")
            }));
        };
        match state.session().safe_envelope(tc) {
            None => json_str(serde_json::json!({
                "error": format!(
                    "Toolpath {} has no tool. Set one with `set_toolpath_tool`.",
                    tc.id
                ),
            })),
            Some(Err(e)) => json_str(serde_json::json!({
                "toolpath_id": tc.id,
                "toolpath_name": tc.name,
                "error": format!("Suggest refused: {e}"),
            })),
            Some(Ok(envelope)) => {
                let mut value = serde_json::to_value(&envelope).unwrap_or_default();
                let cap = rs_cam_mcp::response::MAX_SAFE_ENVELOPE_GRID_POINTS;
                let total = envelope.speeds.points.len();
                if let Some(speeds) = value
                    .get_mut("speeds")
                    .and_then(serde_json::Value::as_object_mut)
                {
                    let points: Vec<serde_json::Value> = speeds
                        .remove("points")
                        .and_then(|p| match p {
                            serde_json::Value::Array(points) => Some(points),
                            serde_json::Value::Null
                            | serde_json::Value::Bool(_)
                            | serde_json::Value::Number(_)
                            | serde_json::Value::String(_)
                            | serde_json::Value::Object(_) => None,
                        })
                        .unwrap_or_default();
                    let capped = rs_cam_mcp::response::CappedArray::from_parts(
                        points.into_iter().take(cap).collect(),
                        total,
                        cap,
                    );
                    speeds.insert(
                        "points".to_owned(),
                        serde_json::Value::Array(capped.values().to_vec()),
                    );
                    capped.insert_keys("points", speeds);
                }
                json_str(serde_json::json!({
                    "toolpath_id": tc.id,
                    "toolpath_name": tc.name,
                    // P29-10: `envelope.limit_rows` holds the planned rows
                    // and the stated rows (the one row type).
                    "envelope": value,
                }))
            }
        }
    }

    pub(super) fn mcp_generate_toolpath(
        &mut self,
        index: usize,
        response_tx: tokio::sync::oneshot::Sender<McpResponse>,
    ) {
        // Find the toolpath ID from the index
        let session = self.controller.state().session();
        let Some(tc) = session.toolpath_configs().get(index) else {
            let _ = response_tx.send(McpResponse {
                result: Ok(json_str(
                    serde_json::json!({"error": format!("Toolpath index {index} not found")}),
                )),
            });
            return;
        };
        let tp_id = tc.id;

        // U4 (2026-10-01): this call does NOT write `debug_options`. It set
        // `enabled = true` before, and the project file saved that change. An
        // MCP call must not change a saved project setting as a side effect.
        // The generation records the debug and semantic traces anyway
        // (`session::compute::execute_job` builds both recorders
        // unconditionally), so `get_generation_debug_trace` and
        // `narrate_toolpath` still answer. Only the per-dressup items and the
        // trace artifact file need the operator's own toggle.

        // Checked before the waiter is stored: a plan already running would
        // refuse this one, and nothing would ever resolve the oneshot. That
        // is the failure that left a `generate_toolpath` unresolved for
        // about nine hours.
        if self.controller.plan_is_busy() {
            let _ = response_tx.send(McpResponse {
                result: Ok(json_str(serde_json::json!({
                    "ok": false,
                    "error": "a generation plan is already running, or one is \
                              waiting on the operator to confirm a simulation \
                              resolution. Poll `generation_status` for its step, \
                              or call `cancel_generation` and try again.",
                }))),
            });
            return;
        }

        // Store the oneshot sender BEFORE the plan runs: a submit-time
        // refusal reaches a terminal state inside the call below, and the
        // waiter has to already be there to be resolved.
        if let Some(ref mut pending) = self.controller.pending_mcp {
            pending.toolpath.insert(tp_id, response_tx);
        } else {
            // If pending_mcp is None, respond immediately with error
            let _ = response_tx.send(McpResponse {
                result: Err("MCP compute tracking not initialized".to_owned()),
            });
            return;
        }

        // R6: by DIRECT CALL, not through `AppEvent`. `self.events` is
        // drained only by `handle_events` inside `draw_frame`, so an event
        // here would wait for a painted frame the MCP path cannot promise.
        // The waiter still resolves off `notify_mcp_toolpath_complete`, keyed
        // by id, so it reads this operation's own outcome and not the plan's.
        self.controller.handle_generate_toolpath_mcp(tp_id);
    }

    pub(super) fn mcp_generate_all(
        &mut self,
        fixpoint: Option<bool>,
        simulation_resolution_mm: Option<f64>,
        response_tx: tokio::sync::oneshot::Sender<McpResponse>,
        progress_tx: Option<tokio::sync::mpsc::Sender<ProgressUpdate>>,
    ) {
        // A/M11: the whole ladder lives on the controller, which owns the
        // compute lane, the simulation state and `pending_mcp` — the three
        // things a fixpoint loop has to coordinate. This is a thin adapter.
        self.controller.mcp_start_generate_all(
            fixpoint.unwrap_or(true),
            simulation_resolution_mm,
            response_tx,
            progress_tx,
        );
    }
}

/// P30-1: `emitted_feeds` of `get_tool_load_report`: the record of each
/// toolpath with a result, from the one door
/// (`ProjectSession::emitted_feeds`), with its id, its name, the line
/// that the GUI and the CLI print, and the warning text of a feed above the
/// stated feed (`EmittedFeeds::above_stated_warning`).
pub(super) fn emitted_feeds_json(
    session: &rs_cam_core::session::ProjectSession,
) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = session
        .toolpath_configs()
        .iter()
        .enumerate()
        .filter_map(|(index, tc)| {
            let feeds = session.emitted_feeds(index)?;
            Some(serde_json::json!({
                "toolpath_id": tc.id,
                "name": tc.name,
                "line": feeds.line(),
                // Operator ruling 2026-11-15: the text of the export
                // warning `export.feed_above_stated`, or null.
                "warning": feeds.above_stated_warning(),
                "feeds": feeds,
            }))
        })
        .collect();
    serde_json::Value::Array(rows)
}

/// P29-10: the verdict rows of every toolpath from the one door
/// (`ProjectSession::limit_rows`): `[{ toolpath_id, toolpath_name, rows }]`,
/// one entry per toolpath (lead ruling 6: a toolpath with no verdict gets
/// its no-simulation rows, never an absent entry). The reply key
/// `limit_rows` of `get_tool_load_report`.
pub(super) fn load_report_limit_rows_json(
    session: &rs_cam_core::session::ProjectSession,
    trace: Option<&std::sync::Arc<rs_cam_core::stock::simulation_cut::SimulationCutTrace>>,
) -> serde_json::Value {
    serde_json::Value::Array(
        session
            .toolpath_configs()
            .iter()
            .enumerate()
            .filter_map(|(index, tc)| {
                let rows = session.limit_rows(index, trace)?.verdict();
                Some(serde_json::json!({
                    "toolpath_id": tc.id,
                    "toolpath_name": tc.name,
                    "rows": rows,
                }))
            })
            .collect(),
    )
}

/// P29-10: the RPM rows of the toolpath at `index` from the one door
/// (`ProjectSession::limit_rows`). An empty list when Suggest made no
/// choice (`MatchChart`). The reply key `limit_rows` of
/// `get_suggest_rationale`.
pub(super) fn rpm_limit_rows_json(
    session: &rs_cam_core::session::ProjectSession,
    index: usize,
) -> serde_json::Value {
    session
        .limit_rows(index, None)
        .map_or(serde_json::Value::Array(Vec::new()), |rows| {
            serde_json::to_value(rows.rpm()).unwrap_or_default()
        })
}
