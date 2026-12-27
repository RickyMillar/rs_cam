//! Row 6c, stage S2: the session holds the holder check of each toolpath.
//!
//! The mesh check ([`ProjectSession::collision_check`]) says whether the
//! shank, the holder, the shoe or a shelf of the head meets the model, an
//! obstacle or the stock box. Before this module each surface carried its
//! own answer by hand, so the exported header named a strike only when a
//! fresh simulation measured it. The session now holds one
//! [`HolderCheckRecord`] per toolpath, and every reader reads it: the
//! diagnostics, the triage, the verdict and the export rows.
//!
//! The act has two steps, as a generation has:
//!
//! 1. the caller takes the [`HolderCheckStamp`] when it submits the check
//!    ([`HolderCheckStamp::capture`]);
//! 2. `apply(Command::AdoptHolderCheck(..))` stores the outcome. It refuses
//!    a stamp that no longer answers for the session.
//!
//! [`ProjectSession::run_holder_checks`] does both steps for each toolpath
//! of a batch surface.
//!
//! # A record is current by its stamp
//!
//! The stamp names each input that the check reads. A record whose stamp
//! does not answer for the session reads as "not checked". No code clears a
//! record by hand, so no edit door can forget to. An undo that brings the
//! inputs back brings the answer back.

use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Weak};

use crate::compute::collision_check::CollisionCheckResult;
use crate::compute::obstacle::{JoinStart, Obstacle, ObstacleGeometry};
use crate::compute::tool_config::ToolConfig;
use crate::geo::BoundingBox3;
use crate::ids::{ModelId, ToolpathId};
use crate::machine::head::HeadFit;
use crate::maps::geom_cache::TransformKey;
use crate::mesh::TriangleMesh;
use crate::stock::collision::{CollisionKind, CollisionReport, HolderCollisionCheck};
use crate::trace::toolpath_spans::AnnotatedToolpath;

use super::export_memo::ModelKey;
use super::load_report::same_allocation;
use super::{
    AdoptHolderCheckArgs, Command, HolderCollisionSweepRow, ProjectSession, ResultProvenance,
    SessionError, SetupEvalContext, ToolpathComputeResult, ToolpathConfig,
};

/// What one holder check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HolderCheckOutcome {
    /// The check ran to the end. The three counts have no hit in common.
    Measured {
        /// The hits on the model.
        workpiece: usize,
        /// The hits on an obstacle of the setup.
        obstacle: usize,
        /// The hits of a shoe part or a shelf on the stock box (H1).
        stock_box: usize,
    },
    /// Nothing can be hit: no mesh, no obstacle and no head band that reads
    /// the stock (F055).
    NotApplicable,
    /// The check could not finish. It says nothing, and never "clear".
    Failed,
}

impl HolderCheckOutcome {
    /// The outcome of a check that ran to the end.
    #[must_use]
    pub fn of_report(report: &CollisionReport) -> Self {
        let (mut workpiece, mut obstacle, mut stock_box) = (0, 0, 0);
        for hit in &report.collisions {
            match hit.kind {
                CollisionKind::Workpiece => workpiece += 1,
                CollisionKind::Obstacle { .. } => obstacle += 1,
                CollisionKind::Stock => stock_box += 1,
            }
        }
        Self::Measured {
            workpiece,
            obstacle,
            stock_box,
        }
    }

    /// The outcome of one answer of [`ProjectSession::collision_check`].
    #[must_use]
    pub fn of(answer: &Result<Option<CollisionCheckResult>, SessionError>) -> Self {
        match answer {
            Ok(Some(check)) => Self::of_report(&check.collision_report),
            Ok(None) => Self::NotApplicable,
            Err(_) => Self::Failed,
        }
    }

    /// The outcome as the evidence reads it. K1: the simulation counts the
    /// obstacle hits and the stock box hits
    /// (`SimulationResult::obstacle_collisions`), so the count here is the
    /// workpiece hits alone.
    #[must_use]
    pub fn check(self) -> HolderCollisionCheck {
        match self {
            Self::Measured { workpiece, .. } => HolderCollisionCheck::Measured(workpiece),
            Self::NotApplicable => HolderCollisionCheck::NotApplicable,
            Self::Failed => HolderCollisionCheck::Failed,
        }
    }

