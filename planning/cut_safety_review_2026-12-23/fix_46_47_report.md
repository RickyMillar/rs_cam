# Rows 46, 47 and 5e (S5): two display faults and one sentry (report, 2026-12-28)

State: done on HEAD `ab5de5611` plus the row 43 tree. Nothing is committed. No stop rule is hit. No advisor tool existed in
this session, so I made no advisor call. No motion, no feed and no export text changes.

## 1. Row 46: the deviation colours

**The fault is real.** The test cuts the model exactly, through the real GUI worker, and reads the deviation of the display mesh.

| Stock origin (mm) | Setups | Largest deviation before | After |
|---|---|---|---|
| 0, 0, 0 | one | 0.0 | below 0.001 |
| 5, 0, 0 | one | 6.0 | below 0.001 |
| 0, -4, 0 | one | -6.0 | below 0.001 |
| 0, 0, 3 | one | -3.0 | below 0.001 |
| 5, -4, 3 | one | -9.0 | below 0.001 |
| 5, -4, 3 | turned, flipped, and two setups (four cases) | -9.0 in each | below 0.001 |

An X or Y error reads 6.0 and not the origin offset: the probe then meets another floor of the model. The test leaves out the
vertices beside a wall, where a 0.5 mm cell cannot be exact.

**Repair.** One place, `core_simulation_request` in `controller/events/simulation.rs`. It calls
`geom_cache::cached_transform` with the transform of `FaceUp::Top` and `ZRotation::Deg0`. That transform is exactly the move by
`-stock_bbox.min`. For a stock at the origin the request holds the model itself, with no copy.

**Turned and flipped setups.** `transform_stock_mesh_to_global` puts each setup in the one stock-relative frame. One model
frame is thus correct for all setups. The table proves it.

**A second memo slot was necessary.** `geom_cache` kept one moved copy for each mesh. A turned setup and the simulation then
evict each other, and each run makes a deep copy. The stock-relative copy now has its own slot.

Costs:
- One more mesh copy stays in memory when the origin is not zero and the project has a mesh. That is about 111 MB for the
  reference terrain. `budget/estimate.rs` does not count it.
- The first run after an origin change makes the copy on the UI thread. I did not measure the time.
- I did not build the alternative: move the query points in core. It needs no copy, but it changes the frame contract.

### Which model must the colours compare with?

The code and the docs do not say it, so I did not change it: the colours use the first model that has a mesh. A project with
several meshes can thus show the colours of the wrong part. The options:
1. The first mesh (today).
2. The meshes of the models that the enabled ops use. **I recommend this one.** The stock is cut to these models. It needs a
   merged mesh, or one query for each model with the smallest deviation.
3. All meshes. A clamp or a reference mesh then enters the comparison.

## 2. Row 47: Re-check after a turn

- `holder_check_target` refuses an op that is not current: `Collision check refused: toolpath <n> '<name>' is out of date.
  Generate it first.` `state/freshness.rs` `freshness_at` holds the rule; there is no second one.
- `freshness_at` answers `Disabled` for each disabled op. For that word the check asks for a core result
  (`session.result_at`). A turn drops that result, so a turned disabled op is refused too.
- The GUI button takes the first op that can be checked. With none, it shows the reason of the first op that is out of date.
- A check in flight when the project changes gives no count and no markers. The GUI and the MCP caller get: `The project
  changed during the check. The holder clearance answer is out of date. Check again.`
- The late report stays in `checks.collision_report`, because the test
  `an_edit_during_the_check_leaves_the_verdict_stale_g_holderstale` requires it. The row shows it as out of date.

"Late" means that the simulation epoch moved. That is the rule that the row already uses. An edit of another op also moves it.

## 3. S5: the collet contact in the header

New sentry `a_collet_contact_is_in_the_header_g_colletline`. No product code. The case has a contact, so row 5e is closed as
"each contact is named, with one line per op".

The model is a plate with two slots, 30 mm deep and 14 mm wide. Three 3D Roughs cut it: two with a stick-out of 20 mm, one with
60 mm. The probe (one op, helix entry, contour-parallel) gave these numbers:

| Stick-out | Fed moves with the holder in wood | Rapid moves with the holder in wood | Header |
|---|---|---|---|
| 20 mm | 108 | 4 | one `project.holder_collision` line, one `project.rapid_collision` line |
| 60 mm | 0 | 0 | none |

A plate with one step (no second slot) gives fed contacts only. The sentry compares the names in the header with the ops, and the
count in each row with `sim.body_contacts`.

**Found, not repaired: lead ruling 3 of `design_21_missing_warnings.md` is not in the code.** The ruling says that the rapid
row names the holder count when it is above 0. The row says only `4 rapid move(s) go through stock`, and all 4 are holder
contacts. The header line is not affected, because it prints only the face.

