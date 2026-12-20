# Tier band fix: an intermediate tool keeps the fine territory (2026-12-21)

Diagnosis: `tier3_starved_middle_2026-12-21.md`. Implementer report. Nothing is
committed. The lead reviews by path.

## 1. Result in short

- The code fix works as designed. The new sentry is red at HEAD, red on two
  injections, and green after the fix.
- All 2-tier rows of batches i, k, k3 and k01 are bit-identical: each surface
  number and each op time is the same.
- Each 3-tier ladder now leaves less material over 0.2 mm and over the R1 reach.
- **Open problem.** Each 3-tier ladder is much slower:
  - i_r3c_r15_r1 goes from 308.9 min to 671.0 min;
  - k_r2_r1_r05_01 goes from 230.3 min to 425.5 min.
- The cause is fragmentation. The finest tier gets the band remainder around
  each island of the intermediate tier, so it cuts many sliver regions. In
  i_r3c_r15_r1 the R1 tier has 25180 rings; before the fix it had 1145.
- Two 3-tier rows get worse over 0.5 mm (section 6). No 2-tier row gets worse,
  so the stop rule of the brief did not fire.
- No 3-tier ladder is better than its best 2-tier row on both time and
  uncut. Thus the fix restores the territory, but it does not make the ladder
  worth its time.

## 2. What I built

File `crates/rs_cam_core/src/maps/tier_islands.rs` (`extract_tier_islands`):

1. **The band.** The band is the raw mask `label >= 1` (rim demotion applied).
   The islands of the band come from the dials of the FINEST tier, through the
   same pipeline: close, label, hole fill, min area, then the cap with bounded
   close raises. The new helper `select_islands` holds that pipeline. It is
   the old per-tier loop body, moved without change. The band record is the
   `cap` of the finest `TierIslandSet`.
2. **The intermediates.** Tiers `1..finest` run coarse first. Each one takes
   the islands of its own label (`label == k`), with its own dials. Those
   islands are clipped to `band ∧ ¬taken ∧ label <= k`. The term `label <= k`
   is the reach clamp: an intermediate never owns a cell that only a finer
   tool reaches.
3. **The finest.** The finest tier owns every band cell that no intermediate
   took. It gets these cells as 8-connected components, largest first.
4. **The dropped area.** `TierIslands::band_dropped_area_mm2` (new field) is
   the area of the cells with `label >= 1` that the band drops. Only those
   cells fall to tier 0.
5. **Refactors.**
   - `ExtractionFrame::island_set` holds the polygon, overlap and area code,
     moved without change.
   - `sort_largest_first` and `mark_cells` are small helpers.
   - The sets are built coarse first, so the old `sets.reverse()` is gone.
6. **2-tier identity.** With one fine tier, the band is `label == 1`, the
   clip is `covered`, and the sort order is the same. Thus the output is
   identical by construction. The batches confirm this (section 6).

Other changes:

- The module doc states the band design, with a section "The fine band
  (2026-12-21)".
- New sentry `maps::tier_islands::tests::tier_islands_intermediate_tool_does_not_shrink_fine_territory`
  (`--lib`). It has two fixtures:
  - A checkerboard of 4×4 blocks of label 1 and label 2, with 1-cell label-0
    lines between the blocks. Each label alone fails min-area. The merged band
    passes.
    - Assert 1: the 3-tier union covers at least the 2-tier control.
    - Assert 2: no cell with label >= 1 is an orphan, and
      `band_dropped_area_mm2 == 0`.
  - A field of label 2 with 30 label-1 blobs. Each blob carries a 1-cell
    label-2 strip. This gives 60 islands against a cap of 24.
    - The reach clamp: tier 1 owns no strip cell.
    - The cap: `islands_after_min_area == 60` and `cap.dropped() == 36`.
    - No label-1 cell is an orphan.

## 3. Differences from the design

- **The sentry cusps.**
  - The diagnosis asks for R1/R0.5. With those cusps, the R0.5 close radius
    (0.625 of a cell) bridges no 1-cell line, so the control is vacuous.
  - The sentry uses `THREE_TIER_CUSPS = [2.0, 1.5, 1.0]`. The test doc says so.
