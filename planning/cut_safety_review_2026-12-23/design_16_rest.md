# Design: the open rows of the core bit (16d, 16e, 16g, 16h)

Marks: [C] read in the code, [M] measured, [I] inferred. The measurements are
in `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/design16rest/` (below: `D/`),
made with `cli_16c`. The bit is 18 mm, core diameter 8 mm (`c` = 4), blade
protrusion `p` = 1 mm, white oak. Row 16c is in the working tree, not committed.
Sites have function names and no line numbers.

## 1. Recommendation

1. **S1 = 16e, and the dwell check for all operations.** A second pass starts
   its ramp at the wood that stands. It saves 1.4 to 1.75 s at 2 passes and 8.6
   to 10.5 s at 4 passes [M]. The dwell check (16c) becomes unconditional.
2. **S2 = 16g part A.** A later plan of 2D Adaptive retracts 30 mm to move 0.6 to
   3 mm. A short link at depth replaces the retract: about 5.3 s for each one.
3. **S3 = 16h.** The search of the dwell check stops too early. A bound from the
   path itself repairs 5 small shapes, for about 0.1 to 1.2 s on these only.
4. **S4 = 16g part B.** An entry in a narrow arm opens along the arm, so that it
   can ramp. This stage has an unproved step; it starts with a diagnosis.
5. **S5 = 16d.** It nearly does not pay: the pitch matters at one hole size of
   those measured. Do the clamp and the warning together, last, or close the row.

**Shared cause.** Rows 16e, 16h, 16c and the ramp of 16g have one cause: the entry
step tests a substitute (length, extent, conservative top) and not the finished
descent. `CoreZone` can test the finished descent. S1 and S3 make that test the
one owner. The plunges of 16g come from the planner, and 16d from the Bore
generator. These two do not share the cause.

## 2. The decided design

### S1. `dressup/mod.rs`, `dressup/entry_descent.rs`

**Cause of 16e** [C]: `rapid_to_entry_top` sets `contact_top` to `None` for a tool
with a core. It then uses `stock_top`, the conservative read over the whole tool
disc. A cell at the edge of the groove holds the top of the stock in that read.

- New field `EntrySafety::core_contact_top: Option<f64>`: the highest wood that
  the straight approach and the ramp of a core tool can meet.
- `rapid_to_entry_top` uses `core_contact_top` when `safety.core` is `Some`, and
  `contact_top` when it is `None`. With `None` in the field it uses `stock_top`,
  as now. The rapid floor does not change.
- New method `OwnStockReplay::core_contact_top(&self, core, path, reach)`. For
  each point of `path` (0.5 mm spacing) it takes the higher of:
  - `max_top_z_in_disc` over the tool disc;
  - `max_conservative_top_z_in_disc` over the CORE disc. This part answers the
    code comment: a sliver under the core stays visible.
  The result is the maximum over `path`. One point with no read gives `None`.
- `apply_entry_at` is the one caller. `path` is: for a ramp, the entry column and
  the run from `collect_following_cut`; for a helix, the entry column and the
  helix circle; for a plunge, the entry column. Read after the style is known.
- Adaptive3d leaves the field `None` in `EntryFrame::safety`. It already computes
  a `contact_top` for a core tool, and the emitter ignores it [C]. Do not make
  it active here: the operator's 3D Rough programs would move.
- Delete `RampFold::holds_core_dwell`. `emit_ramp` calls
  `fold_that_holds_the_dwell` for each fold with a core.

**What proves that the wood is gone** (the start is lower only on a stock read):

| Risk | Proof |
|---|---|
| Order of passes | The replay stamps the moves that are emitted before this entry. `rapid_order_barriered` runs before the entry step. The unbarriered order runs only with no barrier [C] |
| Tabs | The generator writes tabs, so the replay holds them. The follow run stops at a lift [C]; 3 tab cases read correctly [M] |
| Kept plunge | The replay keeps the wood under the core. The read gives -2.0 where the last floor is -3.0 [M] |
| Remaining stock | `prior_stock` seeds the replay. Fresh stock starts as the full prism [C] |
| Arcs | The replay does not stamp them, so the read is too high: the safe side [C] |
| Boundary clip | The clip comes after the entry step. It removes the same XY at each level, and `enter_clip_reentries` replays the clipped path [C]. **Not measured**: my two boundary cases did not clip. The sentry must hold one |
| A wrong read | The ramp holds the dwell rule at any wood height. Only the straight `EntryApproach` feed is at risk. `safety.non_centre_cutting_descent` still judges the program |

