# Simulation perf campaign: hand-over (2026-12-09)

For: a lead session (Fable) that orchestrates Opus implementer agents.
From: the session that wrote `BRIEF.md` and `REVIEW.md`.
Task: complete the work items of section 7, in order, each behind its
identity check. Read this file fully before the first action.

Start prompt for the lead session:

```
Read planning/sim_perf_2026-12-09/HANDOVER.md fully and do the run it
describes. You are the lead: you decide, review, verify and commit; Opus
agents implement, one at a time. Follow sections 3 and 4 exactly. Do not
stop for a question that section 3 answers. Write STATUS.md at the end.
```

Read next, in this order:

1. `REVIEW.md` (the measurement and the reasons; 10 minutes).
2. `crates/rs_cam_core/src/dexel_stock/CLAUDE.md`, `stock/CLAUDE.md`,
   `compute/CLAUDE.md`, `session/CLAUDE.md`, `budget/CLAUDE.md`.
3. `BRIEF.md` section 2 (the rules; section 5 of it is replaced by this file).

Marks: [M] = measured by the hand-over session. [C] = read in the code at
`e2089b491`. [I] = inferred, not measured. Verify an [I] before you build on it.

## 1. Scope

In scope, in this order: **K0, K2, K1** (stamp kernel), **A** (one replay,
no global twin), **D** (display stride), **P** (plan simulations),
**W2** (cell storage). Each item is one commit or more. P0 (section 7.6)
is small and safe: do it at any time.

Not in scope (each needs an operator ruling first; do not start them):
more bands per tool footprint (T), a memo that survives feed modulation
(R1), checkpoint thinning (R2), a closed-form surface rule (R3), a change
of the 16 M cell ceiling, `BRIEF.md` W3, W6 and W7.

The goal of the campaign: a faster and smaller simulation with **no change
of a stock bit and no change of a metric bit**, except where section 3
gives a ruling.

## 2. State at the hand-over

- HEAD is `e2089b491`. `git status --short -- crates/ scripts/` was empty at
  the hand-over. Check it again before the first edit.
- This campaign changed no source file. It added `REVIEW.md`, this file and
  `tools/compare_runs.py`, and one line of `BRIEF.md`. None is committed.
- Evidence, outside the repository (keep it; `/tmp` is RAM and is lost):
  `~/.cache/rs_cam_simperf/`
  - `run_rel_01/`: release CLI, the timing run.
  - `run_prof_01/`: the profile run (`perf.data`, `script.txt`).
  - `run_prof_02_modoff/`: the same job with `--feed-modulation off`.
  - `base_e2089b491/`: the identity baseline of HEAD (section 6.2).
- A build with symbols exists: `target/profiling/rs_cam_cli` (1.5 GB folder).
  Its outputs equal the outputs of the release build [M: `compare_runs.py
  run_rel_01 run_prof_01` prints IDENTICAL], so use this profile for every
  benchmark build. The command is in section 6.2.
- The disk had 63 GB free at the hand-over (93 % used). Another project ran
  `cargo test --workspace` on the machine at that time.

### The numbers to beat [M]

Job: `planning/fixtures/rivmap100/rivmap100_tiered_finish.toml`,
`--resolution 0.1`: 1.21 M cells, 4 toolpaths (Face, 3D Rough with a D6 flat
end mill, Finish tier 0 with R2.0, Finish tier 1 with R1.0), 825 809 samples.

| Reading | Value |
|---|---|
| Wall time, release CLI (a cargo build ran too) | 2:05.5 |
| Peak RSS | 1.53 GB |
| Generation, simulation (profile build) | 47.6 s, 63.9 s |
| The four simulations | 1.0 s, 12.8 s, 17.8 s, 32.2 s (closing) |
| `S5 prefix memo` | lookups 4, hits 0 |
| `RadialProfileLUT::lowest_surface_dist_sq` | 20.5 % of the job CPU |
| `SegmentSurface::at` | 6.9 % |
| The swept metric kernel body | 16.3 % |
| `swept_coverage` | 6.5 % |
| The playback kernel body (the second replay) | 5.1 % |
| Active cores in the metric walk | 6 to 7 (rough), 11 to 13 (finish) |

## 3. Operator rulings for this run

The operator sets these before the run. Where a line is not changed, the
default applies. Do not go past a "no".

| Id | Question | Default |
|---|---|---|
| OR1 | Can the lead commit each item, by path, after its gates are green? (Never push.) | yes |
| OR2 | Can the lead run a test over three minutes without a question (core `--lib`, the viz and CLI crate tests at `-j 2`, the G-OPGOLDEN and FM1 targets)? | yes |
| OR3 | Can the lead run the core full gate? | no |
| OR4 | Item A: the scrub stock comes from the local stock through `map_stock_to_global`. It can differ from the stock of today by one `f32` rounding of the frame shift, and by one cell row on a flipped setup whose stock extent is not a whole number of cells. Accept? | yes |
| OR5 | Item P: feed modulation then runs only after the closing simulation. The G-code must stay byte-equal. The report numbers of the earlier toolpaths can move. Commit P if only report numbers move? | no: keep P as a patch file and report |
| OR6 | Item D: a display mesh with a stride above 1, only for a job whose estimate is over the memory budget at stride 1 (a job that is refused today). Accept? | yes |
| OR7 | Free disk under 25 GB: run `cargo sweep --time 2` (dry run first)? Never `cargo clean`. | yes |
| OR8 | Run the wanaka 0.1 mm job after item A? (The machine has crashed from memory.) | no |

