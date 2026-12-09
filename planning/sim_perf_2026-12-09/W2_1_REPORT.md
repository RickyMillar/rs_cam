# W2.1: the ray interface. The report (2026-12-10)

Base: HEAD `458ed9aae`. The implementer did not commit. No git write ran.
`git status --short -- crates/` was empty before the first edit.

## 1. Result

- `DexelGrid::rays` is private. Every reader and writer outside
  `stock/dexel.rs` goes through the interface of section 2.
- The storage does not change: `Vec<SmallVec<[DexelSegment; 1]>>`.
- Every write calls the same free helper on the same ray in the same order.
  The kernels of `stamping.rs` and `swept.rs` keep their arithmetic. Only the
  access expression changes.
- 48 files changed (`git diff --stat`: 927 insertions, 370 deletions):
  25 under `crates/rs_cam_core/src`, 22 under `crates/rs_cam_core/tests`,
  1 in `crates/rs_cam_viz/src/app/simulation.rs`.
- The folder `CLAUDE.md` files of `stock/` and `dexel_stock/` do not name
  `rays` as a field. They did not change.

## 2. The final interface (`stock/dexel.rs`)

```rust
pub struct DexelGrid { rays: Vec<DexelRay>, /* private */ .. }

impl DexelGrid {
    // read
    pub fn cell_count(&self) -> usize;
    pub fn ray(&self, row: usize, col: usize) -> &[DexelSegment];      // was &DexelRay
    pub fn ray_at(&self, idx: usize) -> Option<&[DexelSegment]>;
    pub fn rays(&self) -> impl ExactSizeIterator<Item = &[DexelSegment]> + '_;
    pub fn rays_eq(&self, other: &Self) -> bool;                       // by segment, slot included
    // write, one cell
    pub fn ray_mut(&mut self, row: usize, col: usize) -> RayMut<'_>;   // was &mut DexelRay
    pub fn ray_mut_at(&mut self, idx: usize) -> RayMut<'_>;
    pub fn set_ray(&mut self, idx: usize, segs: &[DexelSegment]);
    // write, many cells
    pub(crate) fn copy_rays_from(&mut self, src: &Self, span: std::ops::Range<usize>);
    pub(crate) fn parts_mut(&mut self) -> GridPartsMut<'_>;
    // construct, size
    pub fn from_rays(rows: usize, cols: usize, origin_uv: (f64, f64), cell_size: f64,
                     axis: DexelAxis, rays: Vec<DexelRay>, conservative_top: Vec<f32>) -> Self;
    pub const fn column_bytes() -> usize;   // size_of::<DexelRay>() + size_of::<f32>() + size_of::<bool>()
}

pub struct RayMut<'a> { ray: &'a mut DexelRay }            // private field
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

pub(crate) struct RayBandMut<'a> { rays: &'a mut [DexelRay] }  // private field
impl RayBandMut<'_> {
    pub(crate) fn len(&self) -> usize;
    pub(crate) fn get(&self, idx: usize) -> &[DexelSegment];   // panics off the band, as `rays[idx]`
    pub(crate) fn get_mut(&mut self, idx: usize) -> RayMut<'_>; // panics off the band
}

pub(crate) struct RayStoreMut<'a> { rays: &'a mut [DexelRay], cols: usize }  // private fields
impl<'a> RayStoreMut<'a> {
    pub(crate) fn bands(self, band_rows: usize) -> impl Iterator<Item = RayBandMut<'a>>;
    pub(crate) fn par_bands(self, band_rows: usize)
        -> impl IndexedParallelIterator<Item = RayBandMut<'a>>;
    pub(crate) fn into_ray_mut(self, idx: usize) -> RayMut<'a>;
}

pub(crate) struct GridPartsMut<'a> {
    pub(crate) rays: RayStoreMut<'a>,
    pub(crate) conservative_top: &'a mut [f32],
    pub(crate) machined: &'a mut [bool],
    pub(crate) toolpath_cells: &'a mut [ToolpathCell],
    pub(crate) toolpath_pools: &'a mut [LevelPool],
}
```

