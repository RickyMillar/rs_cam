# Chip evacuation in narrow channels (research, 2026-11-24)

Trigger: the operator's white-oak cut of 2026-11-23. Op "V rivers and lakes" (20° V-bit, 1/8 in,
0.3 mm flat tip, one flute, up cut, 24 000 rpm, 3048 mm/min, channels pre-cut by a 6 mm end mill)
packed the channels with wood dust/paste at a 40 % feed override; the operator cleared them by hand
and re-ran the op. A research agent of the lead session wrote this report. No code changed.
Marks: [S] sourced, [M] measured in the repo, [I] inferred.

## Correction 2026-11-25 (lead)

The V depth of 2.24 mm in this report is wrong. It came from the app's depth row for the V op
("value 2.236 mm"), which the lead passed on without a check. Measured on the simulated stock before
the op (heightmap replay of the "1 Back" G-code): wood over the V tip median 6.43 mm, p90 6.49,
p99 7.09, max 8.05; more than 5 mm on 96 % of the path. The op geometry agrees (the 6 mm channel
stops 4.0 mm above the relief; the V goes 2.418 mm below it, 6.42 mm). With 6.43 mm: groove width at
depth = 0.3 + 2 x 6.43 x tan 10 deg = 2.57 mm; depth/width = 2.5; full V section = (0.3 + 2.57)/2 x
6.43 = 9.2 mm^2, about 6 x the section above; at 3048 mm/min about 470 mm^3/s of solid oak. The
pass advice changes: about 3 passes of 2.15 mm, not 3 of 0.75 mm. The app row is under
investigation (an agent of 2026-11-25).

## Summary

1. No source gives a threshold for wood chip evacuation. The sources give qualitative rules: make
   chips, not dust; use an up-cut flute; use compressed air; use fewer flutes; take shallower passes
   in deep slots. The nearest numbers are Amana's V-groove depth derates (S1) and two bulking-factor
   measurements from band-saw research (S6, S7).
2. Two mechanisms can explain the corked channels, and the cut data cannot tell them apart:
   (A) confinement: the chips have no exit; (B) a thin chip: dust packs the kerf. PreciseBits (S4)
   describes symptom B almost exactly. The commanded advance (0.127 mm/tooth) is inside the Amana band;
   only the repo thinning model gives the thin chip (0.0159 mm). At the 40 % override the chip was
   thinner still, so the slow-down made B worse [I].
3. A bulking calculation [I] shows that a closed groove cannot hold its own chips at any feed. The
   chips must be lifted out actively (helix, air, vacuum).
4. rs_cam can compute three candidate metrics cheaply from current data: a rubbing-floor sample gate,
   a groove aspect ratio, and the required chip volume rate. An enclosure (escape) metric needs new
   work inside the simulation walk. Every threshold stays advisory.
5. For this op now: split the depth into passes, lower the RPM to restore the chip, keep one flute,
   use an up-cut or helical flute (never down cut), blow air into the groove.

## Sources

