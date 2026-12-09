# The 16 M cell ceiling, W3 and the core preflight: design (2026-12-10)

Status: design only. Nothing in `crates/` changed. Written read-only at HEAD
`4e6704f52` (item A is `d4ded85ef`). No cargo command ran.

Operator approval (2026-12-10, `STATUS.md`): the 16 M cell ceiling, W3, W6
and W7, "as long as it is architected well".

Marks: [C] = read in the code (file, function); [M] = measured in a campaign
file (named); [I] = inferred, not measured. Line numbers are at `4e6704f52`.
Find each site by name with `rg`, because the lines move.

Contents:

1. Summary and recommendation
2. Facts: every cap of a grid, real limit or policy
3. Item A: the simulation grid has no fixed cap
4. Item B (W3): one cell for every reader
5. Item C: one core door for the memory preflight
6. The edit list, in order, with a gate after each step
7. Sentries and injections
8. Tests, pins and goldens that move; how to show identity under the cap
9. Stop rules
10. Risks
11. Decisions for the operator
12. W6 and W7: short assessment

---

## 1. Summary and recommendation

- The simulation grid gets **no fixed cell cap**. The memory budget decides
  whether a grid fits, through ONE core preflight that every surface calls.
  The display stride of item D is the degrade before a refusal. The `u32`
  vertex index of the display mesh is the only hard index limit, and it
  also acts through the display stride, not through the grid.
- Order: C first (the door), then A (the cap goes), then the W3 clean-up.
  Without the door, the CLI has only the guard, and a large grid ends a CLI
  run in the middle.
- When the simulation clamp goes, the cell that a grid uses IS the
  requested cell, bit for bit. W3 is then true by construction: one value,
  one accessor (`ProjectSession::simulation_resolution_mm`), and the
  realised-cell machinery (`resolution_clamped`, `would_exceed_grid`,
  `effective_cell_size`) is deleted. Section 4.4 gives the fallback design
  if the operator keeps a simulation cap.
- Three other caps stay, as named policy values, decoupled from the
  simulation: `AutoResolution` 8 M, `EntryReplay` 4 M and a new
  `TransientGrid` 16 M (the feed-optimisation stock). Their values do not
  move, so no job under them moves. Each has no derivation; each is a
  stated debt (section 3.5).

Numbers (E = 9, G = 1, budget 12 GiB = 12 884 901 888 B):

| Quantity | Value | Source |
|---|---|---|
| Budget estimate per cell after item A, stride 1 | 502 B | [M] `A_REPORT.md` "Budget" |
| Same at stride 2, stride 4 | 355 B, 318.25 B | [M] same table |
| Cells that fit 12 GiB, no fixed bytes, no baseline | 25.67 M | [I] 12 884 901 888 / 502 |
| Same at stride 2 | 36.3 M | [I] / 355 |
| Wanaka at a true 0.1 mm cell | 18.2 M cells | [M] `BRIEF.md` section 4 |
| Wanaka grid terms at 502 B per cell | 9.14 GB = 8.51 GiB | [I] 18.2 M x 502 |
| Room left for the moves, the trace and the idle baseline | 3.49 GiB | [I] 12 - 8.51 |
| Wanaka 0.1 mm run after item A (OR8) | not measured | `STATUS.md` has no row |
| Stamp time growth, 0.1066 mm to 0.1 mm | about +13.6 % | [I] cells x (0.1066/0.1)^2 = 1.136 |

Recommendation: do C, then A. A is a small code change; its risk is memory
at run time, and C plus the budget hold that risk. W3 then costs one
deletion commit. The wanaka three-tier job then runs at a true 0.1 mm cell
if its fixed bytes and the idle baseline stay under 3.49 GiB [I]; the OR8
run measures it.

---

## 2. Facts: every cap of a grid, real limit or policy

### 2.1 The caps

| # | Cap | Where [C] | Value | Kind | What it protects |
|---|---|---|---|---|---|
| 1 | `GridCapRole::Ceiling` = `GRID_CELL_CEILING` | `budget/grid.rs` | 16 000 000 cells | policy, no derivation | every grid that `DexelGrid::from_bounds` builds (`stock/dexel.rs`, `clamp_cell_size`); it coarsens the cell with only a `tracing::warn!` |
| 2 | `GridCapRole::AutoResolution` | `budget/grid.rs`, read by `session/rest_stock.rs` `auto_tool_rule_for_radius` | 16 M / 2 = 8 M | policy, legacy (8 M literal before B2) | the `Auto` tool rule |
| 3 | `GridCapRole::EntryReplay` | `budget/grid.rs`, read by `dressup/mod.rs` `OwnStockReplay` (`MAX_CELLS`) | 16 M / 4 = 4 M | policy, legacy | the entry replay prism |
| 4 | `GridCapRole::cell_cap_under` | `budget/grid.rs` | min(cap, limit / bytes per cell) | dead code: no production caller; only `memory_budget_core_b1_b2_b3` `a_budget_only_tightens_a_cap` calls it [C: `rg cell_cap_under`] | nothing |
| 5 | `MIN_CELL_MM` | `budget/grid.rs` `floor_cell` | 1e-6 mm | real: a zero cell divides by zero | the division |
| 6 | the simulation clamp record | `compute/simulate.rs` `run_simulation_memoized` (`resolution_clamped`, `column_grid_cell_mm`) | reads cap 1 over `request.stock_bbox` only | report | provenance; its doc says "Per-setup grids over a smaller local bbox can be finer" |
| 7 | the GUI warning label | `rs_cam_viz/src/ui/sim_op_list.rs` ("Grid too large — resolution will be coarsened") | `would_exceed_grid` over `stock_config().x, .y` | report | a hint; it reads a third footprint |
| 8 | the clamp notification | `rs_cam_viz/src/controller/events/compute.rs` (`resolution_clamped` gives "Sim resolution was coarsened ...") | cap 1 | report | a hint |
| 9 | the feed-optimisation stock | `session/compute.rs`, `TriDexelStock::from_bounds(emission_stock_bbox, (diameter / 4).clamp(0.25, 2.0))` | cap 1 by way of `from_bounds` | policy (implicit) | a transient grid in generation; a 1220 x 2440 sheet at 0.25 mm is 47.6 M cells [I], so it clamps today |
| 10 | the overflow pool offset | `stock/dexel.rs` `RayCell::overflow(offset: u32, len: u32)`, `store`, `compact_if_due` | `u32` per band | real, never reached | one pool per band of `BAND_ROWS` = 8 rows; the pool holds at most `2 live + cells / BAND_ROWS` segments [M: `W2_2_REPORT.md` 2.2]; every conversion is `u32::try_from` with a `debug_assert!` [C] |
| 11 | the level pool slot | `stock/dexel.rs` `LevelPool::take` (`u32::try_from`), `ToolpathCell::slot: u32`, `NO_SLOT = u32::MAX` | `u32` per band | real, never reached | per band, as 10 |
| 12 | the batch job index | `dexel_stock/band_batch.rs`, `swept.rs` (`bucket.push(idx as u32)`) | `u32` | not a cell index: a job index inside one batch | none |
| 13 | the marching-cubes vertex id | `stock/dexel_mesh_mc.rs` `emit_envelope`: `top_idx`/`bot_idx` `vec![u32::MAX; corner_count]` (sentinel), `(vertices.len() / 3) as u32` | `u32`, unchecked `as` | **real**: ids must stay under `u32::MAX` | 2 vertices per grid corner, plus wall vertices for multi-segment rays |
| 14 | the preview mesh vertex id | `stock/dexel_mesh.rs` (`(row * cols + col) as u32`, `base + .. as u32`) | `u32`, unchecked `as` | **real** | 1 vertex per cell |
| 15 | the composite mesh base | `stock/stock_mesh.rs` `append_transformed` (`self.vertex_count() as u32`) | `u32`, unchecked `as` | **real** | G group meshes in one index space |
| 16 | the GPU buffer | `rs_cam_viz/src/render/sim_render.rs` `from_heightmap_mesh_colored`, `upload_chunked`; `gpu_safety.rs` `GpuLimits::from_device` | `device.limits().max_buffer_size`, read at run time | real, handled: an oversize mesh splits into chunks | no cell limit; `index_count: .. as u32` is unchecked but bounded by the buffer size of one chunk [C] |
| 17 | GPU memory (VRAM) | `ColoredMeshVertex` = 3 x `[f32; 3]` = 36 B [C] | 2 vertices per corner and 12 `u32` per cell: 120 B per cell at stride 1 [I] | real, not checked: wgpu has no VRAM query (`gpu_safety.rs` doc) | the display |
| 18 | the display stride of item D | `budget/estimate.rs` `preflight_display_stride` | a degrade, not a cap | policy that the budget decides | the display meshes only |
| 19 | the route batch caps | `dexel_stock/whole_path.rs` ("The metric route's batch caps"), `dexel_stock/playback.rs` ("The playback route's batch caps") | jobs per batch | not a cell cap | the batch memory; no change |
| 20 | the S5 memo size cap | `compute/sim_prefix.rs` `DEFAULT_MAX_BYTES` = 1 500 000 000, `SimPrefixCache::max_bytes` | bytes per snapshot | policy, no derivation | over it the snapshot drops (`size_refusals`): a larger grid costs time (a memo miss), not a refusal. Out of scope; a follow-up item |
| 21 | the finest rule cell | `session/rest_stock.rs` `RESOLUTION_FLOOR_MM` = 0.02 mm; the GUI slider `0.02..=1.0` (`ui/sim_op_list.rs`) | 0.02 mm | policy | the finest cell that `Auto` and the rest rule ask for; CLI `--resolution` and MCP can ask for a finer `Fixed` cell |

