# W2 inventory: every reader and writer of a dexel ray

Date: 2026-12-09. Author: a read-only design agent. Input for `W2_DESIGN.md`
(HANDOVER section 7.7, stage W2.0).

Base: the working tree at `5fdc5b406`. No cargo command ran. No file under
`crates/` changed.

Marks:

- [C]: I read the code at that line.
- [G]: I saw only the grep line. I did not read the code around it.
- No mark: a proposal or a conclusion of this document.

## 0. The method and the measure

I used these search patterns over `crates/*/src`, `crates/*/tests`,
`crates/*/benches` and `crates/*/examples`. Each pattern was a separate search.

1. `\.rays\b`
2. `\bDexelRay\b`, `\bDexelSegment\b`
3. `\.ray\(`, `\.ray_mut\(`
4. the free helpers: `ray_subtract_above|below|interval`, `ray_blend_above|below`,
   `ray_union_interval`, `ray_top`, `ray_bottom`, `ray_top_material`,
   `ray_material_length(_above)`
5. `union_cut_height_(above|below)`, `tally_blend_(above|below)`,
   `ToolpathCell::start`, `cut_parts`, `ray_at_index`
6. `SmallVec`, `spilled`, `shrink_to_fit`, `inline_size`
7. `DexelGrid {` (struct literals), `rays:` / `rays,` (field inits)
8. the grid methods that read a ray by index: `top_z_at`, `has_material_above`,
   `material_length_at`, `top_material_at`, `union_interval_at`,
   `subtract_interval_at`, `clear_above_at`, `clear_below_at`

I removed false hits:

- `tests/bvh_pick_equals_brute_force_sel2.rs` (`tally.rays` is a counter) [C].
- `adaptive/geodesic/*` (`field.ray(..)` is a geodesic ray) [G].
- `geometry/nn_order.rs` (`strays.push`) and the viz corridor test (`Ray {`) [G].

The measure is a matched LINE. A `use` line and a signature count as one line
each. A call split over two lines can count twice. The callers of the grid
methods in pattern 8 are not in the line counts, because they compile
unchanged in W2.1 (section 5.1).

## 1. The types today

- `DexelSegment { enter: f32, exit: f32, material: MaterialSlot }`, 12 B
  (`stock/dexel.rs:20`) [C]. `MaterialSlot(pub u8)` (`material_slot.rs:32`) [C].
- `MATERIAL_SLOT_CAPACITY = 8` (`material_slot.rs:23`) [C]. So a slot uses the
  values 0 to 7 only. The values 8 to 255 of the slot byte are free.
- `DexelRay = SmallVec<[DexelSegment; 1]>`, 24 B (`dexel.rs:51`) [C].
- `DexelGrid` (`dexel.rs:605`) [C] has these per-cell fields, all `pub`:
  `rays`, `conservative_top`, `machined`, `toolpath_cells`, and one
  `toolpath_pools: Vec<LevelPool>` for each band.
- `Clone for DexelGrid` (`dexel.rs:746`) [C] copies `rays`,
  `conservative_top` and `machined`. It does NOT copy `toolpath_cells` or
  `toolpath_pools`.
- `begin_toolpath(from_high, band_rows)` (`dexel.rs:846`) [C] makes the level
  pools. They do not exist before a replay.
- `GridBand` (`dexel_stock/band.rs:43`) [C] holds `rays: &mut [DexelRay]`,
  `conservative_top: &mut [f32]`, `machined: &mut [bool]`,
  `toolpath_cells: &mut [ToolpathCell]` and `toolpath_pool: Option<&mut LevelPool>`.
- `serial_bands` (`band.rs:155`) and `par_bands` (`band.rs:207`) [C] chunk
  `rays`, `conservative_top` and `machined` with one chunk size,
  `BAND_ROWS * cols`. They zip the three chunk iterators with `band_records`.
  `BAND_ROWS = 8` (`band.rs:118`) [C].

## 2. The helpers of `stock/dexel.rs` (the ray algebra)

All are free functions on `&mut DexelRay` or `&DexelRay` / `&[DexelSegment]` [C].

| Line | Function | Kind | Segment count effect |
|---|---|---|---|
| 60 | `ray_subtract_above` | cut above | walks from the end; `remove` or trims `exit`. Only shrinks. |
| 84 | `ray_subtract_below` | cut below | walks from the start; `remove` or trims `enter`. Only shrinks. |
| 118 | `ray_blend_above` | blend | `f >= 1` calls `ray_subtract_above`; else trims `exit` or `remove`. Only shrinks. |
| 391 | `ray_blend_below` | blend | the mirror. Only shrinks. |
| 430 | `ray_subtract_interval` | cut interval | trim, `remove`, or SPLIT (`insert(i + 1, ..)`). Can grow by 1 per segment. |
| 468 | `ray_union_interval` | union / add | `insert` per gap, then `ray_merge_touching`, then `shrink_to_fit` if spilled and `len <= 1`. Can grow or shrink. |
| 515 | `ray_merge_touching` (private) | union | merges EVERY neighbour pair on the whole ray with the same slot and `prev.exit >= seg.enter`, not only the pair at the insert. |
| 531 | `ray_top_material` | read top slot | |
| 536 | `ray_material_length` | read all | sums `length()` in segment order. |
| 542 | `ray_top` | read top | `last().exit` |
| 548 | `ray_bottom` | read bottom | `first().enter` |
| 557 | `ray_material_length_above` | read all | |
| 174 | `ToolpathCell::start(&[DexelSegment], from_high)` | read top or bottom | |
| 265 | `union_cut_height_above(&[DexelSegment], ..)` | read top, bottom, `len()` | `release_if_level` reads the segment count (`dexel.rs:283`, `:319`). |
| 291 | `union_cut_height_below` | the mirror | |

