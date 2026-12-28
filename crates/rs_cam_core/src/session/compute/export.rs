//! G-code export: the checked export door, the export warnings and scope,
//! and the feeds cautions. Split out of `session/compute.rs` (P4). The
//! report contexts and diagnostics live in `toolpath_diagnostics.rs`, the
//! freshness rule and the measured lineage in `measured.rs` (P14, L6).

use tracing::instrument;

use crate::session::ProjectSession;
use crate::session::verdict::{danger_to_act_on, setup_of};
use crate::stock::collision::HolderCollisionCheck;
use crate::stock::simulation_cut::SimulationCutTrace;

/// K6 (lead decision 4): the toolpaths an export emits and the ones it
/// leaves out, from [`ProjectSession::export_scope`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportScope {
    /// The enabled toolpaths with a current result, in scope order.
    pub emitted: Vec<usize>,
    /// The enabled toolpaths with no current result, and why.
    pub left_out: Vec<(usize, String)>,
}

/// The label of an export row that concerns no single op.
const PROJECT_ROW_LABEL: &str = "Project";

/// G-HEADERWARN: the export row of one finding, or `None` when the finding
/// is not to act on ([`danger_to_act_on`], the class rule of the verdict) or
/// when a special gate judges its id
/// ([`Gate::owner_of`](crate::diagnostics::Gate::owner_of)): that gate raised
/// the finding with its own text, or it said no.
/// The detail is `Toolpath '<name>': <message>` for the finding of an op,
/// and the message alone for a project finding.
fn current_finding_row(
    finding: &crate::diagnostics::Diagnostic,
    op: Option<crate::ids::ToolpathId>,
    label: String,
) -> Option<crate::gcode::ExportWarning> {
    danger_to_act_on(finding)?;
    if crate::diagnostics::Gate::owner_of(finding.id.as_str()).is_some() {
        return None;
    }
    let (id, _) = crate::diagnostics::ids::CONSEQUENCES
        .iter()
        .find(|(id, _)| *id == finding.id.as_str())?;
    let detail = if op.is_some() {
        format!("Toolpath '{label}': {}", finding.message)
    } else {
        finding.message.clone()
    };
    crate::gcode::ExportWarning::new(id, label, detail).map(|row| {
        row.of_toolpath(op)
            .of_setup(setup_of(finding))
            .of_severity(finding.severity)
    })
}

/// The text between two details of one folded row.
const DETAIL_JOIN: &str = "; ";

/// THE door into the rows of the walk: one row per `(id, op, setup)`, so
/// the header names a finding one time, and names each setup of a setup
/// finding (row 34, stage 2). A second row of the same key adds its detail
/// to the first row. When one detail holds the text of the other (two checks
/// can report one fact), the longer text stands alone. The row keeps the
/// worst severity of the two.
fn fold_in(rows: &mut Vec<crate::gcode::ExportWarning>, row: Option<crate::gcode::ExportWarning>) {
    let Some(row) = row else { return };
    let Some(held) = rows.iter_mut().find(|held| {
        held.id == row.id && held.toolpath_id == row.toolpath_id && held.setup_id == row.setup_id
    }) else {
        rows.push(row);
        return;
    };
    held.severity = held.severity.max(row.severity);
    let prefix = format!("Toolpath '{}': ", row.toolpath);
    let core = |text: &str| text.strip_prefix(&prefix).unwrap_or(text).to_owned();
    if holds_words(&held.detail, &core(&row.detail)) {
        return;
    }
    if holds_words(&row.detail, &core(&held.detail)) {
        held.detail = row.detail;
    } else {
        held.detail.push_str(DETAIL_JOIN);
        held.detail.push_str(&row.detail);
    }
}

/// `text` holds `part`, and `part` starts and ends there at a word edge
/// (`13 a` does not hold `3 a`).
fn holds_words(text: &str, part: &str) -> bool {
    let edge = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
    text.match_indices(part).any(|(at, found)| {
        edge(text.get(..at).and_then(|before| before.chars().next_back()))
            && edge(
                text.get(at + found.len()..)
                    .and_then(|after| after.chars().next()),
            )
    })
}

