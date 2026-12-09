# W2: smaller cell storage. The design (2026-12-10)

The lead wrote this file from `W2_INVENTORY.md` (the reader and writer list
of a read-only agent) and from `HANDOVER.md` 7.7. The inventory holds the
site tables; this file holds the decisions.

## 1. The decision: the compact ray (choice A)

A grid cell becomes one `DexelSegment` (12 B: two `f32`, the slot byte,
three padding bytes). The slot byte holds the tag:

- a slot value of `0 .. MATERIAL_SLOT_CAPACITY`: the cell has one segment
  of that slot, and the cell IS that segment;
- one reserved value: the cell is empty;
- one reserved value: the cell has more than one segment. The segments are
  in an overflow pool, and the two `f32` fields hold the pool offset and
  the count as bits (`f32::from_bits`).

The cell cost falls from 29 B to 17 B (12 + 4 for `conservative_top` + 1
for `machined`). Each size comes from `size_of`.

Reasons:

1. A single-segment cell is a real `DexelSegment`. So the read view of a
   ray is the plain slice `&[DexelSegment]`
   (`std::slice::from_ref` for a single cell, a pool slice for an overflow
   cell, an empty slice for an empty cell). Every slice reader keeps its
   code, hot or not. No `unsafe` is necessary.
2. The stamp kernels never add a segment (`W2_INVENTORY.md` 4.1). In a
   parallel band a ray only shrinks or gives its pool slot back.
3. The band split changes one slice type. The number of arrays stays.
4. The slot stays beside its segment. The tag is an explicit byte, not a
   NaN payload.

The other choice (three arrays, 13 B) has no user today. It gives a plain
`f32` row to a SIMD kernel that does not exist. It needs an owned view at
each slice reader of the hot path and a tag in the `f32` bits. It is not
taken.

## 2. Stage W2.1: the interface (no storage change)

`DexelGrid::rays` becomes private. The storage stays
`Vec<SmallVec<[DexelSegment; 1]>>`. The method and view set is that of
`W2_INVENTORY.md` 5.2, with these fixed points:

- Read: `ray(row, col) -> &[DexelSegment]`, `ray_at(idx) ->
  Option<&[DexelSegment]>`, `rays()` (an iterator of slices),
  `cell_count()`, `rays_eq(&other)` (by segment, not by storage).
- Write, one cell: `RayMut<'_>` from `ray_mut(row, col)` and
  `ray_mut_at(idx)`. It carries each write operation of today
  (`subtract_above`, `subtract_below`, `blend_above`, `blend_below`,
  `subtract_interval`, `union_interval`, `clear`, `set`) and `segments()`.
- Write, many cells: `set_ray(idx, &[DexelSegment])`, `copy_rays_from`,
  and the split borrow `parts_mut()` for `dexel_stock/band.rs`.
- `RayBandMut<'_>` is the ray part of a band.
- Construct: `from_rays(..)` for a test that builds a grid from a list.
- `column_bytes()` gives the cell cost by `size_of`. `budget::estimate`,
  `sample_coalesce` and the memo byte count read it. The typed `32` of
  `sim_prefix.rs` goes.
- `DexelRay` (the `SmallVec`) stays a public value type: the segment list
  of a fixture, of the carry buffer and of the W2.2 reference model.
- The free read helpers take `&[DexelSegment]`.

Rules of the stage:

- No stock bit, no metric bit and no report number changes. The bit nets
  of `HANDOVER.md` 6.1 and the job identity check must be green.
- A whole-grid compare in a test goes through `rays_eq` or `rays()`. A
  compare of the storage is wrong after W2.2.
- A test that reads `spilled()` or `capacity()` of a grid ray keeps only
  its part on a standalone `DexelRay`. The grid part moves to
  `column_bytes()`.
- After the stage, `rg -n "\.rays\b" crates --glob '*.rs'` finds a hit only
  in `stock/dexel.rs` (the field) and in a type that is not `DexelGrid`.

## 3. Stage W2.2: the storage

- `rays: Vec<DexelSegment>` plus `overflow: Vec<OverflowPool>`, one pool for
  each band of `BAND_ROWS` rows. The constant moves to `stock/dexel.rs`;
  `dexel_stock/band.rs` reads it from there. One partition for the bands,
  the level pools and the overflow pools.
- The pool exists from construction and `Clone` copies it. It has a free
  list, as `LevelPool` has.
- A writer by flat index finds its pool by `idx / (BAND_ROWS * cols)`.
- `MaterialSlot` at or above `MATERIAL_SLOT_CAPACITY` is refused where a
  slot enters a ray (`union_interval`), so no caller can write a tag.
- Only the accessor reads the offset and the count of an overflow cell. No
  arithmetic reads those two fields.
- The spill rule is the bit risk. The order of the segments, the slot of
  each segment and each `f32` must be those of today when a ray gains a
  segment (`ray_subtract_interval` split, `ray_union_interval`, the carry
  on a Z flip, `restore_z_window_from`, `Clone`) and when it returns to one
  segment or to zero.
- The reference test: the `SmallVec` ray code of today stays in the test
  module as the model. Random sequences of every ray operation run on both
  forms. After each step the segments are equal by bits, the slot included.
- `budget::estimate::dexel_cell_bytes` follows `column_bytes()`.
  `memory_budget_core_b1_b2_b3` and the `material_per_segment_s1` size
  asserts move; each moved value is listed in `W2_REPORT.md`.
- Stop rule: if a bit net or the job identity check is red after one fix
  attempt, W2.2 becomes `W2_2.patch` and the tree stays at W2.1.

## 4. Two files newer than the inventory

Both read rays by bits and must follow the interface:

- `crates/rs_cam_core/src/dexel_stock/swept_surface_skip_tests.rs` (K1);
- `crates/rs_cam_core/tests/the_scrub_stock_is_the_mapped_local_stock_a.rs`
  (item A evidence).
