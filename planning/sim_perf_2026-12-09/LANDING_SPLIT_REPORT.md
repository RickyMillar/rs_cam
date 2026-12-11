# Landing split (finish path item 2) — report, 2026-12-11

Verdict: **STOP.** The code change is complete and correct. The emitted
machine time does not change. The geometric plunge guard in the feed
stages caps the air part at the plunge rate again, because it reads the
geometry of the move, not its intent. The study's saving of about 54 s
on tier 1 is 0 s. The lead decides the next step (see "Open points").

## What I built

`crates/rs_cam_core/src/finish/surface_link.rs`:

- `LinkLanding::Plunge` now carries `stock_top_z` (the value of
  `LinkCeiling::required_tip_z` at the entry XY). `LinkLanding` drops
  `Eq` (it holds an `f64`). The local `LinkTier` in
  `relink_fragments_reading` drops `Eq` for the same reason.
- `landing_at` writes `stock_top_z`. Its doc holds the air proof (below).
- `push_link_landing` is the one builder of a link landing. Under
  `Plunge`, when the last move ends at the entry XY (a vertical leg):
  - start above `stock_top_z` and entry below it: a `Linking` move at the
    link feed to `stock_top_z`, then an `EntryPlunge` at the plunge feed;
  - entry at or above `stock_top_z`: one `Linking` move;
  - start at or below `stock_top_z`: one `EntryPlunge`;
  - a leg that is not vertical, or an empty path: one `EntryPlunge`.
  A part shorter than `LANDING_SPLIT_EPS_MM` (1e-6 mm) emits no move.
  `Ride` is unchanged. No new parameter, no new default.
- Four unit tests (suffix `_landing_split`).

`crates/rs_cam_core/src/finish/CLAUDE.md`: one sentence on the split
(3985 characters).

## The air proof (at `landing_at`)

`required_tip_z` = max(stock read, obstacle tip z). The stock read
(`max_clearance_tip_z_for_profile`) errs high three ways: the
sliver-safe `conservative_top`, a half-cell dilation of the disc, and the
profile read at the cell-centre distance less the half diagonal. The disc
radius is the envelope radius, so the shank counts. With no stock the read
is `fallback_top_z` = `fresh_stock_top_z` (max of stock top and heights
top). The stock is the generator seed = the session `prior_stock`
(`current_prior_snapshot`). The op only removes material under itself, so
the snapshot overstates the standing stock: the safe side. The
`LiveChain` read (Drop Cutter and Waterline under `KeepChains`) reads the
stock after the earlier chains of the same op: also at or above the true
stock at the time of the landing. So every point above `required_tip_z`
at the entry XY is air for the whole tool.

## Callers and the ops that move

- `relink_fragments_reading` (surface_link.rs, plunge arm ~1764): every op
  that relinks through `relink_fragments` with a ceiling.
- `unified_finish.rs:2524` (the stitch of region links; the landing comes
  from `region_routing.rs` `shape_under_ceiling`).
- Not changed on purpose: the retract arm and the first-fragment arm of
  `relink_fragments_reading` (a Rapid to safe Z, then an `EntryPlunge`).
  `optimize_entry_descents` already splits that pattern with a rapid at
  `entry_split_z`. This is a difference from the brief.
- Pencil does not call `push_link_landing` (`emit_entry_descent`). It does
  not move.

## Readers of the plunge kind and intent

`entry_contract::entry_records` (Linking is not an entry intent, the
plunge record starts at the split point), region-routing head detection,
`feed_modulation`, `feedopt`, `tool_load` locality, `entry_audit`,
`emitted_feeds`, cli `rough_score`. A vertical `Linking` descent already
exists for `Ride` landings, so no reader sees a new kind of move.
`airborne_links` records only moves that travel in XY. The `old_to_new`
slot points at the `EntryPlunge`, as before.

## Injections (unit tests, `--lib -- landing_split`)

- green: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 2997 filtered out`
- split one clearance too low: RED (`test result: FAILED. 3 passed; 1 failed`, line 2710)
- air part at the rapid feed: RED (line 2714)
- both parts at the link feed: RED (line 2722)
- file restored, `cmp` equal.

## Benchmark (rivmap100, `~/.cache/rs_cam_simperf/land/run_01` against `keep/lead_01`)

Script: `~/.cache/rs_cam_simperf/land/compare_split.py`; output
`cmp_lead01.json`. Build `build exit=0`, run `run exit=0`, wall 0:58.08,
max RSS 954300 kB.

(a) Vertex rule: **PASS**. Each old section is a subsequence of the new
one; every new vertex is a split point; `matched_g_or_f_changed` = 0.

(b) Split legs: Face 5 0, 3D Rough 0, tier 0 108 (50050 -> 50158
vertices), tier 1 814 (91316 -> 92130).

(c) `runtime_s` per toolpath, before -> after:

| toolpath | before | after | saving |
|---|---|---|---|
| Face 5 | 820.009 | 820.009 | 0 |
| 3D Rough ladder 8 > 2 | 1591.224 | 1591.224 | 0 |
| Finish tier 0 (R2.0) | 1222.183 | 1222.183 | 0 |
| Finish tier 1 (R1.0) | 2345.907 | 2345.907 | 0 |
| total | 5979.323 | 5979.323 | 0 |

The emitted feeds of the split moves (air G, air F, plunge G, plunge F):
tier 0 `(1, 480, 1, 480)`, tier 1 `(1, 240, 1, 240)`. The air part leaves
the generator at the link feed, but the G-code holds it at the plunge
feed. Cause: the geometric plunge guard, intent-blind by design:

- `dressup/feed_modulation.rs:2030-2059` (Phase 3, 2026-09-07): it caps
  every move that `classify_move` calls `Plunge` at `plunge_rate_mm_min`.
- `dressup/feedopt.rs:216-237` (WP22, G-FEEDOPTPLUNGE): the same cap; its
  comment states "a descent through air still ends in material".

(d) Flags: `flag fields changed: {}`; WARN/ERROR log lines only old 0,
only new 0; G-code header warnings equal; `collision_count`,
`rapid_collision_count`, `collision_checks_failed` 0 both sides. 82
summary fields differ: move counts, `link.moves` (tier 0 402 -> 510,
tier 1 4810 -> 5624), limit-row sample counts and indices (the population
changes with the move count; entry samples tier 0 489 -> 487, tier 1 754
-> 767; every row stays "within"), `average_engagement` 0.0990 -> 0.1026
and the air-cut percent (means over a changed move set), and float noise
in `cutting_distance_mm` and `runtime_s` (last digit).

(e) Surface: the summary holds no removed-volume or deviation field. The
`simulation.json` hash differs (the move count changes). The split points
lie on the old straight leg, so the swept volume is the same; I did not
measure it.

## Goldens, pins, gates

Not run. The stop came first; the lead decides if the change stays.

## Open points (for the lead)

1. The saving needs a change to the geometric plunge guard (feedopt and
   feed modulation): for example, skip a `Linking` move whose end lies at
   or above the proved stock top. That guard is a safety rule outside this
   brief, so it needs a ruling. A guard that reads the intent reopens the
   Phase 3 defect (untagged rough descents), so the exemption must be
   narrow.
2. Keep or drop this change: with the guard as it is, it only re-tags the
   air part (time 0, no flag). If the guard does not change, I advise to
   drop it.
3. `EntryApproach` (the K4 air-lead intent) can be the better tag than
   `Linking` for the air part; the brief named `Linking`.
4. The link costing (`surface_link_time`) is not changed.
5. Pencil landings do not split.