- Each handle method is `#[inline]`, allocates nothing and calls the free
  helper. `RayBandMut::get` / `get_mut` and `ray_mut_at` index with a panic,
  as `self.rays[idx]` did. No bounds check was added in a cell loop.
- No handle has `Deref`, a public field or a public constructor. No method
  gives a `&mut DexelRay`, a `&mut [DexelRay]` or a `&mut Vec<DexelRay>` of a
  grid. No code outside `stock/dexel.rs` names the storage type of a grid.
- The free read helpers (`ray_top`, `ray_bottom`, `ray_top_material`,
  `ray_material_length`, `ray_material_length_above`) take
  `&[DexelSegment]`. The free write helpers stay on `&mut DexelRay`.
- `DexelRay` stays a public value type for standalone rays.
- No shim: no deprecated alias, no `rays_raw()`.

## 3. Sites that changed shape

| Site | Change |
|---|---|
| `stamping.rs` `cut_cell` | takes `&mut RayMut<'_>`; passes `ray.segments()` to `union_cut_height_*` and `tally_blend_*`; calls `ray.blend_above` / `blend_below`. Same order. |
| `stamping.rs` `StampTarget` | `cut_parts` returns `(RayMut<'_>, Option<ToolpathRecord>)`. `ray_at_index` is gone from the trait: every caller was a `GridBand` read, so the callers use `band.rays.get(idx)`. |
| `stamping.rs` `impl StampTarget for DexelGrid::cut_parts` | uses `parts_mut()`: the record from `toolpath_cells` / `toolpath_pools`, the ray from `parts.rays.into_ray_mut(idx)`. Same band index arithmetic. |
| `stamping.rs` 6 callers, `swept.rs` 2 callers | `let (mut ray, cell) = ...cut_parts(idx)`; the length reads use `ray.segments()`; `cut_cell(&mut ray, ..)`. The read-cut-read order at the covered cell of `stamp_segment_with_metrics` stays. |
| `swept.rs:696, 722` | `&band.rays[idx]` becomes `band.rays.get(idx)`. |
| `band.rs` `serial_bands`, `par_bands` | `self.parts_mut()`; `parts.rays.bands(BAND_ROWS)` / `par_bands(BAND_ROWS)` zipped with the `conservative_top` and `machined` chunks. The ray chunk is `band_rows.saturating_mul(cols).max(1)`, the formula of the other chunks. `GridBand.rays` is `RayBandMut<'a>`. |
| `dexel_stock/mod.rs` `restore_z_window_from` | `clone_from_slice` becomes `copy_rays_from(src, start..end + 1)`. A span off either grid still copies nothing. |
| `dexel_stock/mod.rs` `clear_above_at`, `clear_below_at` | `ray_mut_at(idx).subtract_above / below`. The `indexing_slicing` expectations went (unfulfilled). |
| `compute/stock_carry.rs` carry loop | the `iter_mut` zip becomes an index loop. One reused `Vec<DexelSegment>` holds the mapped segments; `set_ray(idx, &segs)` writes them. `set` collects from an exact-size iterator, as the old `collect::<DexelRay>()` did, so the capacity is also the same. |
| `stock/dexel_mesh_mc.rs` `marching_cubes_on_blocks` | `&grid.rays[idx]` with `idx = r * cols + c` becomes `grid.ray(r, c)`. The four reads by a stored flat index (`top_slot`, `bottom_slot`, `rep_len`, `ray_gaps`) become `grid.ray(i / cols, i % cols)`: the same cell, and a panic off the grid as before. |
| `adaptive3d/tests.rs` `make_stock_with_cells` | the struct literal becomes `DexelGrid::from_rays`. |
| `stock/collision.rs` test | `for ray in &mut grid.rays` becomes an index loop on `ray_mut_at`. |
| `swept_surface_skip_tests.rs:618` | `grid.rays[idx][0].exit = c` becomes a copy of `grid.ray(row, col)`, an edit of `segs[0].exit` (no `DexelSegment::new`, so no new `debug_assert`), and `set_ray`. |
| whole-grid compares | `assert_eq!(a.rays, b.rays)` (simulate.rs x2, material_per_segment_s1.rs x2) and `==` (the scrub test) become `rays_eq`. The bit compares (`to_bits()` over two grids) stay bit compares over `rays()`. |
| `material_per_segment_s1.rs` memory test | the grid `spilled()` / heap count goes. The test now asserts that only a filled cell holds two segments (by content), and that `DexelGrid::column_bytes() == 29`. The storage claim (a filled cell spills, its heap is two segments) runs on a standalone `DexelRay` with the same writes as `filled_block`. |
| `memory_budget_core_b1_b2_b3.rs` | `dexel_cell_bytes() == column_bytes()`, and `column_bytes()` equals the `size_of` sum. |
| `sim_prefix.rs` memo estimate, its mirror in `sim_prefix_memo_s5.rs` | `cell_count() * DexelGrid::column_bytes()`. |
| `budget/estimate.rs` | `dexel_cell_bytes()` reads `column_bytes()`. |
| `sample_coalesce.rs` | `staging_column_bytes() = column_bytes() - size_of::<bool>()`. |
| about 70 call sites | rename only: `helper(grid.ray_mut(r, c), ..)` becomes `grid.ray_mut(r, c).method(..)`; `.rays.len()` becomes `cell_count()`; `.rays.iter()` / `&g.rays` become `rays()`; `.rays.get(i)` becomes `ray_at(i)`. |