impl ProjectSession {
    /// **F067: the one checked export door.** The GUI, MCP and the CLI
    /// all emit through here, so one project state gives one program and
    /// one set of checks on every surface.
    ///
    /// In order:
    /// 1. K6 (ruling Q6): the warnings ([`Self::export_warnings`]) of the
    ///    emitted toolpaths, the ops left out and the load report. No
    ///    finding refuses; each warning prints one header comment.
    /// 2. [`crate::gcode::emit_checked`]: the emit errors (inch units, a
    ///    bad feed, controller compensation) and the program. The post and
    ///    the inter-setup retract come from THIS session's post config,
    ///    never from a caller's copy (F072).
    /// 3. The machine-safety pass ([`validate_machine_safety`]) on the
    ///    program as emitted, BEFORE any rewrite, while the rapids are
    ///    still `G0`. The clearance plane is the emitted retract plane of
    ///    the toolpaths in `request.emitted`
    ///    ([`emission_frame_clearance_z`], R11). The feed cap is the
    ///    machine's travel rate, `max_feed_mm_min`: the rapid rewrite
    ///    writes rapids as feeds at the travel rate, so the cutting
    ///    ceiling would flag every rewritten rapid (T-9). The depth-floor
    ///    check stays off: no caller has a stock-bottom limit to hand it.
    /// 4. The high-feedrate rapid→feed rewrite, when the post config asks
    ///    for it (`high_feedrate_mode`).
    ///
    /// Until F067 only the GUI/MCP door ran 3 and 4, so the CLI emitted
    /// `G0` rapids where the GUI emitted `G1` traverses, and no CLI file
    /// was safety-checked. The findings are advisory on every surface: no
    /// door refuses on them.
    ///
    /// [`validate_machine_safety`]: crate::export::gcode_validator::validate_machine_safety
    /// [`emission_frame_clearance_z`]: crate::export::gcode_validator::emission_frame_clearance_z
    ///
    /// # Errors
    /// [`crate::gcode::EmitError`] when the emitter cannot write a valid
    /// program. No finding is an error.
    pub fn export_program(
        &self,
        request: crate::gcode::ExportRequest<'_>,
    ) -> Result<crate::gcode::ExportedGcode, crate::gcode::EmitError> {
        use crate::export::gcode_validator::{
            MachineSafety, Severity, emission_frame_clearance_z, validate_machine_safety,
        };

        let crate::gcode::ExportRequest {
            phases,
            emitted,
            left_out,
            report,
            sim_trace,
            overlay,
        } = request;
        let warnings = self.export_warnings_walk(&emitted, &left_out, report, sim_trace);
        let load_outcome = self.export_load_findings(&emitted, report).outcome;
        let post_config = &self.post;
        let post = post_config.format.definition();
        let mut gcode =
            crate::gcode::emit_checked(&phases, post, post_config.safe_z, overlay, &warnings)?;

        let machine_safety = validate_machine_safety(
            &gcode,
            MachineSafety {
                clearance_z: emission_frame_clearance_z(self, emitted.iter().copied()),
                min_z: None,
                max_feed_mm_min: Some(self.machine.max_feed_mm_min),
            },
        );
        if let Some(first) = machine_safety.first() {
            let errors = machine_safety
                .iter()
                .filter(|f| f.severity == Severity::Error)
                .count();
            tracing::warn!(
                total = machine_safety.len(),
                errors,
                "g-code machine-safety pass raised findings; first: line {} — {}",
                first.line,
                first.message,
            );
        }

        if post_config.high_feedrate_mode {
            gcode = crate::gcode::replace_rapids_with_feed(&gcode, post_config.high_feedrate, post);
        }

        Ok(crate::gcode::ExportedGcode {
            gcode,
            machine_safety,
            load_outcome,
            warnings,
            feeds_cautions: self.feeds_cautions(emitted.iter().copied()),
            emitted_feeds: emitted
                .iter()
                .filter_map(|&idx| {
                    Some(crate::session::NamedEmittedFeeds {
                        toolpath: self.toolpath_configs.get(idx)?.name.clone(),
                        feeds: self.emitted_feeds(idx)?,
                    })
                })
                .collect(),
        })
    }

    /// D47 (G-RESTSTALE): the load findings of the toolpaths the program
    /// emits. An enabled toolpath outside `emitted` (a CLI `--skip`, a
    /// setup the export leaves out) has no result, so the simulation did
    /// not carve it and the program does not cut it; its row would read
    /// `StaleSimulation`.
    fn export_load_findings(
        &self,
        emitted: &[usize],
        report: &crate::tool_load::ToolLoadReport,
    ) -> crate::gcode::LoadFindings {
        let emitted_ids: Vec<crate::ids::ToolpathId> = emitted
            .iter()
            .filter_map(|idx| self.toolpath_configs.get(*idx))
            .map(|tc| tc.id)
            .collect();
        crate::gcode::load_findings(&crate::tool_load::ToolLoadReport {
            per_toolpath: report
                .per_toolpath
                .iter()
                .filter(|verdict| emitted_ids.contains(&verdict.toolpath_id))
                .cloned()
                .collect(),
        })
    }

