# Row 22: report at a stop rule, 2026-12-26

**State: STOP, two stop rules are touched.** The code and its sentry are built and stay in the tree. No commit. No golden is
blessed. No safety stop: the replay finds 0 rapids in wood. Base: HEAD `eeb9181d1`, `cli_5d`, `g_5d`.
`D/` is `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/16k/`. Patch: `D/22.patch`. Marks: [M] measured, [C] read in code, [I] inferred.

## 1. The two stops

**Stop 1, seconds.** Many jobs get more than 1 s. The brief expected about 0.1 s for each FIRST entry. The rule also
raises each later entry on the first level when the tool disc still touches wood that this operation did not cut.

| Set | Jobs | Total before, s | Total after, s | Change | Jobs over 1 s | Largest |
|---|---|---|---|---|---|---|
| E1 (table 6.1 and variants) | 40 | 6715 | 6722 | +7.4 s, 0.11 % | 2 | `pocket_3_default_sienci` +1.61 s |
| E2 | 11 | 6099 | 6129 | +30.0 s, 0.49 % | 2 | `m_adaptive_slot` +27.22 s of 2953 s |
| Board | 163 | 136850 | 137848 | +997.8 s, 0.73 % | 115 | `clip_2pocket_helix_-17.0_center` +94.89 s of 3296 s |
| Gate programs (`nc-time`, whole seconds) | 22 | 16019 | 16083 | +64 s, 0.40 % | 9 rows | `rivmap100_live_0925` Face 5 +14 s |

An own replay on a 0.1 mm grid sorts the raised entries by the wood under the tool disc [M, `D/class22.py`]:

| Job | Raised | Disc over no own cut | Disc partly over uncut wood | Disc over own cut only |
|---|---|---|---|---|
| `pocket_3_default_sienci` | 27 | 1 | 23 | 3 |
| `pocket_6_default_now` | 13 | 1 | 10 | 2 |
| `m_adaptive` | 59 | 1 | 43 | 15 |
| `m_adaptive_slot` | 575 | 15 | 284 | 276 |

- "Partly over uncut wood": the hazard of row 22 is real there. If the stock is thicker than stated, the rim of the tool
  ends a rapid in that wood.
- "Own cut only": no hazard. The conservative read also takes the cells at the edge of the disc, so it reads the nominal top.
- The later levels do not change. Their rapids end in the own cut, at Z -1.0 and lower [M].

**Stop 2, another class of change.** Each changed move on the 214 programs is in one of these classes [M, `D/strict22.py`]:

| Change | E1 | E2 | Board |
|---|---|---|---|
| The rapid ends exactly 1.500 mm higher, and a feed takes the rest | 152 | 634 | 3776 |
| The same move has another feed word | 68 | 0 | 12 |
| An extra move of length zero | 0 | 0 | only in the `clip_*` jobs |

- Feed words, lower (most): `smooth_feed_rates` (`dressup/feedopt.rs:464`) limits the feed rise to 200 mm/min for each mm. The
  new air feed runs at the plunge feed, so the ramp starts slow and the feed rises along it. The numbers agree: 300 + 200 x 0.47
  = 394 (`a_fd_*`), and the steps of `profile_3_default_sienci` are 67.5. The lowest is F716 for F2697 (`profile_18_default_sienci`).
  In that job 3 moves at Z 0 or lower also get a lower feed; in the other E1 jobs all changed ramp feeds are above Z 0.
- Feed words, higher: the first ramp move of `profile_3_default_now` (+8 %) and of 5 3D Rough jobs (+1.5 to +3.8 %). These moves are
  above the stock top. In the two 3D Rough jobs that I ran with `--feed-modulation off`, the feed does not change, so the cap from the
  simulation reads the move in another way [I].
- Zero-length moves: the boundary clip turns the new air feed into a rapid at the same point. In 2 `clip_2pocket_*_-17.0_center`
  programs it leaves one zero-length feed at Z 2.0. The base already prints such repeated rapids. No motion changes.

## 2. Decision for the lead

