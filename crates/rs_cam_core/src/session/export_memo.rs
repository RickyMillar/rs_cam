//! G-FRAMETIME: the memo behind [`ProjectSession::export_warnings`].
//!
//! The export rows walk every gate of every emitted toolpath: the envelope
//! placement, the freshness hash, the stated-cut check, the copy of the
//! load verdicts, the emitted feeds. On the wide block project (1.34 M
//! moves, 5.1 M trace samples) one walk took about 257 ms, and the idle
//! GUI asked for it three times on each frame (the status bar and two
//! workspace tab dots, through `state::freshness::verdict_report`).
//!
//! The memo keeps the last rows and the inputs they read. The key holds
//! each input by value or by `Weak` allocation identity, in the style of
//! `load_report.rs`:
//!
//! - the scope of the caller: `emitted` and `left_out`, by value;
//! - the load report, by [`LoadReportStamp`]: the rows, the results, the
//!   tools, the material, the post, the machine and the trace of the
//!   report key;
//! - the trace of the caller, by `Weak` identity;
//! - the session parts of the triage key ([`TriageSessionKey`]): the name
//!   and stock source of each row, the rest-against-fresh comparisons, the
//!   stock, each setup face, and the `Debug` text of each toolpath config,
//!   each setup, the post and the machine;
//! - each stored result: the `Weak` identity of its moves and its drill
//!   operation, its feed stage tag by value (the modulation pass writes
//!   the tag in place), and the toolpath revision of its index;
//! - the stored simulation: present or not, the `Weak` identity of its
//!   trace, the store count and the drop epoch. `store_simulation` is the
//!   one store and `drop_simulation` the one clear, so the two counts move
//!   on each change of the stored run;
//! - the feed modulation switch;
//! - each loaded model: its id and the `Weak` identity of its mesh, its
//!   items and its enriched mesh. `Gate::CurrentFindings` (G-HEADERWARN)
//!   reads them: the heights, the selection and the pin findings of an op;
//! - the number of stored holder checks (`holder_checks.rs`). The inputs of
//!   a stored check are in the parts above, so an edit moves the key too.
//!
//! `Gate::CurrentFindings` also reads the simulation triage, through its own
//! memo (`triage_memo.rs`). The parts above hold each input of that memo:
//! the report, the trace, the triage key, the stored simulation and the
//! holder checks. So the rows need no part for the triage itself.
//!
//! The key is `O(toolpaths)` to build and compare. It reads no move and no
//! sample.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::gcode::ExportWarning;
use crate::geometry::enriched_mesh::EnrichedMesh;
use crate::ids::ModelId;
use crate::mesh::TriangleMesh;
use crate::ops::drill_op::DrillOp;
use crate::selection::ItemSet;
use crate::stock::simulation_cut::SimulationCutTrace;
use crate::tool_load::ToolLoadReport;
use crate::trace::toolpath_spans::AnnotatedToolpath;

use super::load_report::same_allocation;
use super::{
    FeedModulationSwitch, LoadReportStamp, LoadedModel, ProjectSession, ResultProvenance,
    TriageSessionKey,
};

/// The key part of one stored result.
struct ResultKey {
    index: usize,
    revision: u64,
    annotated: Weak<AnnotatedToolpath>,
    drill_op: Option<Weak<DrillOp>>,
    provenance: ResultProvenance,
}

impl ResultKey {
    fn capture(session: &ProjectSession, index: usize) -> Option<Self> {
        let result = session.results.get(&index)?;
        Some(Self {
            index,
            revision: session.toolpath_revision_at(index),
            annotated: Arc::downgrade(result.annotated()),
            drill_op: result.drill_op().map(Arc::downgrade),
            provenance: result.provenance.clone(),
        })
    }

    fn answers(&self, session: &ProjectSession) -> bool {
        let Self {
            index,
            revision,
            annotated,
            drill_op,
            provenance,
        } = self;
        session.results.get(index).is_some_and(|result| {
            *revision == session.toolpath_revision_at(*index)
                && same_allocation(Some(annotated), Some(result.annotated()))
                && same_allocation(drill_op.as_ref(), result.drill_op())
                && *provenance == result.provenance
        })
    }
}