    /// **K6 (CONTRACT K6, ruling Q6): every finding an export names.** The
    /// export door, the GUI pre-flight chips and the MCP reply read this
    /// one list. It walks [`crate::diagnostics::Gate::ALL`] with one
    /// exhaustive `match`: each gate decides whether its finding is raised;
    /// the id's `diag_ids!` row gives the danger. Nothing here refuses.
    ///
    /// `emitted` are the toolpath indices the program holds; `left_out` the
    /// enabled ops in scope with no current result and the sentence that
    /// says why ([`Self::export_scope`]); `report` the load report the
    /// load rows read; `sim_trace` the cut trace that report was built
    /// from (the K5 simulation rows read it for freshness).
    ///
    /// G-FRAMETIME: this is the walk. A reader takes the memoised door
    /// [`Self::export_warnings`]; the export door
    /// ([`Self::export_program`]) walks once for its one program.
    #[must_use]
    pub(in crate::session) fn export_warnings_walk(
        &self,
        emitted: &[usize],
        left_out: &[(usize, String)],
        report: &crate::tool_load::ToolLoadReport,
        sim_trace: Option<&SimulationCutTrace>,
    ) -> Vec<crate::gcode::ExportWarning> {
        use crate::diagnostics::{Gate, ids};
        let name_at = |idx: usize| {
            self.toolpath_configs
                .get(idx)
                .map_or_else(|| "?".to_owned(), |tc| tc.name.clone())
        };
        let name_of = |id: crate::ids::ToolpathId| {
            self.toolpath_configs
                .iter()
                .find(|tc| tc.id == id)
                .map_or_else(|| format!("toolpath {id}"), |tc| tc.name.clone())
        };
        let id_at = |idx: usize| self.toolpath_configs.get(idx).map(|tc| tc.id);
        let mut out: Vec<crate::gcode::ExportWarning> = Vec::new();
        let load = self.export_load_findings(emitted, report);
        let not_simulated = self.ops_not_simulated(emitted, sim_trace);
        for gate in Gate::ALL {
            // S1C: each row carries the id of its toolpath, so the verdict door
            // groups the rows by id, not by name.
            let mut push = |id: &'static str,
                            toolpath_id: Option<crate::ids::ToolpathId>,
                            toolpath: String,
                            detail: String| {
                let row = crate::gcode::ExportWarning::new(id, toolpath, detail);
                fold_in(&mut out, row.map(|row| row.of_toolpath(toolpath_id)));
            };
            match gate {
                Gate::HeightRefuses => {
                    for tc in emitted.iter().filter_map(|i| self.toolpath_configs.get(*i)) {
                        if let Some(found) = self.height_order_refusal(tc) {
                            for violation in &found.violations {
                                push(
                                    violation.id(),
                                    Some(tc.id),
                                    tc.name.clone(),
                                    found.to_string(),
                                );
                            }
                        }
                    }
                }
                Gate::GougeWarns => {
                    for &idx in emitted {
                        if let Some(row) = self.model_gouge_export_warning(idx) {
                            push(ids::SAFETY_CUTS_INTO_MODEL, id_at(idx), name_at(idx), row);
                        }
                    }
                }
                Gate::CentreCutPlunge => {
                    for &idx in emitted {
                        // P22-0c-3 (one answer per move): a fresh
                        // simulation measured the core on the live stock,
                        // so its answer (`Gate::CentreCutDescent`) stands
                        // for the static one.
                        if self.core_contact_measured(idx, sim_trace).is_some() {
                            continue;
                        }
                        if let Some(plunge) = self
                            .result_at(idx)
                            .and_then(|r| r.stats.non_centre_cutting_plunge)
                        {
                            push(
                                ids::SAFETY_NON_CENTRE_CUTTING_PLUNGE,
                                id_at(idx),
                                name_at(idx),
                                format!("Toolpath '{}': {plunge}", name_at(idx)),
                            );
                        }
                    }
                }
                Gate::CentreCutDescent => {
                    if let Some(simulation) = self.simulation.as_ref() {
                        for tc in emitted.iter().filter_map(|i| self.toolpath_configs.get(*i)) {
                            let rows = crate::compute::simulate::non_centre_cutting_warning_rows(
                                simulation,
                                &[tc.id],
                                |id| {
                                    self.toolpath_configs
                                        .iter()
                                        .find(|t| t.id == id)
                                        .map(|t| t.name.as_str())
                                },
                                |id| self.contact_frame_of(id),
                            );
                            for row in rows {
                                push(
                                    ids::SAFETY_NON_CENTRE_CUTTING_DESCENT,
                                    Some(tc.id),
                                    tc.name.clone(),
                                    row,
                                );
                            }
                        }
                    }
                }
                Gate::NotSimulated => {
                    // G-NOTSIM: one row per program. The row of one op holds
                    // the id of that op; a row of more ops is of no op.
                    let names: Vec<String> = not_simulated.iter().map(|&i| name_at(i)).collect();
                    let names: Vec<&str> = names.iter().map(String::as_str).collect();
                    let feed_caps_wait = self.feed_modulation.mode().is_some()
                        && not_simulated.iter().any(|&i| {
                            matches!(self.feed_stage(i), Some(crate::session::FeedStage::Planned))
                        });
                    let op = match not_simulated.as_slice() {
                        [only] => id_at(*only),
                        _ => None,
                    };
                    let row = crate::gcode::ExportWarning::not_simulated(
                        &names,
                        emitted.len(),
                        feed_caps_wait,
                    );
                    fold_in(&mut out, row.map(|row| row.of_toolpath(op)));
                }
                Gate::LoadRowRefuses | Gate::LoadUnmodeled => {
                    let unmodeled = matches!(gate, Gate::LoadUnmodeled);
                    for row in load
                        .rows
                        .iter()
                        .filter(|r| r.id.ends_with(".unmodeled") == unmodeled)
                    {
                        // The row of `Gate::NotSimulated` says it for the op.
                        // A row that waits for a simulation that IS current
                        // stays: its evidence was lost.
                        if row.awaits_simulation
                            && not_simulated
                                .iter()
                                .any(|&i| id_at(i) == Some(row.toolpath))
                        {
                            continue;
                        }
                        push(
                            row.id,
                            Some(row.toolpath),
                            name_of(row.toolpath),
                            row.detail.clone(),
                        );
                    }
                }
                Gate::NoCurrentResult => {
                    for (idx, reason) in left_out {
                        push(
                            ids::EXPORT_OP_LEFT_OUT,
                            id_at(*idx),
                            name_at(*idx),
                            reason.clone(),
                        );
                    }
                }
                Gate::GuiConfirm => {
                    if let Some(simulation) = self.simulation.as_ref() {
                        let evidence = crate::session::ProjectEvidence::from_simulation(simulation);
                        for tc in emitted.iter().filter_map(|i| self.toolpath_configs.get(*i)) {
                            let count = evidence
                                .attributed_rapid_collisions()
                                .iter()
                                .filter(|hit| hit.toolpath.is_some_and(|(id, _)| id == tc.id))
                                .count();
                            // Lead ruling 3 of 2026-12-26: the row says how
                            // many of them the holder makes, above 0 only.
                            let by_holder = match crate::compute::simulate::rapid_holder_contacts(
                                &simulation.body_contacts,
                                tc.id,
                            ) {
                                0 => String::new(),
                                held => format!(", {held} by the holder"),
                            };
                            if count > 0 {
                                push(
                                    ids::PROJECT_RAPID_COLLISION,
                                    Some(tc.id),
                                    tc.name.clone(),
                                    format!(
                                        "Toolpath '{}': {count} rapid move(s) go through \
                                         stock{by_holder}",
                                        tc.name
                                    ),
                                );
                            }
                        }
                    }
                    // The holder strikes: the stock answer of a fresh
                    // simulation (P22-0c-4, ruling Q1), else the current mesh
                    // check that the session holds (row 6c, S2). The mesh
                    // check needs no simulation.
                    let checks = self.holder_checks_with_stock();
                    let fresh_trace = self
                        .simulation
                        .as_ref()
                        .and_then(|simulation| simulation.cut_trace.as_deref());
                    for &idx in emitted {
                        let Some(tc) = self.toolpath_configs.get(idx) else {
                            continue;
                        };
                        let check = checks.iter().find(|(id, _)| *id == tc.id);
                        let row = match check.map(|(_, check)| *check) {
                            Some(HolderCollisionCheck::MeasuredOnStock(n)) if n > 0 => {
                                self.simulation.as_ref().and_then(|simulation| {
                                    crate::compute::simulate::body_contact_row(
                                        &simulation.body_contacts,
                                        tc.id,
                                        self.contact_frame_of(tc.id),
                                    )
                                })
                            }
                            Some(HolderCollisionCheck::Measured(_)) => {
                                let simulated = fresh_trace
                                    .is_some_and(|t| self.sim_trace_is_fresh_for(t, idx));
                                self.current_holder_check(tc.id)
                                    .and_then(|outcome| outcome.strike_text(simulated))
                            }
                            // `Failed` is `project.holder_check_failed`, a
                            // row of `Gate::CurrentFindings`.
                            Some(
                                HolderCollisionCheck::MeasuredOnStock(_)
                                | HolderCollisionCheck::NotApplicable
                                | HolderCollisionCheck::Failed,
                            )
                            | None => None,
                        };
                        if let Some(row) = row {
                            push(
                                ids::PROJECT_HOLDER_COLLISION,
                                Some(tc.id),
                                tc.name.clone(),
                                format!("Toolpath '{}': {row}", tc.name),
                            );
                        }
                    }
                }
                Gate::RoughLeftStock => {
                    for &idx in emitted {
                        if let Some(left) = self
                            .result_at(idx)
                            .and_then(|r| r.stats.rough_left_stock.as_ref())
                            .filter(|f| f.left.stands())
                        {
                            push(
                                ids::GEOM_ROUGH_LEFT_STOCK,
                                id_at(idx),
                                name_at(idx),
                                format!("Toolpath '{}': {left}", name_at(idx)),
                            );
                        }
                    }
                }
                Gate::BuriedFace => {
                    for &idx in emitted {
                        if let Some(buried) = self.result_at(idx).and_then(|r| r.stats.buried_face)
                        {
                            push(
                                ids::PRECOND_BURIED_FACE,
                                id_at(idx),
                                name_at(idx),
                                buried.to_string(),
                            );
                        }
                    }
                }
                Gate::StatedCutOverLimit => {
                    // Review 2026-11-15 F4: with no current measured verdict
                    // (no simulation that is fresh for the op), the stated
                    // rows are the only judgement of the cut, so every
                    // stated row with the gating tone warns, whatever the
                    // limit. A fresh simulation measured the cut: its gate
                    // rows judge it (`Gate::LoadRowRefuses`). Review R8: a
                    // limit with no sample gate (row `S-NoSampleGate`) has
                    // no gate row, so its stated rows still warn after a
                    // fresh simulation. Open: a stated-point row of a limit
                    // that is not a limit of each cut warns nowhere then.
                    for &idx in emitted {
                        let cover = if not_simulated.contains(&idx) {
                            crate::session::SimulationCover::NoFreshSimulation
                        } else {
                            crate::session::SimulationCover::FreshSimulation
                        };
                        if let Some(over) = self.stated_cut_over_a_limit(idx, cover) {
                            push(
                                ids::EXPORT_STATED_CUT_OVER_LIMIT,
                                id_at(idx),
                                name_at(idx),
                                format!("Toolpath '{}': {}", name_at(idx), over.words()),
                            );
                        }
                    }
                }
                Gate::FeedAboveStated => {
                    // Operator ruling 2026-11-15: a feed above the stated
                    // feed is a warning on every surface. The record of
                    // the slot that the program holds writes the text.
                    for &idx in emitted {
                        if let Some(text) = self
                            .emitted_feeds(idx)
                            .and_then(|feeds| feeds.above_stated_warning())
                        {
                            push(
                                ids::EXPORT_FEED_ABOVE_STATED,
                                id_at(idx),
                                name_at(idx),
                                format!("Toolpath '{}': {text}", name_at(idx)),
                            );
                        }
                    }
                }
                Gate::FeedHeldAtFloor => {
                    // P32 (lead rule 2026-11-15): the modulation of the
                    // slot that the program holds held moves at the rubbing
                    // floor, above a load cap. The record writes the text.
                    for &idx in emitted {
                        if let Some(text) = self
                            .emitted_feeds(idx)
                            .and_then(|feeds| feeds.held_warning())
                        {
                            push(
                                ids::EXPORT_FEED_HELD_AT_FLOOR,
                                id_at(idx),
                                name_at(idx),
                                format!("Toolpath '{}': {text}", name_at(idx)),
                            );
                        }
                    }
                }
                Gate::CurrentFindings => {
                    // G-HEADERWARN: the last gate. Each finding that the
                    // verdict counts as "to act on" (`danger_to_act_on`) and
                    // whose id no special gate judges (`Gate::owner_of`).
                    // The texts are the messages of the findings.
                    //
                    // Row 6d: the own findings of the simulation triage come
                    // after the findings of the op, from the triage that the
                    // GUI shows (`triage_held`). The walk reads them only
                    // when `sim_trace` is the trace of the stored run and
                    // that run is fresh for the op.
                    let held = sim_trace.and_then(|trace| self.held_trace(trace));
                    let triage =
                        held.filter(|_| not_simulated.len() < emitted.len())
                            .map(|trace| {
                                self.triage_held(
                                    Some(trace),
                                    &self.tool_load_report_for(Some(trace)),
                                )
                            });
                    for &idx in emitted {
                        let Ok(found) = self.diagnose_toolpath_with_report(idx, sim_trace, report)
                        else {
                            // A tool id that names no tool: `verdict_findings`
                            // adds no finding for it either.
                            continue;
                        };
                        for finding in &found {
                            let row = current_finding_row(finding, id_at(idx), name_at(idx));
                            fold_in(&mut out, row);
                        }
                        let own = triage
                            .as_ref()
                            .filter(|_| !not_simulated.contains(&idx))
                            .zip(id_at(idx));
                        for finding in own
                            .iter()
                            .flat_map(|(triage, id)| triage.own_toolpath_findings(*id))
                        {
                            let row = current_finding_row(finding, id_at(idx), name_at(idx));
                            fold_in(&mut out, row);
                        }
                    }
                    for (finding, op, label) in self.project_findings_of(emitted) {
                        fold_in(&mut out, current_finding_row(&finding, op, label));
                    }
                }
            }
        }
        out
    }