Five items lost their last indexing, so their `clippy::indexing_slicing`
expectations went: the test files `material_per_segment_s1.rs`,
`rapid_check_catches_real_side_strikes_g_rapid6497.rs` and
`rapid_check_catches_shallow_plunges_g_rapidplungetol.rs`, and the two
`clear_*_at` functions in `dexel_stock/mod.rs`.

## 4. The two `rg` results of step 3

`rg -n "\.rays\b" crates --glob '*.rs'`, without the `.rays()` method calls:

- `stock/dexel.rs`: 72 lines, the field and its test module.
- `dexel_stock/band.rs:185, 239`: `parts.rays`, the field of `GridPartsMut`.
- `dexel_stock/stamping.rs:1172`: `parts.rays`, the field of `GridPartsMut`.
- `dexel_stock/stamping.rs:1210, 2594, 2611, 2640` and `swept.rs:696, 722`:
  `self.rays` / `band.rays`, the field of `GridBand` (type `RayBandMut`).
- `tests/bvh_pick_equals_brute_force_sel2.rs:101, 104`: `tally.rays`, a
  counter.

`rg -n "DexelRay" crates --glob '*.rs'`, outside `stock/dexel.rs`. Each hit
is a standalone value or a size of the type, not a grid cell:

- `tests/memory_budget_core_b1_b2_b3.rs:36, 47`: the import and
  `size_of::<DexelRay>()` in the check of `column_bytes()`.
- `stock/material_slot.rs:27`: a doc comment (`size_of::<DexelRay>() == 24`).
- `tests/material_per_segment_s1.rs:32, 283, 298, 331, 343`: the import,
  `heap_bytes(&DexelRay)`, the 24-byte assert, and two standalone rays.

## 5. The per-cell bytes

`DexelGrid::column_bytes()` = `size_of::<DexelRay>()` (24) +
`size_of::<f32>()` (4) + `size_of::<bool>()` (1) = **29**. This is the real
cost of today's storage for each cell. The test asserts the value.

| Reader | Before | After | Pin |
|---|---|---|---|
| `budget::estimate::dexel_cell_bytes` | 29 (`size_of` sum) | 29 (`column_bytes()`) | no move |
| `sample_coalesce::staging_budget`, per column | 28 (ray + `f32`) | 28 (`column_bytes() - size_of::<bool>()`) | no move (kept on purpose: it sets when the walk compacts) |
| `sim_prefix.rs` memo estimate, per grid cell | 32 (typed) | **29** | see below |
| `sim_prefix_memo_s5.rs` mirror, per grid cell | 32 (typed) | **29** | see below |

The memo estimate falls by 3 B for each cell of each grid it counts (the
global stock, the carry, the group stock). This changes `held_bytes` and the
`est_bytes > max_bytes` refusal test of `SimPrefixCache`. No test pins a
value of either. The two pins that read them are inequalities and stay
green: `held < checkpoint_bytes` (both sides fall) and `held > 100_000`.
`sim_peak_memory_g_simmem` sets `max_bytes = 0` and passes.