| Option | Seconds | Hazard that stays |
|---|---|---|
| A. Accept the rule as built | as in section 1 | none known |
| B. Also stop the feed smoothing at the air lead (`apart` in `feedopt.rs`, as for a clip re-entry) | less than A in the ramp jobs, not measured | none known; it needs a look at the first ramp move |
| C. Read the exact disc for the "own cut only" entries | about half of A in `m_adaptive_slot` [I] | none, if the read has no cell error; it is a new stock read |
| D. Only an entry with no own cut under the disc counts as nominal | about 0.05 s for each such entry [I] | the rim of a later entry can end a rapid in thicker wood |

My recommendation: A now, and B as a small separate row. A costs 0.1 to 0.7 % and adds only air feed, so it breaks "time only for
useful cutting"; it buys the safety of a wrong stock thickness. D is cheap, but it leaves most of the hazard. The straight
plunge entries of a pocket already stop at Z 2.0 at each ring on the base, so A gives the ramp and 3D entries the same rule.

## 3. What I built

- `dressup/entry_descent.rs`: `top_is_measured(read, fresh_top)`, the one rule. A read of a stock that the operation built itself is
  a measure only where the read is lower than the nominal top. The compare is exact in `f32`; it has no tolerance.
- `rapid_to_entry_top` caps the start of the ramp or helix at top + `ENTRY_CONTACT_CLEARANCE` on a nominal read. So the start stays.
- `dressup/mod.rs`: `OwnStockReplay::fresh_top` is set only with no earlier stock. `apply_entry_at` uses the rule.
- `adaptive3d/path.rs`, `clearing.rs`: `RapidFloor { z, measured }` replaces `rapid_floor_z`. The peck, the helix and the ramp use it. The
  peck ladder starts where it started. A keep-down link is a feed, and it keeps its end.
- `adaptive3d/tests.rs`: one new field in a context literal. No expected value of an old test changes.

Break: the crate-private field `rapid_floor_z` is gone. No public shape changes.

### Each reader of `stock_top_measured`

| Reader | Correct? |
|---|---|
| `dressup/mod.rs` `apply_entry_at` | changed, it uses the rule |
| `adaptive3d/path.rs`, `clearing.rs` | changed, they use the rule |
| `adaptive3d/entry_ramp.rs:248` | yes, it passes the value on |
| `compute/execute/dressup_apply.rs:830` | yes, it states `false` as the base |
| `finish/surface_link.rs:297` | yes, it uses only `from_prior` (an earlier stock) and never reads the flag |
| `adaptive/path.rs:347` | a doc comment only |

`air_run_crossover_mm` in `clearing.rs` keeps the 0.5 mm buffer: it plans a descent in the own cleared air, which is measured.

## 4. Sentry and injections

New: `tests/a_rapid_keeps_clear_of_a_nominal_top_g_nominaltop.rs` (4 tests, 11 s), with its own replay. Also one unit test in
`adaptive3d/path.rs`, `a_nominal_top_moves_only_the_rapid_of_a_peck_g_nominaltop`.

| Code | Result |
|---|---|
| HEAD | 1 passed, 3 failed |
| Injection: each read is measured | 1 passed, 3 failed |
| Injection: only the `dressup` door | 2 passed, 2 failed |
| Injection: only the 3D Rough door | 3 passed, 1 failed |
| Clean | 4 passed |

I ran the three injections again on the final code. Each file is restored and compared with `cmp`.

## 5. Proof

- Exact replay on E1 and E2: rapids in wood 0 -> 0 on each job. The live count does not rise on any of the 214 programs.
- `project.rapid_collision` lines: E1 0 -> 0, E2 0 -> 0, board 19 -> 19. No program gets a new line. 13 board projects make no
  program with `cli_22`; the brief also counts 163 programs.
- Golden `every_op_keeps_its_toolpath_g_opgolden`: red as on the base, 173 -> 256 changed values. Row 22 changes 41 cases: 17 with
  moves (adaptive, adaptive3d, pocket, profile, zigzag), and 24 `*/rest` cases only in the hash of the whole G-code. In each of the 17 the
  cutting length grows by the length that the rapid loses. Logs: `D/golden_base.log`, `D/golden_22.log`; programs: `D/opg_base/`, `D/opg_22/`.