- **The reach clamp.** The intermediate clips its islands to `label <= k`.
  The lead ruling says "own-label islands", and the own-label raw mask
  follows that ruling. The close can still grow an island onto a cell of a
  finer label, and the clamp stops that.
- **The finding.** No dropped-territory finding exists:
  - `rg` finds only `DroppedBandFinding`, which is the unified_finish stock
    top, so it is not related;
  - the cap fields;
  - one `tracing::warn`.
  Thus the result carries the field only. The cap warn still fires for the
  band (tier = finest).
- **The finest record.** The `islands` count of the finest
  `TierIslandSet` counts the components of the remainder. This count can be
  larger than `cap.kept`, because the intermediates cut band islands into
  more pieces. The `cap` doc says so.
- **The advisor.** No advisor tool is available in this session, so I did not
  call one.

## 4. Injections (sentry red, then restored with `command cp -f`, `cmp` clean)

| Case | Result |
|---|---|
| HEAD extraction (plus a stub field) | red: "the intermediate tool shrank the fine territory: 0 cells owned by the fine tiers, 7592 cells in the 2-tier control" |
| A: the finest remainder limited to `label == finest` | red: "3072 cells owned by the fine tiers, 6144 cells in the 2-tier control" (the control falls too, because the bridge cells are also stripped) |
| B: the reach clamp `label <= k` removed | red: "tier 1 owns a strip cell that only R1 holds" |
| Fixed | green: `test result: ok. 1 passed` |

The first version of fixture B was green on injection B. I redesigned it with
the strip through each blob, and then it was red.

## 5. Gates (`test result:` lines)

- core `--lib -- maps::`: `test result: ok. 58 passed; 0 failed; 0 ignored; 0 measured; 2992 filtered out`
- core `--lib -- maps session::multitool` (after the fixture B change):
  `test result: ok. 87 passed; 0 failed; 0 ignored; 0 measured; 2963 filtered out`
- 22 tier and planner sentries (`--features research,test-support`): all ok,
  and no pin moved:
  - g_holefill: 2 passed
  - band_cell_ownership_g2: 0 passed, 1 ignored
  - banded_raster_costed_f2: 0 passed, 1 ignored
  - catchment_basin_census_w0: 0 passed, 1 ignored
  - conformal_spiral_synthetic_f2: 45 passed, 1 ignored
  - graded_raster_e1: 0 passed, 1 ignored
  - graded_raster_tier0_e2: 0 passed, 1 ignored
  - job_rows_wp14a: 5 passed
  - multitool_plan_emission_o1: 7 passed
  - roundtrip_o1b: 2 passed
  - multitool_preview_u1: 5 passed
  - planned_tier_regions_boundary_o2: 1 passed
  - spacing_prize_split_f1: 0 passed, 1 ignored
  - thin_organic_island_widths: 0 passed, 5 ignored
  - tier_band_overlap_g_overlapfill: 4 passed, 5 ignored
  - tier_islands_i1: 16 passed
  - speck_weld: 6 passed
  - tier_map_flute_reach: 3 passed
  - valley_branch_falsifier_h1: 0 passed, 1 ignored
  - valley_prize_census_h0: 0 passed, 1 ignored
  - wanaka_region_capture_f1: 0 passed, 2 ignored
  - zone_coherence_census: 1 passed, 1 ignored
- op golden `every_op_keeps_its_toolpath_g_opgolden`:
  `test result: FAILED. 1 passed; 1 failed; 1 ignored`, 43 changes.
  - `tierband/diff_golden.py` prints "OK: the changed rows equal the 43-row
    baseline". The baseline is §11.10 of `seedring_fix_report_2026-12-20.md`.
    No row is new, and no row is gone.
  - The golden has no multitool arm. I blessed nothing.
  - The log is `tierband/golden_after.log`.
