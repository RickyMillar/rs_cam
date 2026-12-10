# COLUMN_DEV — edit-stage report (2026-12-10)

Stage: COLUMN_DEV_DESIGN, edit only. Base: HEAD 35882545e. I ran no cargo
command. Each changed `.rs` file passes `rustfmt --edition 2024 --check`.
Nothing is compiled or tested. The next stage compiles, fills the pins and
runs the gates.

## 1. What changed

### Production code

- `crates/rs_cam_core/src/compute/simulate.rs`
  - The field `SimulationResult::column_deviations` is deleted (about :765).
  - The `finish_group` block that collected column deviations is deleted.
    `finish_group` lost `group_ordinal`, `model_index`, `set_phase` and the
    generic `F`. It now has 7 parameters, so its
    `#[expect(clippy::too_many_arguments)]` is deleted (the default clippy
    threshold is 7; the repository has no `clippy.toml`).
  - The `model_index` build (`SpatialIndex::build_auto`) in the run is deleted.
  - `cold_prefix_state(request)` is now `cold_prefix_state()`.
  - `SimMemoryCensus`: the fields `column_deviations_len` and
    `column_deviations_bytes`, the method `add_column_deviations` and the log
    keys `column_deviations_len`, `column_deviations_bytes` and
    `snapshot_column_deviations_bytes` are deleted.
  - The docs of the struct, of `column_grid_cell_mm`, of `display_degrade`,
    of `finish_group` and of the door `collect_checkpoint_column_deviations`
    now say that the run stores none and that the door is the one way in.
  - Lib test `simulation_produces_mesh`: the `is_none` assert is deleted.
  - Lib test `column_deviations_pointwise_against_flat_model` (about
    :3724-3760): it now builds the world model
    (`translate_mesh(relative, stock min)`) and reads the door on the last
    checkpoint. It keeps its name and its assert texts.
- `crates/rs_cam_core/src/compute/sim_prefix.rs`: the field
  `PrefixState::column_deviations`, its term in `estimated_bytes_with`, its
  entries in `truncated_to_entry`, the `ColumnDeviation` import, the lib test
  literal and the module docs (:24, :207, :514).
- `crates/rs_cam_core/src/budget/estimate.rs` :30-33: the module doc bullet.
- `crates/rs_cam_core/src/metrology/union_coverage.rs` :47-48: the doc names
  the door, not the deleted field. Prose only.
- `crates/rs_cam_core/src/session/mod.rs` :3565, and
  `session/compute/tests.rs` :1519, :1594: the `column_deviations: None,`
  literal lines are deleted.
- `crates/rs_cam_viz/src/controller/events/compute.rs`:
  `core_simulation_from_lane` no longer clears the field. Its parameter is
  now `&crate::compute::SimulationResult` (was `&mut`). The caller at :831
  passes `&simulation`, and the binding at :777 is `Ok(simulation)` (was
  `Ok(mut simulation)`: the only mutation was the deleted line; the other
  uses move fields out, which needs no `mut`). The doc paragraph about the
  per-column deviations is deleted.
- `crates/rs_cam_viz/src/controller/events/simulation.rs` :896: the literal
  line is deleted.

### Test helper (new)

- `crates/rs_cam_core/tests/common/column_deviations.rs`:
  - `tail_column_deviations(result, world_model)`: for each checkpoint that
    is the last of its `group_ordinal` (the next checkpoint has another
    ordinal, or none exists), it calls the door. The checkpoints come in
    boundary order, so the checkpoints of one group are adjacent.
  - `session_world_model(session)`: the first model mesh of the session, the
    mesh that `ProjectSession::run_simulation` takes.
  - `session_tail_column_deviations(session) -> Option<Vec<_>>`: `None` with
    no simulation result or no mesh model.
  - `columns_digest(cols) -> (usize, u64)`: the same fields, order and FNV-1a
    as perf4 `column_digest`.
  - The file starts with `#![allow(dead_code, reason = "...")]`, as the
    other `common/` modules do.
