//! The kept grids of a simulation run (kept grids, mesh on request stage 2;
//! `planning/sim_perf_2026-12-09/RETENTION_DESIGN.md` 2.1-2.2 as
//! `MESH_ON_REQUEST_DESIGN.md` stage 2 amends it).
//!
//! # The unit is the grid slot
//!
//! A group with n entries holds n + 1 grids: [`GridSlot::Start`] (before
//! entry 0) and [`GridSlot::After`]`(k)` for each entry k. The prior stock of
//! entry k + 1 and the checkpoint of entry k share the grid `After(k)` (M3,
//! one `Arc`). The phantom prior stock shares the slot at its position. So
//! the kept set names slots, never a checkpoint or a prior stock alone.
//!
//! # One owner
//!
//! [`SimReadsKind::kept_grids`] is THE rule. The run
//! (`compute/simulate.rs`, `record_pre_carve` and `push_checkpoint`), the
//! memo resume check (`compute/sim_prefix.rs`, `take_match`) and both
//! preflights (`SimulationNeed::of_request`,
//! `ProjectSession::plan_simulation_need`) read it. A `Viewer` run keeps
//! every slot: the scrub reads each checkpoint. A `Batch` run keeps a slot
//! only for a reader of a batch surface (the table on
//! [`SimReadsKind::kept_grids`]).

use std::collections::BTreeSet;

use crate::compute::simulate::SimReadsKind;
use crate::compute::tool_config::ToolId;
use crate::ids::ToolpathId;

/// One grid slot of a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridSlot {
    /// The stock before entry 0 carves.
    Start,
    /// The stock after entry k carves: the checkpoint of entry k and the
    /// prior stock of entry k + 1.
    After(usize),
}

impl GridSlot {
    /// The slot that holds the stock after `carved` entries of the group.
    #[must_use]
    pub const fn after_entries(carved: usize) -> Self {
        match carved.checked_sub(1) {
            None => Self::Start,
            Some(k) => Self::After(k),
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Start => 0,
            Self::After(k) => k + 1,
        }
    }
}

/// The readers of a batch surface: the toolpaths whose prior stock or
/// checkpoint stock a reader reads after the run. The session builds it
/// (`ProjectSession::batch_readers`); a test states what it reads. No
/// `Default`: each builder states its readers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchReaders {
    /// The rest readers: `StockSource::reads_machined_stock`
    /// (`compute/config.rs`).
    pub prior: BTreeSet<ToolpathId>,
    /// The checkpoint readers: the rough coverage reading
    /// (`ProjectSession::rough_coverage_for_run`).
    pub checkpoint: BTreeSet<ToolpathId>,
}

impl BatchReaders {
    /// A surface that reads no prior stock and no checkpoint stock after
    /// the run: only the trace, the group tails and the run-book stocks
    /// (the strategy advisor's candidate run, a test of the trace).
    #[must_use]
    pub const fn none() -> Self {
        Self {
            prior: BTreeSet::new(),
            checkpoint: BTreeSet::new(),
        }
    }
}

/// The facts of one carved entry that decide retention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionRow {
    /// The tool of the entry. A change of tool ends a run-book segment.
    /// `None` (a preflight row with no tool) differs from every tool.
    pub tool_id: Option<ToolId>,
    /// A reader reads the prior stock of this entry.
    pub reads_prior: bool,
    /// A reader reads the checkpoint stock of this entry.
    pub reads_checkpoint: bool,
}

/// The rows of one group in carve order, and the phantom slot
/// (`SimGroupEntry::phantom_prior_stock`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionGroup {
    pub rows: Vec<RetentionRow>,
    pub phantom_at: Option<usize>,
}

/// The kept slots of one run: per group, one `bool` per slot. Index 0 is
/// `Start`, index k + 1 is `After(k)`. Only
/// [`SimReadsKind::kept_grids`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptGrids {
    groups: Vec<Vec<bool>>,
}

impl KeptGrids {
    /// Does the run keep `slot` of group `group`? A slot outside the
    /// request is not kept.
    #[must_use]
    pub fn holds(&self, group: usize, slot: GridSlot) -> bool {
        self.groups
            .get(group)
            .and_then(|slots| slots.get(slot.index()))
            .copied()
            .unwrap_or(false)
    }

    /// The count of kept slots over every group: the grids the result
    /// holds.
    #[must_use]
    pub fn held_grids(&self) -> u64 {
        let count = self.groups.iter().flatten().filter(|kept| **kept).count();
        u64::try_from(count).unwrap_or(u64::MAX)
    }

    /// The kept flags of group `group`, index 0 = `Start`.
    #[must_use]
    pub fn group(&self, group: usize) -> &[bool] {
        self.groups.get(group).map_or(&[], Vec::as_slice)
    }
}