| # | Source | What it gives |
|---|---|---|
| S1 | Amana, "2 Flute Solid Carbide V-Groove Engraving 15°, 60° & 90°" chart, https://www.amanatool.com/pub/media/productattachments/15-60-90_Degree-V-Groove-Engraving-Speed-Chart.pdf | 18 000 rpm; depth 1 × tool diameter; hardwood 0.003–0.007 in/tooth (0.076–0.178 mm); depth 2×D: feed −25 %; 3×D: −50 % |
| S2 | Sandvik Coromant, "Groove or slot milling", https://www.sandvik.coromant.com/en-us/knowledge/milling/groove-or-slot-milling | "Use compressed air to avoid chip congestion"; axial depth "around 70% of the edge length"; slot depth limited by "the capacity of the chip pockets" |
| S3 | Harvey, "Successful Slotting With Miniature Cutting Tools", https://www.harveyperformance.com/in-the-loupe/successful-slotting-with-miniature-cutting-tools/ | Fewer flutes leave room, so you are "not re-cutting chips and clogging the flutes … in deep slots" |
| S4 | PreciseBits, "Finding the Sweet Spot…", https://www.precisebits.com/tutorials/calibrating_feeds_n_speeds.htm (repo copy `planning/extrapolation_2026-09-24/fetch/G1/sources/precisebits_sweetspot_test.txt`) | Too small a chipload: "In most woods, the swarf will be a fine powder that will tightly pack the kerf and have to be picked out by hand"; good chips "blow out … with low pressure air" |
| S5 | Onsrud CNC Production Routing Guide (repo copy `planning/extrapolation_2026-09-24/fetch/G10/sources/wood_onsrud_routing_guide.txt`) | Up cut: "GOOD CHIP EXTRACTION"; down cut: "SOMETIMES REWELDS CHIPS"; heat leaves with the chip; to increase chipload "Decrease RPM … Use less FLUTES"; "make chips not dust" |
| S6 | Bariska et al. 2016, BioResources 11(4) 9811–9822, pp. 9815, 9819 | Free oak sawdust ≈ 6 × solid volume; at maximal permissible gullet filling ≈ 2 × |
| S7 | Matsumura et al. 2004, "Bulking factor of sawdust in band sawing", Wood Industry 59(12) 591–594 (abstract) | Bulking factor 3.1–5.2 by species and conditions |
| S8 | CNCCookbook V-bit page (repo copy `planning/extrapolation_2026-09-24/fetch/G5/sources/cnccookbook_vbit_form_milling.txt`) | V-bits best at depths of cut of 0.1–0.2 mm, where "chip clearing should be easy" |
| S9 | Carbide 3D forum, https://community.carbide3d.com/t/problem-with-v-cutting-with-chips-stuck-in-cut-slots/2348 | Field report: chips stay in V slots; vacuum does not clear them; brush and compressed air do |
| S10 | Autodesk Fusion slot reference; Vectric V-Carve help (search summaries only) | Multiple depth cuts; Z passes from the tool's pass depth; no evacuation metric |

## Findings with numbers

- Groove geometry [I]: width at depth = 0.3 + 2 × 2.24 × tan 10° = 1.09 mm (0.79 mm is the flank
  width without the tip). Depth/width = 2.06. Full V section = (0.3 + 1.09)/2 × 2.24 = 1.56 mm².
- The Amana "D" is the tool diameter [S1]. With D = 3.175 the cut is 0.7 × D (no derate); with D = the
  groove width it is about 2 × D (−25 %). The rule is ambiguous for a V groove.
- Chip band [S1, M]: the commanded 0.127 mm/tooth is inside 0.076–0.178 mm; at 40 % override it was
  0.051 mm, below the band. The sim peak 0.0159 mm comes from the repo thinning model (factor 0.125);
  at 40 % about 0.006 mm [I]. The repo rubbing floor 0.025 mm is "a repo rule with no primary source"
  (`crates/rs_cam_core/src/feeds/mod.rs:1764-1780`).
- CHECK FIRST [I]: a factor of 0.125 means ae/D ≈ 0.004 at the nominal diameter, or a low achieved feed.
  The feeds file lists an open item ("the V-bit hint adds the flat tip"). Confirm which input sets 0.0159
  (the arc, the engaged radius, or `achieved_advance_per_tooth`) before anyone trusts the dust diagnosis.
- Bulking [I from S6, S7]: dust from one tooth takes B × its solid volume (B = 3.1–5.2 loose, ≈ 6 free,
  ≈ 2 compacted). The groove left behind holds exactly the solid volume, so it holds at most 1/B of
  its dust; 50 % (compacted) to 68–81 % (loose) must leave upward, at any feed.
- Removal rate [I]: 1.56 mm² × 3048 mm/min / 60 ≈ 79 mm³/s solid oak ≈ 250–410 mm³/s loose dust,
  through a slot about 1 mm wide.
- The other ops fit [I]: the 6 mm adaptive at ~1.5 mm stepover has one open side, so the chip escapes.

## Proposed metrics (value against effort)

