# Rows 59 and 58: report

Base: `739c4261b`. Contract: `brief_59_58.md`. Scratch: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/59/`. Nothing is committed.

## 1. Result

- **Row 59.** The Bore helix goes through the law of row 55. No measured Bore goes down faster than its limit in the exported program (0.6 % at most over it, section 7).
  Example: 3 mm tool, 3.3 mm hole, pitch 1, plunge rate 300, stated ramp feed 1000: 698 becomes 300 mm/min.
- **Row 58.** A lead move that goes down holds the plunge rate and has a `feed_cap`. A flat or rising lead does not change.
- **Added time: 0 s on each of the six jobs.** The six programs and the 22 gate programs have the same bytes as the base.
  None of the six jobs contains a Bore with a stated ramp feed or an enabled op with leads. So these jobs prove "no side effect", not the repair.
- **One decision for you (section 8, item 1).** In a synthetic copy with stated lead feeds, the lead repair adds 76 s, and most of it is in air.

## 2. What I built

All paths are in `crates/rs_cam_core/`.

| File | Change |
|---|---|
| `src/dressup/entry_descent.rs` | `EntryDescentLaw` gets two constructors. `of_bore`: the law of row 55, a cap on each descent. `of_lead`: the limit is the plunge rate, a cap on held moves only |
| `src/dressup/mod.rs` | `LeadFeeds` (lead-in, lead-out, plunge rate); `apply_lead_in_out` takes it and feeds both leads through the law |
| `src/ops/bore.rs` | `BoreParams` has `ramp_feed: Option<EntryRampFeed>` and `plunge_rate`; the rough helix goes through the law. The step count per turn is the constant of the dressup |
| `src/compute/execute.rs`, `execute/bore.rs`, `execute/dressup_apply.rs` | `ExecutionContext::entry_ramp_feed`; the two doors pass the values |
| `src/session/compute.rs` | fills `entry_ramp_feed` with the stated slope; `dressup_entry` is the one call of the entry rule for it and for `planner_helix` |
| `tests/a_bore_and_a_lead_hold_their_z_rate_row59.rs` | new: 3 session tests, through the export door |
| `src/dressup/CLAUDE.md` (4000 bytes), `src/ops/CLAUDE.md` (3995 bytes) | the invariant and the sentry; I shortened other text to make space |

**Why the Bore has a cap on each descent.** The feed optimiser is on by default for a 2D op and raises the helix (1000 to 1500 in the fixture).
Modulation raises it more (1687). A cap on the slowed moves only leaves a middle hole at 410 over a limit of 300.

This session has no advisor tool, so I did not call the advisor.

## 3. Step 1: the measure

**Bore.** Highest Z rate of the helix in mm/min, base to new. Holes 1.1 D, 1.3 D and 2 D. "-" = no change. Stated ramp feed 1000, plunge rate 300.

| Tool, pitch | Modulation off | Modulation full |
|---|---|---|
| 3 mm, 1 | 1.1 D: 698 to 300 | 2095 to 300; 925 to 300; - |
| 3 mm, 2 | 890 to 300; 545 to 300; - | 2352 to 300; 1568 to 300; 573 to 300 |
| 6 mm, 1 | 438 to 300; -; - | 1314 to 300; 480 to 300; - |
| 6 mm, 2 | 698 to 300; -; - | 2094 to 300; 926 to 300; - |
| 18 mm, 1 | - | 480 to 300; -; - |
| 18 mm, 2 | 309 to 300; -; - | 926 to 300; 322 to 300; - |

**The brief is not exact here.** Suggest gives a Bore no ramp feed, so its helix goes at the plunge rate. With Suggest feeds and modulation off
there is no fault and no change. The fault needs a ramp feed that the operator states, or modulation `full`:

| Suggest feeds in oak, modulation full | Base | New | Plunge rate |
|---|---|---|---|
| 3 mm, pitch 1, 1.1 D | 2095 | 1081 | 1080 |
| 3 mm, pitch 2, 1.1 D and 1.3 D | 2352, 1568 | 1080, 1080 | 1080 |
| 6 mm, pitch 2, 1.1 D | 2094 | 1595 | 1594 |

All 24 Bore programs: same points, same rapids, no faster move. Added time: 0 to 1.2 s for a program of 3 holes, all in the helix.

**Leads.**

| Where | Leads | Lead moves over the plunge rate |
|---|---|---|
| `riv8_geo`, `riv2_cp`, `riv2_geo` | stated, but only on a disabled Scallop Finish | 0 |
| `front` (Wanaka), `rest`, `shelf` | none | 0 |
| Gate programs `radial_finish`, `ramp_finish`, `scallop`, `steep_shallow` | 36, 12, 1, 1 lead-outs | 0 |

To see the repair I made copies of the jobs with leads on (plunge rate 240):

| Copy | Lead moves over | Added time | Path |
|---|---|---|---|
| `front_true`: scallop tier with leads on | 0 | 0 s | same points |
| `riv_true`: Scallop enabled, no stated lead feed | 3 moves, 1.5 mm, peak 512, no wood | 0.1 s | 3 more points |
| `riv_fed`: lead-in and lead-out feed 1500 | 858 moves, 524 mm, peak 1429 | **76.3 s** | 253 more points |

`riv_fed` in detail. 683 of the 858 moves are in air (402 mm, 42.6 s). 175 moves touch wood (122.5 mm, 27 mm3, 12.6 s).
The other 21 s comes from 175 mm more that leaves the 1500 feed. This split does not include it, so I do not know its share of air.
My count reads the net slope of an old arc, and I infer that these are steep parts inside arcs of the base.
The deviation of the two paths is 0.050 mm at most (`riv_true`: 0.046); the arc tolerance is 0.05. The rapids are the same. No feed gets faster.

## 4. Injections (each restored, `cmp` equal, then green)

| Injection | Result |
|---|---|
| no law for the Bore | RED, 2 tests: narrow hole 657 planned, 986 optimised, 704 modulated, over 300 |
| no law for the lead-out | RED: 3 of 3 steep lead-outs, peak 718 over 100 |
| no law for the lead-in | RED: 26 of 26 steep lead-ins, peak 697 over 100 |
| no `feed_cap` | RED, 3 tests |
| a Bore cap on the slowed moves only | RED: middle hole 410 over 300 |
| no `entry_ramp_feed` in the context | RED, 2 tests: a hole loses its ramp feed |

## 5. Tests

| Run | Result |
|---|---|
| core `--lib`, final tree | `test result: FAILED. 3142 passed; 7 failed; 16 ignored`; the 7 known names |
| the new sentry, final tree | `test result: ok. 3 passed; 0 failed` |
| `row55`, `p6_6`, `f040`, `c38`, `f140`, final tree | green: 2, 5, 5, 4 and 4 passed |
| 47 test files (names with `bore`, `lead`, `entry`, `row55`, `opgolden`, and the folder sentries) | 43 green, 4 red |
| core clippy, `--all-targets`, the three features, `-D warnings` | rc 0 |
| `rustfmt --check`, 14 Rust files | clean |

The 47 files ran before one last edit: clippy found an unused `use` line in `planner_helix`, and I removed it. After that I ran only the "final tree" rows again.

**The 4 red files are known.**

- `a_rest_entry_does_not_peck_through_cleared_air_d55`, `adaptive3d_entry_coalescing_f038` and `every_op_conforms_w4` (check 6) have the same failure text as the earlier logs (`cut/25/t_base`, `cut/27/t_B`, `cut/55/t_N`).
- `every_op_keeps_its_toolpath_g_opgolden` gives 294 changed lines, the same lines as in `cut/27/t_B`, `cut/27/t_F` and `cut/55/t_N`. So no opgolden value moves because of this change. I blessed nothing.

**Not run:** viz, cli, mcp, workspace clippy, tests with `heavy-tests` (clippy only compiled them), and the core test files that are not in the list.

**Moved test values:** none. 15 calls of `apply_lead_in_out` in 6 test files have the new argument, with `plunge_rate: f64::INFINITY`. So those tests
do not test the hold; the new sentry does.

## 6. Breaks

- `BoreParams::helix_feed` is gone. `ramp_feed` and `plunge_rate` replace it.
- `apply_lead_in_out` takes one `LeadFeeds` and not two feeds.
- `ExecutionContext` has the new public field `entry_ramp_feed`.
- No file format and no parameter changes.

## 7. Known limits

- The segment merge joins up to three 10 degree steps of a narrow helix into one chord with the same feed. The chord is shorter than the steps, so the Z rate can be up to
  `3 sin 5 / sin 15` = 1.0102 times the limit. I measured 301.7 on 300. The test accepts this derived factor and no more.
- Not changed, seen on the base too: the first arc of a Bore helix goes at the plunge rate, because the entry rule reads its end points as near vertical.
  The descent to the start Z is a `G1` of about 29 mm in air at the plunge rate. The second item costs time in air on each hole; it can be a new row.

## 8. Decisions

1. **Leads in air with a stated lead feed.** The brief asks for the hold on each lead move that goes down, and I built that. In `riv_fed` it adds 76.3 s.
   At least 42.6 s of that is in air. These values are over the limits of your stop rule (20 s, 2 s in air), but `riv_fed` is a synthetic copy and not one of the six jobs. The two choices:
   - (a) Keep the hold on each lead that goes down. It is simple, and it does not depend on a stock model.
   - (b) Hold only the lead moves that touch wood. This saves most of the time in air, but it needs a stock reading in the lead dressup, which is a new design.

   I recommend (a) for this commit, and a new row for (b). No measured job pays for (a) today.
2. **The `G1` descent in air of a Bore** (section 7): a new row, or not?