- Core `--lib`: `3054 passed; 8 failed; 15 ignored`. The 8 are the known reds.
- Entry tests, 20 files: 16 are green, 1 has only an ignored test, and 3 are red. All reds are known:
  - `a_rest_entry_does_not_peck_through_cleared_air_d55`
  - `transform_provenance_fingerprints`: 2 failed, with the same left values as on the base
  - `no_rapid_ends_below_the_stock_bottom_g_boardrapid`: `a_3d_rough_entry_goes_down_in_its_own_cut_only` at line 518. It is row 14 of
    `green_gate_2026-12-23/plan_2026-12-26.md`. I did not run it on the base myself.
- `rustfmt --check`: clean on the 6 files.

**Not run, because of the stop:** clippy, viz `--lib`, the mcp and cli tests. They must run before a commit.

### Table 6.1 jobs (E1, seconds)

| Job | Raised | Before | After | Change |
|---|---|---|---|---|
| pocket_18_default_now | 6 | 60.27 | 60.45 | +0.18 |
| pocket_18_default_sienci | 4 | 60.41 | 60.82 | +0.41 |
| pocket_18_plunge_now | 6 | 64.49 | 64.68 | +0.18 |
| pocket_18_plunge_sienci | 6 | 85.42 | 85.80 | +0.38 |
| pocket_3_default_now | 23 | 489.02 | 490.08 | +1.06 |
| pocket_3_default_sienci | 21 | 489.15 | 490.76 | +1.61 |
| pocket_6_default_now | 13 | 131.95 | 132.44 | +0.48 |
| pocket_6_default_sienci | 11 | 132.04 | 132.62 | +0.58 |
| profile_18_default_now | 1 | 26.57 | 26.63 | +0.06 |
| profile_18_default_sienci | 1 | 27.40 | 28.00 | +0.60 |
| profile_18_plunge_now | 3 | 27.57 | 27.63 | +0.05 |
| profile_18_plunge_sienci | 3 | 40.13 | 40.52 | +0.39 |
| profile_3_default_now | 1 | 30.45 | 30.53 | +0.08 |
| profile_3_default_sienci | 1 | 30.64 | 30.85 | +0.20 |
| profile_6_default_now | 1 | 16.74 | 16.82 | +0.08 |
| profile_6_default_sienci | 1 | 16.80 | 16.95 | +0.14 |
| rough3d_18_default_now | 1 | 234.60 | 234.64 | +0.04 |
| rough3d_18_default_sienci | 1 | 235.76 | 235.82 | +0.06 |
| rough3d_18_plunge_now | 1 | 158.35 | 158.39 | +0.04 |
| rough3d_18_plunge_sienci | 1 | 195.34 | 195.41 | +0.07 |
| rough3d_3_default_now | 1 | 575.27 | 575.36 | +0.08 |
| rough3d_3_default_sienci | 1 | 575.55 | 575.75 | +0.20 |
| rough3d_3_plunge_now | 4 | 561.46 | 561.52 | +0.05 |
| rough3d_3_plunge_sienci | 4 | 563.00 | 563.19 | +0.19 |
| rough3d_6_default_now | 1 | 177.70 | 177.74 | +0.04 |
| rough3d_6_default_sienci | 1 | 178.16 | 178.21 | +0.05 |
| rough3d_6_plunge_now | 1 | 150.76 | 150.77 | +0.01 |
| rough3d_6_plunge_sienci | 1 | 152.03 | 152.06 | +0.03 |

The other E1 rows and 9 of the 11 E2 jobs do not change. E2:

| Job | Raised | Before | After | Change |
|---|---|---|---|---|
| m_adaptive | 59 | 739.43 | 742.23 | +2.79 |
| m_adaptive_slot | 575 | 2953.25 | 2980.46 | +27.22 |

### Gate programs (`nc-time`, whole seconds)