### S2. `adaptive/mod.rs`, `adaptive/path.rs`

**Cause** [C]: each later plan in `adaptive_toolpath_with_helix_fallback` starts
with no last position, and the pass-load rule refuses a short link through a
sliver because it reads the width of the sliver. Both give `Rapid`.

- New function `path::join_near_entries(polygon, params, segments, first_later)`.
  `adaptive_toolpath_with_helix_fallback` calls it one time, before `emit_planned`.
- It changes `Rapid(p)` to `Link(p)` when all of these are true:
  - the segment is in a later plan (index at or after `first_later`);
  - the last cutter position is at most 2 planner cells away (3 mm for this bit);
  - the region contains the line (`LinkLoad::legal_step`).
- Why the load is permitted [I]: `plunge_departure_exempt` already exempts the
  first steps out of a plunge hole, up to one tool radius. The link cuts wood of
  that same zone. The lead must confirm this rule (question 1).
- The first plan does not change: its entry stamps a helix hole wider than a link.

### S3. `dressup/entry_descent.rs`

**Cause** [C]: `fold_that_holds_the_dwell` looks only one core diameter further.

- Replace that limit. Build the ring of the endless fold: the run out and back,
  sampled at `FOLD_ARC_SPACING_MM`. Take `CoreZone::max_dwell_mm(ring)`.
- Upper bound of the half walk: `depth in wood x dwell / (2 p)`, plus one core
  diameter. The search still stops at the first fold with no excess.
- `None` from `max_dwell_mm` (the run fits in the core) keeps the present path.
- Do not use `max_ring_slope` as a second rule. It is `p / max_dwell_mm` [C].

### S4. `adaptive/opening.rs`, `adaptive/path.rs`

**What is known.** In each of keyhole, two pockets and bell, exactly one plunge
puts the core in wood when it goes down; the other 13 plunges of the 5 shapes meet
no wood under the core [M]. In keyhole and two pockets that entry has no cut
after it [M]. The arm is 20 mm wide for an 18 mm bit, so each step is a full slot.
**Not known**: why the direction search takes no step there, since the departure
has no load ceiling [C].

- Step 0 (no product change): trace the keyhole. Read `departure_steps`, the exit
  reason and the source of `Rapid(69, 49.5)`. Report before step 1.
- Step 1: `opening::core_entry_chord(region, p, min_len) -> Option<(P2, P2)>`: the
  longest straight line in the tool-centre region through `p`. The minimum is the
  core diameter. A later plan that enters over wood with no helix room emits
  `Rapid(a)`, `Cut([a, b])` and stamps it. The shared ramp then folds on it.
- The ramp, and not a full-depth pass, cuts the slot: at most 1 mm down for each
  8 mm. This is why the full width is permitted.
- No chord: the plunge and its warning stay (the 20 mm pocket: room 2 mm).

### S5. `compute/execute/bore.rs`

- Clamp the pitch in `generate_bore` with `CoreZone::max_helix_pitch_mm(rough
  radius, STEPS_PER_TURN)`. No new rule.
- Rough radius under `c` (hole under 26 mm): a post stands at any pitch. Record
  `Produced::non_centre_cutting_refusal` with the deepest hole. It is a warning;
  the operation still generates.

## 3. Edit list

| Step | Edit | Gate |
|---|---|---|
| 1 | S1: field, method, `apply_entry_at`, `rapid_to_entry_top` | sentry `g_coredescent`, `one_entry_rule_two_emitters_p29_8`, `g_boardrapid`, `g_wanaka_drill_ramp`, `d55`, core `--lib dressup` |
| 2 | S1: delete `holds_core_dwell` and its text in the sentry | the same, and `k4`, `k5_centrecut`; viz `--lib`, mcp |
| 3 | Lead: 3D Rough wanaka program before and after | byte-identical |
| 4 | S2: `join_near_entries` | core `--lib adaptive`, `g_coredescent`; wood and seconds of the 5 shapes |
| 5 | S3: the bound | `g_coredescent`; seconds of the 12 shapes of `D/need.py` |
| 6 | S4 step 0, report, then step 1 | as step 4 |
| 7 | S5 | Bore tests, `g_coredescent` |

