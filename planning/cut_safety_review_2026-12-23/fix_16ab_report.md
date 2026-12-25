# Rows 16a and 16b: a tool that does not cut at its centre (2026-12-25)

Base: HEAD `f0d7d4901` (code of `cc0ebf825`). Design: `design_16_centre_core_descent.md`. Nothing is committed.
Work folder: `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/lead/cut/onepass5/b16` (`j/` jobs, `b/` before, `n5/` after, `cli_g`, logs).
"Core tool" below is a tool that is stated not to cut at its centre. All cases use the 18 mm bit: core 8 mm, blades 1 mm below it.

## Result

- 2D Adaptive: in 23 of 29 shapes the core no longer goes into wood. In all 29, HEAD pressed it into wood, 10 mm deep in 28 of them.
- Profile On, 6 mm circle: the ramp round a post is now a plunge with its warning.
- Drill and Pin Drill: one warning for each toolpath. No move changes.
- The 22 gate programs (rivmap100 is one) and the 4 wanaka programs are byte-equal.
- 112 twin jobs with a centre-cutting tool are byte-equal.

**Three points need your decision (section 5):** two plunges at a new place in one shape, slivers that stay, and 6 shapes that take more time.

## 1. What I built

**16b, the ramp.** The walk along the following cut goes on until its XY extent is the core diameter. If the cut ends before, the entry is the existing plunge fallback with its warning. The length test stays.

**16b, 2D Adaptive.** With the style none or ramp, a core tool takes the helix. The rule has one owner, `EntryContract::dressup_style`. The planner and the entry dressup both read it.

**16b, the wood that a helix cannot reach (not in the design).** The helix plan enters only where a helix has room, so alone it leaves narrow arms uncut. The fallback now makes more plans, with the entry that the job states, on the wood that is left. It stops when the region is cut or when a plan cuts no wood. If the helix has no room at all, the plan is the plan of HEAD.
- I first tried a room rule. It did not predict the planner and lost up to 15 % of the wood. I removed it.
- One extra plan was not sufficient: the keyhole lost 8.8 %. The loop closes that.

**16a.** The feasibility stage judges each hole and records `safety.non_centre_cutting_plunge` once: the deepest hole and the count of holes. A peck is not a hole. A hole that an earlier op opened gives no warning (remaining stock).
- Text: "Drill plunge: the tool does not cut at its centre, and 2 drill hole(s) go straight into stock, the deepest 10.00 mm at X.. Y.. Z.. (the blades stand 1.00 mm below the centre). Use a drill or a centre-cutting tool."
- The program header has its short line for this id, with no depth. That is the form of the header for each finding.
- The simulation measures no core on a drill hole, so a simulation does not remove this warning.
- The pin depth includes the spoilboard (27.00 mm for a 25 mm board and 2 mm).
- Correction to the design: Pin Drill failed in the design run because the job had no pin positions. With two pins it generates, and the program has the warning.

No advisor tool is available in this session, so I made no advisor call.

## 2. The programs

Contacts come from the exact swept replay (`core.py`: 0.05 mm steps, 0.1 mm cells; core, shank, nut; fed moves and rapids). The numbers are moves with the core in wood and the largest depth.

| 2D Adaptive case | Core, before | Core, after | Time | Wood cut |
|---|---|---|---|---|
| square 60 mm, 10 mm deep | 51 / 10.00 | 0 | 97 -> 55 s | -284 mm3 (-0.8 %) |
| the same, slot clearing | 51 / 10.00 | 0 | 97 -> 55 s | -284 |
| square, 3 mm deep | 21 / 3.00 | 0 | 69 -> 44 s | -85 |
| circle 30 mm | 52 / 10.00 | 0 | 34 -> 17 s | -122 (-1.8 %) |
| L shape | 51 / 10.00 | 0 | 88 -> 75 s | -111 |
| triangle | 51 / 10.00 | 0 | 58 -> 59 s | -195 (-1.4 %) |
| island | 132 / 10.00 | 0 | 139 -> 141 s | -76 |
| arm 3 / arm 5 | 51 / 10.00 | 0 | 55 -> 37 / 38 s | -3 / +8 |
| arm 7 | 51 / 10.00 | 0 | 60 -> 90 s | +174 (+1.0 %) |
| arm 12 | 51 / 10.00 | 0 | 69 -> 75 s | -86 |
| 12 random shapes | 21 to 54 / 10.00 | 0 | 11 less, 1 more (46 -> 62 s) | -139 to +230 |
| keyhole (arm 20 mm) | 51 / 10.00 | 5 / 10.00 | 85 -> 94 s | +48 |
| two pockets | 74 / 10.00 | 20 / 10.00 | 85 -> 54 s | +9 |
| circle 26 mm | 77 / 10.00 | 38 / 10.00 | 27 -> 19 s | 0 |
| two bodies with a neck | 69 / 10.00 | 63 / 10.00 | 147 -> 139 s | 0 |
| strip 24 mm | 51 / 10.00 | 51 / 5.19 | 47 -> 47 s | 0 |
| circle 20 mm (no room) | 1 / 10.00 | 1 / 10.00 | 6 -> 6 s | 0 |

