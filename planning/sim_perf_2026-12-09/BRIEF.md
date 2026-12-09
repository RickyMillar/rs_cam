# Simulation perf campaign: brief (2026-12-09)

Status: brief only. `REVIEW.md` (2026-12-09) holds the first measurement and
replaces the order of section 5. `HANDOVER.md` is the entry point of the work. Nothing here is measured unless a line says "[M]" and
names its source. Written by the session that made the G-SWEPTSLOPE and
G-SIMSCAN F4/F5 fix (`e038bb5d2`, `35a48c8d8`). Candidates in more detail:
`planning/sim_engine_candidates_2026-12-08.md`.

## 1. Goal

Make the dexel simulation faster and smaller, with no change to the stock
bits. A finer cell is the product goal: the R0.5 tier needs a 0.1 mm cell,
and the wanaka three-tier job is refused at it [M: ROADMAP
`multitool_2026-11-26`, 2026-12-09: "needs about 12.85 GiB, but the memory
budget is 12.00 GiB"].

Non-goals: a new stock model (the reasons are in the candidates note), a
change to what the simulation measures, GPU work (section 5, W7).

## 2. Rules for every work item

1. **Identity first.** A change keeps every stock bit unless the operator
   rules otherwise. Before the change, find or write the sentry that pins
   the bits. Inject the defect once and see it go red. The bit nets:
   - `--lib -- the_six_cell_loops` (STK-01, only under `--lib`);
   - `--test a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope`
     (the level pins, every route);
   - `--test a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan`
     (F4, F5, Playback = MetricAuto bit for bit, the record memory);
   - `--test rest_stock_identity_g_restres` (the rest-cascade digest; the
     CLI and viz twins too);
   - G-OPGOLDEN and FM1 must not move. Read the known red rows first
     (`planning/feeds_contract_2026-11-03/opgolden_known_46_rows.txt`; at
     `e038bb5d2` 36 G-OPGOLDEN rows and 50 FM1 values were red from before
     the fix);
   - the job identity check: byte-equal G-code on the benchmark job
     (`perf_sweep_2026-11-03/HANDOVER.md` §1).
2. **Measure on the benchmark projects** in `planning/fixtures/`
   (rivmap100) and on the wanaka job. Never on a copy in a scratchpad.
   Paired runs, same flags, same binary build mode, one at a time.
3. **The machine.** `/tmp` is RAM. Run a big job under
   `systemd-run --user --scope -p MemoryMax=.. -p MemorySwapMax=0`. No
   cargo job while the GUI simulates. Every cargo command goes through
   `scripts/cargo_lane.sh`. No tree-wide git: several sessions share the
   tree.
4. **Areas.** `dexel_stock/`, `stock/dexel.rs` and the stamp sentries are
   the simulation area. `compute/simulate.rs` (W5) and `budget/` (W1b)
   belong to the sessions that own them: agree with them first.
5. One report per item: `planning/sim_perf_2026-12-09/W<n>_REPORT.md`, with
   the before and after table, the sentry and the injection result.

## 3. Phase 0: the baseline (do this first)

No time or memory profile of the simulation exists after the F4 fix. The
F4 fix added work to each partial cut (a sort of 16 levels in
`stock::dexel::area_mean_level`) and was never timed.

1. Time and peak RSS (`/usr/bin/time -v`) of the release CLI on rivmap100
   and on wanaka, at `e038bb5d2^`, `e038bb5d2` and HEAD. Split the time by
   section as `perf_sweep_2026-11-03/HANDOVER.md` §3 does. At `98344a12f`
   "Final simulation + reports" was the largest section (366 s of 14:02)
   [M: that table].
2. A CPU profile (`perf record`) of the simulation phase. Name the top
   ten functions.
3. The memory split of one simulation at the wanaka 0.1 mm cell: the
   grids, the replay record (`LevelPool::high_water`), the cut trace
   (`budget::estimate::trace_sample_bytes`), the checkpoints and meshes.
   Compare it with `budget::estimate` term by term.
4. The criterion benches in `crates/rs_cam_core/benches/perf_suite.rs`
   that touch the simulation: `bench_stamp_tool`,
   `bench_stamp_linear_segment`, `bench_simulate_toolpath`,
   `bench_simulate_toolpath_metrics`, `bench_dexel_checkpoint_clone`,
   `bench_dexel_mesh_extraction`. Record them at the same three commits.

Phase 0 decides the order of section 5. Write it as `P0_BASELINE.md`.

## 4. What the code already tells us

- A Z cell costs `budget::estimate::dexel_cell_bytes`: one `DexelRay`
  (`SmallVec<[DexelSegment; 1]>`), one `f32` (`conservative_top`) and one
  `bool` (`machined`). Almost every production ray has one segment, and
  `DexelSegment` is two `f32`.
- `budget::grid::GRID_CELL_CEILING` is 16 M cells. At it the grid changes
  a requested 0.1 mm cell to 0.1066 mm on wanaka, and the cell check reads
  the stored 0.1 mm [M: ROADMAP, "SEEN ... Not analysed"].
- The replay record (after `35a48c8d8`): 8 B per cell
  (`ToolpathCell`) for the one stock that keeps it, plus 64 B for each
  cell at the edge of the cut. Only the playback stock keeps a record.
- `compute/simulate.rs` stamps every toolpath twice: once on the group
  stock (metric walk) and once on `global_stock` (playback,
  `simulate_toolpath_with_lut_cancel`). The comment in
  `dexel_stock/simulation.rs` calls this "a second full replay of the
  whole project". The two routes now agree bit for bit.

## 5. Work items (order after Phase 0)

| Id | Item | Gain (to measure) | Identity | Size |
|---|---|---|---|---|
| W1 | Sparse replay record: a `ToolpathCell` block per band, made when a stamp first reaches the band | up to 8 B per cell (128 MB at the cap) | bits equal | S |
| W1b | The record term in `budget::estimate` (operator decision: it moves `memory_budget_core_b1_b2_b3` and the refusals) | an honest estimate | no stock bit | S |
| W2 | Heightfield fast path (candidate 1): a single-segment column holds one `f32`; a column spills to a segment list only for added material, an undercut or a side grid | the largest memory item; frees the 16 M cap | bits equal; the spill rule is the risk | L |
| W3 | The cap and the cell check: the check must read the cell that the grid uses | a correct refusal, not a speed gain | a refusal can move | S |
| W4 | The partial cut: keep the 16 levels sorted, or a count per level, in place of a sort per cut | measure in Phase 0 first | bits equal (same sum order) | S |
| W5 | One replay, not two: where a group grid has the same lattice as the global grid, copy the group stock's rays into the global stock in place of a second stamp | up to half of the stamp time | bits equal by the F5 sentry | M, needs the `compute/` owner |
| W6 | Keep the sub-sample levels after the replay (candidate 2): an accuracy item, not a speed item | none; costs memory | the stock changes (operator ruling) | M |
| W7 | GPU stamping (candidate 3), only after W2 | unknown | a CPU path keeps the pins | L |

Notes:

- W2 changes the type that every reader reads (`ray_top`, `top_z_at`, the
  mesh extraction, the contact checks, rest machining). Keep the reader
  interface; change only the storage. Do it behind the bit nets of
  section 2, one kernel at a time.
- W5: a lateral setup uses its own frame, so it keeps its own replay. Check
  the frame of each group before the copy (`SimGroupEntry::local_to_global`,
  `push_checkpoint`).
- W6 and W7 are listed so that the campaign sees them. They are not in
  scope unless the operator asks.

## 6. Decisions for the operator

1. W1b: add the record term to the budget now, or after W1.
2. W3: a job that the cap coarsens past the cell its tier needs: refuse
   it, or warn (feedback rule: never refuse a job; a warning is the
   default).
3. W6: is a finer rim worth its memory?
4. The order after Phase 0.