1. Rubbing-floor sample gate and dust share: the share of removing samples (or volume) whose peak chip
   is below `effective_rubbing_floor`. Data exists (`peak_chip_per_tooth`, `removed_volume_est_mm3`).
   Today `RubbingFloor` has no sample gate (`gate_of` returns `&[]`, `tool_load/groups.rs:361`; row
   `S-NoSampleGate`). Advisory. Low effort (`limits/CLAUDE.md` "How to add a limit", step 3).
2. Groove aspect ratio: axial engagement / engaged width at the top of the cut (`feeds::section`),
   on samples where both sides cut. Data exists; computed after the run (no sample growth, G-SIMMEM).
   No wood threshold; show S1 and S2 as the nearest printed rules. Low effort.
3. Required ejection rate: section area × feed × B (mm³/s) beside the 1/B holding share. B needs a
   cited row (S6/S7) as a sourced constant. Report only.
4. Escape fraction (enclosure): rays out from the tool rim at the cut floor plus a margin, over a length
   L; the share that reach open air before stock above the floor. A slot ≈ width/(πL); an open side ≈ 0.5.
   Needs the stock state inside the simulation walk (`stock::contact`, `zone_top_at`); one value per
   move. No threshold. Medium to high effort.
5. Re-cut risk: removed volume where (4) is low and the tool gives no lift (helix 0 or
   `BitCutDirection::DownCut`) with no air/vacuum input (a new machine fact). Thresholds inferred.
6. Flute fill: chip volume per tooth × 2 (S6) against flute gullet volume. No flute-space fact exists
   and no vendor publishes one. Low value now.

Placement: copy the report-only `cut_force` reading (P17); an unsourced bound must not refuse an export
(`a_weak_bound_cannot_refuse_an_export_g_s4weak`); read cut geometry, tool and stock, never the op type
(`no_limit_reads_the_op_type_p29_last`).

## Validation tests (oak scrap, about 30 min)

Record per groove the corked length and the brushed-out dust mass (0.01 g scale); photograph the chips.
1. Same chip, different enclosure: a closed groove in flat stock against a groove on the wall of a 6 mm
   pocket (one open side). If only the closed one corks, confinement is the cause.
2. Same enclosure, different chip: closed grooves at a fixed feed and 24 000, 16 000, 12 000 rpm
   (advance 0.127, 0.19, 0.25 mm). If packing falls as the chip grows, the thin chip is the cause.
3. Depth: the same groove in 1, 2 and 3 passes.
4. Air: repeat the worst case with an air nozzle aimed into the groove.

## What exists in the repo

- Drill evacuation score: `ops/drill_metrics.rs`, `material/mod.rs:1040-1495` (repo-authored Janka
  bands, not a source).
- `COMPUTED_WIDTH_ASSUMPTIONS = ["chips clear", "tool life not modelled"]` (`feeds/force_budget.rs:469`);
  `feeds/suggest.rs:699`: "No limit models chip evacuation".
- `planning/extrapolation_2026-09-24/EXTRAPOLATION_G10.md:347`: no measurement of chip packing or
  burning in a helix bore. Vendor texts S4, S5, S8 are already in `planning/extrapolation_2026-09-24/fetch/`.
- No milling evacuation metric, no flute-volume fact, no air-blast input.

## Immediate advice for this V-channel op

- Passes: 2.24 mm in 3 passes of about 0.75 mm (S8 puts easy clearing at 0.1–0.2 mm; pass count inferred).
- Feed and RPM: the feed is capped, so RPM is the lever, RPM = feed / (flutes × target advance) (S5).
  At full feed and 0.178 mm: 3048 / 0.178 ≈ 17 100 rpm. At 40 % feed (1219 mm/min) and 0.127 mm:
  ≈ 9 600 rpm. Check the spindle's lowest stable RPM first. No vendor row exists for a one-flute 20°
  1/8 in V-bit (S1 is 2-flute).
- Keep 1 flute; use an up-cut or helical flute, never down cut (S5); aim low-pressure air into the
  groove (S2); vacuum alone does not clear V slots (S9).
- Do not slow the feed as the fix: a lower feed at the same RPM makes dust, and dust packs (S4).