- viz `--lib` (`-j 2 -- --test-threads 2`): `test result: ok. 774 passed; 0 failed; 2 ignored`
- mcp: `test result: ok. 43 passed; 0 failed` and `ok. 0 passed`
- cli: 23 `test result: ok` lines and 0 `FAILED` (the largest is `ok. 88 passed`)
- workspace clippy (the root "Full lint"): rc 0. The only warning is the
  future-incompat note for nom and quick-xml.
- `rustfmt --edition 2024 --check`: ok on the 3 changed .rs files.
  `git status --short -- crates/` shows only these 3 files.

Moved pins: none. No sentry and no test pin changed.

## 6. Real case (release CLI from this tree, keep-through 20)

Bases:
- batches i, k and k3:
  `planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml`;
- batch k01: `variants/j/j_base_ladder_01.toml`.

The batches ran as `i_tb`, `k_tb`, `k3_tb` and `k01_tb`. The metrics are in
`wide_finish_sweep_2026-12-19/metrics/<b>_tb.json`. The old metrics did not
change. I deleted the heavy caches after extraction (the disk was at 35 to
37 GB free).

The table comes from `tierband/compare_tb.py`. Each cell is old -> new.

| variant | fine tiers | front min | over 0.2 mm2 | over 0.5 mm2 | over R1 reach 0.2 mm2 | gouge 0.05 mm2 | max uncut mm |
|---|---|---|---|---|---|---|---|
| i_r1only | 0 | 244.2 -> 244.2 | 4197.6 -> 4197.6 | 490.3 -> 490.3 | 772.0 -> 772.0 | 0.0 -> 0.0 | 2.927 -> 2.927 |
| i_r2_r1 | 1 | 268.9 -> 268.9 | 4589.9 -> 4589.9 | 392.7 -> 392.7 | 983.8 -> 983.8 | 0.2 -> 0.2 | 2.904 -> 2.904 |
| i_r15_r1 | 1 | 282.8 -> 282.8 | 6986.7 -> 6986.7 | 500.8 -> 500.8 | 1740.0 -> 1740.0 | 0.0 -> 0.0 | 3.031 -> 3.031 |
| i_r2_r15_r1 | 2 | 235.3 -> 289.4 | 10004.0 -> 4583.2 | 1016.9 -> 389.5 | 4529.1 -> 977.8 | 0.2 -> 0.2 | 2.932 -> 2.891 |
| i_r3c_r2_r1 | 2 | 295.6 -> 451.4 | 4949.6 -> 3835.0 | 444.4 -> **532.7** | 1247.2 -> 902.6 | 0.2 -> 0.2 | 2.881 -> 2.933 |
| i_r3c_r15_r1 | 2 | 308.9 -> **671.0** | 6754.8 -> 3192.5 | 507.8 -> 345.7 | 1677.2 -> 562.4 | 0.2 -> 0.4 | 2.988 -> 2.948 |
| k_r2_r1 | 1 | 229.6 -> 229.6 | 4406.1 -> 4406.1 | 407.4 -> 407.4 | 900.4 -> 900.4 | 0.1 -> 0.1 | 2.904 -> 2.904 |
| k_r15_r1 | 1 | 215.4 -> 215.4 | 6692.3 -> 6692.3 | 529.7 -> 529.7 | 1677.5 -> 1677.5 | 0.2 -> 0.2 | 3.031 -> 3.031 |
| k_r2_r15_r1 | 2 | 196.0 -> 250.1 | 9413.3 -> 4397.4 | 1009.9 -> 403.8 | 4071.9 -> 892.8 | 0.1 -> 0.1 | 2.94 -> 2.891 |
| k3_r3_r1 | 1 | 270.8 -> 270.8 | 4096.7 -> 4096.7 | 607.8 -> 607.8 | 899.2 -> 899.2 | 0.0 -> 0.0 | 2.919 -> 2.919 |
| k3_r3_r2_r1 | 2 | 305.9 -> 461.8 | 4808.5 -> 3836.9 | 486.1 -> **626.9** | 1142.2 -> 918.6 | 0.0 -> 0.1 | 2.881 -> 2.933 |
| k3_r3_r15_r1 | 2 | 319.5 -> **681.2** | 6678.4 -> 3172.2 | 513.8 -> 357.8 | 1624.8 -> 556.0 | 0.1 -> 0.3 | 2.988 -> 2.948 |
| k3_r3_r1_iso | 1 | 260.6 -> 260.6 | 4095.2 -> 4095.2 | 513.4 -> 513.4 | 883.0 -> 883.0 | 0.1 -> 0.1 | 2.919 -> 2.919 |
| k_r1_r05_01 | 1 | 289.5 -> 289.5 | 3357.3 -> 3357.3 | 225.3 -> 225.3 | 426.4 -> 426.4 | 0.1 -> 0.1 | 2.854 -> 2.854 |
| k_r15_r1_r05_01 | 2 | 213.2 -> 272.5 | 8259.0 -> 5556.9 | 673.8 -> 397.0 | 3085.5 -> 1840.5 | 0.2 -> 0.2 | 2.88 -> 2.898 |
| k_r2_r1_r05_01 | 2 | 230.3 -> **425.5** | 7950.7 -> 3538.2 | 795.0 -> 348.9 | 3644.5 -> 1676.0 | 0.1 -> 0.2 | 2.888 -> 2.875 |