Grid methods in `dexel.rs` that touch `rays` directly [C]: `from_bounds` (825,
construct), `begin_toolpath` (849, read top or bottom of all), `ray` (915),
`ray_mut` (925), `top_z_at` (937), `has_material_above` (948),
`material_length_at` (1028), `top_material_at` (1051), `union_interval_at`
(1064), `subtract_interval_at` (1089), `Clone` (749).

`material_slot.rs:291` `tally_blend_above` and `:309` `tally_blend_below` take
`&[DexelSegment]` and iterate all segments [C].

## 3. The site table

Columns:

- **Hot**: yes = inside a stamp kernel of `stamping.rs`, `swept.rs` or
  `band_batch.rs`, or in the `cut_cell` call chain.
- **Multi &mut**: yes = the code holds `&mut` to more than one cell at one
  time, or the site is in a parallel band.
- **Slice**: yes = the code needs a contiguous `&[DexelSegment]` (it calls
  `windows`, indexes `[0]`, keeps `&[DexelSegment]` values, compares whole
  rays, or passes the ray to a function that takes a slice).

`band_batch.rs` has no ray access [C: grep of `ray`, `rays`, `cut_parts`
found only comments about arrays].

### 3.1 Production sites (outside the test modules)

| File:line | Function | Kind | Hot | Multi &mut | Slice | Mark |
|---|---|---|---|---|---|---|
| `dexel_stock/stamping.rs:800-833` | `cut_cell` | blend (via `union_cut_height_*`, `tally_blend_*`, `ray_blend_*`) | yes | no (one cell) | yes (`union_cut_height_*` and `tally_blend_*` take a slice) | [C] |
| `stamping.rs:958, 961` | trait `StampTarget::ray_at_index`, `cut_parts` | accessor | yes | no | no | [C] |
| `stamping.rs:990, 1002-1012` | `impl StampTarget for DexelGrid` | accessor; `cut_parts` returns the ray plus the record of the band `idx / (BAND_ROWS * cols)` | yes | no | no | [C] |
| `stamping.rs:1041, 1053-1062` | `impl StampTarget for GridBand` | accessor; ray plus the band record | yes | band | no | [C] |
| `stamping.rs:1313, 1442` | `stamp_point_on_grid` (1313), `stamp_segment_on_grid` (1442) | blend | yes | no | no | [C: the two lines] |
| `stamping.rs:1630, 1722` | `stamp_segment_on_band` (both lines) | blend | yes | band | no | [C: the two lines] |
| `stamping.rs:2272-2286` | `stamp_segment_with_metrics`, degenerate branch | read all (length before and after); blend | yes | band | no | [C] |
| `stamping.rs:2420` | `stamp_segment_with_metrics`, inert cell | read all, through `ray_at_index(&mut)` | yes | band | no | [C] |
| `stamping.rs:2437-2470` | `stamp_segment_with_metrics`, covered cell | read all (`pre_len`, `above`); blend; read all again through a second `ray_at_index` | yes | band | no | [C] |
| `dexel_stock/swept.rs:374-387` | `stamp_plunge_chunk` | read all; blend | yes | band | no | [C] |
| `swept.rs:652` | `stamp_swept_chunk`, inert cell | read all; it indexes `band.rays[idx]` DIRECTLY, not through the trait | yes | band | no | [C] |
| `swept.rs:678-694` | `stamp_swept_chunk`, covered cell | read all; blend | yes | band | no | [C] |
| `dexel_stock/band.rs:40, 44, 173-199, 225-251` | `GridBand`, `serial_bands`, `par_bands` | parallel band split: chunks of `rays` zipped with `conservative_top`, `machined`, the records; `rays.len() / cols` gives the band rows | yes | yes (one `&mut` slice per band, in parallel) | no | [C] |
| `dexel_stock/simulation.rs:166` | `simulate_*` range replay | count only (`rays.len()`) | no | no | no | [C] |
| `dexel_stock/mod.rs:552` | `restore_z_window_from` | replace a span of whole rays: `clone_from_slice` of one row span, grid to grid | no | yes (a row span) | no | [C] |
| `dexel_stock/mod.rs:731` | `clearance_scan` (a method of `TriDexelStock`) | read top | no | no | no | [C: lines 724-735] |
| `dexel_stock/mod.rs:763-764` | `clear_above_at` | cut above | no | no | no | [C] |
| `dexel_stock/mod.rs:798-799` | `clear_below_at` | cut below | no | no | no | [C] |
| `dexel_stock/layer_query.rs:91-97` | `layer_over` (under `standing_layer_mm`) | read top | no (read-only probe) | no | no | [C] |
| `dexel_stock/stock_edit.rs:169` | `outline_fill_edits` | read top | no | no | no | [C] |
| `stock_edit.rs:320, 329` | `apply_column_edits` | read all (length before and after); the write goes through `union_interval_at` / `subtract_interval_at` | no | no | no | [C] |
| `dexel_stock/sample_coalesce.rs:63, 103` | the memory estimate | `size_of::<DexelRay>()` | no | no | no | [C: the lines] |
| `compute/stock_carry.rs:41, 184-212` | `carry_stock_into_group` | replace the whole ray (`collect::<DexelRay>()`); `iter_mut` over `rays` zipped with `conservative_top` and `machined` | no | yes (serial `iter_mut` over all cells) | no | [C] |
| `stock_carry.rs:200` | `carry_stock_into_group` | read all of the source ray | no | no | no | [C] |
| `stock_carry.rs:281-285` | `recompute_conservative_top` | read top of all rays | no | no | no | [C] |
| `compute/toolpath_stats.rs:646-651` | `StockSnapshotStamp::of` (the stock digest) | serialisation / hash: `len`, each `enter` and `exit` bit; NOT the slot | no | no | no | [C] |
| `compute/sim_prefix.rs:789` | `estimated_bytes_with` | count only, `rays.len() * 32` | no | no | no | [C] |
| `budget/estimate.rs:42, 57` | `dexel_cell_bytes` | `size_of::<DexelRay>()` | no | no | no | [C: the lines] |
| `stock/dexel_mesh.rs:86-99` | `dexel_stock_to_entry_surface_mesh` | mesh: read top, bottom, top or bottom slot | no | no | no | [C] |
| `dexel_mesh.rs:315` | `side_grid_to_mesh` | mesh: `Vec<&[DexelSegment]>` of ALL cells, then iterates segments | no | no | yes | [C] |
| `dexel_mesh.rs:503-505` | `append_drill_cylinders` | mesh: read top and bottom | no | no | no | [C] |
| `stock/dexel_mesh_mc.rs:84-95` | `z_grid_marching_cubes` | mesh: read top, bottom, slots | no | no | no | [C] |
| `dexel_mesh_mc.rs:150, 366` | `z_grid_marching_cubes` (150), `marching_cubes_on_blocks` (366) | mesh: `ray_gaps` of each ray | no | no | yes (`windows(2)`) | [C] |
| `dexel_mesh_mc.rs:273-310` | `marching_cubes_on_blocks` | mesh: read top, bottom, slots, `len()` | no | no | no | [C] |
| `dexel_mesh_mc.rs:513, 518` | `top_slot`, `bottom_slot` (`&DexelRay`) | read top / bottom slot | no | no | no | [C] |
| `dexel_mesh_mc.rs:844` | `ray_gaps(&DexelRay)` | read all, `windows(2)` | no | no | yes | [C] |
| `adaptive3d/mod.rs:550` | `stock_top_z_at` | read top | no | no | no | [C] |
| `adaptive3d/mod.rs:563` | `stock_has_material_above` | read all | no | no | no | [C] |
| `adaptive3d/path.rs:656` | `PriorStockTops::read` | read top | no | no | no | [C] |
| `adaptive3d/path.rs:1024-1025` | `debug_adaptive_3d_segments_for_f029_probe` | read all (max of `exit`) | no | no | no | [C] |
| `adaptive3d/path.rs:1229, 1305` | `adaptive_3d_segments_probed` (border and boundary clear) | cut above through `ray_mut` | no | no | no | [C] |
| `adaptive3d/level_contour.rs:1426` | `StripTops::new` | read top. Production: the test module starts at line 2244; the `#[cfg(test)]` at 862 is a `thread_local!` [C] | no | no | no | [C] |
| `adaptive3d/region_map.rs:117` | `AreaRegionMap::from_detection` | read top | no | no | no | [G] |
| `dressup/feedopt.rs:103-104` | `estimate_engagement` | read top | no | no | no | [C] |

