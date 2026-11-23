# Burning in the pin drilling (research, 2026-11-24)

Trigger: the operator's white-oak cut of 2026-11-23. "Pin drill, flip pins" (5 holes, 30 mm deep:
25.5 mm oak + 4.5 mm MDF) burned badly, and Z lost steps during the drilling. Tool T1: 6 mm 2-flute
carbide flat end mill, down cut (measured 2026-11-23), 25 mm flute, 30 mm stick-out (estimated);
18 000 rpm, F1000 straight down; 6 mm pecks with a G0 to Z 30.5 and a G0 back to 0.5 mm above the
last depth. G-code: `1_Back.nc` lines 56410-56512 (pins), 56513 on (light holes, about 11 mm deep).
A research agent of the lead session wrote this report. No code changed.
Marks: [S] sourced, [M] measured in the repo, [I] inferred.

## Summary

- Every rs_cam drill gate passed the pin holes. The likely causes are in the hole and tool geometry,
  which no gate compares [I]:
  - the hole is 5 mm deeper than the flute: chips have no path out in the last 5 mm, and the smooth
    shank turns in the top of the hole;
  - the stick-out (30 mm) equals the hole depth: zero collet-nut clearance at the bottom (the export
    warned `tool.reach_to_holder` and `tool.flute_overreach` on this op);
  - a down-cut flute pushes the chips down into a blind hole.
- Chip load [S, M]: 0.0278 mm/tooth, 44 % of Amana's printed plunge chip for a 6 mm 2-flute bit at
  18 000 rpm (0.0635). The repo rubbing floor (0.025, unsourced) passes it.
- The existing gates are blind [M]: the plunge gate is feed / diameter with no rpm term; exemption P28-20
  removes the chip and rubbing checks from drill cycles; no drill check compares hole depth with the
  flute length or the stick-out.
- Lost Z steps [M, I]: the project's machine profile gives Z 2500 mm/min and 550 mm/s² (not 15 000).
  The same rapids ran 266 times earlier in the file without trouble, so thrust from packed chips (a
  down-cut helix also pushes up), the G0 drop onto packed chips, or collet-nut contact are more likely.
- Fix now [S math]: about 7900 rpm at F1000 (vendor chip), an up-cut tool, and a flute longer than the
  hole plus a margin.

## Sources

| # | Source | What it gives |
|---|---|---|
| S1 | Amana Spektra Spiral Plunge chart v24, repo `crates/rs_cam_core/data/vendor_lut/sources/amana_spektra_spiral_plunge_v24.txt` | 18 000 rpm; 6 mm 2-flute wood row: feed 180 in/min, chip 0.0050", ramp down 90 in/min; "Ramp Down = Feed Rate IPM / # of flutes"; derate 2×D −25 %, 3×D −50 % |
| S2 | Freud CNC feed and speed PDF, repo `freud_router_bit_feed_and_speed_for_cnc_20170822.txt` | "If your chip is very small, or just sawdust, then it will not carry enough heat away"; 1/4" solid carbide hardwood chip 0.008-0.011" |
| S3 | USDA FPL Wood Handbook FPL-GTR-190 (2010), ch. 18 p. 18-8, https://research.fs.usda.gov/treesearch/37415 | "Between 100 and 200 °C … with prolonged exposures … wood can become charred"; hemicelluloses pyrolyse at 200-300 °C |
| S4 | Harvey Helical Machining Guidebook (search snippet only, not verified at source) | Straight plunge with an end mill is "the least preferred method"; chip evacuation is tough |
| S5 | ISCAR Drilling Handbook pp. 36-37; Haas high-speed peck; Tormach G83 | G83 full retract, G73 chip break; no peck-depth / diameter number (metal sources) |
| S6 | ToolsToday (2026-06), IDC Woodcraft, WoodWeb "Drilling deep holes in white oak" | low chip → rubbing heat; down cut pushes chips into the cut (weak, advisory) |

Gaps: no wood-drilling temperature study with a burn threshold; Koch's book not reachable
(`planning/extrapolation_2026-09-24/EXTRAPOLATION_G7.md:445`); no source for the edge radius of a wood
router tool.

## The worked case [M]

- Chip per tooth = 1000 / (18 000 × 2) = 0.0278 mm; against Amana 0.0278 / 0.0635 = 0.44; against the
  repo floor 0.0278 / 0.025 = 1.11 (passes).