## 4. Machine and tree rules (hard)

- Several sessions share this working tree. **No tree-wide git**: no
  `git stash`, `git reset`, `git checkout .`, `git clean`, `git add -A`,
  `git commit -a`. Read a baseline with `git show HEAD:<path>`. Write with
  `git add -- <paths>` and `git commit -- <paths>`.
- Before an edit in a folder, run `git status --short -- <folder>`. A dirty
  file that is not yours belongs to another session: do not edit it. Do the
  items of the other folders first, then report.
- Every cargo command: `CARGO_LANE_SLOTS=1 scripts/cargo_lane.sh <args> -j 4`.
  Use `-j 2` for `rs_cam_viz` tests. One cargo job at a time. Never a second
  target directory, never a worktree on the shared `target/`.
- No workspace-wide `cargo test`. No `cargo clean`.
- No cargo job while `rs_cam_gui` generates, simulates or holds a large
  project (`pgrep -a rs_cam_gui`). The machine has no swap; `systemd-oomd`
  kills the whole terminal scope.
- Run each benchmark job as
  `systemd-run --user --scope -q -p MemoryMax=8G -p MemorySwapMax=0 <cmd>`.
- Check `df -h /` before each build. Stop under 15 GB free (OR7).
- Shell: zsh does not split `$VAR`; put a test list in a bash script with an
  array. `cp` and `rm` are interactive: use `command cp -f`, `command rm -f`.
  Quote a glob: `--include='*.rs'`.
- Keep logs, copies and notes under `~/.cache/rs_cam_simperf/<item>/`, never
  only under `/tmp`.
- Constants: derive each by math or cite a source in the repository. Do not
  type a number from memory. (The margin of K1 has a derivation; write it in
  the code comment.)
- Prose (comments, commit messages, reports): ASD-STE100. Short sentences,
  active voice, one word for one meaning, no idioms.
- A lint exception is `#[expect(lint, reason = "..")]`. The workspace denies
  `#[allow]`, `unsafe`, `println!` and a wildcard enum match arm.
- Benchmark projects stay in `planning/fixtures/`. Do not measure on a copy.

## 5. How to orchestrate

- The lead decides, reviews and verifies. One Opus implementer works in the
  tree at a time (`model: "opus"`). A second agent is allowed only as a
  read-only design or search agent that runs no cargo command.
- Agents do not commit and do not run git writes. The lead commits (OR1).
- Make each design call before you start an agent. Section 7 gives the
  design of each item as "decided". Give it to the agent as decided. If the
  code contradicts a decided point, the agent stops and reports; it does not
  choose a new design.
- An agent brief must hold (template in section 9): the goal, the files it
  owns, the files it must not touch, the decided design, the proof
  obligations, the sentry-first rule, the exact commands, the stop rules
  and the report path.
- Sentry first: the agent writes the sentry, runs it RED against an injected
  defect, restores the file from a copy (`command cp -f`), then makes the
  change. The agent quotes each `test result:` line. An empty `failures:`
  section is also what a compile error prints.
- Agents run foreground commands with a timeout of 10 minutes or less. They
  do not wait for a background event. For a longer run, the lead runs it.
- After an agent stops without a final report, read the whole diff of its
  files for an injected fault, a debug print or a half-done edit before any
  gate or commit.
- The lead review of each item, by path:
  1. `git diff -- <paths>`: read all of it.
  2. Check each proof obligation of section 7 against the code, not against
     the report.
  3. Run the gates of section 6 yourself. Do not take a gate result from
     the agent.
  4. Run the job identity check (6.2) and the paired timing (6.3).
  5. Write the numbers in `<ITEM>_REPORT.md`. Commit by path.
- A red gate that the change caused: the implementer fixes it. A red gate
  that is also red at HEAD: record the proof (`git show HEAD:<path>` state or
  the known list) and continue.
- After each item, add its row to `STATUS.md` in this folder (create it):
  item, commit, time before and after, memory before and after, the
  identity result, open points.

## 6. Checks

### 6.1 The bit nets (every item)

```bash
#!/usr/bin/env bash
# ~/.cache/rs_cam_simperf/nets.sh : the bit nets of the simulation area
set -u
cd /home/ricky/personal_repos/rs_cam
T=(a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope
   a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope
   a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan
   the_simulation_meets_the_swept_volume_g_simscan
   swept_stamping_s1 band_stamping_determinism_s3 sub_cell_stamping_fa
   dexel_stock_z_frame_f024 playback_band_dispatch_s6
   sim_trace_sample_rate_g_simmem stock_changes_apply_to_the_stock_s3
   a_helix_inside_the_core_leaves_a_post_g_simcore
   a_split_descent_strikes_like_one_move_g_simcore
   rest_stock_identity_g_restres sim_prefix_memo_s5)
for t in "${T[@]}"; do
  echo "== $t"
  CARGO_LANE_SLOTS=1 scripts/cargo_lane.sh test -p rs_cam_core -q --test "$t" -j 4 2>&1 | grep -E "^test result|FAILED|panicked|error(\[|:)"
done
echo "== lib the_six_cell_loops"
CARGO_LANE_SLOTS=1 scripts/cargo_lane.sh test -p rs_cam_core -q --lib -j 4 -- the_six_cell_loops 2>&1 | grep -E "^test result|FAILED|error(\[|:)"
```

Each name was checked against `crates/rs_cam_core/tests/` at `e2089b491`,
and none of them has a `required-features` row. A name that does not exist
makes cargo fail with no test result, so check a new name before you add
it. `retract_intent_move_type_census_w6` needs `--features test-support`.