The device limits are not set in the code: `rs_cam_viz/src/lib.rs` passes
`..Default::default()` in `WgpuConfiguration`, and the renderer reads
`device.limits()` at run time [C]. This design types no wgpu number.

### 2.2 Which caps are real

- Real limits: 5 (division), 13, 14, 15 (the `u32` vertex index), 16 (the
  GPU buffer, handled by chunks), 17 (VRAM, not measured).
- Real but never reached: 10, 11 (per band of 8 rows).
- Policy: 1, 2, 3, 9, 20, 21. Dead: 4. Reports: 6, 7, 8. A degrade: 18.
  Not a cell cap: 12, 19.

The grid itself has no index limit below `usize`. Every per-cell array is a
`Vec` indexed by `usize`. Only the display meshes use `u32`.

### 2.3 The real index limit, derived

- Rule 13: a marching-cubes mesh at stride k reserves 2 vertices per block
  corner. A grid of r x c cells at stride k has
  `(ceil(r/k) + 1) x (ceil(c/k) + 1)` corners. A vertex id must be under
  `u32::MAX` (the sentinel). So one mesh needs
  `2 x corners <= u32::MAX`, about 2.147 G corners, about 2.147 G cells at
  stride 1 [I, arithmetic].
- Rule 15: the composite holds G group meshes in one index space, so
  `2 x G x corners <= u32::MAX`. At G = 3: about 716 M cells at stride 1.
- Rule 14: the preview mesh has 1 vertex per cell: about 4.29 G cells.
- Wall vertices (rays of 2+ segments) add to rule 13. So the reservation
  bound is a planning bound; the build must also check at run time.

At 502 B per cell, 716 M cells need 359 GB. So on any limited budget the
memory refuses long before an index wraps. An index can wrap only on an
`Unlimited` budget on a machine with more than about 360 GB [I].

### 2.4 What breaks first as the cell count grows (no fixed cap)

In this order, for E = 9, G = 1 on a 12 GiB budget [I unless marked]:

1. **Memory** at about 25.7 M cells (less the fixed bytes and the
   baseline); the preflight refuses or degrades. With stride 2: 36.3 M.
2. **Time**: the stamp cost per stamp grows with the covered cells, so as
   `cells`. The scrub map runs on the UI thread: 0.331 s (Top) to 0.507 s
   (Bottom) at 16 M cells in release [M: `A_REPORT.md` "The map cost"],
   so about 0.38 to 0.58 s at 18.2 M [I, linear].
3. **The GUI upload, not booked**: `SimMesh::build_vertex_data`
   (`render/sim_render.rs`) builds a `Vec<ColoredMeshVertex>` (72 B per
   cell) beside a colour list (24 B per cell) on the UI thread. That is
   about 96 B per cell of CPU memory that `SimulationEstimate` does not
   count [I]. The VRAM is about 120 B per cell [I]; at 18.2 M cells about
   2.2 GB.
4. **The `u32` vertex index** at 716 M to 2.1 G cells (2.3); only on an
   unlimited budget.
5. The overflow and level pools (`u32` per band of 8 rows): never.

---

## 3. Item A: the simulation grid has no fixed cap

### 3.1 The rule

ONE rule: the budget estimator decides whether a simulation grid fits. It
acts only through the preflight (refuse, or degrade the display stride).
No code coarsens a simulation grid. The `u32` vertex index acts only
through the display stride.

This keeps three invariants that exist today:

- `budget/CLAUDE.md`: "A budget never coarsens a simulation grid silently.
  It acts through the preflight refusal and the guard; the grid caps stay
  budget-free." The new rule removes the one silent coarsening that remains
  (`clamp_cell_size`).
- The cell is project state. `ProjectSession::simulation_resolution_mm`
  depends on the project only; it does not read the budget, the machine
  or `--memory-limit`. So `SourceStock::cell_mm`, the rest results and
  surface parity stay machine-free.
- `MemoryBudget::UNLIMITED` stays a valid state.

### 3.2 Why not "raise the cap" or "derive the cap from the budget"

- A higher fixed number is still a number with no derivation (debt), and
  it still coarsens in silence above it.
- A cap from the budget makes the realised cell depend on the machine and
  on `--memory-limit`. Two surfaces with two limits would carve two
  different stocks from one project. That breaks G-RESTRES (one cell for
  every surface) and the parity rule. It also coarsens a grid because of
  the budget, which `budget/CLAUDE.md` forbids.

### 3.3 Types and functions after A

`budget/grid.rs` (owner of every grid cap):

```rust
/// What a grid cap protects. The simulation grid has no role: the budget
/// preflight decides whether it fits (sim perf item A, 2026-12-10).
pub enum GridCapRole {
    /// The target of the project `Auto` resolution rule. Policy value with
    /// no derivation (legacy 8 M of `session/rest_stock.rs` before B2).
    AutoResolution,
    /// The transient prism of the entry-descent replay. Policy, legacy 4 M.
    EntryReplay,
    /// A transient grid of generation (the feed-optimisation stock).
    /// Policy, legacy 16 M (the old ceiling).
    TransientGrid,
}

const AUTO_RESOLUTION_CELLS: usize = 8_000_000;
const ENTRY_REPLAY_CELLS: usize = 4_000_000;
const TRANSIENT_GRID_CELLS: usize = 16_000_000;

impl GridCapRole {
    pub const fn cell_cap(self) -> usize;          // the three values above
    /// The cell a grid of this role uses: the request after the floor and
    /// this role's clamp. The legacy arithmetic of `ceiling_clamp`.
    pub fn capped_cell(self, cell_mm: f64, extent_u: f64, extent_v: f64) -> f64;
}
```

Deleted from `budget/grid.rs`: `GRID_CELL_CEILING`, `GridCapRole::Ceiling`,
`cell_cap_under`, `ceiling_clamp`, `effective_cell`, `effective_grid_cells`.
Kept: `MIN_CELL_MM`, `floor_cell`, `grid_cells`, `cell_for_cap`.

`stock/dexel.rs`:

- `DexelGrid::from_bounds(bbox, cell_size, axis)`: the cell is
  `floor_cell(cell_size)`; no clamp. Rows and columns as today.
- Deleted: `MAX_GRID_CELLS`, `would_exceed_grid`, `effective_cell_size`,
  `clamp_cell_size`. The constructor stays infallible: 168 calls name
  `from_bounds(` [C: `rg -c`], in 32 non-test files; a fallible constructor
  is out of scope.

