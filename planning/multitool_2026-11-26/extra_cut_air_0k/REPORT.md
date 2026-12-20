# Stage 0K: where the air time of the max-depth extra cuts comes from

Date: 2026-12-20. Design: `../extra_cut_links_design_2026-12-20.md` (E1, section 1).
Scope: measurement and report only. No file under `crates/` changed. No probe
was necessary: `rs_cam_cli project --sim-artifact` gives the per-sample data
and `rs_cam_cli variants --deviations` gives the stock before the op.

Tags: [M] measured, [C] computed from a measured value or a source line,
[I] inferred (a model or a reasoned estimate). Each tag names a command `Kn`
of the section "Commands". All files are in this folder. The large outputs are
in `~/.cache/rs_cam_wide/0k/` (23 GB; the lead can delete them).

## 1. Answers

1. The two E1 figures are reproduced, and all of each air difference comes from
   the op with the extra cuts. R1 (op 45, `c_r1only` against `d_r1only_off`):
   55.28 min [M K13] (E1: 55.2). R3 (op 44, `a_base` against `a_t0off`):
   128.14 min [M K13] (E1: 128.2). The other ops of the setup change by 0.00 min [M K13].
2. The split of the air difference (summary basis, the basis of E1):

   | Part | R1 op 45 min | R3 op 44 min |
   |---|---|---|
   | Extra-cut links, air class (fed) | 30.00 (54 %) | 36.82 (29 %) |
   | all link time: plunges / surface links | 19.69 / 10.32 | 16.45 / 20.61 |
   | Extra-cut runs, air class | 21.57 (39 %) | 88.04 (69 %) |
   | of which: removes 0 mm³ / removes a skin | 8.75 / 12.82 | 48.76 / 39.28 |
   | Finish rings: more air after the extra cuts | 3.71 (7 %) | 3.28 (3 %) |
   | Sum | 55.28 | 128.14 |

   Values: [M K11] for the extra-cut rows; [C K11, K13] for the finish row
   (finish air on 32.12 / 50.21 minus op air off 28.41 / 46.93). The sum
   agrees with K13 to 0.01 min [C].
3. The links are the largest part for R1 and a large part for R3. They are not
   in either guess of the designer. The links remove almost nothing: R1 0.63 mm³
   in 17 of 117 457 link samples; R3 45.55 mm³ in 727 of 167 827 [M K16].
4. Guess (b), the ring spacing, is the main cause of the air in the cut runs:
   - R1: 17.69 of 21.57 air min (82 %) are samples whose own tip column needs
     the level ("tip" cause) [M K8, K11]. Before that level is cut, the tip
     column still holds a layer (p50 0.36 mm empty, 0.49 mm skin). For 99.6 %
     of that air, only a cut at the SAME level can have removed the layer [M K9].
     That cut is the neighbour ring, 0.62 mm away [C K8].
   - R3: 59.9 of 88.04 air min (68 %) have the "tip" cause; 90.4 % of that air
     has only a same-level cause [M K9].
5. Guess (a), the footprint maximum, is real but smaller:
   - R1: 3.88 air min (rim 1.94 + spread 1.94; 18 % of the run air) [M K11].
   - R3: 27.81 air min (rim 20.31 + spread 7.50; 32 % of the run air) [M K11].
   - In both, the higher levels of neighbour points cleared the tip column of
     these samples before the sample arrived (R1 93 %, R3 99 % of that air) [M K9].
6. By level (summary basis, air min) [M K12]:
   - R1: L1 18.79, L2 2.64, L3 to L5 0.14.
   - R3: L1 44.40, L2 24.49, L3 11.96, L4 4.81, L5 1.54, L6 and up 0.41.

## 2. Candidate kernel changes

Two rule checks stamp a plan on the stock before the op (the model is in
`analyze.py`, `rule_ordered.py`):

- **Static** (K8, K15): each level reads the stock after all higher levels, with
  no credit for cuts at the same level. This is the contract of the kernel
  (`depth_steps.rs`: D(p) for a cutter at p, the higher levels removed). The
  current plan holds it: max layer 2.000 mm (R1, d = 2.0) and 0.800 mm
  (R3, d = 0.8) [M K8].
- **Ordered** (K14): the levels from the top down, the points inside a level in
  finish order. Each point reads the stock that all earlier points left. This
  is the depth at the front of a moving cutter. It depends on the cut order. The
  current plan gives max 1.889 mm (R1) and 0.800 mm (R3) [M K14].

