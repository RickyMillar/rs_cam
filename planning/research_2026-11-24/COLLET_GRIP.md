# The 18 mm cutter slipped in the collet (research, 2026-11-24)

Trigger: the operator's white-oak cut of 2026-11-23. The 18 mm 2-flute end mill (6 mm shank, 20 mm
flute, about 25 mm stick-out) spun loose in the collet on the face and bulk roughs (10 522-11 096 rpm,
up to 3999 mm/min, about 0.18-0.19 mm/tooth, ap 4.17 mm, ae up to 17.8 mm) until the operator tightened
the nut very hard. The 6 mm shank, 6 mm cutters did not slip. A research agent of the lead session wrote
this report. No code changed. Marks: [S] sourced, [R] repo, [I] inferred.

## Summary

1. The repo has no collet model: only the collet-nut geometry (`machine/head.rs`, H1) and the "Shank Ø
   (in collet)" field. Nothing models grip, slip or pull-out [R].
2. Peak cutting torque on the 18 mm cutter ≈ 0.57-0.59 Nm, about equal to the full spindle torque
   (0.597 Nm, 1.5 kW constant-torque VFD) [R + I].
3. A correctly tightened ER collet on a 6 mm shank holds an estimated 27-40 Nm, about 50-60× the cutting
   torque [I, scaled from a sourced chart].