```
program                toolpath                                       before    after   change  moves
adaptive3d             00 whole program                                 474s     474s      +0s  744 -> 745
adaptive_dense         00 whole program                                 923s     934s     +11s  16198 -> 16223 SLOWER
adaptive_star          00 whole program                                 727s     735s      +8s  14202 -> 14230 SLOWER
adaptive_wave          00 whole program                                 755s     763s      +8s  13272 -> 13288 SLOWER
base                   00 Face back to T1 [inside the clamp ring]       453s     453s      +0s  231 -> 231
base                   01 Back bulk rough 18 mm                        1811s    1812s      +1s  31294 -> 31295
drop_cutter            00 whole program                                 877s     877s      +0s  147597 -> 147597
pocket_dense           00 whole program                                 479s     481s      +2s  41510 -> 41523 SLOWER
pocket_star            00 whole program                                 255s     256s      +1s  3429 -> 3436
pocket_wave            00 whole program                                 479s     481s      +2s  15812 -> 15825 SLOWER
profile_dense          00 whole program                                  39s      40s      +1s  237 -> 238
profile_star           00 whole program                                  40s      40s      +0s  69 -> 70
profile_wave           00 whole program                                  39s      40s      +1s  204 -> 205
radial_finish          00 whole program                                 390s     390s      +0s  5603 -> 5603
ramp_finish            00 whole program                                 301s     301s      +0s  1280 -> 1280
rivmap100_live_0925    00 Face 5                                       1182s    1196s     +14s  1411 -> 1492 SLOWER
rivmap100_live_0925    01 3D Rough ladder 8 > 2                         600s     600s      +0s  4649 -> 4649
scallop                00 whole program                                 116s     116s      +0s  3000 -> 3000
spiral_finish          00 whole program                                1985s    1985s      +0s  8026 -> 8026
steep_shallow          00 whole program                                1230s    1230s      +0s  51918 -> 51918
waterline              00 whole program                                 250s     250s      +0s  13181 -> 13181
zigzag_dense           00 whole program                                 948s     954s      +6s  10000 -> 10039 SLOWER
zigzag_star            00 whole program                                 717s     721s      +4s  8508 -> 8541 SLOWER
zigzag_wave            00 whole program                                 949s     954s      +5s  10004 -> 10043 SLOWER
total 16019 -> 16083 s
```

## 6. Lead check, 2026-12-26

- The operator accepts option A: "yes a safer entry is worth that time". Option B (the feed smoothing at the air lead) is row 31.
- Own replay with a board that is 1.4 mm thicker than typed (`~/.cache/rs_cam_lead_scratch_2026-12/chk22/`, a flat bit, 0.1 mm grid),
  on the emitted programs. Rapids in wood, before -> after: `m_adaptive` 42 -> 0, `pocket_3_default` 24 -> 0, `pocket_6_default` 11 -> 0,
  `pocket_18` 3 -> 0, each `profile_*_default` 1 -> 0, each `rough3d_*` that I ran 1 -> 0. The worst was 0.90 mm deep.
  On the nominal board: 0 before and 0 after in each of the programs. Not run: `m_adaptive_slot` and the drill jobs.
- The first form failed clippy (`cast_possible_truncation` in `top_is_measured`). The lead added the `#[expect]` with its reason.
- It failed in one more place, `expect_used` in the new test of `path.rs`. The lead added the lint name to the list of that module.
- **Moved test:** `air_ladder_emitted_z_levels_g_airladder`, `wasted_fed_cutting_levels_above_the_world_stock_top`. The agent did not run it.
  Row 22 moves it: 0 -> 1 level above the stock top, at Z 5.5, which is the top (5.0) + 0.5 mm. It has 1 straight move and no
  lateral move, and 2.0 mm of feed. That is the end of the accepted safety feed. The test now leaves out this one height only. Its limits
  stay: 0 other levels, and at most 27 mm of feed. It goes on the list of moved values for the operator.
- The 22 gate programs of the lead's build are byte-equal to those of the agent. In 14 of the 15 changed programs, each change is "the
  rapid stops 1.5 mm higher, a feed takes the rest" (354 rapids). In the 15th, `rivmap100_live_0925`, each clipped row of `Face 5` also
  gets one rapid of length zero. Its 4718 lateral cuts are the same before and after.