    /// G-HEADERWARN: the project findings that concern the program, each
    /// with the op and the label of its export row. It reads the evidence
    /// that the session holds and starts no holder sweep.
    ///
    /// - One offender: a row of that op, when the program holds the op.
    /// - More offenders: one row of no op. An offender outside `emitted`
    ///   does not count.
    /// - No offender (a pin finding): one row of no op.
    /// - A setup or a tool: a row when an emitted op is in the setup or
    ///   uses the tool.
    fn project_findings_of(
        &self,
        emitted: &[usize],
    ) -> Vec<(
        crate::diagnostics::Diagnostic,
        Option<crate::ids::ToolpathId>,
        String,
    )> {
        use crate::diagnostics::{DiagnosticEvidence, Scope};
        let ops: Vec<&crate::session::ToolpathConfig> = emitted
            .iter()
            .filter_map(|idx| self.toolpath_configs.get(*idx))
            .collect();
        if ops.is_empty() {
            return Vec::new();
        }
        let evidence = self.session_evidence();
        let mut out = Vec::new();
        for finding in self.project_findings(&evidence) {
            let (op, label) = match finding.scope {
                Scope::Toolpath { id } => {
                    let Some(tc) = ops.iter().find(|tc| tc.id == id) else {
                        continue;
                    };
                    (Some(id), tc.name.clone())
                }
                Scope::Project => {
                    if let Some(DiagnosticEvidence::Counts {
                        offender_toolpath_ids,
                        ..
                    }) = &finding.evidence
                    {
                        let names: Vec<&str> = ops
                            .iter()
                            .filter(|tc| offender_toolpath_ids.contains(&tc.id))
                            .map(|tc| tc.name.as_str())
                            .collect();
                        let Some(label) = crate::gcode::label_of_ops(&names) else {
                            continue;
                        };
                        (None, label)
                    } else {
                        (None, PROJECT_ROW_LABEL.to_owned())
                    }
                }
                Scope::Setup { id } => {
                    let Some(setup) = self.setups.iter().find(|setup| setup.id == id) else {
                        continue;
                    };
                    if !emitted
                        .iter()
                        .any(|idx| setup.toolpath_indices.contains(idx))
                    {
                        continue;
                    }
                    (None, setup.name.clone())
                }
                Scope::Tool { id } => {
                    if !ops.iter().any(|tc| tc.tool_id == Some(id)) {
                        continue;
                    }
                    let label = self
                        .tools
                        .iter()
                        .find(|tool| tool.id == id)
                        .map_or_else(|| PROJECT_ROW_LABEL.to_owned(), |tool| tool.name.clone());
                    (None, label)
                }
            };
            out.push((finding, op, label));
        }
        out
    }