- `crates/rs_cam_core/tests/common/mod.rs` :33, :71: the module and its
  table row.

### Test readers moved

| File | Lines | Change |
|---|---|---|
| `column_deviation_is_the_same_and_fast_perf4.rs` | :23-33, :44-51, :71, :107-124, :216, :252, :291 | `#[path]` include; `world_model()` = `model()` + `STOCK_MIN`; `column_digest` takes `&[ColumnDeviation]`; every pin is unchanged |
| `checkpoint_deviations_use_the_stated_model_g_devmodel.rs` | :1-12, :18-28, :211-218, :228-290 | `#[path]` include; the two compare tests pin `columns_digest` of the door (placeholder); `columns_bits` deleted; the non-vacuity asserts stay; new assert: every group-1 column has `group == 1` |
| `sim_prefix_memo_s5.rs` | :203 (deleted hash block), :1145-1183, :1213-1218, :1249 | `world_mesh`, `fingerprint_with_columns`; `mesh_rounds` returns the column-aware fingerprints; the non-vacuity check reads the helper |
| `a_resume_at_the_first_changed_entry_is_the_cold_run_r1.rs` | :187, :215 | the field leaves the destructure and the hash. Test-shape change, no pin (r1 has no pinned `u64`) |
| `strategy_comparison_h4.rs` | :739, :891, :1665 | `common::column_deviations::session_tail_column_deviations` |
| `common/bandmap.rs` | :296-299 | the same, through `super::column_deviations`; the unused `sim` binding is deleted |
| `unified_tier_coverage_probe.rs` | :30-32, :255, :260 | `#[path]` include; `for c in &cols` |
| `tier_trial_350.rs` | :74-76, :1398-1400, :1709-1714 | `#[path]` include; window: `tail_column_deviations(&result, ctx.mesh)`; board: session helper; `for c in &board_cols` (the vector is read again at :1739) |
| `tier_fine_burial_sources_g_tierburial.rs` | :478, :499 | session helper; `for c in &cols` (read again later) |
| `tier_arcfit_burial_f4.rs` | :418 | session helper; the unused `sim` binding is deleted |
| `classification_columns_ab_m3.rs` | :369-370 | session helper |
| 7 core tests, 9 viz test files | one line each (`tests/mod.rs`: two) | `column_deviations: None,` deleted |
| viz `session_keeps_only_what_it_reads_w2e.rs` | :19, :87, :202 | the import, the literal and the assert on the field are deleted (the assert has no subject now) |

### New sentry

`crates/rs_cam_core/tests/a_run_holds_no_stored_column_deviations_cdev.rs`:
two groups of two entries; group 1 is `FaceUp::Bottom` + `ZRotation::Deg90`;
stock origin (-7, 11, 23); `H = 4`; the model is one world-frame plate at
`PLATE_Z = 2.2` above the stock bottom.

- C1 `the_tail_checkpoints_give_the_pinned_column_deviations`: count and
  `columns_digest` equal `C1_PIN` (placeholder). It also asserts 4
  checkpoints.
- C2 (same test): the dedup of the `group` values is `[0, 1]`.
- C3 `the_estimate_of_the_request_is_pinned`:
  `SimulationNeed::of_request(&req).bytes()` equals `C3_PIN` (placeholder).

Why a thin plate: a flat plate has thickness 0, so the relevance threshold
is the 2 mm floor. Group 0 columns sit at 0.8 mm (cut) and 1.8 mm (uncut)
from the plate; group 1 cut columns at 1.2 mm, uncut at 2.2 mm (out). With
I4 (`.max(1.0)`) the 1.8 mm and 1.2 mm columns leave, so C1 and C2 go red.
These distances are derived from the fixture geometry [I]: the run must
confirm that each group is non-empty.

## 2. Decisions