"Over" counts the finish points with a layer over d + 0.05 mm. Savings are on the
summary basis. "Plan model" savings are Σ n(p) × t(finish sample), on the trace
basis, multiplied by the run ratio summary/trace (R1 1.627, R3 1.071) [M K11]; they are [I].

| Candidate | R1 saving min | R1 rule | R3 saving min | R3 rule |
|---|---|---|---|---|
| C1-own: each sample cuts only its own footprint level (drop the "spread" samples) | 2.72 [M K11] | holds: the per-point plan is the current plan [C K8] | 8.17 [M K11] | holds [C K8] |
| C1 r = 1.5 (level from the footprint inside 1.5 mm) | 2.72 [M K11] | holds (same plan as now) [M K8, K14] | 25.08 [M K11] | **breaks**: static L0 max 4.44, 5.4 %; ordered 170 points over at L1, max 2.55 [M K8, K14] |
| C1 r = 1.0 | 3.28 [M K11] | **breaks** the static rule (L0 max 2.94, 0.2 %) [M K8]; holds when ordered (max 2.000, 0 over) [M K14] | 28.60 [M K11] | **breaks**: ordered 229 points over at L1, max 4.18 [M K14] |
| C1 r = 0.5 | 4.84 [M K11] | **breaks**: static L0 max 4.23 [M K8]; ordered 1 point over, max 2.21 [M K14] | 32.45 [M K11] | **breaks**: ordered 209 over, max 4.24 [M K14] |
| C1 tip column only | 6.05 [M K11] | **breaks**: static L0 max 5.92 [M K8]; ordered 3 over at L1 (max 2.79) and 14 at L0 [M K14] | 35.37 [M K11] | **breaks**: ordered 257 over at L0, max 4.24 at L1 [M K14] |
| C2 every 2nd ring, step d | about 25 [I K14, K11] | **breaks**: static L0 13.3 %, max 4.58 [M K8]; ordered 2 points over, max 2.087 [M K14] | about 61 [I K14, K11] | **breaks**: ordered 1974 over, max 3.68 [M K14] |
| C2 every 3rd ring, step d | about 34 [I K14, K11] | **breaks**: ordered 123 over, max 2.49 [M K14] | about 81 [I K14, K11] | **breaks**: ordered 2898 over, max 4.42 [M K14] |
| C2 with a cover rule (a kept point takes the largest level within m × stepover) | less than C2 | **breaks**: the same L0 result as C2 [M K14, K15] | less than C2 | **breaks** [M K14] |
| C3 drop the samples that remove 0 mm³ | 8.75 (sample) / 4.15 (whole move) / 0.27 (whole run) [M K11] | holds: the stock does not change [C] | 48.76 / 20.62 / 1.03 [M K11] | holds [C] |
| C3' drop the runs that are air class in all samples | 1.30 [M K11] | not checked: it leaves the skins of those runs | 3.39 [M K11] | not checked |
| Air link plunges at the commanded feed | about 9.8 [I K11, K16] | holds: a feed change moves no path [C] | about 3.3 [I K11] | holds [C] |

Notes on the table:

- C1-own and C1 r = 1.5 are the same plan for R1 [M K8]: the R1 footprint layer
  at 1.5 mm already equals the full footprint layer at each finish point.
- C1 savings count only the dropped samples. The links between pieces also
  change; this study does not measure that.
- C2 saves the most, but it breaks the rule in all forms measured. For R1
  with order credit, it is over d at only 2 of 1 364 562 finish points, by up
  to 0.087 mm [M K14]. The cover rule does not change the L0 result [M K14].
  So the failure is not a missing kept neighbour: every dropped R1 point has a
  kept point within 0.74 mm (m = 2) [M K17]. The failure cause is open.
- C3 needs a "does this move remove stock" test in the kernel. The air is
  interleaved with real cuts inside a run: whole runs that remove nothing are
  only 292 of 13 806 runs (R1) [M K8]. So the move or sample level is
  necessary for most of the saving.