Then, for every item: `cargo fmt -p <crate> -- --check`, the folder
sentries that the folder `CLAUDE.md` names for each folder you touched,
`cargo test -p rs_cam_core -q --lib`, and the full lint of the root
`CLAUDE.md`. For an item that touches `rs_cam_viz` or `rs_cam_cli`: that
crate's tests too.

G-OPGOLDEN (`--test every_op_keeps_its_toolpath_g_opgolden`) and FM1
(`--test feeds_matrix_instrument_fm1`) must not move. Both had red rows
before this campaign: read
`planning/feeds_contract_2026-11-03/opgolden_known_46_rows.txt` and take
the red set at HEAD **before the first change** (save the output under
`~/.cache/rs_cam_simperf/base_nets/`). After a change, the red set must be
the same set with the same values. Run them after K2, after A and after W2.

### 6.2 The job identity check (every item)

Build (the same command for every benchmark build):

```bash
CARGO_LANE_SLOTS=1 scripts/cargo_lane.sh build -p rs_cam_cli --profile profiling \
  --config 'profile.profiling.inherits="release"' --config 'profile.profiling.lto=false' \
  --config 'profile.profiling.codegen-units=16' --config 'profile.profiling.strip="none"' \
  --config 'profile.profiling.debug="line-tables-only"' -j 4
```

Run:

```bash
O=~/.cache/rs_cam_simperf/<item>/run_01; mkdir -p "$O"
RUST_LOG=info,rs_cam_cli::project=debug systemd-run --user --scope -q \
  -p MemoryMax=8G -p MemorySwapMax=0 -E RUST_LOG /usr/bin/time -v \
  target/profiling/rs_cam_cli project \
  planning/fixtures/rivmap100/rivmap100_tiered_finish.toml \
  --output-dir "$O" --resolution 0.1 --summary --sim-artifact \
  --emit-gcode "$O/job.nc" > "$O/stdout.log" 2> "$O/stderr.log"
sha256sum "$O/simulation.json" > "$O/simulation.json.sha256"
python3 planning/sim_perf_2026-12-09/tools/compare_runs.py \
  ~/.cache/rs_cam_simperf/base_e2089b491 "$O"
```

`compare_runs.py` compares the G-code byte for byte, the cut trace
(`simulation.json`, every sample) by SHA-256, and `summary.json` and each
`tp_*.json` without the wall-clock keys. It must print `IDENTICAL` for
K0, K1, K2, A, D and W2. For P read section 7.6. After the compare you can
delete the large `simulation.json` and keep its `.sha256` file.

The rest toolpaths of this job read the stock that the simulation left,
and each trace sample holds the removed volume of its stamp. So an equal
G-code and an equal cut trace are strong evidence of equal stock bits.
They do not replace the bit nets.

First action of the run: make the baseline again with the command above
into `base_e2089b491_check/` and compare it with `base_e2089b491/`. It
must print `IDENTICAL`. If it does not, the job is not deterministic:
stop and find the cause before any work item.

### 6.3 Timing

- Paired runs: before and after, the same binary profile, the same flags,
  one job at a time, no other cargo job. Check `uptime` first; another
  project's build makes a run slower by 10 % or more.
- Two runs of each side. Report the lower wall time, `simulate_s` and
  `generate_s` (the `generation plan counts` debug line), each
  `plan simulation finished` line and the peak RSS of `/usr/bin/time -v`.
- For a CPU profile: put `perf record -F 199 -o "$O/perf.data" --` in front
  of the binary, then
  `perf report -i "$O/perf.data" --no-children --sort symbol | head -40`.
- The criterion benches of `crates/rs_cam_core/benches/perf_suite.rs`
  (`bench_stamp_linear_segment`, `bench_simulate_toolpath_metrics`) are a
  second reading for K0 to K2 and W2. They are optional.

## 7. The work items

Paths are relative to `crates/rs_cam_core/src/` unless a crate is named.
Line numbers are those of `e2089b491`; search for the symbol if a line moved.

### 7.1 K0: the flat-tool fast path (small)

Facts:

- `stock/radial_profile.rs:202` `lowest_surface_dist_sq(p_sq, k_sq, q_lo)`
  is a binary search over `LUT_SAMPLES` = 4096 bins for the first bin where
  `4.0 * b * b * (q1 - p_sq) >= k_sq`; `b` is the slope of the bin [C].
- Its one caller is `dexel_stock/stamping.rs:763` (`SegmentSurface::at`) [M].
- For a table whose every bin slope is `0.0` and for `k_sq > 0.0`, the
  condition is false in every bin, the search ends at `lo == n` and the
  function returns `Some(self.radius_sq)` [C]. A flat end mill has such a
  table: `from_cutter` samples `height_at_radius`, which is zero over the
  whole radius [C; the test of this item confirms it].

Decided design:

1. In `RadialProfileLUT::from_cutter` compute one `bool`: every bin slope
   `(h[i + 1] - h[i]) * inv_step` is exactly `0.0` for `i` in `0..n`. Use
   the same expression as the function uses.
2. In `lowest_surface_dist_sq`, after the `nonneg_total`, `in_reach` and
   `n == 0` guards, return `Some(self.radius_sq)` when that `bool` is true
   and `k_sq > 0.0`. A NaN or a zero `k_sq` takes the search, as now.