1. Proof that the door equals the old field, without a stored field:
   - devmodel at HEAD asserts door(tail) == field, bit for bit, for the
     identity frame, the flip and a nonzero origin. The lead holds the HEAD
     logs.
   - The door code and the kernel do not change in this stage.
   - perf4 `COLUMN_DIGEST` / `COLUMN_COUNT` came from the stored field
     (HEAD 40cf411a7). Perf4 now reads the helper and keeps the pins. A
     green perf4 is the bit-for-bit bridge for a one-group run with a
     nonzero stock min.
   - The devmodel and cdev pins are regression pins. They are not a bridge.
2. Pins that I could not take (no cargo in this stage) are named
   `Option` constants set to `None`: `FLIPPED_GROUP_PIN`,
   `IDENTITY_GROUP_PIN` (devmodel), `C1_PIN`, `C3_PIN` (cdev). Each assert
   message prints the value to pin. These four asserts are red by design
   until the next stage pins them from the first run.
3. The perf4 world model is `model()` + `STOCK_MIN`, and the door subtracts
   `STOCK_MIN` again. A Python check found 412 of 1596 coordinates that do
   not round trip exactly (drift of about 1e-15 mm). `dev` and `top_z` are
   `f32`, so the pin very likely holds [I]. If perf4 goes red: small `dev`
   differences only = the round trip (stop rule S1, report); whole columns
   differ = the logic.
4. The other fixtures round trip exactly or use the same arithmetic as the
   door: devmodel and cdev (small exact values), the session fixtures
   (request model = world - origin), tier_trial_350 (`translate` subtracts
   `bbox.min`), the lib test (small integers), s5 (stock min (0, 0, -6)).
5. s5 hashes the column deviations only in `mesh_rounds`. The other s5
   requests carry no model mesh, so the old field hash was the constant `0`
   for them.
6. One `columns_digest` lives in the helper (define once). Perf4 keeps its
   own `column_digest` because it shares the `Fnv` type with
   `vertex_digest`; the two are the same function.
7. Folder `CLAUDE.md` files: the design names none, and I changed none.
   `compute/CLAUDE.md` is at 3,994 of 4,000 characters.

## 3. Differences between the design and the code

- C3: the design names `SimulationLoad::of_request`. The function is
  `SimulationNeed::of_request` (`budget/estimate.rs` :523). The sentry uses
  `SimulationNeed`.
- C1 and C3: the design pins them "at step 1 from the field". I could not
  run step 1, so the pins come from the first run after the deletion. C3
  cannot prove "it must not move" unless the lead reads the value at HEAD;
  the estimate code has no column term, so a move is not expected.
- devmodel loses its door-versus-field compare (the field is gone). It now
  pins the door digest. The pin comes from a clean run, and the nonzero
  origin moves every group-0 query under I2, so devmodel still goes red
  under I2, as the design table says.
- I1 on devmodel: devmodel calls the door on a chosen checkpoint, so it
  stays green under I1, as the design says.
- The `tier_trial_350` window site no longer requires a non-empty set. The
  old `.expect` only required `Some`; I did not add an assert.

## 4. Breaks

- `SimulationResult::column_deviations` and `PrefixState::column_deviations`
  are gone. A reader calls `collect_checkpoint_column_deviations` on a
  checkpoint.
- A group with no entries has no checkpoint, so its columns are not
  available (decided break of the design).
- The memory census log loses the keys `column_deviations_len`,
  `column_deviations_bytes` and `snapshot_column_deviations_bytes`. A log
  parser that reads them breaks. `rg` over the repository finds the keys
  only in planning documents (`COLUMN_DEV_DESIGN.md`,
  `RETENTION_E01_REPORT.md`): no script or code reads them.

## 5. Gates for the next stage, in order (from the design)

Run each through `CARGO_LANE_SLOTS=1 timeout 900 scripts/cargo_lane.sh ... -j 4`.