### 3.2 Test sites inside `src/` (test modules)

| File | Lines | Kind | Mark |
|---|---|---|---|
| `stock/dexel.rs` tests (from 1146) | 84 lines | construct (`mray`, `ray_from`), every helper, `grid.ray` / `ray_mut` | [G] for most; the helper list [C] |
| `dexel_stock/mod.rs` tests (from 973) | 49 lines | read top / bottom through `grid.ray`; `ray_mut(..).clear()` (1627); iterate all rays (1221) | [G]; 1215-1225 [C] |
| `dexel_stock/stamping.rs` tests | 2812-2816 `grid_bit_hash` (hash: `len`, `enter`, `exit`, NOT the slot); 3075-3083 `assert_grids_bit_identical` (compare whole grid) | [C] |
| `dexel_stock/swept.rs` tests | 1311-1319 compare whole grid by bits | [C] |
| `dexel_stock/tile_mip.rs` tests | 319, 334, 360: `rays.len()` only | [C] |
| `dexel_stock/cut_direction.rs` tests | 128-130: `grid.ray(0, 0)`, `len()`, `ray[0]` | [C] |
| `stock/dexel_mesh.rs` tests | 22 lines: `ray_mut` with subtract above / below / interval, `.clear()` | [G] |
| `stock/dexel_mesh_mc.rs` tests | 1101, 1131, 1170-1171: `ray_mut` cuts, `.clear()` | [G] |
| `stock/dexel_mesh_mc/stride_tests.rs` | 14 lines: iterate all, `ray_gaps`, `ray_mut` cuts, `.clear()`, `len() > 1` | [G] |
| `stock/collision.rs` tests | 1036-1038: `for ray in &mut grid.rays` (multi &mut, serial) | [C] |
| `adaptive/mod.rs` tests | 1651-1654: `&mut grid.rays[idx]` cut above | [C] |
| `adaptive3d/tests.rs` | 49-86: struct literal `DexelGrid { rays, .. }` with `SmallVec::new()` / `from_buf` (construct); 782, 2500, 2508, 2543, 2939: `ray_mut` cut above | [C] 40-80; others [G] |
| `adaptive3d/level_contour.rs` tests | 2567, 2655: `ray_mut` cut above | [G] |
| `compute/simulate.rs` tests | 3513-3524: `assert_eq!(a.rays, b.rays)` (compare whole grid); 3941-3950: `ray.len()`, `ray[0]`; 4006-4009: `assert_ne!(ray, ray)` | [C] |
| `dressup/tests.rs` | 3569-3574: compare whole grid by bits | [C] |
| `rs_cam_viz/src/app/simulation.rs` tests (from 902) | 1048-1060: compare whole grid by `rays` zip; `ray(r, c)[0].exit` | [G] |
| `rs_cam_viz/src/compute/worker/tests.rs` | 1755, 1769, 1905, 1917: `z_grid.ray(r, c)` reads | [G] |

### 3.3 Test sites in `crates/*/tests`

