# Stage 2 P5 step 1: the core label owners (Agent L)

Design: `STAGE2_DESIGN.md` §2.5, §3 item 2, §4 injections 6 and 7, §5.
Scope: add only. No call site moves. `ToolConfig::short_label` stays.

## The functions

### `ToolConfig::label`

```rust
// crates/rs_cam_core/src/compute/tool_config.rs
pub fn label(&self) -> String
```

- Text: `T{tool_number} {name} · {summary()}`.
- The name part drops when the trimmed name is empty or equals
  `self.tool_type.label()`. The text is then `T{tool_number} {summary()}`
  (no `·`).
- `summary()` does not change (stop rule §5). Each number comes from the
  fields of the tool type only.

Output per tool kind (metric; `{d}`, `{r}` and the angles come from the tool
fields; the format is the one of `metric_size_label`):

| Kind | Label |
|---|---|
| End mill | `T{n} {name} · End Mill Ø{d:.2} mm` (`, corner R{corner_radius_mm:.2}` only when that field is above 0). No tip radius. |
| Ball nose | `T{n} {name} · Ball Nose Ø{d:.2} mm (R{d/2:.2})` |
| Bull nose | `T{n} {name} · Bull Nose Ø{d:.2} mm, corner R{corner_radius:.2}` |
| V-bit | `T{n} {name} · V-Bit Ø{d:.2} mm, {included_angle:.0}°` |
| Tapered ball | `T{n} {name} · Tapered Ball Nose tip Ø{d:.2} mm (R{d/2:.2}), shank Ø{upper:.2}, {half_angle:.1}° half-angle` |

An imperial tool reads the same, with the `imperial_size_label` text.
Measured examples (test output):

- `new_default(ToolId(0), EndMill)`: `T1 End Mill Ø6.35 mm` (name dropped).
- An end mill named `6mm flat`, diameter 6.0: `T{n} 6mm flat · End Mill Ø6.00 mm`.

Usage:

```rust
let text = tool.label(); // "T3 6mm flat · End Mill Ø6.00 mm"
```

### `ProjectSession::setup_label`

```rust
// crates/rs_cam_core/src/session/mod.rs, beside find_setup_by_id
pub fn setup_label(&self, id: SetupId) -> String
```

- The setup name, or `Setup {position + 1}` when the name is empty.
- An id that no setup holds gives `Setup {id.raw()}`. This is the body of
  viz `controller.rs:445`, moved without change.

Usage:

```rust
let text = session.setup_label(setup_id); // "Top face" or "Setup 1"
```

### `ProjectSession::op_label`

```rust
pub fn op_label(&self, id: ToolpathId) -> String
```

- `op_label_at(index + 1, &config.name)`, with `index` the position in
  `toolpath_configs()`. The `+ 1` is in this function only.
- An id that no toolpath holds gives `#?` (the text of viz
  `overlays/live.rs:146` `toolpath_tag`).

Usage:

```rust
let text = session.op_label(tp_id); // "#2 Second pass"
```

### `op_label_at`

```rust
// crates/rs_cam_core/src/session/mod.rs, free function
pub fn op_label_at(number: usize, name: &str) -> String
```

- `number` is the 1-based number that the caller already holds (for example
  viz `toolpath_number`). The function does not add 1.
- Text: `#{number} {name}`; `#{number}` when the trimmed name is empty.
- Path: `rs_cam_core::session::op_label_at`.

Usage:

```rust
let text = rs_cam_core::session::op_label_at(n, &tc.name); // "#3 Pocket"
```

## Differences from the design

- The design leaves the text open when the tool name drops. I chose
  `T{n} {summary}` with no `·`.
- The design does not state the text for an unknown id. `op_label` gives
  `#?` and `setup_label` gives `Setup {raw}` (both from the viz code that
  they replace).
- `op_label_at` and `ToolConfig::label` trim the name. An empty name and a
  name of spaces give the same label.

## Files and line ranges