- Link plunges (R1): the trace commands 1500 mm/min, but the G-code emits
  p50 830 and p10 240 mm/min for the 8601 linking plunges [M K16]. The feed
  modulator re-times `MoveIntent::Linking` (`dressup/feed_modulation.rs`
  `should_skip_modulation` line 1061 does not skip it; line 408) [C]. The
  linking plunges cost 13.61 summary min against 3.31 trace min [M K11]. At the
  commanded feed they would cost about 3.31 × 1.140 = 3.77 min [I K11]. Why the
  modulator lowers the feed of a move that removes 0 mm³ is an open point.
  R3: 10 452 linking plunges, commanded 1365, emitted p50 846 mm/min; 8.34
  summary min against 4.75 trace min; at the commanded feed about 4.75 × 1.064
  = 5.05 min [M K11; I].

## 3. The basis of E1

- E1 "setup air min" = `total_runtime_s × air_cut_pct_of_total_runtime / 100 / 60`
  over the setup (`summary.json`). The per-toolpath `air_cut_time_s` sums to it [M K13].
- The trace minutes (`segment_time_s` of the samples) are a different basis.
  `rebase_cutting_times` (`stock/simulation_cut/reporting.rs` lines 85-125)
  scales each cutting sample by commanded / emitted feed and then by one
  factor per toolpath (R1 1.1401, R3 1.0643) [M K11]. `rebase.py` does the same
  with the G-code feeds (IR move m = G-code move m + 1: end points agree to
  p99 0.157 mm R1, 0.153 mm R3) [M K10]. Its op air is 83.69 / 175.07 min,
  equal to the summary value [M K11, K13].
- The factor is not uniform: R1 extra-cut runs 1.627 summary/trace, the
  linking plunges 4.1 [M K11]. Trace minutes of the earlier work therefore
  under-state the link share.

## 4. Method

1. K1/K4: the stock before the op (`variants --setup "3 Front" --keep-through 20
   --deviations`, the op and the later ops disabled). Grid 2001 × 3051, 0.2 mm
   cells, y flipped (Y = 400 - y), calibrated by K7 (p50 -0.045 mm) [M K7].
   46 % of the cells are outside the model (NaN) [M K8].
2. K2/K4: the whole job with `--sim-artifact`. K6 extracts the op samples.
3. d from the dz histogram: R1 2.0, R3 0.8 [M K7]. First finish move: R1 249 480,
   R3 340 557 (the first `Ring` annotation of `tp_<id>_*.json`) [M K6].
4. K8: the level k of each extra-cut run sample is the best fit of
   (z - z of the 4 nearest finish samples) / d. R1 residual p99 0.047 mm, 0 %
   over 0.1 mm. R3 residual p99 0.28 mm, 8.2 % over 0.1 mm [M K8]: the R3
   level split is less certain.
5. Cause of a sample: "tip" if its own tip column needs level k; "rim" if only
   the footprint inside 2.75 mm needs it; "spread" if not even the full
   footprint needs it (the piece took a higher level from another sample).
6. Class: air (radial_woc_fraction < 0.02, `stock/simulation_cut.rs` line 291)
   split by removed volume (0 = empty, > 0 = skin); thin (< 0.1); real.
7. K9 stamps the current plan by levels and reads the tip column before each level.
8. The plan model (K8, K14) has 31.06 trace min for R1 against 32.23 measured,
   and 115.31 against 163.05 for R3 [M K8]. The R3 gap includes 44.9 trace
   min of arcs in the runs [M one-off read of `op44.npz`]. R3 plan-model savings are therefore less certain.

## 5. Binary and runs

- `target/release/rs_cam_cli` holds the uncommitted adaptive3d fix. R1 op 20
  has 28 164 moves (sweep: 28 033); op 45 runs 12 150.8 s (sweep 12 146.5 s)
  [M K2]. R3 op 44 equals the sweep: 526 129 moves, 365.65 min [M K4].
- Runs (one CLI at a time): K2 4:18, 5.0 GB RSS; K4 6:44, 5.26 GB; K3 4:48,
  4.5 GB; K5 5:17, 4.6 GB [M `/usr/bin/time -v`].

## 6. Open points

1. Why the modulator lowers the feed of air link plunges (0 mm³) to 240-982 mm/min.
2. Why C2 fails at L0 even with a cover rule (R3: 1974 points).
3. The link time that each candidate also removes (not measured).
4. A kernel test for "this move removes stock" (C3), with the stock state of the planner.
5. C3' (drop all-air runs) leaves skins; a rule check for it is not done.

## Commands

All run from the output directory named; `$D` is this folder.

