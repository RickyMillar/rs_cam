# Report: rows 51 and 37 (added material on a block edge, the peak of a core contact)

Base: `1b408fdeb`. No commit. Scratch: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/51/`.

**Row 51 is complete. Row 37 is built and correct in its sentries, but it stops at the time rule:** the simulation of `rest`
is 3.7 % slower (0.20 s), and the limit is 3 %. I used the one repair attempt (5.0 % before it). The lead decides: accept
the cost, or ask for a faster kernel. The code is in the tree and it compiles.

## 1. Row 51

- `dexel_stock/stock_edit.rs`: a new type `OutlineEdge { Taken, HalfOpen }` owns the answer for a node ON an outline edge.
  `Taken` uses `Polygon2::contains_point_eps` with the float slack of a coordinate (`low_channel_epsilon_mm`).
  `outline_fill_edits` always uses `Taken`. `outline_extrude_edits` and `outline_cell_indices` get the argument `edge`.
- `compute/stock_change_apply.rs`: an `Add` passes `Taken`, a `Remove` passes `HalfOpen`.

**Limit that stays (text for `QUEUE.md`):** an added MODEL (`mesh_cast_edits`) that ends on the block edge keeps the half-open
rule, because its hit count must be even. It loses the nodes of its far edges.

| Program, cell 0.2 mm, against `cli_r64` | G-code | Job files | Printed findings |
|---|---|---|---|
| `rest` | byte-equal | equal but for times | 10, the same 10 |
| `front` | byte-equal | equal but for times | 13, the same 13 |

No new rapid strike and no new warning. The epoxy volume of `front` is the same in all digits (420994.81248725025 mm3), so no
added volume changed there: `front` does not exercise the repair. The sentries do.

Time of `front`, one run each: planning 106.6 s before, 107.3 s after; simulation 9.90 s before, 10.47 s after. The "after"
program also holds the first form of row 37, so I do not assign the simulation change to row 51. With row 51 alone, `rest` simulates in 5.37 to 5.55 s
(6 runs) and the base program in 5.46 s (1 run).

## 2. Row 37

- `stock/contact.rs`: `core_interval` replaces the point samples of the core. For each column it takes the peak while the core
  goes from one sample to the next: the last end for a descent or a level move, the first end for a rising move. The record names the place of the peak.
- `MoveSweep::cut_top`, `MoveAt` and `ColumnTrack` hold the closed forms that `zone_sample` had. A plunge still uses `zone_sample`.
- `MIN_XY_LEN_SQ` is a name for the literal `1e-18` that two places had.

**Difference from the design.** The design visits the disc of radius `outer + dxy/n` at the END of the step. I visit the disc of
radius `outer + dxy/(2n)` at the MIDDLE of the step. Each column that the core covers in the step is in both discs. The area is
1.27 times the old disc in place of 1.56 (core 4 mm, step 1 mm). This is the one repair attempt for the time.

**Behaviour to know.** A rising move after a descent that strikes can give one more finding at the same place, because the peak of a rising move is at its start.

### New warnings

None on the six jobs (`rest`, `front` at 0.2 mm; `riv2_cp`, `riv2_geo`, `riv8_geo`, `shelf` at 0.5 mm) and none on the 22 gate
programs. All 28 programs are byte-equal, warning lines included. So there was nothing to replay.
Only `rest`, `front` and the gate program `base` have a tool with a stated core. The other 25 programs prove only that nothing else moves.

### Time (`simulate_s`, cell 0.2 mm, alternating pairs, row 51 alone against rows 51 and 37)

| Program | Before (s) | After (s) | Change of the mean |
|---|---|---|---|
| `rest`, design form | 5.396, 5.552, 5.459 | 5.688, 5.668, 5.880 | +5.0 % |
| **`rest`, final form** | 5.484, 5.369, 5.477 | 5.649, 5.633, 5.660 | **+3.7 %** |
| `rivmap100_live_0925`, design form | 0.733, 0.737, 0.770 | 0.751, 0.748, 0.750 | +0.4 % |
| `rivmap100_live_0925`, final form | 0.714, 0.757, 0.770 | 0.759, 0.741, 0.769 | +1.3 %, inside the spread |

The two ranges of `rest` do not overlap, so the change is real. It is 0.20 s of a command of 94 s. rivmap100 has no tool with a core.
I timed `release-fast` programs, not `release`. A profile gave no symbols, so I did not measure where the rest of the cost is.

## 3. Sentries and injections

| Injection | Result |
|---|---|
| Row 51: before the repair, and A1 to A5 of the design | red where the design says |
| Row 37: the old kernel | both new tests red |
| Row 37, 1: read at `t_k` only | both red |
| Row 37, 2: the disc of radius `outer` | the descent red |
| Row 37, 3: `t_out` for a rising move | the rise red |

- New: `added_material_that_ends_on_the_block_edge_is_not_clear` (`g_rapidrim2`), `an_add_takes_the_nodes_on_its_outline_and_a_remove_does_not` (`s3`),
  two unit tests in `stock_edit.rs`, and in `p22_0c` `a_core_peak_between_two_samples_of_a_descent_is_a_finding_row37` and
  `a_core_peak_before_the_first_sample_of_a_rise_is_a_finding_row37`.
- Changed helper: `walk_with` in `p22_0c` stamps with `cut_table`. The table is the same for a tool with no core.
- **The split test reads the kernel, not the walk.** In a walk, 0.1 mm parts read 1.027 mm and one move reads 1.040 mm. My reading of the
  cause, not traced to the end: the ring stamp of each part cuts a rim cell as soon as its first sub-sample meets the blade. At the kernel on one stock, the two
  peaks agree within 1e-9 mm. The walk test asks only that the split move gives the finding too.
- Injection 2 was green one time, after I moved the disc. The fixture then had its column in the wrong half of the step. I changed the fixture, and it is red now.

## 4. Gates

| Gate | Result line |
|---|---|
| core `--lib` | `FAILED. 3118 passed; 8 failed; 15 ignored` |
| viz `--lib` | `ok. 797 passed; 0 failed; 4 ignored` |
| mcp | `ok. 43 passed; 0 failed` |
| core clippy (all targets, three features), viz clippy | no lint, exit code 0 |
| `rustfmt --edition 2024 --check`, 6 files | clean |
| `p22_0c` (`a_body_zone_meets_the_stock`) | `FAILED. 6 passed; 1 failed`, known |
| `one_body_for_every_reader`, `--lib contact`, `g_simcore` (2 files) | ok: 4, 5, 5 and 5 |
| `a_turning_descent`, the two `p22_0c6` files, `one_contact_finding_on_every_surface` | ok: 3, 2 and 2, 2 |
| `g_coredescent`, `g_centrecut`, `g_ringwedge`, `g_cpwedge` | ok: 23, 3, 4, 7 |
| `h21`, `f029` (tool domain), `f140` | ok: 3, 9, 4 |
| `k5_centrecut` | `FAILED. 7 passed; 1 failed`, known |
| `k6` (`a_job_with_each_finding`) | `FAILED. 2 passed; 1 failed`, known |
| `g_rapidrim2`, `s3`, `--lib stock_edit` | ok: 14, 18, 4 |
| `r1`, `the_scrub_stock..`, `a_plan_carve..`, `k1`, `s2`, `s6`, `material_per_segment_s1`, `s0` | ok: 6, 3, 12, 2, 13, 5, 4, 9 |
| `a_rough_takes_one_pass_per_layer` | `FAILED. 0 passed; 1 failed`, known |

**Reds, each one known but the last**
- Core `--lib`: `_p43`, `_p44`, four `planner_sim_dexel_parity_*`, `column_deviations_pointwise_against_flat_model` (the 7 known).
- `a_shank_wider_than_the_cutter_meets_standing_wood`: moves 24 and 25, 6.5 mm over 6.0 mm (`fix_5_s0_s1_report.md`, plan item B3).
- `a_refused_later_entry_moves_along_its_cut`: 11.25 mm2 (row 41).
- `a_ramp_that_rubs_..k6`: 1342 to 2100 mm/min and the row `export.not_simulated` (plan item A13).
- `a_rough_takes_one_pass_per_layer`: 1057.13 and 5941.67, as in the `fix_30_report.md` table.
- `the_envelope_meets_its_time_budget` (core `--lib`): a time test. It failed while the job programs ran beside it, and passed alone (`ok. 1 passed`).

I compared the reds with the reports, not with a run of the base commit.

## 5. Not run, and other facts

- The full core gate, the viz integration tests and the CLI tests: not run. `the_contact_rule_count_q2_p22_0c` has one test and it is ignored.
- The folder `CLAUDE.md` files and `FEATURE_CATALOG.md` do not state an old rule, so I did not change them.
- No expected value and no golden file changed. No advisor tool was available to me, so I did not call one.
- API break: `outline_cell_indices` and `outline_extrude_edits` need the argument `edge`.
- `target/release-fast/rs_cam_cli` is built from this tree (md5 `a80e92ca470227902471bd3633c42029`).

## 6. Lead check, 2026-12-29

- Decision: the 0.20 s of simulation time on `rest` is accepted. No cut time changes.
- My own run of the six jobs with this build: the G-code is byte-equal to the `r56` programs, and the job logs are equal line by line
  without the times.
- Full check `r51`: clippy, format, demo and release build 0; 22 programs, 0 differ; 298 named test files, viz 219 programs, cli 130 and
  mcp 43. The list of red tests is equal to the list of the check before it (`r64`).
