# Report 5l, stage S1: a core tool starts a wall line at the level

Date: 2026-12-27. Base: `7298c6562`. Not committed.

## Result

`base` op 01 takes 1821 s, before 1845 s (-24 s). The four defect lines are gone. No gate program is slower. No core
finding appears. The sentry is green, and all six injections are red.

Two points need a decision of the lead (sections "Wood after the setup" and "Known reds").

## What changed

- `level_contour.rs`: `RunStart` (`Entry`, `Link`), `run_start`, the parameter `surface_hm` of `emit_runs`, and seven
  unit tests (`_5l`). `emit_run` takes a `RunStart` in place of the entry point. The strip pass keeps its entry.
- `complete_level.rs`: it passes `RunStart::Entry`. `SAME_PLACE_MM` is `pub(super)`: `run_start` uses it for the height
  tolerance, so there is no second 1e-6 constant.
- `clearing.rs`: only the visibility of `side_link_ok`.
- `adaptive3d/CLAUDE.md`: one line for `run_start`, the new sentry name and `_5l`; some text is shorter (3993 characters).

Differences from the design:

- `core_blocked` has a condition and a test of its own cursor, together with `clip_gap` and an empty `tool_pos`.
- Design box case 4 (contour-parallel) is not in the sentry. See "Open points".
- The session has no advisor tool, so there was no advisor call.

Step 2 (the new type, no new rule) was byte-identical on all 22 gate programs.

## Measurements

"Before" is `lead/cut/36/cli_after`, `g_n30` and `30/full/r36`. "After" is `lead/cut/5l/cli_after`.

1. Gate programs: 21 of 22 are byte-identical. Only `base` differs: 1845 to 1821 s, 33075 to 31532 moves. All programs
   together: 15144 to 15120 s.
2. `base` op 01, `closes.py`: 13 closed lines that descend become 5. The four defect lines (8723, 17374, 23922, 33136) are
   gone. The largest is now 1.84 mm (the old line 23284, which follows the terrain).
   Wood (`hf2`, 0.2 mm): 658.9 mm3 no longer stays; 33.9 mm3 stays more. The 33.9 mm3 is the rim wood of design E4.
   The depth warnings are the same three. The peak of the cleanup warning goes from 6.85 to 7.50 mm.
3. Whole setup: the program takes 597m09s, before 597m39s. Op 01 is 20.1 s faster, op 02 3.7 s faster. "Sea bay pocket
   2 mm" is 0.04 s slower: one retract height moves by 0.021 mm. Collisions 0, machine safety findings 0, 10 load
   advisories and 35 "to act on", the same as before.
4. `slot`, `riv2_geo`, `riv8_geo`: byte-identical, so the times and the findings are the same.

### Rim wood (ruling 3)

After op 01: 33.9 mm3 in 12 places. The three largest:

| Place | Wood | Height |
|---|---|---|
| X 499.6..514.8, Y 45.4..47.2 | 13.3 mm3 | 1.00 mm |
| X 215.4..220.4, Y 332.2..350.0 | 10.5 mm3 | 0.79 mm |
| X 224.6..229.4, Y 353.6 | 8.6 mm3 | 9.00 mm (one cell wide) |

"Back rest 6 mm" and "Cavity rest pocket 6 mm" cut it. 1.3 mm3 stays, at most 0.79 mm high. No rim place over 1 mm stays.

### "Back rest 6 mm" (ruling 6)

The replay of the emitted moves in 1 mm steps gives:

| Value | Before | After | Limit |
|---|---|---|---|
| depth at the rim places | 6.00 mm | 6.00 mm | 6.75 mm |
| wood per mm at the rim places | 37.18 mm2 | 33.31 mm2 | below 37.18 mm2 |
| largest depth of the whole op (one place, not the rim) | 7.24 mm | 7.24 mm | - |
| largest wood per mm of the whole op | 37.18 mm2 | 35.58 mm2 | - |

No new warning. All three conditions hold. The present warning "entry depth of cut" of this op has a higher peak: 5.13 mm
(limit 4.80) becomes 5.60 mm (limit 5.06).

### Wood after the setup: decision for the lead

The stock of op 01 differs, so "Back rest 6 mm" starts some lines at another point. It then leaves other slivers at the
edges of the sea bays. The replay of the 6 mm and the 2 mm operations of "1 Back" gives:

- 20.2 mm3 more and 6.4 mm3 less wood in small places. The net is +13.8 mm3.
- The largest place is X 514.4..520.4, Y 120.4..124.2, at the tip of a bay: 13.5 mm3 more on 2.6 mm2, up to 6.00 mm higher.
  The target there is Z 8.25; the wood stands at Z 15.75. No later operation of the setup cuts it (the V-bit does not
  go there).
- The base has slivers of the same kind. Wood more than 1 mm over the target: 8451.0 mm3 in 307 places before, 8464.7 mm3
  in 307 places after (+0.16 %). At the bay floor: 2863.9 to 2877.9 mm3, 142 to 145 places.
- The largest depth of the 2 mm tool is 0.68 mm in both programs, and its largest wood per mm is 2.20 mm2 in both.

This is not rim wood and op 01 does not leave it, so no stop rule applies by its text. But it is wood over 1 mm that no
later operation of the setup cuts. The lead decides.

## Injections

| # | Change | Red |
|---|---|---|
| 1 | always `Entry` | sentry cases 1 and 2 (268.9 mm3, 355.1 mm3), 3 unit tests |
| 2 | no height condition | `a_core_tool_over_the_start_takes_an_entry_5l` |
| 3 | no `side_link_ok` | `wood_over_one_depth_per_pass_on_the_way_gives_an_entry_5l` |
| 4 | no climb | `a_core_tool_under_the_start_goes_up_in_place_first_5l` |
| 5 | no `clip_gap` | `a_tool_that_is_not_at_its_cursor_takes_an_entry_5l` |
| 6 | no `core_of` | `a_centre_cutting_tool_keeps_its_entry_5l` |

In injection 1 the wedge assertion stops the test first. The assertion on the move before the line did not run in that red.
The file is restored (`cmp`).

## Tests

- Sentry `a_core_tool_cuts_its_wall_line_at_the_level_g_ringwedge`: before 2 passed, 2 failed; after 4 passed.
- 15 sentries of design Q7: the same tests are red as in step 0 (5 files).
- `--lib adaptive3d`: 131 passed, 6 failed, 7 ignored; before 124, 6, 7. The six are the known ones, with the same text.
- viz `--lib`: 778 passed, 0 failed, 3 ignored.
- Clippy (workspace, all targets, the three features): no lint warning. `rustfmt --check`: clean on the four Rust files.

### Known reds: one text differs, decision for the lead

`a_rough_takes_one_pass_per_layer` was red and stays red. Its row "plateau, core / GeodesicAdaptive" changes:

| Value | Pin | Before | After |
|---|---|---|---|
| deepest layer | 6.98 mm | 6.98 | 7.02 (new red) |
| path over the limit | - | 11 mm | 24 mm |
| widest deep cut | - | 1.06 mm | 0.50 mm |
| standing wood | 1411.3 mm3 | 1413.4 (red) | 1415.6 |

The test prints only the first failure of a row, so the standing wood is not in its text now. The path that cuts a wide
deep layer stays 0 mm. No pin was changed.

Not run: the other core `--lib` tests, `opgolden`, `g_adaptpassload`, `p22f2`, `g_boardrapid`, the heavy tests, mcp and cli tests.

## Breaks

None outside the crate. `emit_run` and `emit_runs` are private to `adaptive3d`.

## Open points

1. Contour-parallel with a core tool has a similar defect, and `emit_runs` is not its cause. In the box job `b_cp.nc` the
   first ring of each level descends from Z 23.75 along the wall and no later ring cuts that part. The replay gives wood
   14.78 mm high at X 42, down to 1.28 mm at X 150 (Y 33.5). The design gives "0 wedge" for this case, because
   its method sees only lines that close on their start; these rings stop 1.5 mm before it. It needs its own row.
2. The box wedge is 268.9 and 355.1 mm3 here, and 206.4 and 268.5 mm3 in the design. The sentry stamps the core ring of the
   product; the design replay stamps a flat disc.
3. In the box jobs a skin of about 1.95 mm stays at the pocket wall, for a centre-cutting tool also. It is not from this row.

Scratch: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/5l/` (`full/rim2.py`, `t6.py`, `tgt2.py`, `tot.py`, `logs/`).