impl SimReadsKind {
    /// THE retention rule: the slots that a run of this kind keeps.
    ///
    /// `Viewer` keeps every slot: the scrub, the playback and the MCP
    /// screenshot read each checkpoint.
    ///
    /// `Batch` keeps a slot of a group of n rows when any one of these
    /// holds:
    ///
    /// | Slot | Kept when |
    /// |---|---|
    /// | `Start` | row 0 reads its prior; `phantom_at == Some(0)` |
    /// | `After(k)` | row k reads its checkpoint; row k + 1 reads its prior; `phantom_at == Some(k + 1)`; k = n - 1 (the group tail: the carry, the `variants` report, a final-stock image; the one slot of an empty group is its tail too); the tool of row k + 1 differs from the tool of row k (the end of a run-book segment, `export/runbook/mod.rs` and `scene.rs`) |
    ///
    /// `snapshot_group`: the group of the R1 snapshot that the run stores.
    /// A batch run keeps every slot of that group, because a resume at any
    /// entry of it reads the prior stock of that entry
    /// (`PrefixState::truncated_to_entry`). `None` when the run stores no
    /// snapshot.
    #[must_use]
    pub fn kept_grids(self, groups: &[RetentionGroup], snapshot_group: Option<usize>) -> KeptGrids {
        let groups = groups
            .iter()
            .enumerate()
            .map(|(ordinal, group)| {
                let slots = group.rows.len() + 1;
                match self {
                    Self::Viewer => vec![true; slots],
                    Self::Batch if snapshot_group == Some(ordinal) => vec![true; slots],
                    Self::Batch => batch_slots(group),
                }
            })
            .collect();
        KeptGrids { groups }
    }
}

/// The `Batch` arm of [`SimReadsKind::kept_grids`] for one group.
fn batch_slots(group: &RetentionGroup) -> Vec<bool> {
    let rows = &group.rows;
    let n = rows.len();
    (0..=n)
        .map(|slot| {
            let next_reads_prior = rows.get(slot).is_some_and(|row| row.reads_prior);
            let phantom = group.phantom_at == Some(slot);
            let after = slot.checked_sub(1).and_then(|k| rows.get(k));
            let reads_checkpoint = after.is_some_and(|row| row.reads_checkpoint);
            let tail = slot == n;
            let segment_end = after
                .zip(rows.get(slot))
                .is_some_and(|(row, next)| row.tool_id.is_none() || row.tool_id != next.tool_id);
            next_reads_prior || phantom || reads_checkpoint || tail || segment_end
        })
        .collect()
}

#[cfg(test)]
#[expect(clippy::indexing_slicing, reason = "test: fixed tables")]
mod tests {
    use super::*;

    fn row(tool: usize, reads_prior: bool, reads_checkpoint: bool) -> RetentionRow {
        RetentionRow {
            tool_id: Some(ToolId::from_raw(tool)),
            reads_prior,
            reads_checkpoint,
        }
    }

    fn slots(
        groups: &[RetentionGroup],
        kind: SimReadsKind,
        snapshot: Option<usize>,
    ) -> Vec<Vec<bool>> {
        let kept = kind.kept_grids(groups, snapshot);
        (0..groups.len()).map(|g| kept.group(g).to_vec()).collect()
    }

    /// Each condition keeps the one slot that only it names.
    #[test]
    fn each_condition_keeps_only_its_slot() {
        let group = RetentionGroup {
            rows: vec![
                row(1, false, false), // 0
                row(1, false, true),  // 1: After(1) by the checkpoint
                row(1, false, false), // 2: After(2) by the tool change
                row(2, false, false), // 3: After(3) by the prior of row 4
                row(2, true, false),  // 4
                row(2, false, false), // 5: After(5) by the phantom at 6
                row(2, false, false), // 6: After(6) by the tail
            ],
            phantom_at: Some(6),
        };
        let got = slots(std::slice::from_ref(&group), SimReadsKind::Batch, None);
        assert_eq!(
            got[0],
            vec![false, false, true, true, true, false, true, true]
        );
        let start = RetentionGroup {
            rows: vec![row(1, true, false), row(1, false, false)],
            phantom_at: None,
        };
        assert_eq!(
            slots(&[start], SimReadsKind::Batch, None)[0],
            vec![true, false, true]
        );
        let phantom_start = RetentionGroup {
            rows: vec![row(1, false, false)],
            phantom_at: Some(0),
        };
        assert_eq!(
            slots(&[phantom_start], SimReadsKind::Batch, None)[0],
            vec![true, true]
        );
    }

    /// A viewer run and the snapshot group keep every slot; the count is
    /// the sum of n + 1.
    #[test]
    fn viewer_and_snapshot_group_keep_every_slot() {
        let groups = vec![
            RetentionGroup {
                rows: vec![row(1, false, false), row(1, false, false)],
                phantom_at: None,
            },
            RetentionGroup {
                rows: Vec::new(),
                phantom_at: None,
            },
            RetentionGroup {
                rows: vec![row(1, false, false), row(1, false, false)],
                phantom_at: None,
            },
        ];
        assert_eq!(
            SimReadsKind::Viewer.kept_grids(&groups, None).held_grids(),
            7
        );
        // Batch: the tail of each group. The one slot of an empty group is
        // its tail: the run holds that stock as the carry.
        assert_eq!(
            SimReadsKind::Batch.kept_grids(&groups, None).held_grids(),
            3
        );
        assert_eq!(
            SimReadsKind::Batch
                .kept_grids(&groups, Some(2))
                .held_grids(),
            5
        );
        assert!(
            SimReadsKind::Batch
                .kept_grids(&groups, Some(2))
                .holds(2, GridSlot::Start)
        );
        assert!(
            !SimReadsKind::Batch
                .kept_grids(&groups, None)
                .holds(2, GridSlot::Start)
        );
    }
}