/// The key part of one loaded model. The stamp of a holder check
/// (`holder_checks.rs`) names its models with it too.
#[derive(Debug, Clone)]
pub(super) struct ModelKey {
    id: ModelId,
    mesh: Option<Weak<TriangleMesh>>,
    items: Weak<ItemSet>,
    enriched_mesh: Option<Weak<EnrichedMesh>>,
}

impl ModelKey {
    pub(super) fn of(model: &LoadedModel) -> Self {
        Self {
            id: model.id,
            mesh: model.mesh.as_ref().map(Arc::downgrade),
            items: Arc::downgrade(&model.items),
            enriched_mesh: model.enriched_mesh.as_ref().map(Arc::downgrade),
        }
    }

    pub(super) fn answers(&self, model: &LoadedModel) -> bool {
        let Self {
            id,
            mesh,
            items,
            enriched_mesh,
        } = self;
        *id == model.id
            && same_allocation(mesh.as_ref(), model.mesh.as_ref())
            && same_allocation(Some(items), Some(&model.items))
            && same_allocation(enriched_mesh.as_ref(), model.enriched_mesh.as_ref())
    }
}

/// The key part of the stored simulation. The triage memo
/// (`triage_memo.rs`) keys on it too.
#[derive(PartialEq)]
pub(super) struct SimulationKey {
    present: bool,
    runs: u64,
    epoch: u64,
}

impl SimulationKey {
    pub(super) fn of(session: &ProjectSession) -> Self {
        Self {
            present: session.simulation.is_some(),
            runs: session.simulation_runs,
            epoch: session.simulation_epoch,
        }
    }
}

/// Every input of one answer of [`ProjectSession::export_warnings`].
struct ExportKey {
    emitted: Vec<usize>,
    left_out: Vec<(usize, String)>,
    report: LoadReportStamp,
    trace: Option<Weak<SimulationCutTrace>>,
    stored_trace: Option<Weak<SimulationCutTrace>>,
    session: TriageSessionKey,
    results: Vec<ResultKey>,
    models: Vec<ModelKey>,
    simulation: SimulationKey,
    feed_modulation: FeedModulationSwitch,
    holder_check_stores: u64,
}

/// The stored trace of the session, as the `Arc` that holds it.
pub(super) fn stored_trace(session: &ProjectSession) -> Option<&Arc<SimulationCutTrace>> {
    session
        .simulation
        .as_ref()
        .and_then(|simulation| simulation.cut_trace.as_ref())
}

impl ExportKey {
    fn capture(
        session: &ProjectSession,
        emitted: &[usize],
        left_out: &[(usize, String)],
        report: &Arc<ToolLoadReport>,
        trace: Option<&Arc<SimulationCutTrace>>,
    ) -> Self {
        let mut indices: Vec<usize> = session.results.keys().copied().collect();
        indices.sort_unstable();
        Self {
            emitted: emitted.to_vec(),
            left_out: left_out.to_vec(),
            report: LoadReportStamp::of(report),
            trace: trace.map(Arc::downgrade),
            stored_trace: stored_trace(session).map(Arc::downgrade),
            session: TriageSessionKey::of(session),
            results: indices
                .into_iter()
                .filter_map(|index| ResultKey::capture(session, index))
                .collect(),
            models: session.models.iter().map(ModelKey::of).collect(),
            simulation: SimulationKey::of(session),
            feed_modulation: session.feed_modulation,
            holder_check_stores: session.holder_check_stores(),
        }
    }

    fn answers(
        &self,
        session: &ProjectSession,
        emitted: &[usize],
        left_out: &[(usize, String)],
        report: &Arc<ToolLoadReport>,
        trace: Option<&Arc<SimulationCutTrace>>,
    ) -> bool {
        let Self {
            emitted: key_emitted,
            left_out: key_left_out,
            report: key_report,
            trace: key_trace,
            stored_trace: key_stored_trace,
            session: key_session,
            results,
            models,
            simulation,
            feed_modulation,
            holder_check_stores,
        } = self;
        key_emitted.as_slice() == emitted
            && key_left_out.as_slice() == left_out
            && key_report.answers(report)
            && same_allocation(key_trace.as_ref(), trace)
            && same_allocation(key_stored_trace.as_ref(), stored_trace(session))
            && *simulation == SimulationKey::of(session)
            && *feed_modulation == session.feed_modulation
            && *holder_check_stores == session.holder_check_stores()
            && models.len() == session.models.len()
            && models
                .iter()
                .zip(&session.models)
                .all(|(key, model)| key.answers(model))
            && results.len() == session.results.len()
            && results.iter().all(|result| result.answers(session))
            && key_session.matches(session)
    }
}

