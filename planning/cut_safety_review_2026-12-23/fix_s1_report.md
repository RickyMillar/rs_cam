# Stage S1: the core ramp (rows 16e and 16c, G-COREDESCENT)

Base: `3fc9d3436` (row 10a), CLI `cli_10a`. The tree is not committed. The
scratch files are in `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/s1/`
(named `s1/` here). The new CLI is `s1/cli_s1`. It was built before one format
edit in `mod.rs`; the code is equal.

## Result

- From pass 2 on, the ramp of a core tool starts at the wood. The own jobs with
  ramps save 0.95 to 8.4 s in 2 passes and 7.9 to 50.7 s in 4 passes. The
  largest values are paths that a boundary cuts into pieces.
- Each operation now holds the dwell rule. Pocket 60x60, one pass: the core
  contact goes from 1.40 mm to 0.97 mm (my replay) and the finding goes away.
- No new contact of the core or of a rapid. No straight feed before a ramp
  meets wood.
- All 22 gate programs (rivmap100 and wanaka included) and all 163 board
  programs are equal to the base.
- **A stop rule fires: two jobs with more than one pass get slower**, by 0.95 s
  and 0.10 s. See "Seconds". I made no repair. The lead decides.
- **Two one-pass Pockets are over 0.30 s**: 0.50 s and 0.45 s.

## What I built

All paths are under `crates/rs_cam_core/`.

1. `src/dressup/mod.rs`: the field `EntrySafety::core_contact_top` and the
   function `OwnStockReplay::core_contact_top`. It reads the wood along the
   entry path, each 0.5 mm (`FOLD_ARC_SPACING_MM`). `apply_entry_at` gives it
   the run of the ramp, the entry column of a plunge, or one helix turn.
2. `src/dressup/entry_descent.rs`: `rapid_to_entry_top` uses that read for a
   core tool. `emit_ramp` applies the dwell check for each core tool.
   `RampFold::holds_core_dwell` is deleted. `helix_path` is new.
3. `src/adaptive3d/path.rs`: the field is `None` (row 16i).
4. The sentry `tests/a_core_tool_goes_down_only_beside_its_core_g_coredescent.rs`
   has six new tests. Two other test files, `src/dressup/tests.rs` and
   `dressup_apply.rs` have only the new field.

Break: the public struct `EntrySafety` has a new field. Only `rs_cam_core` uses it.

## Differences from the design

- **The read skips cells at the tool rim.** The design reads the full tool disc.
  The stamp gives a cell on the rim a mean of floor and wall. The full disc then
  read wood along each groove: a ramp to Z -6 started at -2.477, and at -1.469
  with a tab. The read now takes only cells that are whole inside the disc. The
  core disc keeps the conservative read. Limit: wood that enters the rim by less
  than 0.71 cell is not read. The blades meet such wood, not the core. In 382
  replayed programs, 71 of them random with a remaining stock (cell 0.4 or
  1.0 mm), no straight feed before a ramp met wood.
- **The start never goes up.** The new read is limited by the old one
  (`stock_top` at the entry column).
- **The dwell check uses the highest wood along the run**, not the wood at the
  entry column.
- **An op with a surface probe keeps `None`.** Its descent follows the surface.
- **A helix gains nothing.** In my 9 helix jobs the base already starts pass 2
  at the wood (Z -1.917 for a floor at -3). The programs are equal.
- I did not call the advisor. My tool list does not hold it.

## Injections

I restored each file and checked it with `cmp`. After the last injection I
edited only the format of one line.

| Injection | Red tests | First message |
|---|---|---|
| 1. `core_contact_top` gives `None` | S1a, S1b (boundary, tabs, tab in the run) | the ramp to Z -6 starts at Z 0.5 |
| 2. no core read, and a full disc stamp | S1b, kept plunge | the post stands to Z -2 or more, and the feed stops at Z -2.5 |
| 3. entry column only | S1b, tab in the run | the tab stands to Z -1, and the ramp starts at Z -5.5 |
| 4. `fold_at` directly for a core | S1c, S1a, S1b, `a_trace_ramps_along_its_line` | pocket: 1 moves press the core into wood |

- Injection 4 left S1c green at first: my Pocket had the default stepover. S1c
  now uses the stepover of the design (8 mm), and it is red.
- The boundary test asserts that the unclipped path goes past the boundary and
  that the clipped path ends on it (0.01 mm).
- The tab for injection 3 comes from an earlier op. The own tabs do not stand in
  a run, because the run stops where the path lifts.

## Own replay, before and after

`s1/replay.py` is an exact swept replay (cell 0.15 mm, 0.2 mm for the random
jobs). It is not the stamp of the app. Tables: `s1/logs/own.txt`, `shapes.txt`,
`fuzz.txt`.

| Set | Jobs | New core contact | New rapid contact | Wood above a ramp start | Removed wood |
|---|---|---|---|---|---|
| 12 shapes, 1 to 4 passes, tabs, boundary, remaining stock, helix | 117 | see below | 0 | 0 (was 0.642 mm on 3 clipped Traces) | equal |
| shape lists of the designer, 3 mm and 9 mm deep | 194 | 0 | 0 | 0 | equal |
| random, two ops, the second on remaining stock | 71 | 0 | 0 | 0 | equal |