| File | Kind | Mark |
|---|---|---|
| `material_per_segment_s1.rs` | 70, 205, 236: `&mut grid.rays[idx]` cut above; 258: `ray(r, c).as_slice() == [..]`; 268, 310: iterate all, read slots; 276: `assert_eq!(snap.rays, dst.rays)`; 284-329: `spilled()`, `capacity()`, `size_of` (moves in W2.2); 333-338: standalone `DexelRay` plus `ray_union_interval` | [C] |
| `stock_carries_across_setups_s0.rs` | 194 read all; 484 iterate all, `ray[0]`; 587 bits of all; 715 lengths of all | [C] |
| `a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan.rs` | 113: bits of all rays | [C] |
| `rapid_check_catches_real_side_strikes_g_rapid6497.rs` | 97-98: `&mut rays[..]` cut above | [G] |
| `rapid_check_catches_shallow_plunges_g_rapidplungetol.rs` | 106-107: `&mut rays[..]` cut above | [G] |
| `band_stamping_determinism_s3.rs`, `swept_stamping_s1.rs`, `playback_band_dispatch_s6.rs` | compare whole grid by bits | [G] |
| `sub_cell_stamping_fa.rs` | 76, 249, 321 read top; 85-90 compare all, lengths | [G] |
| `sim_prefix_memo_s5.rs` | 255-256 hash of all rays; 622 `rays.len() * 32` (mirror of `sim_prefix.rs:789`) | [G] |
| `sim_trace_sample_rate_g_simmem.rs`, `rapid_replay_shipped_gcode_s1.rs` | lengths of all | [G] |
| `end_to_end.rs` | 434-440 zip and tops; 489-502 iterate and tops | [G] |
| `wanaka_axial_doc.rs` | 314, 699: `&rays[idx]` read | [G] |
| `a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope.rs` | 316: iterate all | [G] |
| `the_simulation_meets_the_swept_volume_g_simscan.rs` | 288 read; 1165 `ray != ray` | [G] |
| `stock_changes_apply_to_the_stock_s3.rs`, `adaptive3d_boundary_clear_parity.rs` | read one ray | [G] |
| `drill_op_step3.rs`, `drill_flip_removal_g_drillflip.rs`, `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift.rs`, `agent_search_coverage.rs` | read top / bottom / length through `ray(r, c)`; `agent_search_coverage.rs:331` cut above through `ray_mut` | [G] |
| `step5_marching_cubes.rs`, `stock_mesh_faces_outward_f1.rs`, `stock_materials_show_in_every_view_s5.rs` | cut above / interval and `.clear()` through `ray_mut` | [G] |
| `memory_budget_core_b1_b2_b3.rs` | 36, 47: `size_of::<DexelRay>()` (moves in W2.2) | [G] |

### 3.4 Callers of the grid methods that read or write a ray by index

These callers do not touch the storage. They compile unchanged in W2.1,
because the method keeps its signature. Only the method body in
`stock/dexel.rs` or `dexel_stock/mod.rs` changes. I counted them with
`rg -n '\.<method>\('` outside `stock/dexel.rs`. I did not read them.

| Method | Kind | Lines | Files |
|---|---|---|---|
| `top_z_at` | read top | 70 | 39 |
| `has_material_above` | read all | 3 | 2 |
| `material_length_at` | read all | 3 | 3 |
| `top_material_at` | read top slot | 1 | 1 |
| `union_interval_at` | union / add | 6 | 4 |
| `subtract_interval_at` | cut interval | 2 | 2 |
| `clear_above_at` (`TriDexelStock`) | cut above | 39 | 28 |
| `clear_below_at` (`TriDexelStock`) | cut below | 1 | 1 |
| `conservative_top_at`, `machined_at` | no ray access | 15, 2 | 9, 2 |

### 3.5 Tests for an empty ray

- Explicit: `ray(1, 1).is_empty()` in `dexel_stock/mod.rs:1628, 1632` (tests)
  [G]. No production site calls `is_empty()` on a ray [C: grep].
- Implicit (an empty ray reads as `None` or NaN):
  - `union_cut_height_above` / `_below`: `ray.last()?` and `ray.first()?`
    return `None` (`dexel.rs:272-273`, `:298-299`) [C].
  - `ToolpathCell::start` writes `base = NaN` for an empty ray
    (`dexel.rs:181`) [C]. `cut_cell` then skips the record on
    `record.cell.base.is_nan()` (`stamping.rs:809`) [C].
  - `ray_top` / `ray_bottom` / `ray_top_material` return `None`. The mesh
    passes treat a `None` top or bottom as an empty cell
    (`dexel_mesh.rs:91-95`, `dexel_mesh_mc.rs:89-94`, `:274`) [C].
  - `top_slot` / `bottom_slot` return `MaterialSlot::STOCK` for an empty ray
    (`dexel_mesh_mc.rs:513-520`) [C].
  - `recompute_conservative_top` reads an empty ray as `floor`
    (`stock_carry.rs:284`) [C].
- Under W2.2 an empty ray must give an empty slice (`&[]`), so every
  implicit test keeps its result.

### 3.6 Benches and examples

- `crates/rs_cam_core/benches/*`: 0 ray sites [C: grep]. The benches use
  `TriDexelStock`, the stamp entry points, `dexel_stock_to_mesh` and the clone
  in `bench_dexel_checkpoint_clone` (`perf_suite.rs:619`) [G].
- `crates/*/examples`: 0 ray sites [C: grep].

## 4. The spill moments

"Grow": a ray goes from one segment to more than one. "Return": it goes from
more than one to one (or zero).

### 4.1 The stamp kernels never grow a ray

- `cut_cell` (`stamping.rs:800`) calls only `union_cut_height_*` (read
  only), `tally_blend_*` (read only), `ray_blend_above` and `ray_blend_below`
  [C].
