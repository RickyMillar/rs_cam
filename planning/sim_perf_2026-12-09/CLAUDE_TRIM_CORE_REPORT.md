# Trim of eight core folder files to 4,000 characters (2026-12-10, HEAD d5ace9489)

## What I did

- I trimmed eight folder files of `crates/rs_cam_core/src/` to 4,000 characters or fewer (`wc -m`).
- For each folder I wrote `planning/folder_notes/rs_cam_core__<folder>.md`. It holds the full original text of the folder file, unchanged, under one heading for each original section ("Introduction", "Files", "Invariants", "Sentries", "Traps", and so on, each marked "full text at d5ace9489"). Thus nothing is lost: the dated history, the phase tags, the reasons, the measurements and the full sentry lists are all there.
- Each folder file ends with the line "History and reasons: `planning/folder_notes/<name>.md`."
- The originals are also in `~/.cache/rs_cam_simperf/claude_trim/<folder>.CLAUDE.md`.

## Sizes

| File | Characters before | After |
|---|---|---|
| `crates/rs_cam_core/src/feeds/CLAUDE.md` | 28414 | 3997 |
| `crates/rs_cam_core/src/adaptive3d/CLAUDE.md` | 17003 | 3792 |
| `crates/rs_cam_core/src/limits/CLAUDE.md` | 16021 | 3980 |
| `crates/rs_cam_core/src/session/CLAUDE.md` | 14186 | 3986 |
| `crates/rs_cam_core/src/dressup/CLAUDE.md` | 13918 | 3936 |
| `crates/rs_cam_core/src/compute/CLAUDE.md` | 13789 | 3919 |
| `crates/rs_cam_core/src/tool_load/CLAUDE.md` | 12978 | 3782 |
| `crates/rs_cam_core/src/selection/CLAUDE.md` | 9915 | 3814 |

(The brief gave byte sizes; the table gives `wc -m` characters.)

## What each trimmed file keeps

- The file map: every `.rs` file and subfolder file stays named (brace groups such as `calculator/{speed,chip,cut,feed,power,close}.rs` and `alignment_pins/{keying,placement,walls,pattern,hole_sources,setup_notes}.rs`).
- Each "THE"/"ONE" owner rule, each "never" rule and each SAFETY rule, in short form, with its identifiers unchanged.
- The traps sections, in short form.
- The sentry command form and a short list of the main sentries.

## Where the trim differs from the brief (decision for the lead)

- **Sentry lists.** Rule 2 says to keep the sentry commands. The full lists do not fit: the feeds list alone has about 100 test names (about 6,000 characters). Each folder file keeps the command form and 7 to 12 main sentries (the guard scans, the "one door" sentries, the goldens), then "Full list: history file." The full lists are in the "Sentries" section of each history file. If the lead wants every sentry name in the folder file, feeds, session, compute and selection go over the limit again (feeds to about 10,000).
- **Short forms of invariants.** The detail of each rule (sub-cases, worked examples, numbers, rulings, phase tags) is in the history file. The folder file gives the rule and its owner identifier. An editor who changes the owner must read the history file section.

## Live rules that I could not fit

None, for the rule itself. All eight files reach the target. The detail that the short form leaves out is in the history files, for example:

- `feeds/`: the full Step 5 lift detail (P23a, P23d), the P29-9 depth cases (`BodyDepth::AtLeast`, `EarlierLeave`), the P13c/P29-4/P29-5 force-budget detail, the `ConstantChip` RPM limit list, the lookup band rules (P16, P18, P23c, P24a).
- `adaptive3d/`: the full P41 to P46 wall pass, region contour and strip pass rules (`wall_point_ships`, `hold_shipped_chords`, `StripTops` lowering, `unleave_cut_pieces`, `PlaceWhy::LineMargin`).
- `limits/`: the `row.rs` face and tone detail (10e, 10f, 10g, 10z), the open items.
- `session/`: the feed-modulation switch detail (P31 to P35), the load and heights detail.
- `dressup/`: the G-CENTRECUT core rules, the P20g/P18 modulator detail, the P32 cap-only rule.

## Stale claims removed

None. I removed no claim as stale; every original line is in the history file.

One correction of form: the original feeds file named `no_project_is_not_a_product_door_p29_9` as a "scan" beside core text. `rg` shows it is a test function in `crates/rs_cam_viz/tests/the_gui_reads_the_session_suggest_door_p29_9.rs`, not a core `--test` binary. The trimmed file calls it a "viz scan" and does not put it in the core `--test` list.

## Check script result

The script `/tmp/claude-1001/s/707812270604/scratchpad/check_trim.py ORIGINAL TRIMMED HISTORY` lists each backticked span and each `--test <name>` of the original that is in neither the trimmed file nor the history file.

| File | Items in the original | Missing |
|---|---|---|
| feeds | 501 | 0 |
| adaptive3d | 204 | 0 |
| limits | 264 | 0 |
| session | 281 | 0 |
| dressup | 203 | 0 |
| compute | 312 | 0 |
| tool_load | 196 | 0 |
| selection | 248 | 0 |

The result is empty by construction, because each history file holds the full original text.

## Sentry

`CARGO_LANE_SLOTS=1 timeout 900 scripts/cargo_lane.sh test -p rs_cam_core -q -j 4 --test folder_maps_name_real_files_f140`:

`test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`

The run included the files that the other agent changed at that time.

## Breaks

None in code. The folder files no longer carry the full sentry lists or the phase history; an agent reads the history file for them.

## Open points

1. The lead decides on the sentry-list rule (see above).
2. Each history file duplicates the kept short rules in their long form. When a rule changes, the editor updates the folder file; the history file is a snapshot at d5ace9489 and is not kept current.
3. I did not check the truth of the kept claims beyond the identifiers I spot-checked with `rg` (`scope_cell_state`, `stated_value_check`, `limit_rows`, `apply_entry_at`, `hold_lead_chords`, `DeepestSample`, the named test files). An example is "`every_op_conforms_w4` check 6 is a known red", which I kept as written.