- Equal wood means less than 5 mm3 of change (random jobs: 5 mm3 or 0.05 %).
- `tabs_sq60_inside` with 3 and 4 passes goes from 0.86 to 1.01 mm (1.018 at a
  0.05 mm cell). This is inside the tolerance of the app (0.02 mm), and the app
  gives no finding.
- In the first set, 11 base programs have a core warning, and no new program has.
- 2 jobs of the second set and 49 of 120 random jobs gave no measurement: no
  cut fits the shape, or the 2.0 mm resolution is refused. They do not count.

## Shapes that still press the core over the limit (row 16h and 16j)

No value is higher than in the base. I did not repair them.

| Shape | Contact, one pass (mm) | App warning |
|---|---|---|
| zigzag, Trace and Profile On | 1.29 | yes |
| `ushort` | 1.12 | yes |
| `corner_short` | 1.10 | no |
| 9x4 rectangle | 1.04 | no |
| 8 mm circle | 1.01 | only with 3 passes, Profile On |
| kept plunge: lines of 5 and 7 mm, 6 mm circle; Profile inside a 20 mm or 26 mm circle, a 20 mm square and the star; Pocket in a 26 mm circle | 3.00 | yes |
| Pocket in a 40 mm circle, inner ring | 3.00 | yes |

With 3 passes, most of the kept plunges read 4.00 mm, before and after.
The random jobs hold 24 programs over 1.05 mm (32 in the base). The
highest is 4.00 mm. I did not examine the cause of each.

## Seconds

One CLI (`cli_16c`) timed both sides. Each program ran 20 times in one file, so
the step is 0.05 s.

Slower with more than one pass, 2 of 267 jobs:

- **Profile On, 8 mm circle, 3 passes: 25.65 to 26.60 s.** The ring is as wide
  as the core, so a needle at its centre stands to the stock top. Each pass must
  start there, and 16e saves nothing. The dwell check makes each ramp 9 to 16 mm
  longer. The base Trace of this ring has that length too. The contact stays at
  1.01 mm, and the warning stays.
- **Random job 69, two Profiles outside on remaining stock: 40.35 to 40.45 s.**
  The contact goes from 1.10 to 0.71 mm, and two warnings go away.

One pass: 17 of 97 designer shapes and 1 of 18 own jobs are slower by 0.05 s or more.

| Job | Added | Contact |
|---|---|---|
| zigzag, Profile On | 0.60 s | 1.35 to 1.29 mm |
| **Pocket 40x40** | **0.50 s** (one entry) | 1.28 to 0.95 mm |
| **Pocket 64x64** | **0.45 s** (two entries) | 1.36 to 0.83 mm |
| each other job | 0.05 to 0.30 s | |

## Tests

Changed expected values: none. No golden file changed.

| Run | Result |
|---|---|
| sentry `g_coredescent` | 23 passed; 0 failed |
| `one_entry_rule_two_emitters_p29_8` | 6 passed; 0 failed |
| `g_boardrapid` | 11 passed; 1 failed (`triage.md`, "Added 2026-12-26") |
| `g_wanaka_drill_ramp` | 5 passed; 0 failed |
| `d55` | 0 passed; 1 failed (`triage.md`) |
| `k4`, two files | 2 passed and 1 passed; 0 failed |
| `k5_centrecut` | 8 passed; 0 failed |
| `g_simcore` (2), `g_centrecut`, `p22_0c6`, `p22_0c` (2), `q8` | all passed |
| `g_opgolden` | 1 passed; 1 failed; the 173 changes are equal to those of the row 16c run |
| core `--lib` | 3051 passed; 8 failed; 15 ignored (the 8 known reds) |
| viz `--lib` | 778 passed; 0 failed; 3 ignored |
| mcp, cli | all passed |
| clippy, workspace, three features | no warning |
| `rustfmt --check`, 8 files | clean |

## Not checked

- The viz integration tests and the other core integration tests.
- A coarse remaining stock above a 1.0 mm cell.
- A Pocket, Profile or Trace with a core bit in a real job: the gate and board
  programs hold none that changes.
- A program on the machine.

## Open points for the lead

1. The two slower jobs with more than one pass: accept them or not.
2. The Pocket entries of 0.45 and 0.50 s: accept them or not.

## Lead rulings, 2026-12-26

1. Accepted: the two slower jobs with more than one pass. Job 69 gets 0.10 s and its contact falls from 1.10 to 0.71 mm. The
   8 mm circle gets 0.95 s with no benefit. It is one rare shape, and row 16h (S3) owns it.
2. Accepted: Pocket 40x40 (+0.50 s) and 64x64 (+0.45 s). They are over the 0.30 s of the first estimate and below the
   0.60 s that the operator accepted. The core contact goes under the limit. The operator is told.
3. Accepted: the read skips the cells that the rim crosses. The blades cut there, and the approach is a feed move.
4. Lead repeat, `~/.cache/rs_cam_lead_scratch_2026-12/chks1/`: 40 Pocket and Profile programs and 15 Trace programs. Equal
   wood, no rapid contact, no new core contact (two tab cases go from 1.18 to 0). One pass is equal; Profile with 4 passes
   goes from about 73 to 53 s.