Sentry first: keep the body of today as a `#[cfg(test)]` reference function
in the test module of `radial_profile.rs`. For each shipped tool shape
(`FlatEndmill`, `BallEndmill`, `BullNoseEndmill`, `VBitEndmill`,
`TaperedBallEndmill`, and a blade-ring tool if a constructor exists) and
for a grid of `(p_sq, k_sq, q_lo)` that includes zero, a NaN, values past
the radius and bin edges, assert `to_bits` equality of the two results.
Assert that the flat tool sets the `bool` and that the ball does not.
Injection: remove the `k_sq > 0.0` guard; the test must go red.

Expected gain: about 45 % of the stamp CPU of a flat-tool toolpath, on both
replays [M: the search and `SegmentSurface::at` are 3.7 of 6.2 active
cores in the metric walk of the rough].

### 7.2 K2: one table read for each search step (small; do it with K0)

Decided design: store a second table of 4096 `f64`, `c[i] = 4.0 * b * b`,
made with the same expression and the same `b` as the closure `holds`
uses. `holds(i)` becomes `c[i] * (q1 - p_sq) >= k_sq`. Keep `q1`, the probe
order of the search and the code after the search as they are.

Do **not** change the probe order, start the search from a hint or replace
the search by a closed form. The condition is monotone in theory only; with
rounded table values, a different probe order can find a different bin.
That is a stock change and it needs a ruling (R3 of `REVIEW.md`).

The sentry of K0 covers K2 (the reference function is the body of today).
Injection: write `c[i]` as `4.0 * (b * b)`; if the test stays green on every
shape, the grid of inputs is too thin: add inputs until it goes red, or
record that the two orders are equal for every table value and say why.

Expected gain: about 1.5 times on the search for a ball, a bull nose, a
V-bit and a tapered ball [I]. Measure it.

### 7.3 K1: no surface search for a cell that the stamp cannot cut (medium)

Facts [C]:

- `dexel_stock/swept.rs:412` `stamp_swept_chunk` (the default metric route).
  At lines 646 to 651 it computes `h_center`, then
  `surface = rule.at(..)` for **every** covered cell, then
  `reject = min(depth, surface)`, then the inert test
  `air_skip && !cell_can_remove(band.conservative_top[idx], reject)`.
- `dexel_stock/stamping.rs:1535` `stamp_segment_on_band` (the playback
  route): the visit closure at line 1721 calls `rule.at(..)` for every
  `CellVisit::Covered`, then `cut_cell`.
- `SegmentSurface::at` (`stamping.rs:741`) returns the projection value
  `old = depth + h` at once for a level segment. For a sloped segment it
  returns the lower of `old` and `z(x) + H(d(x))`, where `x` is a position
  on the segment.
- `cell_can_remove(top, bound)` is `top > bound`, or a NaN on one side.
  Invariant: `ray_top <= conservative_top` (doc of `cell_can_remove`).
- Both kernels hold `tip_lo = segment_tip_low(sd, seg_dd)` (`swept.rs:462`,
  `stamping.rs:1653`). The cell driver of the playback kernel already
  rejects a cell with `reject_depth: tip_lo`; K1 adds `h_center` to that
  bound.

The math: each candidate position `x` is on the segment. So `z(x)` is not
under `tip_lo` (the lowest tip of the segment), and `d(x)` is not under the
distance from the cell centre to the segment. `H` does not decrease
(`profile_is_nonneg_total`). So `surface >= tip_lo + h_center`, apart from
the rounding of the two computations.

Decided design, for a sloped segment, `from_high`, a total profile and a
tool with no core ring (`core_sq == 0.0`), in the two kernels named above
only:

1. `bound = tip_lo + h_center - margin`. A cell with
   `conservative_top <= bound` (as `f64`, false for a NaN) and with no
   level slot in the replay record takes the short path. The stamp cannot
   change it: the surface as `f32` is not under `conservative_top`, because
   the `f32` rounding is monotone and `conservative_top` is an `f32`.
2. Playback kernel: the short path is `return` (no `rule.at`, no
   `cut_cell`).
3. Swept metric kernel: on the short path the verdict needs no surface.
   `conservative_top <= surface` holds, so the inert test is
   `conservative_top <= depth`. If inert (and `air_skip`): the inert branch
   of today, unchanged. Else (not inert, or `air_skip` is off): the cell
   takes the addends of the cut branch with `post_len = pre_len` (the same expressions, so the same
   bits: `pre_len * cell_area` and `w * pre_len * cell_area`), and nothing
   else.
4. `stamp_segment_on_grid` and `stamp_segment_with_metrics` do not change.
5. The margin: derive it and write the derivation in the comment. Inputs:
   the rounding of `z = sd + (x * inv_len) * seg_dd` (`x * inv_len` can be
   one ulp over 1), the cancellation in
   `p_sq = pu * pu + pv * pv - x_c * x_c`, and the largest bin slope of the
   table (compute it when the table is made; a ball has `64 / R` per mm^2
   in its last bin [I]). The hand-over session estimated the total at about
   1e-11 mm for the shipped tools [I]; do not copy that number, derive it.

Proof obligations (the agent writes each one in `K1_REPORT.md` with the
line it read; the lead checks each one in the code):

- `h_center` is the height at the squared distance from the cell centre to
  the **same** segment that `rule` was made from, in each kernel.
- `tip_lo` is the attainable minimum in the kernel's own arithmetic
  (`segment_tip_low`, `stamping.rs:643`, and its lib test).