    /// **K6 (lead decision 4): THE export scope rule.** Of the toolpaths in
    /// `indices`, the enabled ones whose result `current` accepts are
    /// emitted; every other enabled one is left out and named
    /// (`export.op_left_out`) with the sentence `reason` gives. A disabled
    /// toolpath is skipped. The core door ([`Self::export_gcode_checked`])
    /// and the viz door (`io::export::emitted_toolpaths`) both call it.
    pub fn export_scope(
        &self,
        indices: impl Iterator<Item = usize>,
        current: impl Fn(usize) -> bool,
        reason: impl Fn(usize) -> String,
    ) -> ExportScope {
        let mut scope = ExportScope::default();
        for idx in indices {
            let Some(tc) = self.toolpath_configs.get(idx) else {
                continue;
            };
            if !tc.enabled {
                continue;
            }
            if current(idx) {
                scope.emitted.push(idx);
            } else {
                scope.left_out.push((idx, reason(idx)));
            }
        }
        scope
    }

    /// The export scope of the batch door ([`Self::export_gcode_checked`]):
    /// every enabled toolpath that holds a session result is emitted; every
    /// other enabled one is left out with the sentence "has no current
    /// result". The batch verdict ([`Self::batch_verdict_report`]) reads the
    /// same scope, so the CLI verdict names the rows that the CLI export
    /// names.
    #[must_use]
    pub fn batch_export_scope(&self) -> ExportScope {
        self.export_scope(
            0..self.toolpath_configs.len(),
            |idx| self.result_at(idx).is_some(),
            |idx| {
                format!(
                    "'{}' has no current result: generate it",
                    self.toolpath_configs
                        .get(idx)
                        .map_or("?", |tc| tc.name.as_str())
                )
            },
        )
    }