    /// The text of an export row: the hits that no other row states, or
    /// `None` when there is none. `simulated` says that a fresh simulation
    /// of the toolpath counts the obstacle hits and the stock box hits.
    pub(super) fn strike_text(self, simulated: bool) -> Option<String> {
        let Self::Measured {
            workpiece,
            obstacle,
            stock_box,
        } = self
        else {
            return None;
        };
        let (obstacle, stock_box) = if simulated {
            (0, 0)
        } else {
            (obstacle, stock_box)
        };
        let all = workpiece + obstacle + stock_box;
        if all == 0 {
            return None;
        }
        let mut text = format!("{all} holder contact(s)");
        if obstacle > 0 {
            text.push_str(&format!(", {obstacle} on an obstacle"));
        }
        if stock_box > 0 {
            text.push_str(&format!(", {stock_box} on the stock box"));
        }
        Some(text)
    }
}

/// Every input that the holder check of one toolpath reads
/// ([`ProjectSession::collision_check`]).
///
/// - `moves`: the path, by the identity of the DRESSED path. The feed
///   modulation pass writes a new path with the same positions, so a check
///   stays current across a simulation and across its drop.
/// - `mesh`: the model mesh that the check reads, before the setup
///   transform (`ProjectSession::toolpath_mesh`).
/// - `frame`: the setup frame that the check moves the mesh into: the face,
///   the rotation, and the stock size and corner (row 45). The stock box
///   cannot stand for it: Top at 0 and at 180 degrees can have one box.
/// - `tool`: the whole tool record, the stick-out and the shank included.
/// - `obstacles` and `obstacle_models`: the obstacles of the setup, and
///   each loaded model that one of them names.
/// - `stock_box`: the fresh stock box in the setup frame.
/// - `join`: where the tool is before the first move, from the toolpaths
///   that run before this one.
/// - `head`: the machine head with the shoe at its resolved position. The
///   check reads no other part of the machine.
///
/// The index and the cancel flag of the check are no project input.
#[derive(Debug, Clone)]
pub struct HolderCheckStamp {
    moves: Weak<AnnotatedToolpath>,
    mesh: Option<Weak<TriangleMesh>>,
    frame: TransformKey,
    tool: Option<ToolConfig>,
    obstacles: Vec<Obstacle>,
    obstacle_models: Vec<ModelKey>,
    stock_box: BoundingBox3,
    join: JoinStart,
    head: HeadFit,
}

/// The path whose positions the check reads: the dressed one.
fn dressed_path(result: &ToolpathComputeResult) -> &Arc<AnnotatedToolpath> {
    match &result.provenance {
        ResultProvenance::Dressed => result.annotated(),
        ResultProvenance::Modulated { dressed, .. } => dressed.path(),
    }
}

/// Do both records give the check the same tool? The unit that the size is
/// SHOWN in is no input, as `ProjectSession::replace_tool` also reads it.
fn same_tool(stored: Option<&ToolConfig>, live: Option<&ToolConfig>) -> bool {
    match (stored, live) {
        (Some(stored), Some(live)) => {
            stored == live
                || (stored.size_units != live.size_units && {
                    let mut same_units = stored.clone();
                    same_units.size_units = live.size_units;
                    same_units == *live
                })
        }
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    }
}

/// The obstacles of the setup of toolpath `index`.
fn obstacles_of(session: &ProjectSession, index: usize) -> &[Obstacle] {
    session
        .find_setup_for_toolpath_index(index)
        .map_or(&[], |setup| setup.obstacles.as_slice())
}

/// The model mesh that the check of `tc` reads, before the setup transform.
/// A surface model that is not in the project gives `None`: the check fails.
fn raw_mesh(session: &ProjectSession, tc: &ToolpathConfig) -> Option<Arc<TriangleMesh>> {
    session.toolpath_mesh(tc).ok().flatten()
}

/// The setup frame of toolpath `index`.
fn frame_of(session: &ProjectSession, index: usize) -> TransformKey {
    let ctx =
        SetupEvalContext::build_for_setup(session, session.find_setup_for_toolpath_index(index));
    TransformKey::new(&session.setup_transform_info(ctx.face_up, ctx.z_rotation))
}

/// The models that `obstacles` name.
fn models_named(obstacles: &[Obstacle]) -> BTreeSet<ModelId> {
    let mut ids = BTreeSet::new();
    for obstacle in obstacles {
        match &obstacle.geometry {
            ObstacleGeometry::Box { .. } => {}
            ObstacleGeometry::OutlineExtrude { model_ids, .. } => ids.extend(model_ids),
            ObstacleGeometry::Model { model_id } => {
                let _ = ids.insert(*model_id);
            }
        }
    }
    ids
}