/// The stored rows and the key they answer.
struct Entry {
    key: ExportKey,
    rows: Vec<ExportWarning>,
}

/// The session's export-rows memo.
///
/// A clone of the session starts with an empty memo. The memo is derived
/// data, and a what-if copy diverges from its source at once.
#[derive(Default)]
pub(crate) struct ExportWarningsMemo {
    entry: Mutex<Option<Entry>>,
    /// How many times the memo walked the gates. Read by the sentries
    /// through [`ProjectSession::export_warnings_builds`].
    builds: AtomicU64,
}

impl Clone for ExportWarningsMemo {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl ProjectSession {
    /// **K6: every finding an export names, memoised (G-FRAMETIME).** The
    /// GUI pre-flight chips, the verdict and the MCP reply read this door.
    /// It gives the rows of [`Self::export_warnings_walk`] and walks the
    /// gates again only when an input of the key moves (see the module
    /// documentation).
    ///
    /// `report` is the load report the load rows read, and `sim_trace` the
    /// cut trace that report was built from, each as the `Arc` that holds
    /// it: the memo keys on their identity. Pass the `Arc` that
    /// [`Self::tool_load_report_for`] gives.
    #[must_use]
    pub fn export_warnings(
        &self,
        emitted: &[usize],
        left_out: &[(usize, String)],
        report: &Arc<ToolLoadReport>,
        sim_trace: Option<&Arc<SimulationCutTrace>>,
    ) -> Vec<ExportWarning> {
        let mut guard = match self.export_warnings_memo.entry.lock() {
            Ok(guard) => guard,
            // The entry is written whole, after its walk returns.
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(entry) = guard.as_ref()
            && entry
                .key
                .answers(self, emitted, left_out, report, sim_trace)
        {
            return entry.rows.clone();
        }
        self.export_warnings_memo
            .builds
            .fetch_add(1, Ordering::Relaxed);
        let rows = self.export_warnings_walk(emitted, left_out, report, sim_trace.map(Arc::as_ref));
        *guard = Some(Entry {
            key: ExportKey::capture(self, emitted, left_out, report, sim_trace),
            rows: rows.clone(),
        });
        rows
    }

    /// How many times [`Self::export_warnings`] walked the gates on this
    /// session. A test reads it.
    pub fn export_warnings_builds(&self) -> u64 {
        self.export_warnings_memo.builds.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    // G-FRAMETIME sentries: an unchanged call of
    // [`ProjectSession::export_warnings`] walks the gates once, and each input
    // that moves the rows walks them again, so the memo rows are the rows of
    // the walk.

    #![expect(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        reason = "test: a fixture failure panics"
    )]

    use std::sync::Arc;

    use crate::compute::config::{BoundaryConfig, DressupConfig, HeightsConfig};
    use crate::compute::tool_config::{ToolConfig, ToolId, ToolType};
    use crate::compute::toolpath_stats::ToolpathStats;
    use crate::gcode::{CoolantMode, ExportWarning};
    use crate::geo::P3;
    use crate::ids::ToolpathId;
    use crate::session::{
        Command, ProjectSession, ReplaceToolpathConfigArgs, StatedFeeds, ToolpathComputeResult,
        ToolpathConfig,
    };
    use crate::stock::simulation_cut::SimulationCutTrace;
    use crate::toolpath::Toolpath;
    use crate::trace::debug_trace::ToolpathDebugOptions;
    use crate::trace::toolpath_spans::AnnotatedToolpath;

