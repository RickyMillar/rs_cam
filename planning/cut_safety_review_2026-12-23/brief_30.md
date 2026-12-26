# Brief: rows 29 and 30 together (wall dots and wall skin)

One implementer. Start only when the lead says that row 29d is committed. No commit by the agent.

## Read
- `design_30_wall_skin.md`, all, with the lead rulings (section 13). It is the design.
- `design_29_wall_dots.md`, `brief_29.md`, `fix_29_report.md` (all sections), `fix_29d_report.md`.
- Machine rules: `brief_16k_22.md`, section "Machine rules".

## Steps
1. Put `29c.patch` (`~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/29/`) on top of the commit of 29d, with its test file.
   `find_entry_point` then reads `ToolCentreRegion::stands` and `LATTICE_EPS_MM`: keep one owner, delete the helper that 29d needed on HEAD.
   Run `--lib adaptive`, the sentries `g_adaptwalldots` and `g_adaptentrywall`. Save `29_on_d.patch`.
2. Do edits 1 to 4 of `design_30_wall_skin.md` section 3, in that order, with the gate of each. Save `2930.patch`.
3. Measure first, before the long gates: retracts, time, skin and wood of the three gate programs, the five jobs and `k10`, `k95`.
   Columns: HEAD (`cli_r22`), 29c (`cli_29c`), new.
4. Then: the 81 places (8 mm), the 134 + 30 places (4 mm), the seven shapes of `design30/gen.py` with four tools, the islands, the rest job,
   the slot job, the Geodesic jobs, the 22 gate programs. Check each: rapids in wood, cut past a wall or an island, cut below the floor,
   wood over the floor, peak width, time.
5. The sentry `g_adaptwallskin`, U1 to U6, the six injections, clippy `--all-targets`, the format check.
6. Reds on row 29 that must be explained on this tree: `g_coredescent` (2, must be green), `a_rough_takes_one_pass_per_layer`,
   `adaptive3d_emission_byte_parity` (two Geodesic counts), the values of the two Geodesic pins.

## Open questions of row 29 that this stage answers with a measurement
- Places 10.9 and -8.0 (4 mm): is the wood back at HEAD or less?
- Place -0.9: the strip on the two LOW walls. The design now covers it (section 7.1: the first column is 1 ulp outside the low wall). Confirm it.
- Islands with slot lines (+4m19s) and `k95` (+51 s): the cause, with a trace of the added cycles.

## Fixed places from row 29d
- 18 mm centre-cutting bit, corner (106.2, 19.6), 85.4 x 67.8 mm, stepover 7.2: step D leaves a strip of about 13 mm2 at the LOW Y wall,
  X 20 to 30, and no warning names it. It must go.
- The 56 (6 mm), 17 (18 mm centre-cutting) and 2 (18 mm core) fault places of `fix_29d_report.md` section 5: no more wood than HEAD in the sum,
  and the 7 places that step D made slower are not slower than HEAD, or ruling 8 of the design holds.
- `path.rs` `mop_patch_start` keeps the truncated read until `29c.patch` is on the tree. Confirm that it is gone.

## Stop rules
Those of design 30, section 5, and:
- a gate program or one of the five jobs slower than HEAD; for a small pocket see ruling 8 of the design;
- a stand or a cut past a wall by more than HEAD has;
- more wood than HEAD at any place, pocket or shape, by more than 0.1 mm2;
- a changed test limit.

Report: `fix_30_report.md`, in Simplified Technical English, with what you did not run. The lead runs the long lists.

## Handover from fix-29
Root of the paths: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/29/`.
- `29c.patch` and `tree_29c/` are older than step D. Step D already has `LATTICE_EPS_MM`, `stands` and the `region` parameter of
  `find_entry_point`, so expect conflicts there.
- The 29c tree had its own plunges past a wall (4 mm bit: 3.2 and 52.9). Run `g_adaptentrywall` on the joined tree, and measure those two places.
- The strip at (106.2, 19.6): total wood 141.18 mm2 on the old HEAD, 155.59 with step D, 107.97 with 29c. Look at the strip itself, not only at the total.
- The 7 slower places: `d/cmpv_3_cut/L.json` (6 mm) and `d/cmpv_9_cut/L.json` (18 mm).
- The lead's random pockets: `../../../chk29d/my.py N SEED` (copy it; it writes its jobs in the current folder).