    /// UX-7b (SAFETY): the export row of toolpath `index` when its stored
    /// result cuts into the mesh of its model, else `None`. The row is the
    /// toolpath name and the finding sentence of the diagnostic
    /// `safety.cuts_into_model`. K6: the export warns on it.
    #[must_use]
    pub fn model_gouge_export_warning(&self, index: usize) -> Option<String> {
        let finding = self.result_at(index)?.stats.model_gouge?;
        // B2: a cut into the leave alone (a 3D Rough) is Caution, not an
        // export warning.
        if !finding.warns_at_export() {
            return None;
        }
        let name = self
            .toolpath_configs
            .get(index)
            .map_or("?", |tc| tc.name.as_str());
        Some(format!("Toolpath '{name}': {}", finding.message()))
    }

    /// Export every enabled toolpath that holds a session result, through
    /// [`Self::export_program`], with the load report built over
    /// `sim_trace` ([`Self::build_tool_load_report`]). The CLI and the
    /// core tests take this door; the GUI and MCP build their own phases
    /// and take `export_program`.
    ///
    /// # Errors
    /// [`crate::gcode::EmitError`] only: no finding refuses (K6).
    #[instrument(skip(self, sim_trace))]
    pub fn export_gcode_checked(
        &self,
        sim_trace: Option<&crate::stock::simulation_cut::SimulationCutTrace>,
    ) -> Result<crate::gcode::ExportedGcode, crate::gcode::EmitError> {
        // The trace of the stored run takes the memo, which the triage of
        // the walk reads too, so an export builds the report one time.
        match sim_trace.and_then(|trace| self.held_trace(trace)) {
            Some(trace) => {
                self.export_gcode_with(&self.tool_load_report_for(Some(trace)), sim_trace)
            }
            None => self.export_gcode_with(&self.build_tool_load_report(sim_trace), sim_trace),
        }
    }

