# Fix 36 report: a Scallop takes the next ring

Date: 2026-12-27. Status: **stopped at a stop rule**. The code of stage 1 is in the tree. It is not committed.

## Result

1. The rule works in the real code. The R1 Scallop of `nz_wanaka_wide_r3_r1_auto.toml` goes from 26.3 % to 1.2 %
   closing length.
2. The operation time of that Scallop goes from 6296.4 s to 6299.4 s (+3.0 s, +0.05 %). Design section 5 and the brief
   say: stop if a Scallop is slower. I stopped there. I did not run the later gates (see the last section).
3. The other two Scallops of the wide fixtures and `rivmap100` have identical output.

## What I built

- `src/finish/surface_link.rs`: the new private function `rotatable_cycle` holds the three guards. `rotate_closed_loop`
  and the order step call it. The order step pushes each vertex of a closed ring, or the entry point only.
  `LOOP_SEED_POINTS` and `loop_seed_points` are gone. No public signature changes.
- `tests/a_scallop_takes_the_next_ring_g_ringorder.rs`: arms a, b and c of the design.
- `src/finish/CLAUDE.md`: names the sentry. I removed one sentence of the introduction. The file has 3987 characters.

Difference from the design: I made steps 2 and 3 in one build. `link_stage_g_linkstage` did not run between them.

## Measurements

"Before" is a build of the tree without this change. It is equal to `cli_n30` except for the build stamp and the build
id. "After" is the same tree with this change. One `variants` run gives both wide fixtures (setup "3 Front").

| Scallop | Closing length | Operation time | Ring to ring travel | Retract links | Rapid distance |
|---|---|---|---|---|---|
| R1 fixture, op 45 (contour) | 0.0 % / 0.0 % | 12139.7 / 12139.7 s | 0.223 / 0.223 m | 0 / 0 | 6.11 / 6.11 m |
| R3+R1 fixture, op 44 (iso field) | 9.5 % / 9.5 % | 21984.7 / 21984.7 s | 1.004 / 1.004 m | 51 / 51 | 57.16 / 57.16 m |
| **R3+R1 fixture, op 45 (contour)** | **26.3 % / 1.2 %** | **6296.4 / 6299.4 s** | 3.758 / 3.345 m | 15 / 20 | 2.64 / 2.89 m |

- `nb.py` gives the closing length (rings only). `classify2.py` on the complete operation gives 27.0 % / 2.0 % for the
  last row. Both are below the limit of 2.4 %.
- R1 fixture: the G-code and the deviation grid are byte-identical. Its rings already were in order, so this fixture
  is a control and not a proof.
- `rivmap100`: the G-code is byte-identical (sha256 `9c6cbb32a64b...`).
- R3+R1 fixture: 0 collisions and 0 rapid collisions, before and after. The deviation percentiles (p1, p50, p95, p99)
  are equal to 0.0001 mm. 6 cells of 3 307 500 stand more than 0.05 mm high, before and after. 2542 cells change; the
  largest change is 0.028 mm.
- Fed positions of op 45, sampled each 0.05 mm: 90 mm of 188 m of the old path is more than 0.06 mm from the new path,
  and 128 mm of the new path from the old one. Almost all of it is within 17 mm of an end of an open run. I read this
  as leads and links, not ring cuts (inferred, not proved).
- Generation time: 72.4 s before and 72.8 s after. Peak memory: 4.39 GB and 4.32 GB.

### Why op 45 is 3.0 s slower

Nominal time (length divided by feed) of the ring part:

| Part | Before | After | Change |
|---|---|---|---|
| Fed moves over 240 mm/min | 5083.8 s | 5072.7 s | -11.1 s |
| Fed moves at 240 mm/min or less (plunges) | 214.2 s | 228.0 s | +13.8 s |

The new order feeds 588 mm less, but it plunges 55 mm more at 240 mm/min. It also has 5 more retract links and
0.29 m more rapid travel. Design E2 names this effect: the XY rule does not count the descent. The replay of the
full program gave a gain of 38 s; this fixture does not show such a gain. The full program must show its own number.

## Sentry and injections

Old code: arm a is red (order 0, 2, 4, ...), arm b is red, arm c is green. New code: 3 passed.

| Injection | Red arms |
|---|---|
| 1. Each 16th vertex only | a, b |
| 2. Entry point only | a, b |
| 3. All points of an open run | c |
| 4. The vertex after the nearest one | a (the hop is 0.719 mm, not 0.5 mm) |

I restored the file after each injection, and `cmp` found no difference.

## Golden arms

`every_op_keeps_its_toolpath_g_opgolden` is red before and after with the same 272 lines. **This change moves no arm.**
The red baseline is wider than the brief says. It also holds `pocket`, `profile`, `zigzag`, `unified_finish`,
`adaptive3d/fresh`, six `scallop` arms and others. I blessed nothing.

## Tests that ran on the new code

- `a_scallop_takes_the_next_ring_g_ringorder`: ok. 3 passed.
- `link_stage_g_linkstage`: ok. 6 passed.
- `scallop_intra_pass_relink_am7`: ok. 6 passed.
- `scallop_trace_survives_relink_g_linktrace`: ok. 2 passed.
- `nn_order_scaling_g5_g6`: ok. 3 passed.
- `every_op_keeps_its_toolpath_g_opgolden`: FAILED. 1 passed; 1 failed (the known red, see above).
- `rustfmt --check` on the two Rust files: clean.

## Tests that did not run (because of the stop)

- The other sentries of design section 6: `b16`, `b20`, `d1`, the `g_livelink`, `g_tierburial` and `g_maxdepth` tests,
  `scallop_is_the_same_in_parallel_perf3`.
- Core `--lib` (with `nn_order::tests`), viz `--lib`, mcp, clippy.
- The full program (stage 2, step 4), which the lead runs.

## Open decision

Accept +3.0 s on op 45, or not. I recommend that the lead accepts it: the order is correct, the cost is 0.05 %, and
design E2 shows that a time cost in the rule brings the strips back. If the lead accepts it, the gates above must run
before the commit.

Data and scripts: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/36/` (`cli_before`, `cli_after`, `before/`, `after/`,
`m/one.py`, `m/parts.py`, `logs/`).