`session/compute.rs` (the feed-optimisation stock): the cell becomes
`GridCapRole::TransientGrid.capped_cell((d / 4).clamp(0.25, 2.0), w, h)`
over the XY extent of `emission_stock_bbox`. Same bits as today
(`capped_cell` is today's `ceiling_clamp` arithmetic with the same 16 M).

`dressup/mod.rs` `OwnStockReplay`: no change (it already takes
`cell_for_cap(.., EntryReplay)`; with no ceiling behind it, its grid is the
same, because its cell is always at or above the 4 M cell).

`session/rest_stock.rs` `auto_tool_rule_for_radius`: no change in value
(`AutoResolution` stays 8 M). Note: `resolution_mm` takes
`tool_rule.min(rest)`, and the rest rule has no grid cap [C]. So an `Auto`
project with a fine rest tool can ask for a grid above 16 M today, and
today the ceiling clamps it. After A it gets the grid it asks for, or the
preflight refusal. That job moves (section 8).

`budget/estimate.rs`:

- `SimulationNeed::cells`, `grid_dims`, `effective_cell_mm` read
  `grid_cells` at `floor_cell(cell_mm)`. `effective_cell_mm` is deleted
  (it equals `cell_mm`); `PreflightRefusal::requested_cell_mm` keeps its
  name and now holds the requested cell, which is the grid cell.
- The vertex-index bound joins the stride decision (3.4).
- The two mesh constants (`VERTICES_PER_CORNER`, `INDICES_PER_CELL`) move
  from inside `mesh_cell_bytes` to module constants, so the index bound
  and the byte term use one value. Their source stays
  `stock/dexel_mesh_mc.rs` (`emit_envelope`).

### 3.4 The vertex index as a stride rule

In `budget/estimate.rs`:

```rust
/// The smallest display stride whose composite mesh reservation keeps every
/// vertex id under `u32::MAX` (`stock/dexel_mesh_mc.rs`, the `top_idx`
/// sentinel; `stock/stock_mesh.rs` `append_transformed`).
/// `2 x G x (ceil(r/k) + 1) x (ceil(c/k) + 1) <= u32::MAX`.
pub fn index_stride_floor(need: &SimulationNeed) -> u32;
```

The decision (section 5) starts its search at this stride, also with no
limit. At wanaka scale it is 1, so no job of today moves.

Every unchecked vertex `as u32` (rules 13, 14, 15 and `index_count` in
`render/sim_render.rs`) becomes `u32::try_from`. On failure the mesh build
returns an empty mesh and the result states one warning. The stock, the
trace and the metrics do not read the mesh, so no measured value moves
[C: D sentry 2 and `compute/simulate.rs` test at line 3410 hold that the
stride does not move `column_grid_cell_mm` or the stocks].

### 3.5 The policy caps that stay (stated debt)

| Cap | Value | Why it stays | Debt |
|---|---|---|---|
| `AutoResolution` | 8 M | a change moves the cell of every `Auto` project, so the stock bits of each such job | no derivation; a future item can derive it from a reference budget |
| `EntryReplay` | 4 M | a transient prism with conservative reads | no derivation |
| `TransientGrid` | 16 M | the feed-optimisation stock is not in any estimate; without a cap a sheet job allocates 47.6 M x 17 B = 809 MB in generation [I] | no derivation, no estimate term |

`budget/CLAUDE.md` changes its invariant from "The three caps keep their
legacy values (16 M, 8 M, 4 M) as fractions of `GRID_CELL_CEILING`" to
"The simulation grid has no cap; the preflight decides. The three policy
caps (8 M, 4 M, 16 M) are separate named values, pinned by the sentry;
each is a stated debt."

### 3.6 Proof obligations of A

- **PA1 (identity under the cap).** A grid whose request gives at most
  16 M cells over its footprint did not enter the clamp branch before, so
  its cell bits and its dimensions are equal after. By construction: the
  only code change on that path is the deleted branch. The census of step
  0 (section 6) and the pre-change sentry (7.1, test 1) make it measured.
- **PA2 (the estimate counts the built grid).** For every grid of a run,
  `need.cells()` equals `rows x cols` of the largest grid that
  `from_bounds` builds, with no clamp in either.
- **PA3 (no index wraps).** No vertex id conversion is an unchecked `as`.
- **PA4 (the feed-optimisation stock keeps its bits).**
  `TransientGrid.capped_cell` equals the legacy `ceiling_clamp` result for
  every extent and cell of `old_callers_get_the_same_cells_bit_for_bit`.
- **PA5 (no surface simulates or carves without the door).** Section 5,
  PC1: the run and the carve both take an `Admission`. The one product
  run with no budget check, the isolated candidate run of the advisor, is
  bounded by `Admission::under_policy_cap`.

---

## 4. Item B (W3): one cell for every reader

### 4.1 Inventory: who reads which cell [C]

"Requested" = `ProjectSession::simulation_resolution_mm()` or
`request.resolution`. "Realised" = the cell of a built grid
(`DexelGrid::cell_size`), or `SimulationResult::column_grid_cell_mm`, or the
trace provenance `column_grid_cell_mm`.

| # | Site | Reads | What it decides or prints |
|---|---|---|---|
| R1 | `session/rest_stock.rs` `rest_resolution_refusal` | requested (`Fixed(mm)` only) | the rest refusal of MCP and the CLI; the GUI question (R1) |
| R2 | `session/rest_stock.rs` `source_is_current`, `carved_sources`; `compute/source_stock.rs` (`cell_mm: request.resolution`, three sites) | requested | the identity key of a rest snapshot (`SnapshotMiss::OtherCell`) |
| R3 | `session/compute/diagnostics.rs` (the cell fallback near line 1556) | realised when a simulation exists (`evidence.resolution_mm`), else requested | the air-cut and measurability abstentions before a run |
| R4 | `compute/simulate.rs` `run_simulation_memoized` (`column_grid_cell_mm`, `resolution_clamped`) | realised, over `request.stock_bbox` only | provenance; `MeasurabilityReport`, `tool_load` resolution notes, rubbing |
| R5 | `session/diagnostics_types.rs` (`resolution_mm: Some(sim.column_grid_cell_mm)`), `session/compute/diagnostics.rs` (narration, triage) | realised (R4) | measurability abstentions |
| R6 | `tool_load/mod.rs` `resolution_by_group`, `tool_load/rubbing.rs` | realised (trace provenance) | the width and depth notes (tool tip against the cell, `limits::resolution::depth_note`) |
| R7 | `stock/standing_islands.rs` (`grid.cell_size`) | realised, from the grid itself | `rough_leaves_islands`: "`cell > stock to leave` abstains" |
| R8 | `budget/estimate.rs` `trace_sample_step_mm(request.resolution)`; `SimulationNeed::of_request` | requested | the trace sample step (floor 0.25 mm) and its estimate |
| R9 | `budget/estimate.rs` `PreflightRefusal::requested_cell_mm` | realised (`need.effective_cell_mm()`), under a name that says requested | the refusal text "this run asked for X mm" |
| R10 | `rs_cam_cli/src/project.rs` `ResolutionUsed::mm` ("The cell every simulation of the run used") | requested | `summary.json` `resolution.mm` |
| R11 | `rs_cam_viz/src/controller/generate_all.rs` `ResolutionReport::of` | requested | the MCP reply key `simulation_resolution` |
| R12 | `rs_cam_viz/src/ui/sim_op_list.rs` | requested for the label; `would_exceed_grid` over `stock_config().x, .y` for the warning | the panel text |
| R13 | `rs_cam_viz/src/app/simulation.rs` (the fresh stock of a scrub reset, `from_bounds(&active.stock_bbox, res)`) | requested; the grid clamps on the group box | the viewer stock before the first checkpoint |
| R14 | `rs_cam_viz/src/controller/events/compute.rs` `plan_preflight_refusal` | requested, over the world box only | the Generate All refusal |
| R15 | `rs_cam_cli/src/variants.rs` (cell change check), `smoke.rs` | requested | a refusal of a variant; the smoke cell |
| R16 | `maps/`, `finish/unified_finish/region_routing.rs`, `session/multitool.rs`, `measurement.rs`, `compute/config.rs`, `rs_cam_viz/src/state/multitool_planner.rs` | their own grids (planning maps, the multi-tool cell) | not the simulation cell; out of scope |

Defects that this inventory shows today [C]:

- D1. Under a clamp, R1 compares the requested cell. Wanaka: requested
  0.1 mm, rest needs 0.1 mm (the R0.5 tier: 0.5 / 5), grid 0.1066 mm. R1
  passes; the stock cannot resolve the rest it claims to [M: `BRIEF.md`
  section 4; I: the rest need from `rest_resolution_required_mm`].
- D2. `Auto` never reaches R1 (it returns `None` for `Auto`), but `Auto`
  can ask for a grid that the ceiling clamps (3.3).
- D3. R4 reads only `request.stock_bbox`. Each group grid clamps on its own
  `local_bbox` (`compute/simulate.rs`, the lateral branch
  `from_bounds(local_bbox, request.resolution)`). So one result can hold
  grids at two cells and report one.
- D4. R10 and R11 print the requested cell as "the cell the run used".
- D5. R12 and R14 read footprints that the run does not use.

### 4.2 The design with A (recommended): one value by construction

After A no simulation grid is clamped, and the request is always at or
above `RESOLUTION_FLOOR_MM` = 0.02 mm (`Auto`) or a positive finite value
(`set_simulation_resolution_impl` refuses others) [C]. So
`floor_cell(request) == request` bit for bit, and every grid's
`cell_size` equals the requested cell. D1 to D5 cannot occur.

The one accessor: `ProjectSession::simulation_resolution_mm()` before a
run, and the grid's own `cell_size` after a run. Both are the same bits.
`SimulationResult::column_grid_cell_mm` stays as the provenance field (its
readers R4 to R6 need a run value), and it is set to
`floor_cell(request.resolution)`, the cell that `from_bounds` uses.

Changes:

1. Delete `SimulationResult::resolution_clamped`, the session copy of it,
   and its readers (the viz notification and 28 files in all; see
   section 8).
2. `column_grid_cell_mm` = `floor_cell(request.resolution)`, with a
   `debug_assert!` in `group_start_stock` that each built grid has the
   same cell bits.
3. R12: delete the "Grid too large" label (it can no longer be true).
4. R9: `requested_cell_mm` = `need.cell_mm`.
5. R1, R2, R3, R8, R10, R11, R13, R14, R15: no change in value; each
   already reads the one value.
6. The doc of `SimulationRequest::display_stride` names
   `budget::estimate` (D open point 2).

No refusal and no report moves for any job that is not clamped today. For
a job that is clamped today, the grid moves (section 8); every report then
prints the cell that the grid uses.

### 4.3 Proof obligations of W3

- **PW1.** For every group of a run, `grid.cell_size.to_bits() ==
  session.simulation_resolution_mm().to_bits() ==
  result.column_grid_cell_mm.to_bits() == trace provenance cell bits`,
  lateral groups included.
- **PW2.** `session/compute/diagnostics.rs` gives the same cell before a run
  and after it.

### 4.4 Fallback design, only if the operator keeps a simulation cap

If decision O1 keeps a cap on the simulation grid, then the realised cell
differs from the requested one, per grid. Then:

- One type in `budget/grid.rs`:
  `SimulationCell { requested_mm: f64, realised_mm: f64 }`, with
  `SimulationCell::over(requested, footprints)` = the largest
  `capped_cell` over the footprints (the coarsest grid governs a "fine
  enough" check), and `coarsened()`.
- Two producers, one function: `SimulationCell::of_request(&request)` over
  `request.stock_bbox` and each `local_stock_bbox`;
  `ProjectSession::simulation_cell()` over `stock_bbox()` and each setup's
  `SetupEvalContext::sim_local_stock_bbox()`. A sentry holds them equal on
  a fixture with a lateral setup.
- R1 compares `realised_mm` for `Fixed` AND `Auto`; the text names both
  cells. R3, R4, R9, R10, R11, R12, R14 read `realised_mm`. R2 keeps the
  requested cell as the key (a stock edit drops the simulation:
  `SimulationDropCause::Operations` names "stock" [C]; the key is then
  machine-free and builder-free). R8: decision O4.
- Refusals and reports that then move: R1 (wanaka 0.1 mm is refused by MCP
  and the CLI, and asked by the GUI, until the cell fits); R10 and R11 gain
  `realised_mm`; R3 and R14 can refuse earlier.

---

## 5. Item C: one core door for the memory preflight

### 5.1 Facts [C]

- Viz: the run builder (`controller/events/simulation.rs`,
  `submit_simulation_for_groups`), `plan_preflight_refusal`
  (`controller/events/compute.rs`) and the ledger (`compute/worker.rs`)
  call `budget::estimate::preflight_display_stride` through the trait
  method `ComputeBackend::preflight_display_stride`. The baseline is the
  RSS that `JobBudget::probe` reads when the backend starts, or when a limit
  first appears (`set_memory_budget`). No baseline gives `Ok(1)`.
- The refusal sentence is in viz: `ComputeError::preflight_refusal_message`
  with `settings_file_text` and `cell_text_up` (`compute/mod.rs`).
- `plan_preflight_refusal` builds its own need: no trace, one box
  (`build_world_stock_bbox` = `session.stock_bbox()`), the moves of the
  results that exist. The run builder uses `SimulationNeed::of_request`.
- MCP `run_simulation` (`app/mcp/simulation.rs`) pushes
  `AppEvent::RunSimulation`, so it takes the GUI builder and its preflight.
- The session door (`ProjectSession::run_simulation`,
  `run_simulation_memoized`) has no preflight. Its product callers:
  `rs_cam_cli/src/project.rs` (the closing run), `smoke.rs` (two),
  `rough_score.rs` (one), and `variants.rs` through
  `run_generation_plan_under`. The two MCP command callers
  (`app/mcp/commands/dressups.rs`, `stock_changes.rs`) are test modules.
  `carve_plan_stock` builds a request and carves with no preflight.
- The CLI reads the budget from `--memory-limit`, else `[memory] limit`
  (`rs_cam_cli/src/memory_budget.rs`, `current()`), and holds a
  `BudgetGuard` for the walk. It has no baseline reading.
- The compute-level entry `compute::simulate::run_simulation_memoized`
  has three public faces: `run_simulation`, `run_simulation_with_phase`
  and `run_simulation_memoized` (`compute/simulate.rs`). Their non-test
  callers in `src/` [C: `rg` over `rs_cam_core/src`, `rs_cam_viz/src`,
  `rs_cam_cli/src`]:
  - `session/compute/simulation.rs` `run_simulation_memoized` (the
    session door);
  - `rs_cam_viz/src/compute/worker/execute/mod.rs`
    `run_simulation_with_phase` (the GUI lane; called from
    `compute/worker.rs`);
  - `session/compute.rs`, the isolated candidate run of the strategy
    advisor (`simulate_candidate_isolated` calls a function that ends in
    `run_simulation(&request, cancel).ok()?.cut_trace`). Its cell comes
    from `auto_resolution_for_groups`, so `auto_tool_rule_for_radius`
    holds its grid at about the `AutoResolution` cap (8 M cells; the rule
    ignores the `+ 1` edge column). It is not a `Command`; it runs inside
    generation;
  - `rs_cam_viz/src/app/simulation.rs` line 1013 is inside `mod tests`.
- The plan carve has two callers of
  `compute::plan_carve::carve_prior_stock`: the session door
  `carve_plan_stock` and the GUI lane (`compute/worker.rs`,
  `AnalysisRequest::PlanCarve`). Neither has a preflight. The GUI
  `plan_preflight_refusal` returns `None` when `plan.target.is_some()`, so a
  one-operation generate carves with no check at all.

### 5.2 Types (core)

`budget/mod.rs`:

```rust
/// The memory a simulation may use, as one process sees it: the budget and
/// the resident size of the idle process. A per-process reading; every
/// surface states it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MemoryRoom {
    pub budget: MemoryBudget,
    /// `None`: no limit, or no reading on this platform. Then the memory
    /// test passes, as the viz backend does today.
    pub idle_baseline_bytes: Option<u64>,
    /// The physical memory of the machine (`budget::system_memory_bytes`),
    /// or `None` when the platform does not say. Read only when the budget
    /// has no limit (decision O2): a need above it is refused.
    pub system_bytes: Option<u64>,
}

impl MemoryRoom {
    /// No limit, no baseline, no system reading. Tests and benches only
    /// (the scan sentry 7.3 test 5).
    pub const UNLIMITED: Self;
    /// The budget, the RSS of `probe` now, and `system_memory_bytes()`.
    /// Call it before a project loads (the CLI: in `main`; the GUI: when
    /// the backend starts, and again in `set_memory_budget` as today).
    pub fn measure_idle(budget: MemoryBudget, probe: &dyn UsageProbe) -> Self;
}
```

`budget/estimate.rs`:

```rust
/// The proof that a simulation passed the preflight. Only `admit` makes one
/// for a product surface; `unbudgeted` exists for a test, a bench or an
/// instrument (a sentry scans `src/` for it, 7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Admission { display_stride: u32 }

impl Admission {
    pub fn display_stride(self) -> u32;
    /// Stride 1, no check. Tests, benches and instruments only.
    pub const fn unbudgeted() -> Self;
    /// The admission of a run whose grid a policy cap already bounds: `Some`
    /// (stride 1) when `need.cells()` is at most
    /// `GridCapRole::TransientGrid.cell_cap()`, else `None`. The ONE product
    /// caller is the isolated candidate run of the advisor (its cell comes
    /// from the `AutoResolution` rule); it returns no trace on `None`, as it
    /// does today on any failure.
    pub fn under_policy_cap(need: &SimulationNeed) -> Option<Self>;
}

/// THE decision. Today's `preflight_display_stride`, renamed, with the
/// index floor of 3.4 as the first candidate:
/// - start at `index_stride_floor(need)`;
/// - no limit: `Err` when `room.system_bytes` is known and `need.bytes()`
///   passes it (O2), else `Ok` at that stride;
/// - a limit and no baseline: `Ok` at that stride (the viz rule of today);
/// - else the smallest stride from there that `fits_beside` passes;
/// - none: `Err` with the refusal of `preflight_simulation`, unchanged.
pub fn admit(room: &MemoryRoom, need: &SimulationNeed)
    -> Result<Admission, PreflightRefusal>;

/// The job that a refusal names.
pub enum PreflightJob { Simulation, GenerateAll }

impl PreflightRefusal {
    /// THE sentence of every surface (moved from viz
    /// `ComputeError::preflight_refusal_message`; the same bytes).
    /// It names the settings file through `crate::settings::paths::settings_path`.
    pub fn describe(&self, job: PreflightJob) -> String;
}
```

`preflight_simulation` stays `pub`: the item D sentry and
`wave3_tests` call it. `preflight_display_stride` is deleted (renamed to
`admit`); its callers move (viz, the item D sentry).

`compute/simulate.rs`:

- `SimulationRequest::display_stride: u32` is deleted.
- `run_simulation_memoized(request, admission: Admission, cancel,
  set_phase, memo)`: the stride comes from `admission`. So do the two
  wrappers `run_simulation` and `run_simulation_with_phase`. The S5 key
  (`compute/sim_prefix.rs`) reads the admitted stride where it read
  `request.display_stride`. The type holds that no run starts without an
  `Admission`.
- `compute/plan_carve.rs` `carve_prior_stock(request, admission, upto,
  cache, cancel)`: the same token. The carve admits the need of the full
  run of its request (`SimulationNeed::of_request`), an upper bound of what
  a carve holds (one grid and its record). So a carve is refused exactly
  when the closing run would be refused at every stride. The carve ignores
  the stride (it builds no mesh).

`session/compute/simulation_preflight.rs` (new file; `session/CLAUDE.md`
says a new stage goes in `session/compute/`):

```rust
impl ProjectSession {
    /// The need of the run that `run_simulation(opts, ..)` would make:
    /// `SimulationNeed::of_request` of the session request, built with no
    /// model mesh.
    pub fn simulation_need(&self, opts: &SimulationOptions)
        -> Result<SimulationNeed, SessionError>;

    /// THE plan-start need (moved from viz `plan_preflight_refusal`): the
    /// load of every enabled operation in setups `0..=last_setup` (the moves
    /// of the results that exist, no trace), over the same boxes as
    /// `SimulationNeed::of_request` (the stock box and each
    /// `sim_local_stock_bbox`), at `simulation_resolution_mm()`.
    pub fn plan_simulation_need(&self, last_setup: usize) -> SimulationNeed;
}
```

`session/mod.rs` `SessionError`: a new variant
`OverMemoryBudget { job: PreflightJob, refusal: PreflightRefusal }`. Its
`Display` is `refusal.describe(job)`. A caller matches the variant, never
the text (`session/CLAUDE.md`).

### 5.3 The doors

Session (`session/compute/simulation.rs`):

```rust
pub fn run_simulation(&mut self, opts, cancel, room: &MemoryRoom)
    -> Result<&SimulationResult, SessionError>;
pub fn run_simulation_memoized(&mut self, opts, cancel, memo, room: &MemoryRoom)
    -> Result<&SimulationResult, SessionError>;
```

Order inside `run_simulation_memoized`:

1. groups, resolution, request (as today, no `display_stride`);
2. `need = SimulationNeed::of_request(&request)`;
3. `admission = admit(room, &need)`; on `Err` return
   `SessionError::OverMemoryBudget` **before** `release_simulation`, so the
   old result stays (the GUI rule of today);
4. model mesh, `release_simulation`, `compute::simulate::run_simulation_memoized(&request, admission, ..)`,
   modulation, store (as today).

`build_sim_request` (`session/compute.rs`) loses its `display_stride: 1`.

GUI (`rs_cam_viz`):

- `ComputeBackend::preflight_display_stride` becomes
  `ComputeBackend::memory_room() -> MemoryRoom`, with **no default body**
  (a default of `UNLIMITED` would put the test value in product source).
  `ThreadedComputeBackend` builds it from its budget, its baseline and
  `system_memory_bytes()`; each test backend states its own room.
- The run builder calls `admit(&room, &SimulationNeed::of_request(&core))`;
  `Err` gives `refusal.describe(PreflightJob::Simulation)` through
  `report_simulation_over_budget`. The viz `SimulationRequest` carries the
  `Admission` beside `core`. The ledger books
  `need.bytes_at_stride(admission.display_stride())`.
- `plan_preflight_refusal` calls `session.plan_simulation_need(last_setup)`
  and `admit`; `Err` gives `describe(PreflightJob::GenerateAll)`. Its own load
  loop is deleted.
- `submit_plan_carve`: `admit` on the need of the carve request; `Err`
  closes the plan step through `report_simulation_over_budget`, as a run
  refusal does. The lane request carries the `Admission`.
- `ComputeError::preflight_refusal_message`, `settings_file_text` (for
  this sentence) and `cell_text_up` move to core. The over-budget sentence
  of a stopped job stays in viz (it is not the preflight).

CLI (`rs_cam_cli`):

- `memory_budget.rs`: a `OnceLock<MemoryRoom>`, set in `main` right after
  `memory_budget::set` and before any project load, by
  `MemoryRoom::measure_idle(current(), &ProcessRss)`. `room()` reads it.
- `project.rs` `run_generation_plan_under`: when the plan simulates, call
  `plan_simulation_need(last setup)` and `admit` before the walk
  generates. `Err` gives `anyhow::bail!("{}", refusal.describe(GenerateAll))`
  and no G-code is written. The closing run passes `room()`.
- `smoke.rs`, `rough_score.rs`: pass `room()`.
- `summary.json`: a key `display_degrade: {stride, message}` only when
  the stride is above 1 (the same shape and the same rule as the MCP reply
  key of item D). Absent at stride 1, so the benchmark `summary.json` does
  not change. `--summary` prints the message line.
- `carve_plan_stock(upto, opts, cancel, cache, room)`: `admit` on the
  need of its request, before the carve. `Err` gives
  `SessionError::OverMemoryBudget { job: GenerateAll, .. }`.

### 5.4 "The same answer on every surface"

- For one project state, every surface builds the same
  `SimulationNeed` (one builder for a run, one for a plan start, both in
  core) and the same bytes at every stride.
- The decision reads two inputs that belong to the process: the limit and
  the idle baseline. Same limit and same baseline give the same
  `Admission` or the same `PreflightRefusal`. The sentence states the need,
  the baseline and the limit, so a reader sees why two processes differ.
- The estimate is `SimulationEstimate::total()` on every surface, the
  scrub term included. The CLI never holds the scrub term
  (2 meshes + 2 grids + top = 98 + 98 + 34 + 4 = 234 B of the 502 B per
  cell [I, from the `A_REPORT.md` formula]). The default books it anyway,
  so the verdict is the same (decision O3).
- The display degrade: a surface with a display (GUI, MCP) shows
  `DisplayMeshDegrade::describe` (banner, reply key). The CLI has no
  display: it runs at the admitted stride (its meshes are never shown and
  no CLI number reads them [C: `rg` in `rs_cam_cli/src`; the `variants
  --deviations` writer reads a checkpoint stock, not a mesh]) and states the
  stride in `summary.json`. A refusal is the same plain sentence on each
  surface.

### 5.5 Proof obligations of C

- **PC1.** No product surface runs a simulation or a carve without
  `admit` (or, for the advisor run only, `under_policy_cap`): the type (an
  `Admission` argument) plus the scan sentry (7.3, test 5).
- **PC2.** A refusal changes nothing: the old simulation stays, no grid is
  allocated (the session door refuses before `release_simulation`).
- **PC3.** `ProjectSession::simulation_need(opts)` equals
  `SimulationNeed::of_request` of the GUI request for the same project
  (`generate_all_fixpoint_parity` style fixture, a lateral setup included).
- **PC4.** The stride never reaches the stock, the trace or the rest stock
  (item D sentry 2, now through the session door).
- **PC5.** With `MemoryRoom::UNLIMITED` every existing test gives the same
  result as today (stride 1, no refusal).
- **PC6.** The sentence is byte-equal to today's viz sentence.

---

## 6. The edit list, in order, with a gate after each step

Machine rules (`HANDOVER.md` section 4; `STATUS.md`): every cargo call
through `scripts/cargo_lane.sh`, `-j 4` (viz `-j 2`), `timeout` around each
test run, one job at a time, no tree-wide git, `df -h /` at least 60 GB
free before a build that builds the heavy core test binaries.

"Gate N" = the 6.1 nets (`~/.cache/rs_cam_simperf/nets.sh`), the folder
sentries of each touched folder, `rs_cam_core --lib` (the same 8 known
reds), `rs_cam_viz --lib`, `rs_cam_cli`, `rs_cam_mcp`, format, the full
lint, and `compare_runs.py` gives `IDENTICAL` on rivmap100 (1.21 M cells; it
never clamps [M: `REVIEW.md` section 1]). G-OPGOLDEN and FM1 equal to the
logs of HEAD after steps 3 and 4.

**Step 0. Census (no product change, nothing kept).**

- A temporary `panic!` in the `Some` arm of `clamp_cell_size`. Run the
  gate test set once (not the heavy features). Record every test that
  panics: it is a test whose stock bits can move under A. Restore with
  `command cp -f` and `cmp`.
- The census cannot run the heavy or ignored wanaka tests. List them as
  "can move, not run": `swept_wanaka_ab_s1`, `union_coverage_m1`,
  `tier_trial_350`, and every test that `rg -l wanaka
  crates/rs_cam_core/tests` names. Stop rule S2 does not fire on them.
- Gate 0: the census list is in the report. Stop rule S1.

**Step 1. Core types of C, no behaviour change.**

- `MemoryRoom` (`budget/mod.rs`), `Admission`, `admit` (rename of
  `preflight_display_stride`, no index floor yet), `PreflightJob`,
  `PreflightRefusal::describe` (moved text).
- Viz: `preflight_refusal_message` calls `describe`; the trait method
  becomes `memory_room()`; the builder and `plan_preflight_refusal` call
  `admit`.
- Gate 1: `a_display_stride_degrades_before_a_refusal_d`,
  `memory_budget_core_b1_b2_b3`, the viz test
  `the_preflight_refuses_a_simulation_that_cannot_fit_and_names_the_cell`
  green with no edit to its expected text (PC6), viz `--lib`.

**Step 2. The admission at the compute layer.**

- The same token on `compute::plan_carve::carve_prior_stock` (callers
  pass `Admission::unbudgeted()` until step 3).
- Delete `SimulationRequest::display_stride`; add the `admission`
  argument to the three compute functions; the S5 key reads the admitted
  stride; the 41 `display_stride: 1` literals [C: `rg -c`] are deleted;
  test and bench callers pass `Admission::unbudgeted()`. The isolated
  candidate run of the advisor (`session/compute.rs`) takes
  `Admission::under_policy_cap(&need)`; on `None` it returns no trace.
  The session door and the GUI lane pass `Admission::unbudgeted()` until
  step 3 (and the GUI builder its present stride decision).
- Gate 2: gate set, `sim_prefix_memo_s5` unchanged (the key still holds
  the stride value), `compare_runs` `IDENTICAL`.

**Step 3. The session door and the CLI (C complete).**

- `room` argument on `run_simulation` and `run_simulation_memoized`;
  `SessionError::OverMemoryBudget`; `simulation_preflight.rs` with
  `simulation_need` and `plan_simulation_need`; viz
  `plan_preflight_refusal` reads `plan_simulation_need`; CLI room, plan
  check, closing run, smoke, rough-score; `summary.json`
  `display_degrade` at stride above 1.
- The test call sites (about 190 `.run_simulation(` and
  `.run_simulation_memoized(` [C: `rg -c`]) pass
  `&MemoryRoom::UNLIMITED`. This is a mechanical edit. Do it file by file,
  and check `git status --short` for each file first (stop rule S5).
- `carve_plan_stock` and the GUI carve take the room or the admission
  (5.3).
- New sentries 7.3, and 7.1 test 1 (it reads the request footprints
  through `ProjectSession::simulation_need`, which exists only from this
  step). Test 1 must be green here, before step 4. `rs_cam_mcp`: a
  `build_info().features` token
  `session_memory_preflight`; `rs_cam_mcp/CLAUDE.md` one line.
- Gate 3: gate set; `compare_runs` `IDENTICAL` (the benchmark is
  admitted at stride 1, so no key is added); the CLI tests.

**Step 4. Item A: the cap goes.**

- `budget/grid.rs` as 3.3; `from_bounds` with no clamp; delete the four
  `DexelGrid` functions; feed-optimisation stock through `TransientGrid`;
  `index_stride_floor` in `admit`; checked vertex conversions (rules 13 to
  16); the two mesh constants as module constants.
- `budget/CLAUDE.md`, `stock/CLAUDE.md` (one line each; at most 40 lines).
- Gate 4: gate set; G-OPGOLDEN and FM1 equal to HEAD; `compare_runs`
  `IDENTICAL`; every test that moves is on the census list of step 0
  (stop rule S2).
- Then the OR8 run (operator permission; nothing else on the machine):
  wanaka at 0.1 mm under `systemd-run --user --scope -p MemoryMax=12G -p
  MemorySwapMax=0`. Record cells (expect 18.2 M), peak RSS, `simulate_s`,
  the admitted stride, and the estimate need beside the peak RSS.

**Step 5. W3 clean-up.**

- Delete `resolution_clamped` and its readers; `column_grid_cell_mm` =
  `floor_cell(request.resolution)` with the `debug_assert!`; delete the
  "Grid too large" label; `PreflightRefusal::requested_cell_mm` from
  `need.cell_mm`; the doc of the stride.
- Gate 5: gate set; the W3 sentry 7.2; `compare_runs` `IDENTICAL`.

---

## 7. Sentries and injections

Each sentry is written and run green (or red where stated) before the code
change it holds. Each injection is applied, the named test goes red, then
the file is restored with `command cp -f` and `cmp` is clean.

### 7.1 Item A

File `crates/rs_cam_core/tests/a_simulation_grid_takes_the_cell_it_asks_for_a16m.rs`
(no `required-features`; check the name before you add it to a list).

1. `no_fixture_meets_the_grid_cap` (written at the end of step 3, green
   before and after step 4): for each fixture project of G-OPGOLDEN, FM1,
   the 6.1 nets that load a project, and `planning/fixtures/rivmap100`,
   every footprint of `ProjectSession::simulation_need` gives at most 16 M
   cells at the project cell. It is the identity check: a fixture that
   passes it does not enter the deleted branch (PA1). The panic census of
   step 0 is the measured list; this test keeps the check after the
   branch is gone.
2. `a_grid_over_sixteen_million_cells_keeps_its_cell`: the grid dimensions
   for a 5000 x 5000 mm footprint at 0.1 mm, by `grid_cells` and by
   `SimulationNeed::grid_dims`, are 50 001 x 50 001, and the estimate counts
   that product (PA2). No allocation. Red at HEAD (the clamp). Plus one
   `#[ignore]` evidence test that allocates a 17 M cell Z grid (17 x 17 B =
   289 MB) and asserts `cell_size` bits equal the request.
3. `the_feed_optimisation_stock_keeps_its_legacy_cell` (PA4): every extent
   and cell of `old_callers_get_the_same_cells_bit_for_bit` gives
   `TransientGrid.capped_cell` == the legacy 16 M arithmetic.
4. `the_vertex_index_raises_the_stride_with_no_limit` (3.4): a need whose
   composite reservation passes `u32::MAX` at stride 1 is admitted with
   `MemoryRoom::UNLIMITED` (no system reading, so O2 does not act) at the
   smallest stride that fits the index; a need under it gets 1.
5. `policy_caps_are_pinned`: 8 M, 4 M, 16 M (moves
   `the_three_caps_keep_their_legacy_values`).
6. `an_unlimited_budget_refuses_past_the_system_memory` (O2): a room with no
   limit and `system_bytes: Some(need.bytes() - 1)` refuses; with
   `Some(need.bytes())` it admits.

Injections (each must go red):

- A-i1: put the clamp back in `from_bounds`. Red: test 2 (and the ignored test, when it runs).
- A-i2: `SimulationNeed::cells` keeps `effective_grid_cells` (a capped
  count). Red: test 2.
- A-i3: `capped_cell` of `TransientGrid` returns the floored request (no
  cap). Red: test 3.
- A-i4: `admit` skips `index_stride_floor`. Red: test 4.
- A-i6: `admit` ignores `system_bytes`. Red: test 6.
- A-i5: a vertex conversion back to `as u32`. Red: the unit test
  `a_vertex_id_past_u32_is_refused_not_wrapped` (new, in
  `stock/stock_mesh.rs` tests, on a synthetic `vertex_count`).

### 7.2 Item B (W3)

File `crates/rs_cam_core/tests/every_reader_takes_the_cell_the_grid_uses_w3.rs`.

1. `every_grid_and_every_report_hold_one_cell` (PW1): a session with a Top
   setup and one lateral setup simulates; each checkpoint grid
   `cell_size`, `simulation_resolution_mm()`, `column_grid_cell_mm` and the
   trace provenance cell have equal bits.
2. `the_diagnostics_cell_is_the_same_before_and_after_a_run` (PW2).
3. `a_stock_edit_drops_the_rest_record` (holds the key choice of R2): a
   stock size edit drops the simulation and the rest results.

Injections:

- W3-i1: `column_grid_cell_mm` = `request.resolution * (1 + EPSILON)`. Red:
  test 1.
- W3-i2: the lateral branch of `group_start_stock` builds at
  `request.resolution * 2`. Red: test 1 (and the `debug_assert!`).
- W3-i3: the diagnostics fallback reads `TOOL_RULE_CEILING_MM`. Red: test 2.
- W3-i4: remove the stock-edit drop. Red: test 3.

### 7.3 Item C

Core file `crates/rs_cam_core/tests/one_memory_preflight_for_every_surface_c.rs`:

1. `the_session_door_degrades_before_it_refuses`: a session job (the
   fixture of `sim_prefix_memo_s5`) with a room whose limit sits in
   `[bytes_at_stride(2), bytes())`: `run_simulation` stores a result with
   `display_degrade == for_stride(2)`; cut trace bytes, prior stocks and
   final stock equal to the `UNLIMITED` run (PC4); non-vacuity as item D
   (more than 100 samples, more than 10 mm³).
2. `a_refusal_keeps_the_old_simulation`: a first run with `UNLIMITED`,
   then a room one byte under `bytes_at_stride(cap)`:
   `Err(SessionError::OverMemoryBudget { job: Simulation, .. })`, the text
   equals `refusal.describe(Simulation)`, and `simulation_result()` is the
   first run (PC2).
3. `the_plan_need_reads_every_grid_box`: the fixture is a stock of
   100 x 40 x 60 mm (X, Y, Z: Z larger than Y) with a Top setup and one
   lateral setup whose local box is 100 x 60 in XY. `plan_simulation_need`
   takes the lateral footprint (100 x 60), not the world box (100 x 40)
   that the old viz loop took. E, G and moves are pinned from the old loop
   at HEAD (they do not move); the footprint is pinned at the new value.
4. `no_room_and_no_baseline_admit_at_the_index_floor` (PC5).
5. `no_product_source_skips_the_preflight` (PC1): a scan of
   `crates/rs_cam_core/src`, `crates/rs_cam_viz/src`,
   `crates/rs_cam_cli/src`: `Admission::unbudgeted` and
   `MemoryRoom::UNLIMITED` occur only inside `#[cfg(test)]` modules and
   test files (the pattern of `folder_maps_name_real_files_f140`), except
   their own definitions in `budget/`. `Admission::under_policy_cap`
   occurs in exactly one product file, `session/compute.rs`.

Viz (`compute::worker::tests`, `controller::tests`):

6. `the_gui_and_the_session_build_one_need` (PC3): the GUI request of a
   fixture with a lateral setup and `session.simulation_need(opts)` are
   equal.
7. The item D test `a_larger_display_stride_runs_what_stride_one_refuses_d`
   keeps its three arms through `memory_room()`.

CLI (`rs_cam_cli/tests/`):

8. `a_run_over_the_memory_limit_is_refused_with_the_core_sentence`:
   `project <fixture> --memory-limit 1MiB --emit-gcode ..` exits with an
   error whose text contains the core sentence; no `.nc` file exists.
9. `an_unlimited_run_states_no_degrade`: `--memory-limit unlimited`:
   `summary.json` has no `display_degrade` key; G-code as before.

Injections:

- C-i1: the session door passes `Admission::unbudgeted()` instead of
  `admit(..)`. Red: test 1 and test 5.
- C-i2: `release_simulation` before `admit`. Red: test 2.
- C-i3: `plan_simulation_need` reads only the world box. Red: test 3.
- C-i4: the CLI passes `MemoryRoom::UNLIMITED`. Red: test 8.
- C-i5: the GUI builder adds the model box to the need. Red: test 6.
- C-i6: one word of `describe` changes. Red: viz
  `the_preflight_refuses_a_simulation_that_cannot_fit_and_names_the_cell`
  (PC6).

---

## 8. Tests, pins and goldens that move; how to show identity under the cap

### 8.1 Identity for jobs under the cap

1. Before the change: sentry 7.1 test 1 is green on every fixture of
   G-OPGOLDEN, FM1, the 6.1 nets and rivmap100. So none of them enters the
   clamp branch.
2. The change deletes only that branch on the simulation path, and keeps
   the same arithmetic for the feed-optimisation stock (7.1 test 3).
3. After the change: the 6.1 nets green, G-OPGOLDEN and FM1 equal to the
   logs of HEAD line for line, `compare_runs.py` `IDENTICAL` on rivmap100.
4. The census of step 0 names every test that entered the branch. Only
   those tests may move. A move outside the census list is stop rule S2.

### 8.2 Expected moves

| Test or pin | Step | Move |
|---|---|---|
| `memory_budget_core_b1_b2_b3` `the_three_caps_keep_their_legacy_values` | 4 | `Ceiling` gone; 8 M, 4 M, 16 M (`TransientGrid`) |
| same, `old_callers_get_the_same_cells_bit_for_bit` | 4 | the legacy comparison targets `TransientGrid.capped_cell`; the `DexelGrid::would_exceed_grid` and `effective_cell_size` arms go |
| same, `a_budget_only_tightens_a_cap` | 4 | deleted with `cell_cap_under` (no production caller) |
| same, the `effective_grid_cells` assertions (near line 174) | 4 | read `grid_cells` |
| `a_display_stride_degrades_before_a_refusal_d` | 1, 4 | `preflight_display_stride` becomes `admit`; its "one grid clamped by the ceiling" is no longer clamped; the relation `rows x cols == need.cells()` still holds |
| `rapid_replay_shipped_gcode_s1` (`would_exceed_grid`) | 4 | the check goes; `MAX_FINE_WINDOW_CELLS` already bounds the window, and the "silently coarsened" assert stays true |
| `swept_wanaka_ab_s1` (`effective_cell_mm`) | 5 | reads `column_grid_cell_mm`; at wanaka 0.1 mm its value moves from 0.1066 to 0.1 if it runs at that cell |
| every reader of `resolution_clamped` [C: `rg -c`, 28 files]: core `compute/simulate.rs`, `session/mod.rs` (the session copy), `session/compute/tests.rs`, 13 core test files (`strategy_comparison_h4` 9 hits, `swept_wanaka_ab_s1` 4, `tier_trial_350` 2, ten with 1), viz `controller/events/compute.rs` (the notification), `controller/events/simulation.rs` and 9 `controller/tests/*` files | 5 | the field goes; a test that asserted `false` drops the line; a test that printed it prints `column_grid_cell_mm` |
| viz `the_preflight_refuses_a_simulation_that_cannot_fit_and_names_the_cell` | 1 | no text move; the call path changes |
| `sim_prefix_memo_s5` | 2 | no value move; the stride source changes |
| the census list of step 0 | 4 | stock bits move; list each with the cell before and after |
| the wanaka three-tier job | 4 | grid 16 M at 0.1066 mm becomes 18.2 M at 0.1 mm; the rest operations and their G-code move; a re-export is due |
| `Auto` projects whose rest rule asks for more than 16 M cells | 4 | the grid moves, or the GUI and CLI refuse with the core sentence |
| CLI `summary.json` | 3 | a new key only when the stride is above 1 |
| the GUI Generate All refusal (`plan_preflight_refusal`) | 3 | the need reads every grid box, not only the world box: a project whose lateral or flipped local box has more cells than the world box can now refuse at plan start where it did not; E, G and moves do not move |
| a one-operation generate with a rest carve (GUI `plan.target`, CLI walk) | 3 | the carve is now admitted; it can refuse where it ran before (only when the closing run fails at every stride) |
| item D sentry `a_display_stride_degrades_before_a_refusal_d`, `wave3_tests` | 1 | call `admit` in place of `preflight_display_stride`; `preflight_simulation` keeps its name |

---

## 9. Stop rules

- S1. Step 0: a fixture of G-OPGOLDEN, FM1, the 6.1 nets or rivmap100 is
  over 16 M cells. Stop: a pinned golden would move. Report to the lead.
- S2. After step 4 a test outside the census list moves. Stop.
- S3. `compare_runs.py` is not `IDENTICAL` on rivmap100 after any step.
  Stop.
- S4. Core `--lib` shows a red outside the known 8. Stop.
- S5. The mechanical edit of step 3 meets a file that `git status --short`
  shows as modified by another session. Stop and ask the lead.
- S6. The OR8 wanaka run: the guard stops it, or the peak RSS is above the
  estimate need plus the baseline. Stop: the estimate under-books. Report
  both numbers.
- S7. `df -h /` under 60 GB before a heavy build. Do not build.
- S8. A test that the census names allocates more than 2 GB after the
  change. Mark it `#[ignore]` with a reason and stop for a ruling.

---

## 10. Risks

- K1. **An unlimited budget has no grid net.** With `--memory-limit
  unlimited` and an absurd cell, `vec!` aborts on allocation. Today the
  16 M ceiling stops that. Mitigation: decision O2 (refuse a need above
  `system_memory_bytes()` when the budget is unlimited). The default limit
  is half of the RAM, so this needs an explicit choice.
- K2. **The GUI upload is not in the estimate**: about 96 B per cell of
  CPU memory during `build_vertex_data`, and about 120 B per cell of VRAM
  [I]. Near the budget edge the guard, not the preflight, catches it.
  Follow-up item: a core term from `size_of` of three `[f32; 3]`, pinned by
  a viz test against `size_of::<ColoredMeshVertex>()`.
- K3. **UI pauses grow with the grid**: the scrub map on the UI thread
  (about 0.38 to 0.58 s at 18.2 M [I]). Follow-up of item A is already
  open: move the map off the UI thread.
- K4. **Time grows with the grid**: about +13.6 % on wanaka [I].
- K5. **The operator's wanaka G-code changes** after A: a finer stock gives
  other rest moves. A re-export is due.
- K6. **The mechanical edit of about 190 call sites** in a shared tree.
  Stop rule S5.
- K7. **The baseline is per process.** Two surfaces can differ in verdict
  at the edge. The sentence states the baseline.
- K8. **`TransientGrid` keeps a silent coarsening** for the feed-optimisation
  stock. It is not the simulation grid, so the `budget/CLAUDE.md` rule
  holds, but it stays a debt.

---

## 11. Decisions for the operator

| Id | Question | Recommended default |
|---|---|---|
| O1 | Remove the simulation cap (section 3), or keep a cap with the fallback of 4.4? | remove |
| O2 | With an unlimited budget, refuse a need above the system RAM? | yes: a physical limit, derived, not a policy number |
| O3 | Book the scrub term (234 B per cell) for the CLI too, so every surface gives the same verdict? | yes (parity) |
| O4 | Fallback only: does the trace sample step read the realised cell? | yes; it moves bits only of a job clamped above 0.25 mm |
| O5 | `BRIEF.md` section 6, decision 2, in its new form. An `Auto` project whose rest rule asks for more than 16 M cells runs today at the ceiling cell (coarser than its rest needs). After A it runs at the cell it asks for when that fits the budget, and is refused (GUI, MCP and CLI, the core sentence) when it does not. Choose: (a) refuse when it does not fit; (b) cap the rest term of `Auto` at a grid that fits, which is a coarsening that the rest rule forbids | (a): no silent coarsening; the sentence names the finest cell that fits |

---

## 12. W6 and W7: short assessment

**W6: keep the sub-sample levels after the replay.**

- Today: the record lives for one toolpath replay and `end_toolpath`
  drops it (`toolpath_cells = Vec::new()`, `toolpath_pools = Vec::new()`);
  a clone drops it too [C: `stock/dexel.rs`; M: `A_REPORT.md` "Step 4"].
- Cost per cell from the types [C]: `ToolpathCell` = `f32` + `u32` = 8 B
  for every cell (dense), plus `SubSampleLevels` = `[f32; 16]` = 64 B per
  partly cut cell, plus 4 B per free slot. If each kept grid keeps its
  levels (E prior + G tail + 2 scrub = 12 grids at E = 9, G = 1), the dense
  part alone is 12 x 8 = 96 B per cell: 502 to 598 B per cell (+19 %) [I],
  plus 64 B x the edge cells of each grid. One measured share: on the
  sentry raster of `the_replay_record_holds_only_the_edge_of_the_cut`,
  319 slots at the peak and 98 at the end, of 2926 cut cells (10.9 % and
  3.3 %) [M: `planning/sim_engine_candidates_2026-12-08.md`, "Open item"].
  No share is measured on a production job. A sparse form (levels only, a per-band index) removes the dense
  8 B.
- What it needs: an operator ruling that the stock bits change (every pin
  and golden that reads a rim cell is re-blessed); the union of the next
  toolpath reads the levels, not the area mean; the plan carve (P2), the
  stock carry (`stock_carry.rs`, a flipped map must map or rebuild 16
  levels) and the playback route must keep Playback = `MetricAuto`; a
  reader must read the levels (wall position, rest near walls, scallop),
  or no reported value improves.
- Compare: a half cell costs 4 x the cells (+300 %); W6 costs about +19 %
  plus the edge. If W6 gives rim accuracy near that of a half cell, it
  costs fewer bytes for the same accuracy. Nobody measured that.
- Recommendation: no design phase now. First a one-day spike: in a test,
  keep the levels on one stock, and measure the rim error against a 0.05 mm
  reference and against the 0.1 mm stock of today, on rivmap100. Design
  only if the error falls by more than a half cell does per byte.

**W7: GPU stamping.**

- What it needs: a GPU dependency in core (core is GUI-free today; wgpu is
  a GPU, not a GUI, dependency, but the CLI also runs on machines with no
  GPU); WGSL kernels for the surface search (K0 to K2), the F4 16-bit mask
  and the engaged span; a CPU fallback for an overflow cell (2+ segments);
  device memory of at least the 17 B per cell grid plus the 8 B per cell
  record, so about 455 MB at 18.2 M cells [I], uploaded per group.
- Bit identity is not reachable: GPU `f32` `sqrt` and FMA and the reduction
  order differ from the CPU. So W7 needs a ruling that the GPU route is not
  bit-equal, or a GPU route for the display playback only.
- After K0, K1, K2, A and W2.2 the rivmap100 simulation is 21.5 s [M:
  `STATUS.md` row A]; item T (more bands per footprint, approved) costs
  less and keeps the stock bits.
- Recommendation: no design phase. Revisit after T and after the OR8
  wanaka timing, and only if the stamp phase is still more than half of
  the wall time.