### The time per tier op (min, old -> new)

| variant | tier 0 (op 44) | tier 1 (op 45) | tier 2 (op 50) | rings of the finest tier |
|---|---|---|---|---|
| i_r2_r15_r1 | 120.4 -> 120.4 | 18.4 -> 9.2 | 54.8 -> 118.1 | 1032 -> 2561 |
| i_r3c_r2_r1 | 113.9 -> 113.9 | 32.7 -> 56.0 | 107.2 -> 239.8 | not kept |
| i_r3c_r15_r1 | 113.9 -> 113.9 | 93.1 -> 91.6 | 60.1 -> 423.8 | 1145 -> 25180 |
| k_r2_r15_r1 | 81.0 -> 81.0 | 18.4 -> 9.2 | 55.0 -> 118.2 | - |
| k3_r3_r2_r1 | 124.1 -> 124.1 | 32.7 -> 56.0 | 107.4 -> 240.0 | - |
| k3_r3_r15_r1 | 124.1 -> 124.1 | 93.1 -> 91.6 | 60.6 -> 423.8 | - |
| k_r15_r1_r05_01 | 112.6 -> 112.6 | 12.7 -> 4.8 | 46.2 -> 113.4 | new 1628 |
| k_r2_r1_r05_01 | 80.8 -> 80.8 | 58.2 -> 26.2 | 49.6 -> 276.8 | new 7901 |

The ring counts come from the CLI log line "Scallop rings generated" of the
finest tier op. In i_r3c_r15_r1, the R1 tier cuts 492833 mm. The R1 alone
cuts the whole board in 409182 mm (i_r1only, op 45).

### What the rows show

- **2-tier rows.** They are bit-identical. The stop rule did not fire.
- **3-tier rows over 0.2 mm and over the R1 reach.** These areas fall in every
  3-tier row. Examples:
  - i_r2_r15_r1, over the R1 reach: 4529 -> 978 mm²;
  - k_r2_r1_r05_01, over 0.2 mm: 7951 -> 3538 mm².
- **The R2/R1.5 ladders recover their quality.**
  - i_r2_r15_r1 reaches 389.5 mm² over 0.5 mm. The best 2-tier row,
    i_r2_r1, reaches 392.7 mm².
  - But i_r2_r15_r1 needs 289.4 min, and i_r2_r1 needs 268.9 min. The ladder
    is slower and not better.
- **Two rows get worse over 0.5 mm.**
  - i_r3c_r2_r1: 444.4 -> 532.7 mm².
  - k3_r3_r2_r1: 486.1 -> 626.9 mm².
  - I have no cause for this yet. The over 0.2 mm area in the same rows falls.
    A candidate cause is the sliver regions: the ring cascades on thin
    remainder pieces may stop short (G-RINGCAP). I did not prove this.
- **Gouge.** The gouge area rises by 0.1 to 0.2 mm² in 4 rows. The highest
  value is 0.4 mm² (i_r3c_r15_r1).