- With `surface_f32 >= conservative_top` and no level slot, `cut_cell`
  writes nothing: no ray bit, no `ToolpathCell` field, no pool slot. Read
  `stock::dexel::union_cut_height_above` and `ray_blend_above` for a
  partial mask too. If one of them writes, narrow the short path until it
  does not (for example to a full mask) and say so.
- In the swept kernel after the cut: the slot tally merges nothing, the
  `lower_conservative_top` call changes nothing (so `machined` does not
  change), `fresh_enough` is false and `removed_here` is `0.0`, so no
  engagement value is written. Check every counter of the partial
  (`cells_skipped` and the others).
- A stock with added material (`band.has_added_material`): prove it or
  leave such a band on the path of today.

Sentry first: lib tests in `dexel_stock/` that call the two chunk kernels
with the short path on and off (give the kernels one extra argument; the
production callers pass "on"; do not add a process switch or a field of
`TriDexelStock`, because `sim_prefix` holds that the kernel is a process
constant). Cases: ball, tapered ball, bull nose, V-bit and flat tools;
descents and climbs; a pass beside an earlier lower pass; a partly covered
rim; a stock with added material; a cell exactly at the bound and one
`f32` step each side of it. Assert equal `rays`, `conservative_top`,
`machined`, record and pool state, and every field of every partial, all
by bits. Assert that the short path fired (a test-only counter).
Injection: drop the `- margin`, and then use `depth` in place of `tip_lo`;
one of the two must go red, or the cases are too thin.

Keep rule: if the paired timing shows under 3 % on `simulate_s`, do not
commit K1. Record the numbers and continue.

Expected gain: unknown [I]. On a finish pass the cells on the side of the
earlier, lower pass take the short path; that can be near half of the
footprint.

### 7.4 A: one replay; the checkpoint has no global twin (medium)

Facts [C]:

- `compute/simulate.rs:2091` `stamp_playback_stock` replays each entry of a
  Z-axis group into `run.global_stock` (the playback route). It is the
  "second replay": about 30 % of the closing simulation [I, from the core
  split of the profile].
- `compute/simulate.rs:2151` `push_checkpoint`: `mesh_stock =
  Arc::new(group_stock.clone())` (local frame; shared with the next prior
  stock) and `stock = run.global_stock.checkpoint()` (a full clone; for a
  lateral group a clone of the group stock).
- The only readers of `SimCheckpointMesh::stock` outside `simulate.rs` and
  `sim_prefix.rs`: `rs_cam_viz/src/app/simulation.rs:268` (the scrub
  reset) and `rs_cam_viz/src/app/mcp/simulation.rs:286`.
- `run.global_stock` is also written at `simulate.rs:2612` (stock changes)
  and dropped at the end (`simulate.rs:2835`).
- `compute/stock_carry.rs:243` `map_stock_to_global(src, src_frame,
  stock_bbox)` maps a local stock to the zero-rooted global frame. The
  viewer already uses it for the start stock of a carried group
  (`carried_group_start_stock`). Each Z-axis group starts from the carried
  stock of the Z-axis group before it, so the local stock of a group holds
  the cuts of the groups before it. A lateral group carries nothing in
  both designs.
- The carry is exact when the stock extent is a whole number of cells on
  each mirrored axis; else it takes the nearest node
  (`CarryMap::max_node_offset_mm`). It sets `conservative_top` again from
  the 3 x 3 neighbourhood.
- `tests/retract_intent_move_type_census_w6.rs`: the playback route stamps
  a `Retract` feed and the metric route does not; the sentry holds that no
  generator emits one.

Decided design (OR4):

1. Delete the field `SimCheckpointMesh::stock`. Add
   `SimCheckpointMesh::scrub_stock(&self, stock_bbox: &BoundingBox3) ->
   TriDexelStock`: for a lateral checkpoint (`stock_local_to_global` is
   `Some`) a clone of `mesh_stock`; else
   `map_stock_to_global(&self.mesh_stock, &self.mesh_frame, stock_bbox)`.
   Keep `stock_local_to_global`.
2. The two viz readers call `scrub_stock`. The viz accessor `stock()` goes
   or wraps it.
3. Delete `run.global_stock`, `stamp_playback_stock`, the global arm of
   `apply_group_stock_changes` and the `global_stock` field of
   `PrefixState` (and its bytes in `estimated_bytes`). Find each reader of
   `run.global_drill_ops` before you delete it.
4. `budget/estimate.rs`: the term `checkpoint_stock: e * dexel` goes (each
   checkpoint now holds only the `Arc` it shares with the prior stock).
   Every size stays a `size_of`. The sentry
   `memory_budget_core_b1_b2_b3` moves: list each moved value.
5. Do not change the scrub's forward replay.

Order of work (the evidence must exist before the twin goes):

1. First, with the twin still in the tree, write the test
   `tests/the_scrub_stock_is_the_mapped_local_stock_a.rs`. On each fixture
   it compares, for every checkpoint of a Z-axis group, `cp.stock` with
   `map_stock_to_global(mesh_stock, ..)`: every Z ray, segment by segment.
   Fixtures: one Top setup at a zero origin; one Top setup at a non-zero
   origin; a Top and Bottom pair with a whole number of cells; the same
   pair with a fractional extent; a group with stock changes (S3); a drill
   operation; added material. Reuse the builders of
   `stock_carries_across_setups_s0.rs`, `sim_identity_setup_playback_frame.rs`,
   `stock_changes_apply_to_the_stock_s3.rs` and
   `lateral_scrub_playback_stock_g_lateralscrub.rs`.