Commit S1 as one stage: 16e pays for the dwell check.

## 4. Sentry and injections

Extend `tests/a_core_tool_goes_down_only_beside_its_core_g_coredescent.rs`:

- S1a: Profile, Pocket and Trace, 3 passes: each ramp of pass 2 and 3 starts at
  most `entry_clearance_mm` above the last floor. Core contact 0.
- S1b: the same with tabs, with a boundary that really cuts the path (assert that
  the path is clipped), and after a kept plunge (start above the core post).
- S1c: Pocket 60x60, one pass: no core finding (1.57 mm now [M]).
- S2: two pockets: no retract between points at most 3 mm apart; the wood that is
  removed is not less than before.
- S3: `corner_short`, `zigzag`, `ushort`, 9x4 rectangle, 8 mm circle: no finding.
- S4: keyhole: no entry plunge over wood; the arm is cut.
- S5: 26 mm hole at pitch 3 has no finding; 20 mm hole has one warning.

Injections that must go red:

| Injection | Red |
|---|---|
| `core_contact_top` returns `None` | S1a |
| Drop the core-disc read, and stamp a kept plunge as a full disc | S1b |
| Read the entry column only, with a tab in the run | S1b (give the tab case a tab inside the ramp run) |
| `emit_ramp` calls `fold_at` directly for a core | S1c |
| `join_near_entries` returns with no change | S2 |
| Put back the limit of one core diameter | S3 |
| Remove the pitch clamp | S5 |

Tests that go red and are correct to change: those that pin a start at the stock
top for a core tool in pass 2 or later. List each one for the lead.

## 5. Stop rules

- An Adaptive3d program moves in any stage: stop.
- A program of a tool that cuts at its centre moves: stop.
- Any new `safety.non_centre_cutting_descent`, or a rapid that touches wood: stop.
- S1: a job with 2 or more passes gets slower: stop.
- S2 or S4: a shape loses wood removal, or gets slower: stop.
- S3: a shape outside the list gets slower by more than 0.05 s: stop.
- S4 step 0 shows a cause other than the full slot: stop and report.

## Evidence (for the lead)

### 16e [M] `D/e16.py`, `D/emu.py`

Seconds now and saved. The emulation keeps the rapid floor and moves only the
straight feed. Core contact, rapid contact and removed wood do not change.

| Case | 6 mm, 2 passes | saved | 12 mm, 4 passes | saved |
|---|---|---|---|---|
| Pocket 60x60 | 54.75 | 1.45 (3 %) | 119.85 | 8.80 (7 %) |
| Profile outside | 25.45 | 1.40 (6 %) | 58.25 | 8.60 (15 %) |
| Profile inside | 20.90 | 1.45 (7 %) | 49.35 | 9.00 (18 %) |
| Trace 60x60 | 23.85 | 1.55 | 54.85 | 8.80 (16 %) |
| Trace 12 mm line | 15.65 | 1.75 (11 %) | 39.65 | 10.45 (26 %) |
| 2D Adaptive | | 0 | | 0 |

The saving is about 1.5 s for each 3 mm of air above the pass, not a flat 3.3 s.
A tool that cuts at its centre already starts at the lower Z in the same code.

The proposed read on real programs, 9 mm deep, 3 passes (`D/rd.py`): 0.0, -3.0,
-6.0 for a plain profile, 3 tab cases, a square Trace, two crossed lines and a
Pocket. Today the read is 0.0 at each pass, but the inner rings of a Pocket
already read -3.0 and -6.0. The lower start is thus in shipped programs now.

### `holds_core_dwell` for Profile and Pocket: yes [M] `D/h.py`, `D/p.py`

- Without it, one-pass pockets press the core 1.37 to 1.57 mm (limit 1.00), and
  12 of 30 Profile On shapes 1.03 to 2.80 mm. The cause is a stub leg of the fold.
- With it: 0, except the shapes of S3.
- Cost: 0.05 to 0.30 s for each entry on 12 of 30 shapes (zigzag 0.60), else 0.
  A one-pass job with a stub leg gets this much slower; 16e does not pay there.
- Not measured: Profile inside and outside on small shapes (the script stopped).

### 16h [M] `D/need.py`

