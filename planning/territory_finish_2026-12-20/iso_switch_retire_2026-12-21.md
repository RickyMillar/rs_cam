# Retire the whole-board iso switch? Proof run, 2026-12-21

Verdict: **the proof fails. The switch stays.** No production code, test,
golden or doc changed in this stage.

The planner rule `iso_field: matches!(strategy, TierStrategy::IsoScallop) ||
!tier_is_per_island(tier, spec)` (`crates/rs_cam_core/src/session/multitool.rs`
~1271-1283) is still a guard against the ring cap. It is not only
compensation for the inverted offset ring that da4ed5efd fixed.

Binary: release `rs_cam_cli` built from HEAD 8fbc866e6. No crate file
changed between da4ed5efd and HEAD (`git diff --stat da4ed5efd HEAD --
crates` is empty), so batches i, j, k and this run use the same code.
Copy: `/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_isoretire`.

## 1. The 2026-12-07 case at HEAD: the cascade still reaches the cap

Job: `planning/rivmap_block_job/nz_wanaka_21_front_planner_review.toml`,
setup "3 Front", prefix ops 18, 20, 19 (keep-through 19). Tail: op 44 only
(R3.175 tapered ball, whole board). Ops 45 and 24 removed. Op 44 takes the
whole-board dials that `plan_tier_operation` emits at HEAD:
`continuous = true`, `intra_pass_hookup_mm` = type default (key removed),
then `iso_field` true or false and cusp 0.05 or 0.075. Cell 0.2 mm.
Variant files: `/tmp/claude-1001/s/949112028092/scratchpad/isoretire/variants/`
(`mk.py` writes them).

| cusp | strategy | result | rings | uncut (mm²) | tier 0 time | over 0.2 / 0.5 / 1.0 mm (mm²) | worst gouge |
|---|---|---|---|---|---|---|---|
| 0.05 | iso | generates | n/a | 0 | 51.2 min | 30 320 / 11 378 / 2 094 | -0.048 |
| 0.05 | offset cascade | **refuses** `RingLimit` | 154 (cap) | **4 914** | none | none | none |
| 0.075 | iso | generates | n/a | 0 | 42.6 min | 32 295 / 12 254 / 2 353 | -0.050 |
| 0.075 | offset cascade | **refuses** `RingLimit` | 128 (cap) | **4 640** | none | none | none |

The refusal text at cusp 0.05: "The scallop ring cascade reached its ring
limit (154 rings) before it covered region 1 of 1; 4914 mm² of the interior
would stay uncut." This is the same 4 914 mm² as on 2026-12-07
(commit 3f56065c9). da4ed5efd does not change this case. The cause is the
ring budget, not the inverted ring: `finish/scallop/research.rs:401` sets
`max_rings = ceil(max_extent / flat stepover × 0.5) + 10`, and on the
wanaka relief the per-ring stepover is smaller than the flat stepover.

Criterion (a) "never refuses" fails on this case. Step 2 does not start.

## 2. The wide block, batch k (confirmation of the brief's step 1.2)

`metrics/k.json` and `metrics/k01.json`: every variant reads `status ok` and
`generation_errors []`. Tier 0 `untouched_material_mm2` and
`truncated_core_mm2` are 0 on R2, R1.5 and R1. So on the wide block the
cascade on tier 0 does not refuse. Batch k changes three keys at once
(`iso_field`, `intra_pass_hookup_mm` 3 → 40, `lead_in_out` on → off), so
it is not an iso-only A/B.

## 3. The wide block, iso-only flip (new, batch x02)

Batch i variants with ONE change: tier 0 `iso_field` true → false. Base
`planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml`,
keep-through 20, cell 0.2 mm. The iso row is batch i (`metrics/i.json`).
Files: `/tmp/claude-1001/s/949112028092/scratchpad/isoretire/x02/`,
numbers `/tmp/claude-1001/s/949112028092/scratchpad/isoretire/metrics/x02.json`.