| Other case | Core, before | Core, after | Time |
|---|---|---|---|
| Profile On, circle 6 mm, 3 mm deep | 97 / 3.00 | 33 / 3.00, a plunge | 7 -> 5 s |
| the same, 6 mm deep | 292 / 6.00 | 66 / 6.00 | 15 -> 10 s |
| Profile On, small Z shape | 15 / 3.00 | 5 / 3.00 | 8 -> 6 s |
| Profile On, circle 8.5 mm, 7 degrees | 52 / 3.00 | 30 / 2.09 | 7 -> 7 s |
| Drill, peck, Pin Drill | no change | no change | one header line is new |

No case has a new shank or nut contact. The wood cut does not change in the Profile and drill cases.

**Speed gate** (base `g_3k`): 16008 s before and after. **Wanaka** (`cli_3k` against `cli_g`): back Face and rough 3.4, back Face and rough 4.125, front Face and rough, and the clamp-ring Pocket enabled in a copy. All are byte-equal.

## 3. The sentry

`crates/rs_cam_core/tests/a_core_tool_goes_down_only_beside_its_core_g_coredescent.rs`, 10 tests, 3 s.

| Code | Red tests |
|---|---|
| HEAD | 4: circle 6 mm, 2D Adaptive, Drill, Pin Drill |
| the length in place of the extent | circle 6 mm |
| the drill warning off | Drill, Pin Drill |
| the core rule on for each tool | the centre-cutting 2D Adaptive |
| the core rule off for each tool | 2D Adaptive |
| no second plan | the narrow arm |

I restored each file and compared it after each injection.

## 4. The tests

- Core `--lib`: 3045 passed, 8 failed (the 8 known reds).
- 145 integration files: 129 from the names in the brief and the folder lists, then 16 more (source scans and doors). 15 files are red. No red comes from this change.
  - 13 are in `green_gate_2026-12-23` (`reds.json` or `triage.md`). The texts of opgolden (164 changes) and of byte parity are the same as before my change.
  - `the_geodesic_preset_keeps_its_plan_s7_3` (feature `research`) is **not** in that list. I ran it on the code of HEAD: it is red there with the same values (2266 against 2282).
  - `every_ignore_states_its_kind_f152` is also not in that list. It names one line of `a_pocket_clears_its_core_on_a_dense_outline.rs` (line 318). I did not edit that file, and it has no change against HEAD.
  - I did not run 46 more files that a folder `CLAUDE.md` names (for example the tier map, reach map and kinematics files, and some `adaptive3d_` files). The list is `listed_notrun.txt` in the work folder, less the 16.
- viz `--lib`: 778 passed, 3 ignored. Two viz contact and K6 files: 2 and 3 passed. mcp: 43 passed. cli: all passed.
- clippy with the three features: 0 warnings. `cargo fmt --all -- --check`: clean.
- I changed no golden row and no expected value.

## 5. For your decision

1. **Keyhole: two plunges at a new place.** The helix has no room in the 20 mm arm (2 mm for the tool centre). So the second plan plunges there two times, 10 mm deep, with the warning. HEAD had its contact in the body, not in the arm. The replay also counts the two retracts over the same posts. Your ruling keeps the plunge where the helix has no room, but your stop rule names a new contact. I read the ruling as the one that applies.
2. **Slivers stay.** 13 of the 29 shapes cut less wood than HEAD, at most 1.8 %. The new plan leaves slivers of at most 0.73 mm half width. HEAD also leaves slivers, up to 0.5 mm. A job with a stated helix leaves the same type today.
3. **More time in 6 shapes:** arm 7 +30 s, one random shape +16 s, keyhole +9 s, arm 12 +6 s, island +2 s, triangle +1 s. None was correct before. The time goes to more entries; arm 7, the random shape and the keyhole also cut more wood.

## 6. Breaks

- `ExecutionContext.entry_helix_radius` is now `entry_helix: Option<PlannerHelix>`.
- `NonCentreCuttingRefusal` has the new field `descent: CoreDescent`.
- An operator Ramp in 2D Adaptive becomes a helix for a core tool. This is an exception to G10 D3.

## 7. Open points

- The extent is necessary, not sufficient. Curved runs a little wider than the core still press it up to 2.20 mm (limit 1.00), as on HEAD: circles of 8 to 10 mm, an ellipse, a curl, one pocket. The exact slope limit is `CoreZone::max_ring_slope`. I did not build it.
- A stated helix with no room still leaves wood uncut with no warning, as on HEAD. The new fallback can serve it too.
- A job with style none or ramp and no helix room now also shows `safety.helix_inside_core`.
- `adaptive/CLAUDE.md` and `dressup/CLAUDE.md` do not name the fallback and the new sentry yet. They are not in my file list.

## 8. Files

Under `crates/rs_cam_core/`:
- `src/adaptive/{mod,path,material_grid}.rs`, `src/adaptive/geodesic/mod.rs`, `src/stock/dexel.rs`
- `src/dressup/{mod,entry_descent}.rs`
- `src/compute/{config,execute,feasibility,tool_config}.rs`, `src/compute/execute/{clearing_2d,dressup_apply}.rs`, `src/compute/catalog/{entry_contract,registry}.rs`
- `src/session/compute.rs`, `src/session/compute/measured.rs`, `src/diagnostics/adapters/from_generation.rs`, `src/tool/body.rs`
- `tests/findings_transport_join_h21.rs` (one literal)
- New: `tests/a_core_tool_goes_down_only_beside_its_core_g_coredescent.rs`