- Readers: `rg "held_bytes|estimated_snapshot_bytes"` over `crates/` finds
  only `compute/sim_prefix.rs`, `compute/simulate.rs:2755`
  (`cache.admits(run.estimated_snapshot_bytes(..))`) and the two memo tests.
  No reader is in `budget/`, viz or cli.
- `rg "\* 32\b" crates --glob '*.rs'` finds no third copy of the typed 32
  (the one hit is `turns * 32.0` in a viz UI file, not a byte count).
- The ceiling is `DEFAULT_MAX_BYTES = 1_500_000_000` (`sim_prefix.rs:226`).
- The estimate only falls. So `admits` can only change from "refused" to
  "stored" for a snapshot whose estimate sits within 3 B per grid cell above
  the ceiling. A stored snapshot holds memory, so the peak RSS of a run can
  only rise, and only for such a run. No change can refuse a snapshot that
  was stored before.

## 6. Test results (each `test result:` line)

The bit nets (HANDOVER 6.1; split over two runs for the 10-minute limit):

```
a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope: test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.52s
a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope:        test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s
a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan:     test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.30s
the_simulation_meets_the_swept_volume_g_simscan:              test result: ok. 0 passed; 0 failed; 9 ignored; 0 measured; 0 filtered out; finished in 0.00s
swept_stamping_s1:                                            test result: ok. 9 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 2.59s
band_stamping_determinism_s3:                                 test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.19s
sub_cell_stamping_fa:                                         test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
dexel_stock_z_frame_f024:                                     test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.85s
playback_band_dispatch_s6:                                    test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.14s
sim_trace_sample_rate_g_simmem:                               test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.97s
stock_changes_apply_to_the_stock_s3:                          test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
a_helix_inside_the_core_leaves_a_post_g_simcore:              test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.32s
a_split_descent_strikes_like_one_move_g_simcore:              test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.49s
rest_stock_identity_g_restres:                                test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
sim_prefix_memo_s5 (after the mirror edit):                   test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.13s
--lib the_six_cell_loops:                                     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2969 filtered out; finished in 0.39s
```

The two all-ignored nets have the same counts in
`~/.cache/rs_cam_simperf/base_nets/`.

The named sentries and every other edited test file:

```
material_per_segment_s1:                                  test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s
added_material_cuts_as_stock_s6:                          test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.55s
stock_carries_across_setups_s0:                           test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
checkpoint_mesh_ab_m2:                                    test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
checkpoint_mesh_on_demand_m2:                             test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
memory_budget_core_b1_b2_b3:                              test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
the_scrub_stock_is_the_mapped_local_stock_a:              test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.42s
a_display_stride_degrades_before_a_refusal_d:             test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
lateral_scrub_playback_stock_g_lateralscrub:              test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
sim_identity_setup_playback_frame:                        test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
sim_peak_memory_g_simmem:                                 test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.38s
a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth:     test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer:   test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
agent_search_coverage:                                    test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.84s
end_to_end:                                               test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.78s
rapid_check_catches_real_side_strikes_g_rapid6497:        test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
rapid_check_catches_shallow_plunges_g_rapidplungetol:     test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
rapid_replay_shipped_gcode_s1:                            test result: ok. 7 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
step5_marching_cubes:                                     test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
stock_materials_show_in_every_view_s5:                    test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.24s
stock_mesh_faces_outward_f1:                              test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s
wanaka_axial_doc:                                         test result: ok. 0 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

The other edited test files are bit nets (above).

Edits with compile proof only (the code is in an ignored test):

- `wanaka_axial_doc.rs:314, 699` (all 3 tests are ignored evidence runs).
- `rapid_replay_shipped_gcode_s1.rs:486` (`stock_volume_mm3`, called only
  from `run_setup`, which the ignored `replay_shipped_wanaka_rapids_s1`
  runs).

After the last code edit (the `dexel_mesh_mc.rs` reads of section 3) these
ran again:

```
--lib -- stock::dexel_mesh:              test result: ok. 30 passed; 0 failed; 0 ignored; 0 measured; 2940 filtered out; finished in 0.14s
step5_marching_cubes:                    test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
stock_mesh_faces_outward_f1:             test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.04s
stock_materials_show_in_every_view_s5:   test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.25s
checkpoint_mesh_on_demand_m2:            test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
checkpoint_mesh_ab_m2:                   test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
a_display_stride_degrades_before_a_refusal_d: test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
```

The workspace clippy also ran again after that edit: exit 0. The four files with
`required-features = ["test-support"]` (end_to_end, step5_marching_cubes,
stock_materials_show_in_every_view_s5, stock_mesh_faces_outward_f1) build
with it, because a test build turns `test-support` on.

The new unit tests of `stock/dexel.rs` (`--lib -- stock::dexel::`):

```
test result: ok. 60 passed; 0 failed; 0 ignored; 0 measured; 2910 filtered out; finished in 0.00s
```

They compare each new method with a direct read or write of the field, by
bits (`enter`, `exit`, slot): `ray`, `ray_at`, `rays`, `cell_count`,
`rays_eq` (a slot change, a one-ulp change and a different cell count each
read as different), `ray_mut` and `ray_mut_at` with each `RayMut`
operation against its helper (10 cases on a grid of empty, 1-, 2- and
4-segment rays with two slots), `set_ray`, `copy_rays_from` (including a
span off the grid), `from_rays`, `parts_mut` (serial and parallel bands of
1, 2, 3 and 8 rows cover each cell once, in order; a band write lands on
its own cell; `into_ray_mut`) and `column_bytes`.

Core `--lib` (`log: ~/.cache/rs_cam_simperf/w2_1/core_lib.log`):

```
test result: FAILED. 2947 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 156.66s
```

The 8 reds are the 8 known reds at HEAD and no other:
`planner_sim_dexel_parity_contour_parallel`, `..._world_stock_declared`,
`planner_sim_dexel_parity_geodesic_adaptive`, `..._world_stock_declared`,
`a_slot_narrower_than_the_field_is_cut_to_its_floor_p44`,
`a_fresh_level_cuts_the_band_of_a_sweep_region_p43`,
`compute::simulate::tests::column_deviations_pointwise_against_flat_model`,
`the_envelope_meets_its_time_budget`. Their messages (the `PARITY:` counts,
`worst 0.18873018`, `cuts 3.52 mm`, `cuts 8.98 mm`) are equal, line for
line, to the same reds in `~/.cache/rs_cam_simperf/p1/core_lib.log`. The four
parity tests and p43/p44 build their stock through `make_stock_with_cells`,
which now uses `from_rays`.

The other gates:

- `check --workspace --all-targets --features ..`: `Finished`, no warning.
- `check -p rs_cam_core --benches`: `Finished`, no warning.
- `clippy --workspace --all-targets --features .. -- -D warnings`: exit 0.
- `cargo_lane.sh fmt -p rs_cam_core -- --check`: exit 0.
  `rustfmt --edition 2024 --check` on each of the 48 files: clean. After the
  one write-mode `rustfmt` (9 of my files), `git status --short -- crates/`
  showed the same 48 files and no other.
- viz `--lib`:
  `test result: ok. 716 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 61.84s`
- cli (21 `test result:` lines, all `ok`):

```
test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.20s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.06s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.24s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.16s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.11s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.25s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.77s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.59s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.25s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.67s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.04s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.78s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.08s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.88s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.89s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.88s
```

The lead runs the job identity check, G-OPGOLDEN, FM1 and the benchmark.

## 7. The sentry injection

Defect: `RayMut::blend_above` called
`ray_blend_above(self.ray, surface.next_up(), f)`. The copy before the
injection is `~/.cache/rs_cam_simperf/w2_1/dexel.rs.pre_inject`. Three nets
went RED (`test result: FAILED`, no compile error):

```
a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope: test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.25s
swept_stamping_s1:                                            test result: FAILED. 8 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 2.53s
--lib the_six_cell_loops:                                     test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2969 filtered out; finished in 0.40s
```

The failed tests: `a_level_pass_keeps_its_pinned_bits_on_every_route`,
`swept_plunge_only_is_bit_identical_to_the_shipped_dispatch`,
`the_six_cell_loops_write_the_bits_they_wrote_before_the_driver`. The other
nets stayed green; most of them compare two routes that both go through
`RayMut::blend_above`.

Restore: `command cp -f` from the copy; `cmp` reported no difference, and
`grep next_up` found nothing. After the restore the three nets are green:

```
a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope: test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.16s
swept_stamping_s1:                                            test result: ok. 9 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.06s
--lib the_six_cell_loops:                                     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2969 filtered out; finished in 0.39s
```

## 8. Open points for W2.2

Each point is a place where W2.2 needs more than a change inside
`stock/dexel.rs`, or a decision of the lead.

1. **The band row count is a free parameter.** `band.rs` calls
   `parts.rays.bands(BAND_ROWS)` / `par_bands(BAND_ROWS)`, and `BAND_ROWS`
   lives in `band.rs`. W2.2 ties the overflow pools to one partition. If
   W2.2 moves `BAND_ROWS` to `stock/dexel.rs` and drops the parameter, the
   two calls in `band.rs` change. Without a call-site change, W2.2 can
   `debug_assert_eq!(band_rows, BAND_ROWS)` inside `bands`.
2. **The record band index of `DexelGrid::cut_parts`** (`stamping.rs`) is
   still `idx / BAND_ROWS.saturating_mul(cols).max(1)`. `into_ray_mut(idx)`
   must find its overflow pool with the same arithmetic. One shared helper
   in `stock/dexel.rs` would keep the two equal.
3. **`GridPartsMut` and `GridBand`.** W2.2 adds the overflow pools to the
   split. If `RayStoreMut::bands` zips the pools itself, `band.rs` keeps its
   code. If the pools become a separate field of `GridPartsMut`, `band.rs`
   changes.
4. **`sample_coalesce` staging budget** is `column_bytes() - size_of::<bool>()`
   (28 today). Under W2.2 it becomes 16, so the walk compacts at a smaller
   raw tail. The module doc calls a flush result-neutral; the identity check
   must confirm it, or the lead keeps a fixed value.
5. **The memo estimate** follows `column_bytes()` (29 today, 17 under W2.2).
   It does not count the overflow pool bytes. W2.2 must decide whether the
   estimate adds them.
6. **The tests in the test module of `stock/dexel.rs`** that read the field
   (`mixed_grid`, the W2.1 reference tests, `grid_union_raises_..`) need a
   rewrite in W2.2. They are inside `stock/dexel.rs`.
7. **`material_per_segment_s1.rs`** asserts `column_bytes() == 29` and
   `dexel_cell_bytes() == 29`. Both move to 17 in W2.2. The standalone
   `size_of::<DexelRay>() == 24` assert stays true.
8. **`RayMut::set` and the carry.** The carry writes each cell with
   `set_ray`. Under W2.2 a multi-segment cell takes a pool slot from the
   pool of its band; the carry runs serially, so one pool borrow at a time
   is enough.

## Lead review and gates (2026-12-10)

- The lead read the kernel diffs (`stamping.rs`, `swept.rs`): each cut calls
  the same ray function in the same order.
- Job identity (6.2): `IDENTICAL` against `base_e2089b491`, two runs.
- Timing: wall 1:22.1 (D: 1:23.4); `simulate_s` 31.4 (P1: 30.5, D: within
  the run noise); peak RSS 1.519 GB. No change that the two runs can show.
- Nets of 6.1: green. FM1: green. G-OPGOLDEN: red, and its log equals the
  log of HEAD line for line. `rs_cam_core --lib`: 2947 passed, the same 8
  red as at HEAD. `rs_cam_mcp`, format and the full lint: green.
- `rs_cam_viz --lib`: the first run stopped at the 10 minute timeout near
  test 717 of 718 (`with_no_settings_the_budget_is_half_of_the_system_memory`
  ran over 60 s; the same family hung before K2). The second run: 716
  passed, 0 failed.
- The memo byte estimate moves from 32 to 29 B for each cell. A memo hit is
  identical by construction, so no result can move.