Step 1/2 (fill the four placeholder pins from the first run of devmodel and
cdev, then re-run them):

1. `cargo test -p rs_cam_core -q --test column_deviation_is_the_same_and_fast_perf4`
2. `cargo test -p rs_cam_core -q --test checkpoint_deviations_use_the_stated_model_g_devmodel`
3. `cargo test -p rs_cam_core -q --test sim_prefix_memo_s5`
4. `cargo test -p rs_cam_core -q --test a_run_holds_no_stored_column_deviations_cdev`
5. `cargo test -p rs_cam_core -q --test a_resume_at_the_first_changed_entry_is_the_cold_run_r1`
6. `cargo test -p rs_cam_core -q --test memory_budget_core_b1_b2_b3`
7. `cargo test -p rs_cam_core -q --lib` (watch `column_deviations_pointwise_against_flat_model`)

Injections (restore each from a copy outside the repository):

| | Injection | Expected red |
|---|---|---|
| I1 | the helper takes the FIRST checkpoint of a group | cdev C1 |
| I2 | the door skips the `-mesh_stock_min` move | cdev C1, devmodel, perf4 |
| I3 | the helper skips group 1 | cdev C2 |
| I4 | threshold `.max(2.0)` to `.max(1.0)` | perf4 `COLUMN_COUNT`, cdev C1/C2 |
| I5 | `truncated_to_entry` keeps the untruncated group stock | r1, s5 |

Step 3: full clippy with `heavy-tests,research,test-support`.

Step 4: `cargo test -p rs_cam_viz -q --lib -j 2 -- --test-threads 2`;
`cargo test -p rs_cam_mcp -q`; `cargo test -p rs_cam_cli -q`;
`--test variants_share_one_prefix` (cli); clippy again.

Step 5: the rivmap100 IDENTICAL check, then the lead runs wanaka.

The heavy / research readers (h4, tier_*, m3, the probe) compile only under
their features; the step-3 clippy run with all three features compiles them.

## 6. Compile-risk list

1. The `#[path = "common/column_deviations.rs"] mod column_deviations;`
   includes in perf4, devmodel, cdev, `unified_tier_coverage_probe` and
   `tier_trial_350`. The inner `#![allow(dead_code)]` must cover the unused
   helpers in each binary.
2. A crate-level `#![expect(clippy::expect_used, ..)]` that is no longer
   fulfilled: I removed `.expect` calls in perf4 and devmodel, but other
   `.expect` calls remain in both. Check for `unfulfilled_lint_expectations`.
3. The `as u64` casts in `columns_digest`, and the closure that borrows `h`
   mutably before `(cols.len(), h)`.
4. `&session` / `&s` where the binding is `&mut ProjectSession`
   (`tier_fine_burial`): it relies on deref coercion to `&ProjectSession`,
   beside a live shared borrow from `simulation_result()`.
5. viz `core_simulation_from_lane(&simulation)` with `Ok(simulation)` (no
   `mut`): the later field moves out of `simulation.core` must not need
   `mut`.
6. `finish_group` without its `#[expect(too_many_arguments)]`: 7 parameters.
7. Unused imports after the deletion: `ColumnDeviation` in `simulate.rs`
   users, `SpatialIndex` in `simulate.rs` (still used by the door), and
   the devmodel import list.
8. The four placeholder pins are red by design until the lead fills them.
9. The `tier_trial_350` window reader passes `ctx.mesh` (`&TriangleMesh`).
10. The perf4 round trip [I] (decision 3).

## 7. Compile-and-gate stage (2026-12-11)

The commands ran through `CARGO_LANE_SLOTS=1 timeout <N> scripts/cargo_lane.sh <args> -j 4`.
The viz run used `-j 2 -- --test-threads 2`. Free disk stayed at 184 GB.

### 7.1 Clippy (full lint command of the root `CLAUDE.md`)