- Amana plunge for this tool: 90 in/min × 25.4 = 2286 mm/min at 18 000 rpm → 2286 / (18 000 × 2) =
  0.0635 mm/tooth.
- 18 revolutions per mm of depth; 540 revolutions in the cut per 30 mm hole.
- Plunge gate: 1000 / 6 = 166.7, inside [50, 613.83]; no rpm term (`tool_load/drill_gates.rs`
  `classify_plunge_feed`).
- Depth past the flute = 30 − 25 = 5 mm; at Z −4.5 the flute top is 5 mm under the surface.
- Collet-nut clearance = 30 − 30 = 0 mm (stick-out estimated).
- Z: 2500 mm/min, 550 mm/s² → full speed after 41.7² / (2 × 550) = 1.58 mm; about 212 mm of Z rapid and
  11 reversals per pin hole.
- Fix the chip: 1000 / (2 × 0.0635) = 7874 rpm (above the 6000 rpm profile minimum; constant-torque
  VFD model power 1.5 × 7874 / 24 000 = 0.49 kW). Raising the feed to 2286 mm/min at 18 000 rpm doubles
  the thrust: not while Z loses steps.

Question for the operator: did the 11 mm light holes burn (same tool, feed, rpm)? If not, depth and
chip evacuation caused the burn, not the chip load.

## Proposed metric (each drill hole, plunge and ramp)

1. Axial chip `h_a = v_z / (N × z)` against the vendor plunge chip scaled to the diameter (Amana ramp
   IPM × 25.4 / (18 000 × flutes)). Below 1.0× → advisory; never critical (no lower-bound source).
2. Depth past the flute = hole depth − `cutting_length`. Above 0 → critical (geometry, no constant).
3. Holder clearance = stick-out − hole depth. 0 or less → critical.
4. Down-cut tool in a blind axial plunge → advisory (S6 weak).
5. Revolutions per mm (`N / v_z`) and per hole: report only.
6. Peck load: Z reversals and Z rapid distance per hole against the machine Z limits.

Items 2 and 3 can be checked from `Tool` and `DrillHole`. Item 1 closes the P28-20 blind spot for the
axial chip only (P28-20's reason is "no radial engagement"); do not lift P28-20 itself.

## What exists in the repo

- Exemption P28-20 (`limits/exemptions.rs:277`, `limits/scope.rs:70,104`) removes ChipMax, ChipMin,
  RubbingFloor and VendorDepthTable from `CutGroup::Drill`.
- Drill gates (`tool_load/drill_gates.rs`): chip welding (D/d against 6.0 for oak), peck adequacy,
  plunge feed (feed / diameter against [50, 613.83], `material/mod.rs:650-669`; the floor 50 is
  unsourced; no rpm term). Per-peck limit 5×D for Janka 700-1500, labelled "REPO-AUTHORED"
  (`material/mod.rs:1112`).
- FluteGuard and CuttingLength are `NotACutLimit(DepthOnly)` (`feeds/planned.rs:1532`); no drill-hole
  depth check against `cutting_length` or stick-out in `ops/drill*.rs` was found.

## Validation

- Unit test (to write): the wanaka op values give an axial chip ratio 0.44 (advisory), depth past the
  flute 5 (critical), holder clearance 0 (critical); the 11 mm light holes give only the chip advisory.
- Scrap test: drill white oak at 18 000 / F1000, 7900 / F1000, and 7900 / F1000 with an up-cut tool, to
  depths of 12 mm and 30 mm; photograph each hole.

## Immediate advice for the next block

1. Measure the T1 stick-out and flute length. Stick-out at least hole depth + a margin (the 5 mm margin
   is not sourced). If the hole is deeper than the flute, do not drill it with this tool.
2. Tool: a 6 mm up-cut, centre-cutting bit with a flute longer than 30 mm, or a 6 mm brad-point wood
   drill (no sourced rpm: scrap test first).
3. Feed and rpm on the 6 mm 2-flute bit: F1000 at about 7900 rpm. Do not raise the feed while Z loses steps.
4. Peck: keep 6 mm (1×D) with a full retract.
5. The Bore op cannot make these holes with this tool: helix radius (d − D) / 2 = 0 for a 6 mm tool in a
   6 mm hole; the 2 mm tool's 8 mm flute cannot reach 30 mm.
