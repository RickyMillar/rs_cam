//! The column deviations of a finished simulation, read from its
//! checkpoints (sim perf 2026-12, `COLUMN_DEV_DESIGN.md` 2.2).
//!
//! The run stores no column deviations. The one door is
//! `collect_checkpoint_column_deviations`, and these helpers call it on the
//! tail checkpoint of each group. A group with no entries has no
//! checkpoint, so the helpers give no column for that group.
//!
//! A test that includes `common` gets this module from `common/mod.rs`. A
//! test that does not include `common` includes this file alone with
//! `#[path = "common/column_deviations.rs"]`.

#![allow(
    dead_code,
    reason = "each test binary that includes this module uses only part of it"
)]

use rs_cam_core::compute::simulate::{
    ColumnDeviation, SimulationResult, collect_checkpoint_column_deviations,
};
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::ProjectSession;

/// The column deviations of every group, in group order, each from the
/// tail checkpoint of its group (the last checkpoint with that ordinal).
/// `world_model` is the model in world coordinates.
///
/// The checkpoints come in boundary order, so the checkpoints of one group
/// are adjacent. A checkpoint is the tail of its group when the next
/// checkpoint has another ordinal, or when no next checkpoint exists.
#[expect(
    clippy::expect_used,
    reason = "test code: every run keeps its group tails, so a dropped tail is a failure"
)]
pub fn tail_column_deviations(
    result: &SimulationResult,
    world_model: &TriangleMesh,
) -> Vec<ColumnDeviation> {
    let mut out = Vec::new();
    for (i, checkpoint) in result.checkpoints.iter().enumerate() {
        let is_tail = result
            .checkpoints
            .get(i + 1)
            .is_none_or(|next| next.group_ordinal != checkpoint.group_ordinal);
        if is_tail {
            out.extend(
                collect_checkpoint_column_deviations(checkpoint, world_model)
                    .expect("every run keeps its group tail"),
            );
        }
    }
    out
}

/// The world model of a session: the untranslated mesh of the first model
/// that has a mesh. `ProjectSession::run_simulation` takes the same mesh
/// (`session/compute/simulation.rs`) and moves it by `-stock.origin` into
/// the request frame. The door makes the same move.
pub fn session_world_model(session: &ProjectSession) -> Option<std::sync::Arc<TriangleMesh>> {
    session.models().iter().find_map(|m| m.mesh.clone())
}

/// [`tail_column_deviations`] of the session's simulation result against
/// its world model. `None` when the session has no simulation result or no
/// mesh model (the old field was `None` with no model too).
pub fn session_tail_column_deviations(session: &ProjectSession) -> Option<Vec<ColumnDeviation>> {
    let result = session.simulation_result()?;
    let world_model = session_world_model(session)?;
    Some(tail_column_deviations(result, &world_model))
}

/// The (count, FNV-1a digest) of `cols`, in output order. The field order
/// and the hash are those of `column_digest` in
/// `column_deviation_is_the_same_and_fast_perf4.rs`, whose pin came from
/// the old stored field.
pub fn columns_digest(cols: &[ColumnDeviation]) -> (usize, u64) {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: u64| {
        for x in v.to_le_bytes() {
            h ^= u64::from(x);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for c in cols {
        eat(c.x.to_bits());
        eat(c.y.to_bits());
        eat(u64::from(c.dev.to_bits()));
        eat(c.group as u64);
        eat(u64::from(c.top_z.to_bits()));
        eat(c.row as u64);
        eat(c.col as u64);
    }
    (cols.len(), h)
}