- Run 1: `needless_borrow` at `tests/tier_arcfit_burial_f4.rs:418`, `(&session)`.
  The binding is already `&ProjectSession`. Fix: `(session)`.
- Run 2: `needless_borrow` at `tests/tier_fine_burial_sources_g_tierburial.rs:478`,
  `(&s)`. Fix: `(s)`.
- Run 3: rc=0, zero warnings. The only other output is the future-incompat
  note for `nom` and `quick-xml`; it is not from this stage.

Compile-risk items 1 to 7, 9 and 10 of section 6 compiled with no change.

### 7.2 Gate results (verbatim)

| Gate | `test result:` line |
|---|---|
| `--test column_deviation_is_the_same_and_fast_perf4` (first; pins unchanged) | `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s` |
| `--test checkpoint_deviations_use_the_stated_model_g_devmodel` (pins filled) | `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s` |
| `--test a_run_holds_no_stored_column_deviations_cdev` (pins filled) | `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s` |
| `--test a_resume_at_the_first_changed_entry_is_the_cold_run_r1` | `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.27s` |
| `--test sim_prefix_memo_s5` | `test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.93s` |
| `--test memory_budget_core_b1_b2_b3` | `test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s` |
| `--test one_memory_preflight_for_every_surface_c` | `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.85s` |
| `--test a_plan_carve_is_the_simulated_prior_stock_p2` | `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.26s` |
| `--test folder_maps_name_real_files_f140` | `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s` |
| core `--lib` | `test result: FAILED. 2956 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 173.08s` |
| `cargo test -p rs_cam_viz -q --lib` | `test result: ok. 726 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 62.83s` |
| `cargo test -p rs_cam_cli -q` | 22 binaries, each `test result: ok.`; the first is `test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.32s`; no `FAILED` line |
| `cargo test -p rs_cam_mcp -q` | `test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.39s` and `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s` |

Core `--lib`: the 8 red names are the same 8 names as
`~/.cache/rs_cam_simperf/base_nets/core_lib_red_at_head.txt`. The only
difference in the text is the ` --- FAILED` suffix. No other test is red.
The list includes `compute::simulate::tests::column_deviations_pointwise_against_flat_model`.
At this tree it panics with "flat-endmill floor vs flat model must be
pointwise-exact within 50um, worst 0.18873018". This stage has no HEAD
message to compare. Open point 1 (section 7.6).

### 7.3 The four pins and their ties

1. `FLIPPED_GROUP_PIN = Some((357, 8_920_423_406_454_078_054))` (devmodel).
2. `IDENTITY_GROUP_PIN = Some((357, 13_658_099_934_969_983_626))` (devmodel).
   Ties for 1 and 2:
   - At HEAD 35882545e, each devmodel test asserted door output == the
     stored `SimulationResult::column_deviations` slice of the group, on
     this same fixture.
   - A body compare against HEAD (Python, text of the two functions) shows
     that `collect_checkpoint_column_deviations` and
     `collect_column_deviations` are unchanged. Thus the door gives at
     this tree what HEAD stored.
   - perf4 is green with its old pins. perf4 pins the door output on
     another fixture, so the kernel output did not move.
   - The count 357 is derived: each test asserts it is equal to
     `budget::grid::grid_cells(W, D, 1.0)` = (20 + 1) x (16 + 1).
   - Each test also asserts, in the same run, that the helper output of
     the group has the same `columns_digest` as the door output.