impl HolderCheckStamp {
    /// The stamp of a check of `toolpath` on `session` as it is now. `None`
    /// when the session holds no result for it: there is nothing to check.
    #[must_use]
    pub fn capture(session: &ProjectSession, toolpath: ToolpathId) -> Option<Self> {
        let (index, tc) = session.find_toolpath_config_by_id(toolpath)?;
        let result = session.results.get(&index)?;
        let obstacles = obstacles_of(session, index);
        Some(Self {
            moves: Arc::downgrade(dressed_path(result)),
            mesh: raw_mesh(session, tc).as_ref().map(Arc::downgrade),
            frame: frame_of(session, index),
            tool: session.tool_of(tc).ok().cloned(),
            obstacles: obstacles.to_vec(),
            obstacle_models: models_named(obstacles)
                .into_iter()
                .filter_map(|id| session.model_by_id(id).map(ModelKey::of))
                .collect(),
            stock_box: session.setup_stock_box_for_toolpath(index),
            join: session.obstacle_join_for_toolpath(index),
            head: session.head_fit_for_toolpath(index),
        })
    }

    /// Does this stamp name the inputs that a check of `toolpath` reads now?
    #[must_use]
    pub fn answers(&self, session: &ProjectSession, toolpath: ToolpathId) -> bool {
        let Self {
            moves,
            mesh,
            frame,
            tool,
            obstacles,
            obstacle_models,
            stock_box,
            join,
            head,
        } = self;
        let Some((index, tc)) = session.find_toolpath_config_by_id(toolpath) else {
            return false;
        };
        let Some(result) = session.results.get(&index) else {
            return false;
        };
        let live_obstacles = obstacles_of(session, index);
        let models_answer = || {
            let live: Vec<_> = models_named(live_obstacles)
                .into_iter()
                .filter_map(|id| session.model_by_id(id))
                .collect();
            obstacle_models.len() == live.len()
                && obstacle_models
                    .iter()
                    .zip(live)
                    .all(|(key, model)| key.answers(model))
        };
        let live_box = session.setup_stock_box_for_toolpath(index);
        same_allocation(Some(moves), Some(dressed_path(result)))
            && same_allocation(mesh.as_ref(), raw_mesh(session, tc).as_ref())
            && *frame == frame_of(session, index)
            && same_tool(tool.as_ref(), session.tool_of(tc).ok())
            && obstacles.as_slice() == live_obstacles
            && models_answer()
            && stock_box.min == live_box.min
            && stock_box.max == live_box.max
            && *join == session.obstacle_join_for_toolpath(index)
            // The head goes last: with a shoe, its position needs the shoe
            // plan of the project.
            && *head.head == session.machine.head
            && *head == session.head_fit_for_toolpath(index)
    }
}

/// One stored check: its inputs and what it found.
#[derive(Debug, Clone)]
pub(crate) struct HolderCheckRecord {
    stamp: HolderCheckStamp,
    outcome: HolderCheckOutcome,
}

impl HolderCheckRecord {
    pub(super) const fn new(stamp: HolderCheckStamp, outcome: HolderCheckOutcome) -> Self {
        Self { stamp, outcome }
    }
}

impl ProjectSession {
    /// The stored holder check of `toolpath`, when it is current. `None`
    /// means NOT CHECKED: no check, or a check of other inputs.
    #[must_use]
    pub fn current_holder_check(&self, toolpath: ToolpathId) -> Option<HolderCheckOutcome> {
        let record = self.holder_checks.get(&toolpath)?;
        record
            .stamp
            .answers(self, toolpath)
            .then_some(record.outcome)
    }

    /// How many holder checks the session has stored. A cache of a view that
    /// reads the checks keys on it, beside the inputs of the stamp.
    #[must_use]
    pub const fn holder_check_stores(&self) -> u64 {
        self.holder_check_stores
    }

    /// Check every computed toolpath and store each answer: the act of a
    /// batch surface (the CLI) before it reads the diagnostics, the triage,
    /// the verdict or the export. It gives the full rows, for a caller that
    /// prints more than the counts.
    ///
    /// It writes the session only through `apply(Command::AdoptHolderCheck)`.
    /// It costs one sweep: one spatial index per distinct mesh and one
    /// interpolated walk per toolpath. An interactive surface checks one
    /// toolpath on its own lane instead.
    ///
    /// # Errors
    /// Only [`SessionError::StaleHolderCheck`], when an answer no longer fits
    /// the session. A check that fails is a row, not an error.
    pub fn run_holder_checks(
        &mut self,
        cancel: &AtomicBool,
    ) -> Result<Vec<HolderCollisionSweepRow>, SessionError> {
        let rows = self.holder_collision_sweep(cancel);
        for (_, toolpath, answer) in &rows {
            let Some(stamp) = HolderCheckStamp::capture(self, *toolpath) else {
                continue;
            };
            let _ = self.apply(Command::AdoptHolderCheck(AdoptHolderCheckArgs {
                toolpath: *toolpath,
                stamp: Box::new(stamp),
                outcome: HolderCheckOutcome::of(answer),
            }))?;
        }
        Ok(rows)
    }
}