| ladder | tier 0 | front min | tier 0 min | over 0.2 mm² | over 0.5 mm² | 0.5 limit (iso + 5 %) | worst gouge | (b) | (c) |
|---|---|---|---|---|---|---|---|---|---|
| R2→R1 | iso | 268.9 | 120.4 | 4 590 | 392.7 | 412.3 | -0.062 | | |
| R2→R1 | offset | 244.0 | 95.4 | 4 406 | 407.4 | | -0.051 | pass | pass |
| R1.5→R1 | iso | 282.8 | 181.7 | 6 987 | 500.8 | 525.8 | -0.055 | | |
| R1.5→R1 | offset | 239.5 | 138.1 | 6 692 | 529.5 | | **-0.130** | **fail** | **fail** |
| R3→R2→R1 | iso | 295.6 | 113.9 | 4 950 | 444.4 | 466.6 | -0.085 | | |
| R3→R2→R1 | offset | 311.5 | 129.7 | 4 809 | 486.1 | | -0.050 | **fail** | pass |

All three offset variants generate (criterion (a) holds on the wide block).

Notes:
- The R2→R1 offset surface is equal to k_r2_r1 (4 406.1, 407.4,
  -0.051). So the hookup and the lead change of batch k move only time:
  tier 0 95.4 min here against 81.0 in k (14.4 min from hookup 40 and no
  lead).
- The R3 numbers agree with the lead's k3 data (iso wins on the R3).
- The -0.130 mm gouge of R1.5 offset is the setup minimum. I did not
  locate it by op.

## 4. Answers to the lead's message (2026-12-21)

1. Step 1.1: yes. At HEAD the offset cascade reaches the cap on the
   2026-12-07 case at both cusps (154 rings, 4 914 mm²; 128 rings,
   4 640 mm²). The switch is still a SAFETY guard for the whole-board tier.
   It is not only a strategy choice.
2. Because the switch is still needed against the cap, I did not do the
   "why iso wins on R3" analysis (the message makes it conditional).
3. A derived rule. The data cannot support a speed/finish rule yet (three
   wide-block ladders, mixed results). A safety rule follows from the
   code: the cascade is safe only when it completes inside `max_rings`.
   The planner cannot know that before it runs the cascade. Two options
   for the lead:
   - (i) Keep the switch (the current state). Cost: +25 min (R2) and
     +44 min (R1.5) tier 0 on the wide block.
   - (ii) Fall back per op: run the cascade, and on `RingLimit` run the
     iso field for the same region. This changes the finish layer
     (`finish/scallop*`), which this stage may not touch, and it needs an
     operator ruling (the 2026-12-07 ruling says a truncated cascade fails
     hard; a fallback is not a partial path, but it is a silent strategy
     change).
   A rule on the R1.5 surface also needs (c): the cascade gouge -0.130
   against -0.055 is not explained yet.

## 5. What did not run

- No code change, so no sentry, injection, golden or gate ran. No pin
  moved. No break.
- `a_truncated_scallop_cascade_refuses_g_ringlimit`: not re-checked; the
  switch stays, so its role does not change.
- The 0.1 mm cell ladders (j / k01) were not re-run as an iso-only flip.

## 6. Open points

1. The ring budget at `finish/scallop/research.rs:401` is too small on the
   wanaka relief (2026-12-07 diagnosis, still true at HEAD). A budget from
   the real per-ring stepover, or no cap with a progress test, would remove
   the safety reason for the switch. Then the iso/offset choice becomes a
   pure strategy question.
2. The R1.5 offset gouge -0.130 mm: find the op and the place.
3. The batch k time gain mixes three keys. Hookup 40 mm and no lead on the
   whole-board tier save 14.4 min on R2 with an equal surface: a separate
   candidate.

Heavy output (`~/.cache/rs_cam_wide/isoretire/`) is deleted.