3. `C1_PIN = Some((427, 4_964_962_029_753_583_535))` (cdev). Ties:
   - The count is derived: 357 + 70.
     - Group 0: every column is inside the 2 mm floor, so the count is
       `grid_cells(W, D, 1.0)` = 357. The test asserts it.
     - Group 1: only the cut columns are inside the floor.
       `CUT_COLUMNS_PER_PASS = 11 * 3 + 2`, two passes, so 70. The test
       asserts it.
   - Each deviation is in a derived range (tolerance 1e-4):
     - group 0: [H - 1 - PLATE_Z, H - PLATE_Z] = [0.8, 1.8];
     - group 1: [-2.0, 1.0 - PLATE_Z] = [-2.0, -1.2].
   - In the same run, the helper output on the tail checkpoints [1, 3] is
     equal to the door output on those checkpoints.
   - The digest itself has no tie to the old stored field on this new
     fixture. The fixture did not exist at HEAD. The digest pins the door
     output against later drift, and the derived asserts above hold its
     content.
4. `C3_PIN = Some(208_164)` (cdev, the `SimulationNeed` bytes). Ties:
   - The non-comment diff of `budget/estimate.rs` against HEAD is empty.
   - `rg` finds no reference in `budget/` to `ColumnDeviation` or to a
     `SimulationResult` size. The estimate never read the deleted field.
   - Thus the value is the HEAD value of the same request. The stage did
     not run the test at HEAD, so this tie is by code, not by a HEAD run.

### 7.4 Difference from the edit stage: cdev deviation asserts

The first cdev design asserted exact deviation values {0.8, 1.8} for
group 0. This was red: the edge cells of the grid sample a sloped wall of
the stock mesh, for example tops 26.5 and 26.9375 (deviations 1.3 and
1.7375). The test now asserts the derived ranges of 7.3 item 3. The
counts stay exact.

### 7.5 Fault injections

Each injection used a copy of the file in the scratchpad. The restore
used `command cp -f` from that copy, and `cmp` confirmed it. All three
files are edits of this stage.

| # | Injection | Sentries run | Result |
|---|---|---|---|
| I1 | helper takes the first checkpoint of a group (`.get(i + 1)` to `.get(i.wrapping_sub(1))`) | cdev | red: `test result: FAILED. 1 passed; 1 failed; ...`; "group 1 gives its cut columns only", left 35, right 70 |
| I2 | door skips `translate_mesh(.., -mesh_stock_min ..)` | cdev, devmodel, perf4 (`--no-fail-fast`) | red on all three: cdev 1 failed; devmodel 2 failed (both pin tests); perf4 1 failed (`the_deviation_output_is_pinned_perf4`) |
| I3 | helper skips group 1 | cdev | red: "each group gives columns, in group order", left [0], right [0, 1] |
| I4 | `relevance_threshold` floor `.max(2.0)` to `.max(1.0)` (simulate.rs:3311 only) | cdev, perf4 | red on both: cdev left [0], right [0, 1]; perf4 left (10163, 8997110247318023968, ..), right (10772, 9523803477485249676, ..) |
| I5 | `truncated_to_entry` keeps the old `group_stock` | r1, s5 | red on both: r1 `test result: FAILED. 3 passed; 3 failed; ...`; s5 `test result: FAILED. 20 passed; 1 failed; ...` |

After all restores, one run of the five sentries is green:

```
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.30s   (r1)
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s   (cdev)
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s   (devmodel)
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s   (perf4)
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.94s  (s5)
```

The helper-only injections I1 and I3 also had a green cdev run after
their restore (`test result: ok. 2 passed; ... finished in 0.01s`).

### 7.6 Format and tree

- `rustfmt --edition 2024 --check` passes on each of the changed `.rs` files.
- `git status --short -- crates/` shows 38 entries: 36 ` M` and 2 `??`
  (the helper and the cdev sentry). All are files of this item.

### 7.7 Open points

1. `column_deviations_pointwise_against_flat_model` is red at HEAD and at
   this tree. The lead must compare the HEAD "worst" value with 0.18873018.
   The door and the kernel bodies are unchanged, so the value must be the
   same.
2. The C1 digest and the C3 value have a tie by derivation and by code,
   but no run at HEAD. A HEAD run of the cdev fixture (with the old
   stored field) gives a direct tie. The lead holds the HEAD binaries.