2. Record the largest difference of each fixture in `A_REPORT.md`.
   Expected: zero at a zero origin; one `f32` rounding of the shift at a
   non-zero origin; up to one cell row on the fractional flip.
   **Stop rule:** any other difference (a drill hole, a stock change, a
   missing cut) is a finding. Stop A, keep the test, report.
3. Then remove the twin. Change the test so that it pins the mapped stock
   against values that step 1 recorded.
4. Check the replay record: the scrub resumes at a toolpath boundary on a
   stock with no record (`toolpath_cells`, `toolpath_pools`). Read how the
   viewer's forward replay starts the record of the next toolpath and prove
   that it starts it at that boundary. If the playback stock of today
   carries a record across the boundary that the replay needs, stop and
   report.

Sentries to run: the nets of 6.1; `sim_prefix_memo_s5`,
`checkpoint_mesh_ab_m2`, `checkpoint_mesh_on_demand_m2`,
`lateral_scrub_playback_stock_g_lateralscrub`,
`sim_identity_setup_playback_frame`, `stock_carries_across_setups_s0`,
`sim_peak_memory_g_simmem`, `a_rerun_releases_the_old_simulation_g_simmem`,
`memory_budget_core_b1_b2_b3`; `rg -l "\.stock\b|global_stock|SimCheckpointMesh"
crates/*/tests crates/*/src` for the others; the `rs_cam_viz` tests at
`-j 2`. A test that asserted the twin changes to assert `scrub_stock`;
list each such test in the report.

Identity: `compare_runs.py` must print `IDENTICAL` (the CLI never read the
twin). Expected gain: the playback share of each simulation [M: 5.1 % of
the job CPU in the kernel body, and more in `swept_coverage` and the
surface rule], and one grid fewer for each simulated toolpath (874 to 613 B
per cell by the formula of `REVIEW.md`, with E = 9 and G = 1 [I]).

Report the peak RSS before and after, and `SimulationLoad::bytes_per_cell`
before and after for E = 4 and E = 9.

### 7.5 D: the display stride as a degrade (small)

Facts [C]:

- `session/compute.rs:2614` (`build_sim_request`) sets `display_stride: 1`.
  It is the one production site.
- `stock/dexel_mesh_mc.rs:418` `display_stride_for(allowance_bytes, cells,
  bytes_per_cell)` returns the smallest stride whose mesh fits. It has no
  production caller. The mesh code and the S5 key already read
  `SimulationRequest::display_stride`.
- `budget/estimate.rs`: `SimulationLoad::estimate` has no stride input;
  `preflight_simulation` gives the refusal.
- `budget/CLAUDE.md`: "A budget never coarsens a simulation grid
  silently." The display mesh is not the grid, but the rule of this item
  is the same: never silent.

Decided design (OR6):

1. Give the estimate a display stride: each mesh term divides by `k * k`
   (as `display_stride_for` counts). Stride 1 gives the bytes of today.
2. Where the preflight would refuse at stride 1, ask `display_stride_for`
   with the allowance that the budget leaves for the mesh terms. If a
   stride fits, the request takes it; else the refusal of today, unchanged.
   A job that fits at stride 1 is not changed in any way.
3. The stride is visible: a field of the simulation result, `summary.json`
   and the `run_simulation` MCP reply. In the GUI use the existing
   notification door; add no new panel text.
4. The stock, the metrics and the rest stock do not read the stride.

Sentry first: a job that is over the budget at stride 1 and fits at stride
2 runs, states stride 2, and gives the same cut trace and the same prior
stocks as the run with no limit. Injection: let the stock read the stride.
`compare_runs.py` must print `IDENTICAL` on the benchmark (it fits at
stride 1). `memory_budget_core_b1_b2_b3` can move for an over-budget case
only: list each moved value.

### 7.6 P: the plan simulations (medium to large; read all of it)

Facts:

- `session/generation_plan.rs:173` emits one `Step::Simulate { upto }`
  before each rest operation that has no current snapshot [C].
- `rs_cam_cli/src/project.rs:627` runs each of them, and the closing
  simulation at line 717, through `ProjectSession::run_simulation_memoized`
  with one `SimPrefixCache` [C]. The viz controller does the same with
  `PlanStep::SimulatePrefix` and `PlanStep::SimulateAll` [C].
- Each plan simulation replays the whole prefix with the full metric
  route, the twin, the checkpoints, the mesh and the deviations
  (1.0, 12.8, 17.8 s; then 32.2 s for the closing one) [M].
- The generator of `upto` reads only its prior stock and the `SourceStock`
  record (`session/rest_stock.rs`, `compute/source_stock.rs`) [C].
- The S5 memo never hits: 4 lookups, 0 hits [M]. It also never hits with
  `--feed-modulation off` [M: `run_prof_02_modoff`]. No size refusal is in
  the debug log [M]. **The cause is not known.** `take_match`
  (`compute/sim_prefix.rs:895`) returns `None` with no log line for a key
  mismatch. The first guess of the hand-over session (the feed modulation
  pass replaces each toolpath `Arc`, `session/compute/simulation.rs` after
  line 297) is at most a part of the cause.
- After each simulation the modulation pass rewrites the feeds of the
  toolpaths that the run simulated (cap-only by default) [C]. So the
  closing simulation of today reads modulated feeds for the earlier
  toolpaths and the dressed feeds for the last one. Report numbers that
  weight by time read those feeds: `average_engagement` is 0.1065 with
  modulation and 0.0991 without it on this job [M].
- The G-code header names the run: "(feeds: capped from simulation run
  1, ..)" [M: `base_e2089b491/job.nc`].