- `ray_blend_above` / `ray_blend_below` call `ray_subtract_above` / `_below`
  or trim one end or `remove` [C]. None of them inserts.
- Conclusion: the hot path and the parallel bands NEVER add a segment. They
  only trim a segment, remove a segment, or empty a ray. Under W2.2 a band
  writes to its overflow store only to shrink or to release a slot.
- The HANDOVER names "an undercut, a side grid" as a spill cause. In the
  code I read, a stamp from the low side (`ray_blend_below`) also only
  shrinks. A Z-grid ray cut from the top and then from the bottom stays one
  segment (`compute/simulate.rs:3941` test asserts `len() == 1` after top and
  bottom cuts) [C]. I found no stamp path that splits a ray.

### 4.2 Where a ray grows (every production and test path)

1. **`ray_subtract_interval`, split branch** (`dexel.rs:441-446`) [C].
   A segment `[e, x]` with `e < a` and `x > b` becomes `[e, a]` at index `i`
   and `[b, x]` at `i + 1`. Both keep the slot of the source. The loop then
   steps `i += 2`. Order: ascending.
   Production callers: `DexelGrid::subtract_interval_at` ← `apply_column_edits`
   with `ColumnEditOp::Subtract` (`stock_edit.rs:326`) [C] ←
   `compute/stock_change_apply.rs:306, 318` (the S3 stock change, on the
   setup stock and on the global stock) [G].
2. **`ray_union_interval`** (`dexel.rs:468-507`) [C].
   - The gaps of `[a, b]` come out in ascending order (one pass over the
     sorted ray).
   - Each gap goes in at `partition_point(|s| s.enter < lo)`, with the new slot.
   - `ray_merge_touching` then merges every same-slot neighbour pair whose
     `prev.exit >= seg.enter`. The merged segment keeps the slot of `prev`
     and takes `exit = max(prev.exit, seg.exit)`.
   - Then `shrink_to_fit` runs only if the ray is spilled and `len <= 1`.
   - It grows when a new gap segment does not touch a neighbour of the same
     slot. Examples: a different slot above the top or below the bottom; a
     part fill of an interior gap. A fill of a WHOLE interior gap with the
     slot of both neighbours merges the three segments into one, because
     `ray_merge_touching` walks the whole ray (`dexel.rs:515-527`) [C].
   Production callers: `union_interval_at` ← `apply_column_edits` with
   `ColumnEditOp::Union` (`stock_edit.rs:325`) [C] ← `stock_change_apply.rs`
   [G].
3. **The carry** (`compute/stock_carry.rs:200-212`) [C]. The whole ray is
   replaced by a `collect::<DexelRay>()` of the source ray. A multi-segment
   source gives a multi-segment ray. When `z_flipped`, the code walks the
   source in REVERSE and writes `DexelSegment::new(map_z(exit), map_z(enter),
   slot)`. `map_z = z_offset + z_sign * z` with `z_sign = -1` when flipped
   (`stock_carry.rs:157-163`) [C], so the result is ascending again.
4. **`restore_z_window_from`** (`dexel_stock/mod.rs:552`) [C]. It copies whole
   rays from a source grid of the same shape with `clone_from_slice`, one row
   span at a time. A multi-segment source ray gives a multi-segment ray.
5. **`Clone for DexelGrid`** (`dexel.rs:749`) [C]. It copies every ray.
6. **Construction**: `from_bounds` always gives one segment (`dexel.rs:824-826`)
   [C]. `adaptive3d/tests.rs:63-66` gives zero or one [C]. The test helper
   `mray` (`dexel.rs:1165`) and `material_per_segment_s1.rs:333` build rays
   directly [C].

### 4.3 Where a ray returns to one segment (or to zero)

- `ray_subtract_above`: `remove(i)` from the end (`dexel.rs:68`) [C].
- `ray_subtract_below`: `remove(i)` from the start (`dexel.rs:90`) [C].
- `ray_blend_above` / `_below`: `remove(i)` when the trimmed segment has no
  length (`dexel.rs:143`, `:414`) [C]. This is the HOT path, inside a band.
- `ray_subtract_interval`: `remove(i)` of a segment inside `[a, b]`
  (`dexel.rs:440`) [C].
- `ray_merge_touching`: `remove(i)` after a merge (`dexel.rs:522`) [C].
- `clear()` through `ray_mut`: tests only [G].
- The carry and `restore_z_window_from` can also replace a multi-segment ray
  with a single one.

The heap rule of today: a `SmallVec` that spilled KEEPS its heap buffer after
a `remove` takes it back to one segment. Only `ray_union_interval` calls
`shrink_to_fit` (`dexel.rs:504-506`) [C]. So today a stamp that cuts a
two-segment ray down to one leaves a spilled ray of length 1. The bits do not
depend on this. The memory and the `spilled()` asserts of
`material_per_segment_s1.rs` (284-338) do [C].

## 5. The interface proposal for W2.1

### 5.1 The key question: does a site need a contiguous slice?

These sites need a `&[DexelSegment]`:

- `union_cut_height_above` / `_below`, `ToolpathCell::start` (hot or replay).
- `tally_blend_above` / `_below` (hot, on a stock with added material).
- `side_grid_to_mesh` (`Vec<&[DexelSegment]>` of all cells at one time).
- `ray_gaps` (`windows(2)`).
- every `ray[0]`, `as_slice()`, `ray == ray`, `rays == rays` in tests.

The answer decides the read view type:

- **Three arrays** cannot give a `&[DexelSegment]` for a single-segment cell.
  No `DexelSegment` exists in memory. Every slice site then needs an owned
  view (a copy) or a rewrite.