## 4. Differences from the brief and the design

1. The second memo slot in `geom_cache.rs` (section 1).
2. Injection 3 of S5 runs as two injections, one for each id. The walk folds equal rows, so the injection removes that fold too.
3. The viz tests are in modules that exist. The count of viz test files does not change.

## 5. Injections, on the final code

Each file was restored and `cmp` found it equal. `46raw` and `46turned` ran again after the lint repair of section 6.

| Injection | Result |
|---|---|
| 46: the raw mesh | 0 passed; 3 failed |
| 46: the frame of a setup that is turned 180 degrees | 0 passed; 3 failed |
| 46: a new deep copy for each run | 2 passed; 1 failed |
| 46: one memo slot | 7 passed; 1 failed |
| 47: no refusal | 22 passed; 3 failed |
| 47: each disabled op is accepted | 24 passed; 1 failed |
| 47: each disabled op is refused | 23 passed; 2 failed |
| 47: the button hides the reason | 24 passed; 1 failed |
| 47: a late answer is shown | 23 passed; 2 failed |
| 47: a late answer leaves its markers | 24 passed; 1 failed |
| S5-1: no holder probe on a rapid | 0 passed; 1 failed (no rapid line) |
| S5-2: no holder probe on a fed move | 0 passed; 1 failed (no holder line) |
| S5-3a: one rapid line for each contact | 0 passed; 1 failed (4 lines for each op) |
| S5-3b: one holder line for each contact | 0 passed; 1 failed |

Before the repairs: row 46 `FAILED. 0 passed; 2 failed`, row 47 `FAILED. 0 passed; 4 failed`. S5 has no red run before its
injections, because the product code was already correct.

## 6. Tests and gates

| Run | `test result:` |
|---|---|
| S5 sentry | ok. 1 passed |
| core `g_holderframe`, `g_holderheld`, `g_notsim`, `geometry_cache_g8` | ok. 4, 4, 9 and 7 passed (1 ignored) |
| core `--lib` | FAILED. 3091 passed; 8 failed; 15 ignored |
| viz `--lib` | ok. 791 passed; 0 failed; 3 ignored |
| viz `effects_are_stamped_wp19`, `g_vpstate`, `lh1`, `ic1`, `s7_8`, `apply_contract_a3` | ok. 4, 23, 1, 8, 2 and 16 passed |
| mcp | ok. 43 passed |
| cli | ok, 0 failed in each target |
| workspace clippy with the three core features | clean, exit 0 |
| `rustfmt --check` on the six Rust files | clean |
| 21 gate programs against `g_ws4` | 21 byte-equal |
| `tree.sha` of row 43 | all OK |

The 8 core reds are all in `planning/green_gate_2026-12-23/triage.md` by name: four `planner_sim_dexel_parity_*`, p43, p44,
`column_deviations_pointwise_against_flat_model` and `the_envelope_meets_its_time_budget`.

The first clippy run was red: `chunks_exact_to_as_chunks` in my new test in `stock_frame.rs`. I changed that line. After it I ran
clippy and the three `g_devframe` tests again, not the whole viz `--lib`.

Changed expectations of old tests: none. Breaks: none for a file or a caller. MCP `collision_check` now returns an error for an
op that is out of date and for a late answer. Before, it returned a count.

**Not run:** `base.nc` of the gate folder (it comes from the user's own project), the core full gate, the other viz `--test`
files, the GUI itself, and a time or memory measurement of the model copy.

## 7. Open decisions

1. Which models the deviation colours compare with (section 1). I recommend the models of the enabled ops.
2. Ruling 3: the holder count in the detail of the rapid row (section 3).
3. Whether the memory estimate must count the moved model copy (section 1).

## 8. Files

- `crates/rs_cam_viz/src/controller/events/simulation.rs`, `crates/rs_cam_viz/src/controller/events/compute.rs`
- `crates/rs_cam_viz/src/controller/tests/stock_frame.rs`
- `crates/rs_cam_viz/src/controller/holder_clearance_scope_g_holderscope.rs`
- `crates/rs_cam_viz/src/controller/CLAUDE.md` (two sentry names)
- `crates/rs_cam_core/src/maps/geom_cache.rs`, `crates/rs_cam_core/src/maps/CLAUDE.md` (one invariant)
- `crates/rs_cam_core/tests/a_collet_contact_is_in_the_header_g_colletline.rs` (new)
- `planning/cut_safety_review_2026-12-23/fix_46_47_report.md` (new)

Logs: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/w46/`.

## Lead check, 2026-12-28

Full check: clippy 0, fmt 0, demo job 0, 22 gate programs byte-identical, 177 named core tests, viz 1800, cli 130, mcp 43. No new
red. Decisions: (1) and (3) are row 48. (2) stays open in row 21 with S3.