Step P0 (small, always do it): make the miss visible. Add one debug line
with the reason at each `return None` of `take_match` (which key, which
group, which entry field), and add `snapshots_stored`, `size_refusals` and
`phantom_refusals` to the CLI line "S5 prefix memo over the generation
plan". Run the benchmark with `RUST_LOG=info,rs_cam_core::sim_prefix=debug`,
with and without `--feed-modulation off`. Write the cause in `P_REPORT.md`.
P0 is a commit of its own; it changes no result.

Step P1 (only if P0 shows a defect that is not the modulation): fix it, so
that the memo hits with modulation off. The memo is identical by
construction when it hits. Gate: `IDENTICAL` against a baseline made with
`--feed-modulation off`, and against the default baseline. P1 does not
replace P2: in the default mode the last entry of each prefix changes
from the dressed to the modulated toolpath after each simulation, so a
sound key misses there [I].

Step P2 (the gain): a plan step carves the stock only, and only the new
toolpaths.

Decided constraints (the lead writes `P_DESIGN.md` from them with a
read-only design agent before an implementer starts; the session code was
not read in full by the hand-over session):

1. One core door, used by the CLI walk, the viz plan step and the MCP
   `generate_all`. No surface gets its own logic.
2. A plan step produces the prior stock of `upto` and its `SourceStock`
   record, and nothing else: no trace, no checkpoint, no mesh, no
   deviation, no twin, no feed modulation.
3. The plan stock is never stored as the session's simulation. No reader
   of `ProjectSession::simulation` (triage, limit rows, diagnostics,
   `sim_trace_is_fresh`, the epoch) can see it. A plan that stops halfway
   leaves the simulation state that it found.
4. One read rule for the prior stock of a rest operation: the snapshot
   whose `SourceStock` record is current (`snapshot_is_current`). Do not
   add a second staleness rule.
5. The running stock is kept between plan steps and is keyed by content:
   the cell, each carved toolpath by `carve_digest` (geometry only), the
   tool, the group frame and the stock changes. `SourceStock` already
   holds this identity; reuse it. The cache belongs to the caller, as
   `SimMemo` does (`ProjectSession` derives `Clone`).
6. The carve of a plan step is the non-metric route
   (`simulate_toolpath_with_lut_cancel`). The operator ruling of
   2026-09-24 (G-RESTRES, "mcp and gui should cut the same") removed a
   switch that chose a carve, because the two routes then left different
   stock. Since G-SIMSCAN F5 the two routes agree bit for bit
   (`a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan`). P2 needs
   its own sentry: on the benchmark shapes and on the fixtures of
   `rest_stock_identity_g_restres`, the prior stock of a plan step equals
   the prior stock of a full simulation, ray for ray, by bits. If this
   sentry cannot be made green, P2 keeps the metric route for the carve
   (a smaller gain) and the report says so.
7. The closing simulation does not change.

Gates: the nets of 6.1; `rest_stock_identity_g_restres` and its CLI and
viz twins (`rest_cascade_parity_g_restres`);
`a_plan_resimulates_after_an_upstream_change_w1_5b`,
`generation_plan_is_the_edge_walk_w0b`, `fresh_generation_ignores_simulation_b19`,
`a_late_simulation_does_not_refill_the_core_d7`,
`stock_changes_stale_from_their_setup_on_s2`,
`the_adopt_modulates_as_run_simulation_does_f115`,
`feed_modulation_has_three_modes_p32`, `feed_modulation_is_a_project_switch_p31`,
`a_rerun_releases_the_old_simulation_g_simmem`; the viz controller lib
tests in `crates/rs_cam_viz/src/controller/tests/`
(`generate_all_plan_g_genplan`, `setup_only_plan_g_setuponly`,
`rest_sim_reads_core_results_g_reststale`, `rest_cascade_parity_g_restres`);
the `rs_cam_cli` and `rs_cam_viz` crate tests.

Identity for P2 (OR5):

- The G-code must be byte-equal, apart from a header comment that names
  the simulation run. If one cutting line differs, P2 is wrong: fix it or
  stop.
- Run `compare_runs.py --allow-reports`. List **every** moved report
  number in `P_REPORT.md`, with the reason (for example: the closing
  simulation now reads the dressed feed of an earlier toolpath).
- If a report number moves and OR5 is "no": do not commit P2. Save
  `git diff -- <paths> > planning/sim_perf_2026-12-09/P2.patch`, add each
  new file to the patch, restore the paths with a path-scoped
  `git checkout HEAD -- <paths>` and remove the new files that P2 added,
  check `git status --short -- crates/`, and continue with W2.
- If no report number moves, commit P2.

Expected gain: the three plan simulations (31.6 s of 63.9 s) fall to about
one cheap carve of each toolpath [I]. The gain grows with the number of
rest operations.

### 7.7 W2: smaller cell storage (large; staged)

Facts:

- `stock/dexel.rs:51`: `DexelRay = SmallVec<[DexelSegment; 1]>` is 24 B;
  `DexelSegment` is two `f32` and a `MaterialSlot` (`u8`), 12 B.
  `DexelGrid` (`stock/dexel.rs:605`) holds `pub rays: Vec<DexelRay>`,
  `conservative_top: Vec<f32>` and `machined: Vec<bool>`: 29 B per cell
  (`budget::estimate::dexel_cell_bytes`) [C].
- 69 lines in `src/` read `.rays` (17 in `stock/dexel.rs`); 14 files name
  `DexelRay` or `DexelSegment` [M]. Count again; tests and benches add more.