- **The compact ray** can give one with no copy, IF the single-segment cell
  IS a `DexelSegment`. `DexelSegment` is 12 B: two `f32`, one `u8`, three
  padding bytes. The workspace denies `unsafe`, so the tag cannot live in the
  padding. But the slot byte has free values: a slot is 0 to 7
  (`MATERIAL_SLOT_CAPACITY = 8`, `material_slot.rs:23`) [C]. So the tag can
  be a reserved slot value. For example: 0 to 7 = one segment of that slot;
  `0xFE` = empty; `0xFF` = overflow, with `enter` and `exit` holding the pool
  offset and the count as `f32::from_bits(u32)`. Then
  `std::slice::from_ref(&cells[idx])` is the view of a single ray, and
  `&pool[off..off + n]` is the view of an overflow ray. Both are
  `&[DexelSegment]`, with no `unsafe`.
- **Both choices still need an overflow store** for a ray of more than one
  segment. Three arrays only change the layout of the single case.

So the read interface of W2.1 can be the plain slice. That is the smallest
interface, and it is the reason for the recommendation in 5.4.

CAUTION: the plain slice view COMMITS W2.1 to choice A. The lead chooses in
W2.0. To keep choice B open, W2.1 must use an owned view instead:
`RayRef<'a>` with `Deref<Target = [DexelSegment]>` (W2.1: it wraps
`&'a [DexelSegment]`; under B: `Empty | One(DexelSegment) | Many(&'a [..])`).
With that fallback these sites change:

- every caller that passes `grid.ray(r, c)` to a free helper adds a `&`
  (`ray_top(&grid.ray(r, c))`), about 11 files plus most test modules;
- `grid.rays.get(i).and_then(ray_top)` becomes a closure (a function item
  does not take a deref coercion): `stock_edit.rs:169`, `mod.rs:731`;
- `dexel_mesh.rs:315` collects `Vec<RayRef>`;
- `ToolpathCell::start`, `union_cut_height_*` and `tally_blend_*` take
  `&ray_ref` (a deref), with one 12 B copy per single-segment cell on the
  hot path.

### 5.2 The method and view set

The owned `DexelRay` (the `SmallVec`) STAYS as a public value type. It is the
segment list for a fixture, for the carry, and for the reference model of the
W2.2 test. Only the grid field becomes private.

```rust
// stock/dexel.rs
pub struct DexelGrid { rays: Vec<DexelRay>, /* private */ .. }

impl DexelGrid {
    // read
    pub fn cell_count(&self) -> usize;                        // rays.len()
    pub fn ray(&self, row: usize, col: usize) -> &[DexelSegment];   // was &DexelRay
    pub fn ray_at(&self, idx: usize) -> Option<&[DexelSegment]>;    // rays.get(idx)
    pub fn rays(&self) -> impl ExactSizeIterator<Item = &[DexelSegment]> + '_;
    pub fn rays_eq(&self, other: &Self) -> bool;              // logical, by segment
    // write, one cell
    pub fn ray_mut(&mut self, row: usize, col: usize) -> RayMut<'_>; // was &mut DexelRay
    pub fn ray_mut_at(&mut self, idx: usize) -> RayMut<'_>;
    pub fn set_ray(&mut self, idx: usize, segs: &[DexelSegment]);    // carry
    // write, many cells
    pub(crate) fn copy_rays_from(&mut self, src: &Self, span: Range<usize>); // restore
    pub(crate) fn parts_mut(&mut self) -> GridPartsMut<'_>;   // band split
    // construct
    pub fn from_rays(rows, cols, origin_u, origin_v, cell_size, axis,
                     rays: Vec<DexelRay>, conservative_top: Vec<f32>) -> Self;
    pub fn column_bytes() -> usize;                           // budget, sample_coalesce
}

/// One cell, writable. W2.1: wraps `&mut DexelRay`.
/// W2.2: `{ cell: &mut DexelSegment, pool: &mut OverflowPool }`.
pub struct RayMut<'a>(..);
impl RayMut<'_> {
    pub fn segments(&self) -> &[DexelSegment];
    pub fn subtract_above(&mut self, z: f32);
    pub fn subtract_below(&mut self, z: f32);
    pub fn blend_above(&mut self, surface: f32, f: f32);
    pub fn blend_below(&mut self, surface: f32, f: f32);
    pub fn subtract_interval(&mut self, a: f32, b: f32);
    pub fn union_interval(&mut self, a: f32, b: f32, slot: MaterialSlot);
    pub fn clear(&mut self);
    pub fn set(&mut self, segs: &[DexelSegment]);
}

/// The rays of one band. W2.1: wraps `&mut [DexelRay]`.
/// W2.2: `{ cells: &mut [DexelSegment], pool: &mut OverflowPool }`.
pub(crate) struct RayBandMut<'a>(..);
impl RayBandMut<'_> {
    pub fn len(&self) -> usize;
    pub fn get(&self, idx: usize) -> &[DexelSegment];
    pub fn get_mut(&mut self, idx: usize) -> RayMut<'_>;
}

/// The split borrow that `band.rs` needs: all per-cell arrays at once.
pub(crate) struct GridPartsMut<'a> {
    pub rays: RayStoreMut<'a>,          // gives chunks_mut / par_chunks_mut of RayBandMut
    pub conservative_top: &'a mut [f32],
    pub machined: &'a mut [bool],
    pub toolpath_cells: &'a mut Vec<ToolpathCell>,
    pub toolpath_pools: &'a mut Vec<LevelPool>,
}
```

The free read helpers (`ray_top`, `ray_bottom`, `ray_top_material`,
`ray_material_length`, `ray_material_length_above`) change their parameter
from `&DexelRay` to `&[DexelSegment]`. A `&DexelRay` coerces to a slice at a
call, so the old callers compile. The free write helpers stay on
`&mut DexelRay`; `RayMut` calls them in W2.1.

Hot path changes:

- `StampTarget::ray_at_index(&mut self, idx) -> &mut DexelRay` becomes
  `ray_view(&self, idx) -> &[DexelSegment]`. Every caller only reads
  (`stamping.rs:2420, 2437, 2466`) [C].
- `StampTarget::cut_parts` returns `(RayMut<'_>, Option<ToolpathRecord<'_>>)`.
- `cut_cell(ray: &mut RayMut<'_>, ..)`. It passes `ray.segments()` to
  `union_cut_height_*` and `tally_blend_*`, and calls `ray.blend_above` /
  `blend_below`.
- `GridBand.rays` becomes `RayBandMut<'a>`.

### 5.3 Sites that need a change of shape, not only a rename

| Site | Change |
|---|---|
| `band.rs:155-253` | `self.rays.chunks_mut` / `par_chunks_mut` while other fields are borrowed: needs `parts_mut()` and a chunk iterator of `RayBandMut`. |
| `stamping.rs:958-1062` | trait signatures (`ray_view` by `&self`, `cut_parts` returns `RayMut`). |
| `stamping.rs:2437-2470`, `swept.rs:678-694`, `stamping.rs:2272-2286`, `swept.rs:374-387` | `cut_cell(&mut ray, ..)` and the length reads go through `ray.segments()`; no move of the handle. |
| `swept.rs:652` | `&band.rays[idx]` becomes `band.rays.get(idx)`. |
| `stock_carry.rs:184-212` | the `iter_mut` zip over `rays`, `conservative_top`, `machined` holds `&mut` to all cells. It becomes an index loop with `set_ray(idx, ..)` (a lending iterator over `RayMut` with one pool is not possible), or uses `parts_mut()`. Build the segments in a small local buffer. |
| `dexel_stock/mod.rs:552` | `clone_from_slice` becomes `copy_rays_from`. Under W2.2 it copies segment by segment, because the two grids have different pool offsets. |
| `adaptive3d/tests.rs:75-86` | struct literal becomes `DexelGrid::from_rays(..)`. |
| `collision.rs:1036` (test) | `for ray in &mut grid.rays` becomes an index loop on `ray_mut_at`. |
| `dexel_mesh.rs:315` | `Vec<&[DexelSegment]>` keeps its shape with the slice view. Under three arrays it needs owned views. |
| whole-grid compares (`simulate.rs:3513-3524`, `material_per_segment_s1.rs:276`, the bit-compare helpers) | `rays_eq`, or `a.rays().eq(b.rays())`. A derived compare of storage is WRONG under W2.2: equal content can sit at different pool offsets. |
| `material_per_segment_s1.rs:284-338` | `spilled()` and `capacity()` read the storage. Keep only the standalone `DexelRay` part; the grid part moves in W2.2. |

All other sites are a rename (`grid.rays.get(i)` → `grid.ray_at(i)`,
`&grid.rays` → `grid.rays()`, `grid.rays.len()` → `grid.cell_count()`,
`ray_subtract_above(grid.ray_mut(r, c), z)` → `grid.ray_mut(r, c).subtract_above(z)`).

### 5.4 The two W2.2 choices: the hard sites

**Choice A: the compact 12 B ray in one `Vec`, plus an overflow pool for each band.**

- With the tag in the slot byte (5.1), a cell is a `DexelSegment` and every
  slice reader stays as it is.
- Hard sites:
  - The overflow pool must exist from `from_bounds` and survive `Clone`.
    The level pools of today do neither: `begin_toolpath` makes them and
    `Clone` drops them (`dexel.rs:746-762`, `:846-855`) [C]. So the overflow
    pool cannot reuse `toolpath_pools`. It is a new `Vec<OverflowPool>`, one
    for each `BAND_ROWS` rows, made in `from_bounds` and copied by `Clone`.
  - `BAND_ROWS` is `pub(super)` in `dexel_stock/band.rs:118` [C].
    `from_bounds` in `stock/dexel.rs` cannot see it. `begin_toolpath` gets
    the value as an argument (`band_rows`) [C]. So a pool made at
    construction needs the constant moved to `stock/dexel.rs` (and
    `band.rs` reads it from there), or the pool needs its own partition. The
    chunk iterator of `parts_mut` must then use that one value and must not
    take a free chunk size, or a band and its pool can disagree.
  - Each serial writer by flat index (`union_interval_at`,
    `subtract_interval_at`, `clear_*_at`, `set_ray`, the carry) must find the
    pool by `idx / (BAND_ROWS * cols)`, as `DexelGrid::cut_parts` does today
    (`stamping.rs:1003`) [C]. This ties the storage to `BAND_ROWS`.
  - `restore_z_window_from` copies between two grids with different pools.
  - The pool needs a free list (as `LevelPool`, `dexel.rs:194-230` [C]), or
    repeated stock edits grow it.
  - The reserved slot values need a guard: `MaterialSlot(pub u8)` is public,
    so a caller can build `MaterialSlot(0xFF)`. `union_interval` must refuse
    a slot at or above `MATERIAL_SLOT_CAPACITY`.
  - The overflow encoding stores `u32` values as `f32::from_bits`. A plain
    copy keeps the bits. No arithmetic must touch those fields; only the
    accessor may read them.

**Choice B: three arrays (`enter`, `exit`, the slot only on a stock with
added material).**

- Hard sites:
  - Every slice reader in 5.1 needs an owned view or a rewrite:
    `union_cut_height_*` and `tally_blend_*` (hot), `side_grid_to_mesh`,
    `ray_gaps`, every `ray[0]` and whole-ray compare.
  - The band split zips four or five chunk iterators, and the slot chunk is
    optional (`band.rs:173-199`, `:225-251` today zip three) [C].
  - `union_interval_at` with a non-stock slot must create the slot array
    for the whole grid on first use.
  - It still needs an overflow store and a tag for empty and for overflow.
    The 13 B figure has no tag byte, so the tag must be encoded in the
    `enter` / `exit` bits (for example a NaN payload). I did not prove that a
    segment never holds a NaN value; that encoding is a bit risk.