- **Tier 0 time.** The tier 0 op time does not change in any row. Thus tier 0
  does not get shorter when the fine tiers own more cells. All the gain comes
  from more fine passes, at more cost.
- **The fine-owned area.** I did not measure it directly. No CLI door reports
  `owned_area_mm2`. The diagnosis instrument
  (`tier3/tier3_regions_instrument.rs`) needs a copy under
  `crates/rs_cam_core/tests/`, and that file is not mine. The proxy is the
  cutting length of the finest tier: in i_r2_r15_r1 it goes from 86578 mm to
  194911 mm.

## 7. Breaks

- `TierIslands` has a new public field, `band_dropped_area_mm2: f64`. Each
  struct literal must set it.
  - Changed for that reason: 4 test literals in
    `crates/rs_cam_core/src/maps/rest_heatmap_mesh.rs`, and 1 test literal in
    `crates/rs_cam_viz/src/ui/multitool_planner.rs` (`islands_with`).
- On a ladder with 3 or more tiers, the finest `TierIslandSet` changes
  meaning:
  - `cap` is the band record;
  - `islands` counts the remainder components.
- The ownership of each 3-tier map changes: band cells go from tier 0 to the
  finest tier. Every 2-tier map is identical.

## 8. Open points (for the lead)

1. **Fragmentation (main point).** The remainder of the band forms rims
   around each intermediate island. The finest tier cuts each rim as its own
   region, with its own ring cascade. This is the cause of the time cost
   (section 6). Options for a ruling:
   - The finest owns whole band components and overlaps the intermediate
     islands. The intermediate then only pre-cuts.
   - Apply the finest close and the min area to the remainder.
   - Merge each remainder rim into the next intermediate island when that
     tool reaches the rim.
   I did not try an option. The brief gives one design, and the stop rule did
   not fire.
2. The rise over 0.5 mm in i_r3c_r2_r1 and k3_r3_r2_r1 has no proven cause.
3. `band_dropped_area_mm2` is not surfaced in the MCP bridge, the CLI summary
   or the UI. No finding exists for it.
4. The fine-owned area is not measured directly (section 6).
5. The tier 0 op time does not change when the fine territory grows. Check
   whether tier 0 has to cut the band cells that a fine tier now owns.

## 9. Files

Changed:
- `crates/rs_cam_core/src/maps/tier_islands.rs`
- `crates/rs_cam_core/src/maps/rest_heatmap_mesh.rs`
- `crates/rs_cam_viz/src/ui/multitool_planner.rs`

New:
- `planning/territory_finish_2026-12-20/tierband_fix_2026-12-21.md` (this file)
- `planning/territory_finish_2026-12-20/tierband/diff_golden.py`
- `planning/territory_finish_2026-12-20/tierband/golden_after.log`
- `planning/territory_finish_2026-12-20/tierband/compare_tb.py`
- `planning/rivmap_block_job/wide_finish_sweep_2026-12-19/variants/{i_tb,k_tb,k3_tb,k01_tb}/`
- `planning/rivmap_block_job/wide_finish_sweep_2026-12-19/metrics/{i_tb,k_tb,k3_tb,k01_tb}.json`

Release CLI: `/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_tierband`.

## 10. Lead ruling (2026-12-21): not landed

Design 1 holds the invariant (no fine territory lost) but the remainder rims make the finest tier cut
thousands of sliver regions: every 3-tier row gets slower (i_r3c_r15_r1 308.9 -> 671.0 min) and two get
worse over 0.5 mm. Even the recovered i_r2_r15_r1 (289.4 min) loses to the 2-tier i_r2_r1 (268.9). The
code is reverted; `tierband/tierband_design1.patch` keeps it (with the sentry design of section 2).
Next design (designer first): option 3, a remainder rim merges into the neighbouring intermediate island
when that tool reaches the rim, so the finest tier owns only whole components; the acceptance is a 3-tier
row that is faster than the best 2-tier row at no more uncut over 0.5 mm. The defect (fine territory
dropped to tier 0) stays open at HEAD.