- K1 `bash $D/run_pre45.sh` → `~/.cache/rs_cam_wide/0k/pre45/r1_pre45/`
- K2 `bash $D/run_trace.sh` → `~/.cache/rs_cam_wide/0k/trace_r1/`
- K3 `bash $D/run_off.sh` → `~/.cache/rs_cam_wide/0k/trace_r1_off/`
- K4 `bash $D/run_r3.sh` → `~/.cache/rs_cam_wide/0k/{pre44,trace_r3}/`
- K5 `bash $D/run_off_r3.sh` → `~/.cache/rs_cam_wide/0k/trace_r3_off/`
- K6 `python3 $D/extract_trace.py simulation.json 45 op45.npz` (trace_r1); `... 44 op44.npz` (trace_r3)
- K7 `uv run --with numpy --with scipy python $D/calib.py op45.npz 249480 <deviations dir>` (and op44.npz 340557)
- K8 R1: `uv run -q --with numpy --with scipy python $D/analyze.py op45.npz 249480 2.0 ~/.cache/rs_cam_wide/0k/pre45/r1_pre45 tp_45_Finish_one_tier_scallop__R1_0_.json 1.0 5.7106 3.0 0.05 $PWD/air_r1.json`;
  R3: `... analyze.py op44.npz 340557 0.8 ~/.cache/rs_cam_wide/0k/pre44/r3_pre44 tp_44_Finish_tier_0_scallop__R3_2_.json 3.0 0 3.0 0.05 $PWD/air_r3.json`
- K9 `... attribute.py op45.npz 249480 2.0 <pre45 dir> air_r1_samples.npz 1.0 5.7106 3.0 attr_r1.json`; R3: `op44.npz 340557 0.8 <pre44 dir> air_r3_samples.npz 3.0 0 3.0 attr_r3.json`
- K10 `python3 $D/align_check.py op45.npz job_by_tool/job_3_Front_b_T5.nc 6 785366`; `python3 $D/gcode_feeds.py job_by_tool/job_3_Front_b_T5.nc 6 785366 feeds45.npy`; R3: `op44.npz job_by_tool/job_3_Front_b_T43.nc 6 526137`, `feeds44.npy`
- K11 `python3 $D/rebase.py op45.npz feeds45.npy 1 12064.181944111104 249480 air_r1_samples.npz - rebase_r1.json`; R3: `op44.npz feeds44.npy 1 20042.66419203509 340557 air_r3_samples.npz - rebase_r3.json` (the cutting seconds are `cutting_runtime_s` of the op in `simulation.json`)
- K12 `python3 $D/tables.py air_r1.json rebase_r1.json`; `tables.py air_r3.json rebase_r3.json`
- K13 `python3 $D/summary_air.py trace_r1/simulation.json trace_r1_off/simulation.json 18,20,45,24`; `summary_air.py trace_r3/simulation.json trace_r3_off/simulation.json 18,20,44,45,24` (from `~/.cache/rs_cam_wide/0k`); the sweep values from `~/.cache/rs_cam_wide/sweep/{a,c,d}/<variant>/summary.json`
- K14 `uv run -q --with numpy --with scipy --with numba python $D/rule_ordered.py <K8 arguments> rule_ordered_r1.json` (and `rule_ordered_r3.json`)
- K15 `uv run -q --with numpy --with scipy python $D/c2_cover.py <K8 arguments> c2_cover_r1.json` (static check of C2 with the cover rule; R1 only)
- K16 link volume and emitted feeds: one-off `python3` reads of `op45.npz`, `op44.npz` and `feeds45.npy` (link = extra-cut move, `is_cutting`, `in_transit_span`; move m reads G-code feed m + 1); the K11 field `extra_links_by_intent_kin` holds the feeds per intent
- K17 one-off `cKDTree` query: nearest kept finish point of each dropped finish point (R1, m = 2: p50 0.493, p99 0.574, max 0.737 mm)

Files: `split.py`, `plunge.py` (designer E7 G-code tools, copied), `make_variant.py`,
`run_pre45.sh`, `run_trace.sh`, `run_off.sh`, `run_r3.sh`, `run_off_r3.sh`,
`extract_trace.py`, `calib.py`, `analyze.py`, `attribute.py`, `gcode_feeds.py`,
`align_check.py`, `rebase.py`, `tables.py`, `summary_air.py`, `rule_ordered.py`,
`c2_cover.py`.