**Recommendation: choice A, with the tag in the slot byte.**

- The W2.1 read interface is then the plain `&[DexelSegment]`. Every reader
  in the table, hot or not, keeps its code. Only the writers and the band
  split change shape.
- The band split changes one slice type, not the number of arrays.
- The slot stays beside its segment. No lazy slot array.
- The tag is an explicit byte. No NaN encoding.
- The stamp kernels never grow a ray (4.1). So the band overflow pool only
  shrinks or releases during a stamp, which keeps the parallel path simple.
- The price: 17 B per cell against 13 B. Choice B has a gain only for a
  later SIMD kernel over an `f32` row, and no such kernel exists today.

## 6. The counts

Matched lines (measure of section 0):

| Where | Lines | Files |
|---|---|---|
| `src`, production code | 148 (43 in `stock/dexel.rs`) | 21 |
| `src`, test modules | 215 (84 in `stock/dexel.rs` tests) | 18 |
| `crates/*/tests` | 96 | 26 |
| `crates/*/benches` | 0 | 0 |
| `crates/*/examples` | 0 | 0 |
| total | 459 | 57 (31 under `src`, 26 under `tests`) |

The HANDOVER measure, counted again [C: `rg -c`]:

- `\.rays\b` in `src`: 69 lines (17 in `stock/dexel.rs`). This equals the
  HANDOVER figure.
- `\.rays\b` in `crates/*/tests`: 38 lines in 15 files (after I removed the
  `bvh_pick` counter).
- Files that name `DexelRay` or `DexelSegment` in code or doc text: 14
  (`stock/dexel.rs` included). This equals the HANDOVER figure.
- `.ray_mut(`: 50 lines in 12 files.

Files touched in W2.1 (with the slice read view of 5.2):

- **Must edit: 42 files.** 23 under `src` (including `stock/dexel.rs`,
  `band.rs`, `stamping.rs`, `swept.rs`, `stock_carry.rs`, `mod.rs`,
  `stock_edit.rs`, `layer_query.rs`, `simulation.rs`, `tile_mip.rs`,
  `toolpath_stats.rs`, `sim_prefix.rs`, the two mesh files, `stride_tests.rs`,
  `collision.rs`, `adaptive/mod.rs`, `adaptive3d/{path,level_contour,tests}.rs`,
  `compute/simulate.rs`, `dressup/tests.rs`, viz `app/simulation.rs`) and 19
  under `tests/`. These name `.rays`, `ray_mut`, `cut_parts`, `ray_at_index`
  or the struct literal.
- **Compiles unchanged: 4 files.** `budget/estimate.rs`,
  `dexel_stock/sample_coalesce.rs`, `tests/memory_budget_core_b1_b2_b3.rs`
  (they use only `size_of::<DexelRay>()`, and `DexelRay` stays) and
  `material_slot.rs` (a doc comment and slice parameters).
- **Depends on the return type of `ray()`: about 11 files** that only call
  `grid.ray(r, c)` and read it (`feedopt.rs`, `region_map.rs`,
  `adaptive3d/mod.rs`, viz `worker/tests.rs`, `drill_op_step3.rs`,
  `drill_flip_removal_g_drillflip.rs`, `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift.rs`,
  `the_simulation_meets_the_swept_volume_g_simscan.rs`,
  `adaptive3d_boundary_clear_parity.rs`, `stock_changes_apply_to_the_stock_s3.rs`,
  `cut_direction.rs`). With `ray() -> &[DexelSegment]` they compile with no
  edit, if no site calls a `SmallVec`-only method on the result. I did not
  read each of these sites.

## 7. The values that move in W2.2 (not in W2.1)

- `budget::estimate::dexel_cell_bytes` (29 today; the test asserts it at
  `material_per_segment_s1.rs:302`) [C]. Under choice A: 12 + 4 + 1 = 17.
- `size_of::<DexelRay>() == 24` assert (`material_per_segment_s1.rs:299`) [C]
  stays true if `DexelRay` stays the owned `SmallVec`, but it no longer
  describes a grid cell. Use `DexelGrid::column_bytes()` there.
- `memory_budget_core_b1_b2_b3.rs:47` [G] and `sample_coalesce.rs:103, 412`
  [C] use `size_of::<DexelRay>()` as the cell cost. They must follow
  `column_bytes()`.
- `sim_prefix.rs:789` (`rays.len() * 32`) [C] and its mirror
  `sim_prefix_memo_s5.rs:622` [G]: a fixed 32 B per cell. Decide whether it
  follows the real size.
- `material_per_segment_s1.rs:314-338`: the `spilled()` count, the heap bytes
  and `capacity()` [C]. They describe `SmallVec` storage.
- The stock digest `toolpath_stats.rs:646-651` and `grid_bit_hash`
  (`stamping.rs:2809`) hash `len`, `enter` and `exit` but NOT the slot [C].
  They do not move if the logical content is equal. But they cannot catch a
  wrong slot after a spill. Add the slot to the W2.2 reference test, not to
  the production digest (a digest change can move a cache key; I did not
  check its readers).

## 8. What I did not read

- Most test sites in section 3.2 and 3.3 marked [G].
- Every caller in section 3.4 (the grid methods).
- The kernel bodies of `stamping.rs` around lines 1313, 1442, 1630, 1722
  (I read only the two lines of each call).
- `compute/stock_change_apply.rs` beyond the grep lines.
- The function name around `dexel_stock/mod.rs:731`.
- `adaptive3d/region_map.rs:117` beyond the grep line.
- The readers of the `toolpath_stats` digest.