    /// [`Self::export_gcode_checked`] with the load report the caller
    /// gives. An enabled toolpath with no session result is left out and
    /// named (K6, `export.op_left_out`). The overlay is the default with the
    /// controller options of the session's post config and machine profile
    /// (G5-G7, G10).
    ///
    /// # Errors
    /// [`crate::gcode::EmitError`] only: no finding refuses (K6).
    pub fn export_gcode_with_report(
        &self,
        report: &crate::tool_load::ToolLoadReport,
    ) -> Result<crate::gcode::ExportedGcode, crate::gcode::EmitError> {
        let sim_trace = self
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.cut_trace.as_deref());
        self.export_gcode_with(report, sim_trace)
    }

    /// [`Self::export_gcode_with_report`] with the cut trace the report was
    /// built from (K5: the simulation rows read it for freshness).
    fn export_gcode_with(
        &self,
        report: &crate::tool_load::ToolLoadReport,
        sim_trace: Option<&SimulationCutTrace>,
    ) -> Result<crate::gcode::ExportedGcode, crate::gcode::EmitError> {
        use crate::gcode::{GcodePhase, PhaseTool};

        let scope = self.batch_export_scope();

        // G-EXPORT-DATUM: re-express each toolpath in the shared export
        // datum BEFORE building phases, so the emitted program has one XY
        // zero across every setup. Owned here (not written back to the
        // session) so nothing downstream of generation is disturbed.
        let emitted: Vec<(usize, std::borrow::Cow<'_, crate::toolpath::Toolpath>)> = scope
            .emitted
            .iter()
            .filter_map(|&idx| {
                let result = self.result_at(idx)?;
                let shift = crate::gcode::export_datum_shift_for_toolpath(self, idx);
                Some((
                    idx,
                    crate::gcode::toolpath_in_export_datum(result.toolpath(), shift),
                ))
            })
            .collect();

        let mut by_index: Vec<(usize, GcodePhase<'_>)> = emitted
            .iter()
            .filter_map(|(idx, emitted_toolpath)| {
                let tc = self.toolpath_configs.get(*idx)?;
                // Tool identity (config id) + display number + name, so the
                // emitter inserts the post's tool-change block between
                // toolpaths that use different tools. Change detection keys
                // on the config id — NOT the user-curated T-number, which
                // collides in real projects (WANAKA: two distinct tools both
                // T1).
                let tool = self.toolpath_tool(tc).map(|t| PhaseTool {
                    id: t.id,
                    number: t.tool_number,
                    label: t.name.as_str(),
                });
                let phase = GcodePhase {
                    toolpath: emitted_toolpath.as_ref(),
                    spindle_rpm: crate::compute::catalog::effective_spindle_rpm(
                        &tc.operation,
                        self.post.spindle_speed,
                    ),
                    label: &tc.name,
                    tool,
                    // P0-D1 (2026-09-11): the operation's own coolant.
                    coolant: tc.coolant,
                    pre_gcode: tc.pre_gcode.as_deref(),
                    post_gcode: tc.post_gcode.as_deref(),
                    controller_compensation: crate::gcode::controller_compensation_for(tc),
                    drill: crate::gcode::phase_drill_for(tc),
                    // W2.5 (D10), P30-1: this door emits the session slot,
                    // so the record of that slot names the feeds.
                    feeds: self.emitted_feeds(*idx),
                };
                Some((*idx, phase))
            })
            .collect();

        // G3 (SAFETY, 2026-10-08): a project with more than one setup gets
        // an M0 pause between the setups.
        let phases = crate::gcode::arrange_phases_by_setup(self, |idx| {
            let pos = by_index.iter().position(|(i, _)| *i == idx)?;
            Some(by_index.swap_remove(pos).1)
        });

        let mut overlay = crate::gcode::WizardOverlay::default();
        self.post
            .apply_controller_options(&self.machine, &mut overlay);
        self.export_program(crate::gcode::ExportRequest {
            phases,
            emitted: emitted.iter().map(|(idx, _)| *idx).collect(),
            left_out: scope.left_out,
            report,
            sim_trace,
            overlay: &overlay,
        })
    }

    /// W2.5 (D10): the caution line of each toolpath in `indices` whose
    /// session result was modulated from a simulation the session no
    /// longer holds. The export door and the GUI pre-flight modal read
    /// this one list. A toolpath with no session result (the GUI emits
    /// its previous geometry with planned feeds) adds no line.
    #[must_use]
    pub fn feeds_cautions(&self, indices: impl Iterator<Item = usize>) -> Vec<String> {
        indices
            .filter_map(|idx| {
                let tc = self.toolpath_configs.get(idx)?;
                if !tc.enabled {
                    return None;
                }
                let feeds = self.feed_stage(idx)?;
                feeds
                    .is_superseded()
                    .then(|| format!("'{}': {}", tc.name, feeds.statement()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    // G-HEADERWARN, part e: each id of `ids::CONSEQUENCES` that warns has a
    // special gate as its owner, or a made finding of it gives a row of the
    // general gate. The test walks the table, so a new id is in it with no
    // edit here.

    #![expect(
        clippy::expect_used,
        reason = "test: a panic is how a test reports a failure"
    )]

    use super::{current_finding_row, fold_in};
    use crate::diagnostics::{
        Category, Confidence, Diagnostic, DiagnosticId, DiagnosticState, Gate, Scope, Severity,
        Source, ids,
    };
    use crate::ids::ToolpathId;

    fn made(id: &str, state: DiagnosticState) -> Diagnostic {
        Diagnostic {
            id: DiagnosticId::from(id),
            scope: Scope::Project,
            category: Category::Safety,
            severity: Severity::Caution,
            confidence: Confidence::Static,
            state,
            source: Source::StaticValidation,
            message: "the made finding".to_owned(),
            face: crate::diagnostics::presentation::face(id),
            anchor: crate::diagnostics::presentation::anchor(id),
            evidence: None,
            fix: None,
            supersedes: vec![],
            suppressed_diagnostics: vec![],
            group: None,
        }
    }

    #[test]
    fn each_id_that_warns_has_an_owner_or_passes_the_gate_g_headerwarn() {
        let op = Some(ToolpathId::from_raw(7));
        let (mut warns, mut owned) = (0, 0);
        for (id, kind) in ids::CONSEQUENCES {
            let row = current_finding_row(
                &made(id, DiagnosticState::Current),
                op,
                "Made op".to_owned(),
            );
            match kind.warns() {
                Some(_) if Gate::owner_of(id).is_some() => {
                    owned += 1;
                    assert_eq!(row, None, "{id}: the general gate overrules its gate");
                }
                Some(danger) => {
                    warns += 1;
                    let row = row.expect("a finding that warns gives a row");
                    assert_eq!((row.id, row.danger, row.toolpath_id), (*id, danger, op));
                    assert_eq!(row.detail, "Toolpath 'Made op': the made finding");
                    let mut rows = Vec::new();
                    fold_in(&mut rows, Some(row.clone()));
                    fold_in(&mut rows, Some(row));
                    assert_eq!(rows.len(), 1, "{id} comes one time");
                }
                None => assert_eq!(row, None, "{id} does not warn"),
            }
            // A finding that waits for a simulation is a note.
            let stale = made(id, DiagnosticState::NeedsSimulation);
            assert_eq!(
                current_finding_row(&stale, op, "Made op".to_owned()),
                None,
                "{id}"
            );
        }
        assert!(
            warns > 0 && owned > 0,
            "non-vacuity: {warns} open, {owned} owned"
        );
    }

    /// The owner lists hold the ids that the arms can raise, and no other: an
    /// `INFO` id in a list would be dead, and an id with two owners would
    /// hide which rule judged it.
    #[test]
    fn the_owner_lists_hold_the_ids_of_their_arms_g_headerwarn() {
        let mut seen = std::collections::HashSet::new();
        for gate in Gate::ALL {
            for id in gate.judges() {
                assert!(seen.insert(*id), "{id} has two owners");
                assert!(ids::warn_danger(id).is_some(), "{id} does not warn");
                assert_eq!(Gate::owner_of(id), Some(gate));
            }
        }
        assert!(Gate::CurrentFindings.judges().is_empty());
        for violation in crate::compute::config::HeightOrderViolation::EXAMPLES {
            assert_eq!(Gate::owner_of(violation.id()), Some(Gate::HeightRefuses));
        }
        // Each load id that warns has a load gate, but the `load.max_depth.*`
        // ids: no load row raises them, so the general gate does.
        for (id, kind) in ids::CONSEQUENCES {
            if kind.warns().is_none() || !id.starts_with("load.") {
                continue;
            }
            let expected = if id.starts_with("load.max_depth.") {
                None
            } else if id.ends_with(".unmodeled") {
                Some(Gate::LoadUnmodeled)
            } else {
                Some(Gate::LoadRowRefuses)
            };
            assert_eq!(Gate::owner_of(id), expected, "{id}");
        }
    }

    /// G-NOTSIM: a second detail of one `(id, op)` goes to the row that
    /// stands, and a detail that the row holds is not repeated.
    #[test]
    fn a_second_detail_joins_the_row_that_stands_g_notsim() {
        let row = |op: usize, detail: &str| {
            crate::gcode::ExportWarning::new(ids::LOAD_CHIPLOAD_HIGH, "Op", detail.to_owned())
                .map(|row| row.of_toolpath(Some(ToolpathId::from_raw(op))))
        };
        let mut rows = Vec::new();
        for (op, detail) in [(1, "13 a"), (1, "b"), (1, "3 a"), (1, "b"), (2, "b")] {
            fold_in(&mut rows, row(op, detail));
        }
        let details: Vec<&str> = rows.iter().map(|r| r.detail.as_str()).collect();
        assert_eq!(details, ["13 a; b; 3 a", "b"]);

        // Two checks report one fact: the longer text stands alone, in
        // either order.
        let (short, long) = (
            "Toolpath 'Op': over 5 mm",
            "Toolpath 'Op': TP1: over 5 mm. Fix it.",
        );
        for pair in [[short, long], [long, short]] {
            let mut rows = Vec::new();
            for detail in pair {
                fold_in(&mut rows, row(1, detail));
            }
            let details: Vec<&str> = rows.iter().map(|r| r.detail.as_str()).collect();
            assert_eq!(details, [long]);
        }
    }

    #[test]
    fn a_project_finding_keeps_its_own_message_g_headerwarn() {
        let finding = made(
            ids::PROJECT_ALIGNMENT_PINS_UNKEYED,
            DiagnosticState::Current,
        );
        let row = current_finding_row(&finding, None, "Project".to_owned()).expect("it warns");
        assert_eq!(row.detail, "the made finding");
        assert_eq!(row.toolpath_id, None);
    }
}