- `crates/rs_cam_core/src/compute/tool_config.rs`
  - `label` at 1165-1184 (doc and body).
  - Tests at 3006-3092: `label_states_the_numbers_of_each_tool_type`,
    `a_flat_end_mill_label_has_no_tip_radius`,
    `label_drops_an_empty_or_default_name`, `two_equal_tools_have_two_labels`.
- `crates/rs_cam_core/src/session/mod.rs` (shared with Agent S4; I added
  lines only)
  - `op_label_at` at 183-194.
  - `setup_label` and `op_label` at 2655-2683.
  - Tests at 3555-3588: `op_label_counts_from_one`,
    `setup_label_is_the_name_or_the_position`.

Line numbers are those at the time of this report. Agent S4 edits
`session/mod.rs` at the same time, so its numbers can move.

## Tests

- `label_states_the_numbers_of_each_tool_type` loops over `ToolType::ALL`.
  It builds each expected number from the tool fields. For the end mill it
  asserts no `tip` and no `R` in the label. The test tool name (`shop bit`)
  has no `R`.
- `label_drops_an_empty_or_default_name` also asserts
  `new_default(id, t).name == t.label()` for every type. This holds the drop
  rule to the `new_default` names.
- `op_label_counts_from_one` calls `session.op_label` on a real session with
  two toolpaths (`#1 …`, `#2 Second pass`), an unknown id (`#?`) and
  `op_label_at`.

## Injections (design §4)

| # | Injection | Result |
|---|---|---|
| 6 | In `op_label`, `op_label_at(index + 1, ..)` to `op_label_at(index, ..)` | RED: `op_label_counts_from_one`, `left: "#0 Test Pocket"`, `right: "#1 Test Pocket"`. Reverted with `Edit`; `diff` against the copy: identical. |
| 7 | In `label()`, drop `T{tool_number}` from both formats | RED: `two_equal_tools_have_two_labels`, `left: "End Mill Ø6.35 mm"`, `right: "End Mill Ø6.35 mm"`. Restored with `command cp -f` from the copy; `diff`: identical. |

The first run of injection 7 did not compile, because Agent S4 had open
work in `session/`. I restored the file, waited 5 minutes and ran it again.

## Proof commands

- `scripts/cargo_lane.sh test -p rs_cam_core -q --lib -j 4 -- session::tests::op_label_counts_from_one session::tests::setup_label_is compute::tool_config::tests::label_ compute::tool_config::tests::two_equal compute::tool_config::tests::a_flat`
  - `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 3012 filtered out`
- `scripts/cargo_lane.sh clippy -p rs_cam_core --all-targets --features heavy-tests,research,test-support -j 4 -- -D warnings`
  - `Finished` with no warning.
- `scripts/cargo_lane.sh check -p rs_cam_viz -p rs_cam_cli -p rs_cam_mcp --all-targets -j 4`
  - First run: red in viz on `ProjectVerdict` (open work of Agent S4).
    Retry after 5 minutes: `Finished` with rc 0 and no warning of the
    workspace (only the future-incompatibility note for `nom` and
    `quick-xml`).
- `rustfmt --edition 2024 --check crates/rs_cam_core/src/compute/tool_config.rs`: clean.
- `rustfmt --edition 2024 --check crates/rs_cam_core/src/session/mod.rs`: one
  diff, in the `pub use diagnostics_types::{..}` line of Agent S4. My hunks
  are clean. I did not format the file, because that changes lines of
  Agent S4.

## Breaks

None. The step only adds functions.

## Open points

1. "tip radius R3.00 mm" on the flat end mill (IA_FINDINGS M21) does not
   come from `summary()` or `label()`. The likely source is viz
   `state/runtime.rs:1154` (`full colour at one tip radius R = {radius:.2} mm`,
   with the radius from `MillingCutter::cusp_radius_mm`), shown in the
   multitool planner (P3). I did not edit it.
2. `setup_label` for an unknown id gives `Setup {raw}`. A raw id is
   0-based, so this text can read "Setup 0" (the M21 fault). The lead can
   choose `Setup ?` when P5 step 2 moves the controller call.
3. `ToolConfig::short_label` stays until P5 step 3.