- Almost every production ray has one segment [C: `BRIEF.md` section 4].
- The band split gives each band its own slices and one `LevelPool`
  (`dexel_stock/band.rs:175`, `:227`). That is the pattern for any
  per-cell side storage that a parallel stamp writes.

Stages (each is a commit; each must pass every net of 6.1 and print
`IDENTICAL`):

- **W2.0, design (lead and a read-only agent).** List every reader and
  writer of a ray by kind: read the top, read all segments, cut above, cut
  below, blend, union, carry, mesh extraction, tests. Write `W2_DESIGN.md`.
- **W2.1, the interface.** `rays` becomes private. Every reader and
  writer goes through a small set of methods and view types of
  `stock/dexel.rs`. The storage does not change. This stage is the larger
  diff and carries no bit risk.
- **W2.2, the storage.** Recommended: a 12 B compact ray (`enter`, `exit`,
  the slot, a tag for empty, single or overflow) in the one `Vec`, and the
  rays with more than one segment in an overflow pool for each band, as
  `LevelPool` does. That gives 17 B per cell and keeps the band split. The
  other choice is three arrays (`enter`, `exit`, the slot only on a stock
  with added material): 13 B per cell and a plain `f32` row for a later
  SIMD kernel, with a larger change of the band split. The lead chooses in
  W2.0 and writes the reason.
- The spill rule is the risk: the moment a single ray becomes two segments
  (an undercut, a side grid, a union of added material) and the moment it
  becomes single again. The order of segments, the slot of each segment
  and each `f32` must be those of today. Test it directly against a copy
  of the `SmallVec` code that stays in the test module as the reference:
  random sequences of every ray operation on both forms, equal by bits
  after each step. `--lib -- the_six_cell_loops` and
  `material_per_segment_s1`, `added_material_cuts_as_stock_s6`,
  `stock_carries_across_setups_s0` and the mesh tests
  (`checkpoint_mesh_ab_m2`) are the other nets.
- `budget::estimate::dexel_cell_bytes` follows the real type by
  `size_of`; `memory_budget_core_b1_b2_b3` moves. List each moved value.

Stop rule: W2.1 alone is a good end state. Start W2.2 only when W2.1 is
committed and green. If W2.2 is not green at the end of the run, keep it
as `W2_2.patch` (as in 7.6) and leave the tree at W2.1.

Run G-OPGOLDEN and FM1 after W2.2. Report the peak RSS, the timing and the
criterion bench `bench_dexel_checkpoint_clone` before and after.

## 8. The end of the run

Stop the whole run and write `STATUS.md` when one of these is true:

- a stock bit or a cut-trace bit moved and the cause is not found in one
  attempt;
- the baseline is not repeatable (6.2);
- another session has uncommitted work in every folder that remains;
- the disk or the memory rule of section 4 cannot be met;
- an item needs a ruling that section 3 does not give.

Deliverables in `planning/sim_perf_2026-12-09/`:

- `STATUS.md`: one row for each item (done, patch only, stopped; commit;
  time and memory before and after; identity result) and the open points.
- `<ITEM>_REPORT.md` for each item; `P_DESIGN.md`, `W2_DESIGN.md`.
- A final benchmark of the last commit against `base_e2089b491` in
  `STATUS.md`: wall time, `simulate_s`, each simulation, peak RSS, and a new
  profile with the top ten symbols.
- The new bytes per cell from `budget::estimate` and the largest cell
  count that fits 12 GiB for E = 9, G = 1. Do not run the wanaka job (OR8).
- Update the folder `CLAUDE.md` of each folder whose file map, invariant
  or sentry list changed (40 lines or fewer each). Add one line for the
  campaign to `planning/PROGRESS.md`.
- The decisions that remain for the operator: T, R1, R2, R3, the 16 M
  ceiling, and each stop.

## 9. The brief of an implementer (template)

```
You implement ONE work item of the rs_cam simulation perf campaign. You do
not commit and you run no git command that writes.

Read first: planning/sim_perf_2026-12-09/HANDOVER.md sections 4, 6 and
<7.x>, then the CLAUDE.md of each folder you edit.

Item: <id and one-line goal>
You own: <files>. Do not edit any other file. Other sessions share the tree.
Decided design (do not reopen; if the code contradicts a point, stop and
report): <copy the "Decided design" list>
Proof obligations: <copy>. Write each in <ITEM>_REPORT.md with the file
and line you read.
Order: 1. write the sentry; 2. copy the file, inject the defect, run the
sentry RED, quote the "test result:" line, restore the file with
`command cp -f`; 3. implement; 4. run the sentry and <the named tests>;
5. `cargo fmt -p <crate> -- --check`.
Commands: every cargo command is
`CARGO_LANE_SLOTS=1 scripts/cargo_lane.sh <args> -j 4` (viz tests: -j 2),
in the foreground, with a timeout of 10 minutes or less. No workspace-wide
test, no `cargo clean`, no second target directory. Do not run the
benchmark job; the lead runs it.
Keep copies, logs and notes under ~/.cache/rs_cam_simperf/<item>/.
Prose (comments, report): ASD-STE100. Each constant is derived in a
comment or cites a file of the repository.
Stop and report when: a bit net goes red and one fix does not clear it; a
decided point does not fit the code; you need a file you do not own.
Report: planning/sim_perf_2026-12-09/<ITEM>_REPORT.md with the paths you
changed, each proof obligation, each "test result:" line, the injection
result and the open points.
```