4. So friction at the catalogue nut torque does NOT predict slip. The slip points to a nut far below the
   catalogue torque, a dirty or worn collet, a wrong collet bore (1/4" on a 6 mm shank), or a collet not
   snapped into the nut [I]. The event bounds the actual grip that day at about 0.2-0.6 Nm, roughly 1-2 %
   of the catalogue value [I].
5. Recommendation: the sourced nut torque and a collet-bore check in the run book; an advisory torque
   check that never gates.

## Sources

| # | Source | What it gives |
|---|---|---|
| S1 | Rego-Fix ER Technical Information, Ed. 9/2009, pp. 14.03-14.04, https://www.productivity.com/wp-content/uploads/2015/05/Rego-Fix-Technical-Information-Catalog-Section.pdf | Nut torque by bore ("ft-lbs"); max ≤ recommended + 25 %; ER11 nut OD 17 mm, ER20 26.5 mm |
| S2 | PreciseBits, "ER Collet Torque Chart", https://www.precisebits.com/reference/ertorque | Nut torque in Nm by nut type and shank; too little torque gives slip and pull-out; keep parts clean |
| S3 | ISCAR ER info sheet, https://www.iscar.com/eCatalog/Ecat/datafileENM/INFO/ER.pdf | Nut torque for the largest bore, "gradually reduced" for smaller shanks; oil the nut thread and collet taper |
| S4 | Leitz Lexicon Ed. 7, ch. 7 Clamping systems, p. 29, https://www.leitz.org/fileadmin/Downloads/Lexicon/EN/Leitz_Lexicon_Edition_7_-_07_Clamping_systems.pdf | ER32 at 75 Nm nut torque: transmittable torque D12 ≈ 80, D16 ≈ 120, D20 ≈ 145 Nm (read from bars, ±10) |
| S5 | CTE, "Avoiding holding penalties", https://ctemag.com/articles/avoiding-holding-penalties/ | ER32 holding torque "50 to 75 ft-lbs" (BIG Kaiser); helix pull-out risk from 50° helix (Sandvik) |
| S6 | Carbide 3D forum, https://community.carbide3d.com/t/er20-collet-nut-tightening-torque-tooling/15797?page=2 | Unit errors in the Rego-Fix sheet; spindle threads damaged by over-tightening |
| S7 | Techniks torque chart, https://www.techniksusa.com/downloads/brochures/Torque_Chart_Allholders.pdf | ER11 20 ft-lb, ER20 67 ft-lb (large-shank maximum) |

## Findings

- Nut torque for a 6 mm shank [S]: ER11 standard nut 24 Nm (S2; Rego-Fix Hi-Q 20 ft-lb = 27 Nm, S1);
  ER11 mini nut 16 Nm (S2); ER20 (1.5-6.9 mm row) 32 Nm (S2; Rego-Fix 25 ft-lb = 34 Nm, S1). The ER20
  figures of 80 Nm / 59 ft-lb / 67 ft-lb are for 7-13 mm shanks: not for a 6 mm shank.
- Holding torque for a 6 mm shank [I]: no published figure. Grip torque scales with the shank radius and
  the radial force (∝ nut torque / thread diameter). S4 slope 6.7-7.4 Nm per mm of shank → 40-44 Nm at
  d = 6 (ER32, 75 Nm nut). ER11 at 24 Nm: 40 × (24/75) × (40/14) ≈ 37 Nm. ER20 at 32 Nm:
  40 × (32/75) × (40/25) ≈ 27 Nm. Even divided by 3 for model error, both stay above 9 Nm.
- Axial pull [S, I]: the only sourced fact is the ≥ 50° helix risk (S5). F_ax = F_t·tan(helix) is
  inferred; `DEFAULT_HELIX_DEG` = 30 is unsourced in the repo. Axial grip ≈ 2·T_grip/d ≈ 9 000 N (ER20).
- Contamination, wear, imperial shank, runout: no numbers, only "clean", "consumable", "inspect,
  replace" (S2, S5); oil the thread and taper only, not the bore or shank (S3).
- Repo [R]: `tool_config.rs:3073` accepts a "6mm shank" name on a 6.35 shank (10 % tolerance); no check
  compares collet bore with shank. The head preset nut is "about 20 mm" (`head.rs:331`): nearer the
  ER11 nut OD (17) than ER20 (26.5), weak evidence for ER11.

## The worked case

- White oak force line [R]: ρ = 761.6 kg/m³, Ks = 0.07683 × 761.6 = 58.5 N/mm², F_edge = 0.006033 ×
  761.6 = 4.60 N/mm (`material/force_line.rs`). The 0.18-0.19 mm chip is outside `CURTI_CHIP_RANGE_MM`
  (0.04-0.10): extrapolated.
- Spindle [R]: `VfdConstantTorque` 1.5 kW at 24 000 rpm; at 10 522 rpm the limit is 0.658 kW; max torque
  = 1500 / 2513 rad/s = 0.597 Nm. K_r = 0 in the model (`engagement.rs:345`), so torque = r × the
  tangential edge sum.
- Front rough (ae 17.8, r 9, ap 4.17, Z 2, fz 0.18): ψ = 2.93 rad; mean force = (4.17·2/2π) ×
  (58.5·0.18·1.978 + 4.60·2.93) = 45.5 N; mean torque 0.41 Nm; power 451 W = 68.6 % of 658 W (the repo
  shows 68 %). Peak force ≈ ap(Ks·fz + F_edge) = 63 N (65.5 N at fz 0.19) → peak torque 0.57-0.59 Nm.
- Back rough (ae 10.8): same peak 0.57 Nm; mean 0.25 Nm, 41.5 % power (repo 44 %).
- Verdict: 0.59 Nm against 27-37 Nm (ratio 0.016-0.022): no slip predicted at catalogue nut torque.

## Proposed metric (advisory, never gating)

- Per sample: T_peak = r_eng × max over rotation of (Ks·fz·shear_len + F_edge·edge_len) (`EdgeSample`
  holds `shear_len` and `edge_len`); F_ax = (T_peak/r)·tan(helix); utilisation
  U = √((T_peak/(d_s/2))² + F_ax²) / (2·T_grip/d_s).
- Plan-level shortcut: if T_grip > spindle max torque (P_rated/ω_rated), the steady cut cannot slip.
- New inputs: machine `collet { system: ER11|ER16|ER20|ER25|ER32, nut: Standard|Mini|Hex,
  nut_torque_nm }`; tool `collet_bore_mm` against `shank_diameter`, flute hand. T_grip has no sourced
  constant: Unsourced, advisory; put the S4 slope in a sourced-constant row with the chart path.
- Plug-in: `CutLoad::peak_torque_nm`, `EdgeForce::peak_tangential_n`; `LimitId::ColletGrip` (cells in
  `limits::scope`, `feeds::planned::planned_limit_of`, `tool_load::groups::gate_of`); gate
  `tool_load/collet.rs`; an Unsourced `BoundSource` so `Basis::gates_export` is false; the spec beside
  the spindle power fields (`machine/mod.rs:31`). Run book: print the nut torque for the collet and
  shank (S2) and flag a bore that does not match the shank.
- Tests: mean torque × ω = `sample_power_kw`; peak tangential ≥ `peak_resultant_n`; pin D18 Z2 ap 4.17
  ae 17.8 fz 0.18 white oak → T_peak 0.567 Nm ±2 %; with the event-bounded T_grip the 18 mm ops exceed
  and the 6 mm ops do not.

## Immediate advice

- Torque the nut with a wrench, 6 mm shank: ER11 standard 24 Nm, ER11 mini 16 Nm, ER20 32 Nm. Never
  more than +25 % (S1); over-torque damages spindle threads (S6). Do not use the 80 Nm ER20 figure.
- Clean the collet bore, shank, spindle taper and nut; keep bore and shank dry. Snap the collet into the
  nut before threading it on. Check the collet is marked 6 mm, not 1/4" (6.35); replace a worn collet.
- The 18 mm cutter on a 6 mm shank: torque is not the problem with a tight nut; the spindle is (the cut
  needs about 100 % of the 0.6 Nm peak at 10.5 k rpm). Shank bending at 25 mm stick-out ≈ 75 MPa [I].
- If slip persists, lower peak torque ≈ ap·r·(Ks·fz + F_edge): first the axial depth, then the chip
  (raise rpm at the same feed); width lowers the peak only below ae = r. Do not lower the rpm at the
  same feed: that raises the chip and the torque.