Contact with the dwell check on: 8 mm circle 1.11, `corner_short` 1.10, zigzag
1.43, `ushort` 1.13, 9x4 rectangle 1.05 mm. Circles of 8.2 to 9.5 mm are already
repaired by 16c. Walk needed for 3.5 mm down: 76 to 116 mm at 36 mm/s. The 0.1 to
1.2 s in section 1 is calculated from these lengths, not from a program.
A shape with an extent under 8 mm cannot hold the rule: plunge and warning.

### 16g [M] `D/side.py`, `D/keep.py`, `D/drop.py`, `D/g.out`; one level, 10 mm deep

| Shape | s now | Plunge runs (core in wood) | s with no plunge runs | Entries at most 3 mm from the last cut |
|---|---|---|---|---|
| Keyhole | 94.05 | 5 (1) | 67.00 | 2 |
| Two pockets | 54.20 | 7 (1) | 18.55 | 6 |
| Bell | 139.40 | 2 (1) | 126.45 | 3 |
| Arm 7 mm | 89.75 | 1 (0) | 84.20 | 4 |
| Strip 24 mm | 46.35 | 1 (0) | 41.20 | 1 |

- One plunge run costs about 5.3 s. "No plunge runs" removes less wood in
  keyhole and two pockets, so it is a limit and not a goal.
- S2 estimate [I]: entries x 5.3 s. Two pockets about 32 s, arm 7 mm about 21 s,
  bell 16 s, keyhole 11 s, strip 5 s. No planned program was run.
- This answers "look at the count of entries": 4 of the 6 later entries of the
  7 mm arm stand 1.5 to 2.2 mm from the end of the last cut.
- In keyhole, the same wood goes without the plunge at X69 Y49.5 (21371 against
  21370 mm3, 5.3 s less), but the next plunge then presses the core 10 mm. A
  filter that only drops the entry is thus not a repair.
- Strip (51 contacts, 5.19 mm) and bell (49 contacts, 3.11 mm) press the core
  with no plunge. A ramp or a helix does it. S1 may repair them [I]; measure it.
- **Rejected: a side entry from cleared wood.** I planned it first. For each of
  the 3 real plunges the nearest cleared stand is 20 to 24 mm away and the link
  cuts 100 % of the diameter at full depth. The pass load refuses it.

### 16d [M] `D/b.py`, 9 mm deep

| Hole | Result |
|---|---|
| 20, 22, 24 mm | contact 9.00 mm at each pitch: a post stands, the pitch has no effect |
| 26 mm | clean at pitch 1 (10.10 s) and 2 (7.65 s); 1.24 mm at pitch 3 (7.10 s) |
| 27 to 34 mm | clean at pitch 1, 2 and 3 |

The clamp costs 0.55 s at 26 mm and pitch 3. The simulation already warns in each
bad case. Only a warning at generation is new.

### New findings, not in a stage

- Pocket, 40 mm circle: the inner ring has a radius of 3 mm, under `c`. Contact
  3.00 mm, 6.00 mm in two passes, with a warning. No ramp repairs it.
- A closed ring that ramps in one direction may use slope 1/8 and not 1/16. It
  saves about 0.9 s for each ring entry [I]. Propose it as its own row.
- Adaptive3d can take the read of S1 later, with a wanaka measurement.

### Questions

1. S2: may a link of at most 3 mm at depth ignore the pass load, as the first
   steps out of a plunge hole do? S2 depends on it.
2. S1: may a one-pass Pocket or Profile get 0.05 to 0.30 s slower to keep the core
   out of wood? The user condition permits time only for useful cutting.
3. S5: do it, or close row 16d with the simulation warning as the guard?
4. Is a 3D Rough row for the read of S1 wanted?

## Lead rulings, 2026-12-26

1. S2: yes, on a condition. A replay must show that no link takes a wider or deeper cut than the first steps out of a
   plunge hole, which the same code permits today. If one does, that link stays a retract.
2. S1: the operator decides the 0.05 to 0.30 s for an entry in one pass. The 16e part of S1 does not wait for it.
3. S5: no clamp. Row 16d becomes a warning at generation only (0 s), with the next stage that touches the Bore.
4. 3D Rough: a separate row, 16i. It is measured on the wanaka programs first.
5. Order: S1 after row 10a, then S2, S3, and step 0 of S4.