    fn pocket_config(tool_id: usize) -> ToolpathConfig {
        ToolpathConfig {
            shoe: Default::default(),
            feeds_lock: Default::default(),
            id: ToolpathId::from_raw(0),
            name: "memo".to_owned(),
            enabled: true,
            operation: crate::compute::fixture_values::fixture_op(
                crate::compute::catalog::OperationType::Pocket,
            ),
            dressups: DressupConfig::default(),
            heights: HeightsConfig::default(),
            tool_id: Some(crate::ids::ToolId::from_raw(tool_id)),
            model_id: crate::ids::ModelId::from_raw(0),
            pre_gcode: None,
            post_gcode: None,
            boundary: BoundaryConfig::default(),
            boundary_inherit: true,
            stock_source: crate::session::StockSource::Fresh,
            coolant: CoolantMode::Off,
            debug_options: ToolpathDebugOptions::default(),
            feeds_provenance: crate::feeds::FeedsProvenance::default(),
            rest_analysis: crate::compute::config::RestAnalysisConfig::default(),
            planner_origin: None,
        }
    }

    /// A zig-zag cut at `feed`.
    fn zigzag(feed: f64) -> Toolpath {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 5.0));
        tp.feed_to(P3::new(0.0, 0.0, -1.0), feed * 0.3);
        for row in 0..10 {
            let y = f64::from(row) * 2.0;
            let x = if row % 2 == 0 { 50.0 } else { 0.0 };
            tp.feed_to(P3::new(x, y, -1.0), feed);
            tp.feed_to(P3::new(x, y + 2.0, -1.0), feed);
        }
        tp.rapid_to(P3::new(0.0, 0.0, 5.0));
        tp
    }

    fn result_of(toolpath: Toolpath) -> ToolpathComputeResult {
        ToolpathComputeResult {
            op_data: crate::ops::drill_op::OpData::Toolpath(Arc::new(AnnotatedToolpath::new(
                toolpath,
            ))),
            stats: ToolpathStats::default(),
            debug_trace: None,
            semantic_trace: None,
            provenance: crate::session::ResultProvenance::Dressed,
            lineage: Arc::new(crate::trace::lineage::Lineage::unrecorded()),
        }
    }

    /// The stated cutting feed of the fixture op, in mm/min.
    fn stated_cut(session: &ProjectSession) -> f64 {
        StatedFeeds::of(&session.toolpath_configs()[0].operation)
            .cut
            .expect("the fixture op states a cutting feed")
    }

    /// One op whose result cuts at twice its stated feed: the export names it
    /// (`export.feed_above_stated`), so a row carries the op name.
    fn session() -> ProjectSession {
        let mut s = ProjectSession::new_empty();
        let _ = s.add_tool(ToolConfig::test_default(
            ToolId::from_raw(0),
            ToolType::EndMill,
        ));
        let tool_id = s.tools()[0].id.raw();
        let _ = s.add_toolpath(0, pocket_config(tool_id)).unwrap();
        let fast = 2.0 * stated_cut(&s);
        s.insert_result(0, result_of(zigzag(fast))).unwrap();
        s
    }

    /// The memoised rows of the batch scope, with `trace`.
    fn rows_with(
        s: &ProjectSession,
        trace: Option<&Arc<SimulationCutTrace>>,
    ) -> Vec<ExportWarning> {
        let scope = s.batch_export_scope();
        let report = s.tool_load_report_for(trace);
        s.export_warnings(&scope.emitted, &scope.left_out, &report, trace)
    }

    /// The rows of the walk, with no memo.
    fn walked(s: &ProjectSession, trace: Option<&Arc<SimulationCutTrace>>) -> Vec<ExportWarning> {
        let scope = s.batch_export_scope();
        let report = s.tool_load_report_for(trace);
        s.export_warnings_walk(
            &scope.emitted,
            &scope.left_out,
            &report,
            trace.map(Arc::as_ref),
        )
    }

    /// Does a row name the op `name`?
    fn names(rows: &[ExportWarning], name: &str) -> bool {
        let quoted = format!("'{name}'");
        rows.iter().any(|row| format!("{row:?}").contains(&quoted))
    }

    #[test]
    fn an_unchanged_call_walks_once_and_a_rename_walks_again_g_frametime() {
        let mut s = session();
        let first = rows_with(&s, None);
        assert_eq!(s.export_warnings_builds(), 1);
        assert!(
            names(&first, "memo"),
            "non-vacuity: the fixture op cuts above its stated feed, so a row names it: {first:?}"
        );
        let second = rows_with(&s, None);
        assert_eq!(
            s.export_warnings_builds(),
            1,
            "an unchanged call walked again"
        );
        assert_eq!(first, second);

        // A rename keeps the result and moves no load-report input. Only the
        // session part of the key sees it.
        let mut renamed = s.toolpath_configs()[0].clone();
        renamed.name = "renamed".to_owned();
        let _ = s
            .apply(Command::ReplaceToolpathConfig(ReplaceToolpathConfigArgs {
                index: 0,
                config: Box::new(renamed),
            }))
            .unwrap();
        assert!(s.result_at(0).is_some(), "a rename keeps the result");
        let after = rows_with(&s, None);
        assert_eq!(s.export_warnings_builds(), 2, "the rename was missed");
        assert!(
            names(&after, "renamed"),
            "the rows keep the old name: {after:?}"
        );
        assert!(!names(&after, "memo"));
        assert_eq!(after, walked(&s, None));

        // The verdict reads the same door: its rows name the new name.
        let verdict = format!("{:?}", s.batch_verdict_report());
        assert!(
            verdict.contains("'renamed'"),
            "the verdict keeps the old name"
        );
        assert!(!verdict.contains("'memo'"));
    }

    #[test]
    fn a_new_result_and_a_new_trace_walk_again_g_frametime() {
        let mut s = session();
        let before = rows_with(&s, None);
        assert!(names(&before, "memo"));

        // A new result at the stated feed: the row goes.
        let stated = stated_cut(&s);
        s.insert_result(0, result_of(zigzag(stated))).unwrap();
        let after = rows_with(&s, None);
        assert_eq!(s.export_warnings_builds(), 2, "the new result was missed");
        assert_ne!(before, after, "the feed row stays after the new result");
        assert_eq!(after, walked(&s, None));

        // A new trace with the same report: the trace part of the key sees it.
        let scope = s.batch_export_scope();
        let report = s.tool_load_report_for(None);
        let trace = Arc::new(SimulationCutTrace::test_fixture());
        let _ = s.export_warnings(&scope.emitted, &scope.left_out, &report, None);
        let builds = s.export_warnings_builds();
        let _ = s.export_warnings(&scope.emitted, &scope.left_out, &report, Some(&trace));
        assert_eq!(
            s.export_warnings_builds(),
            builds + 1,
            "a new trace was missed"
        );
        let again = Arc::new(SimulationCutTrace::test_fixture());
        let _ = s.export_warnings(&scope.emitted, &scope.left_out, &report, Some(&again));
        assert_eq!(
            s.export_warnings_builds(),
            builds + 2,
            "a trace in a new allocation was missed"
        );
    }

    #[test]
    fn a_new_model_mesh_walks_again_g_headerwarn() {
        let mut s = session();
        let mesh = || {
            Arc::new(crate::mesh::TriangleMesh::from_raw(
                vec![
                    P3::new(0.0, 0.0, 0.0),
                    P3::new(10.0, 0.0, 0.0),
                    P3::new(0.0, 10.0, 0.0),
                ],
                vec![[0, 1, 2]],
            ))
        };
        let _ = s.add_model_impl(crate::session::LoadedModel {
            id: crate::ids::ModelId::from_raw(0),
            name: "part".to_owned(),
            mesh: None,
            items: Default::default(),
            path: std::path::PathBuf::from("part.stl"),
            kind: None,
            units: None,
            enriched_mesh: None,
            winding_report: None,
            load_error: None,
            import_options: Default::default(),
            import_report: None,
            drawing: Default::default(),
        });
        let _ = rows_with(&s, None);
        let builds = s.export_warnings_builds();
        s.models[0].mesh = Some(mesh());
        let _ = rows_with(&s, None);
        assert_eq!(s.export_warnings_builds(), builds + 1, "a mesh was missed");
        s.models[0].mesh = Some(mesh());
        let _ = rows_with(&s, None);
        assert_eq!(
            s.export_warnings_builds(),
            builds + 2,
            "a mesh in a new allocation was missed"
        );
        let _ = rows_with(&s, None);
        assert_eq!(s.export_warnings_builds(), builds + 2, "no input moved");
    }

    #[test]
    fn a_clone_starts_with_an_empty_memo_g_frametime() {
        let s = session();
        let _ = rows_with(&s, None);
        let copy = s.clone();
        assert_eq!(copy.export_warnings_builds(), 0);
        assert_eq!(rows_with(&copy, None), walked(&s, None));
    }
}
