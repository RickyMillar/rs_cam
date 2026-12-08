# Simulation engine: candidates for the perf campaign (2026-12-08)

Status: candidates only. Nothing here is planned or measured. The operator
asked for these three items to go into the notes for the coming performance
campaign (2026-12-08, during the G-SWEPTSLOPE / G-SIMSCAN F4 fix).

## Why not a different stock model

The defects of G-SWEPTSLOPE and G-SIMSCAN F4 are in how a stamp maps onto
cells (the height of a cell under a sloped move; the cut of a partly
covered cell). They are not in the tri-dexel model. A Z-map, a voxel grid or
a GPU depth buffer needs the same two rules. The fixes
(`stamping::SegmentSurface`, `stock::dexel::union_cut_height_above`) carry
over to any grid model. Rest machining, the contact checks, the engagement
and load metrics, the stock meshes, the material slots and the budget all
read the dexel stock, so a replacement is a rebuild of most of the
simulation layer. An SDF, an octree or a B-rep swept volume gives accuracy
that candidate 2 mostly gives, at a much higher cost.

## Candidate 1: a heightfield fast path inside the dexel grid

Production stamps only the Z grid (`dexel_stock/CLAUDE.md`), and almost
every ray has one segment. A cell can hold one `f32` top and change to a
segment list only where it needs one: added material (S1/S6), an undercut,
and the side grids. Every reader keeps its interface (`ray_top`,
`top_z_at`, the mesh extraction).

- Gain: memory per cell (now 29 B, `budget::estimate::dexel_cell_bytes`)
  and the stamp inner loop (no `SmallVec` walk).
- Risk: the bit pins of the stamp kernels; the spill rule must be exact.

## Candidate 2: keep the sub-sample levels after the replay

The F4 fix keeps the 4 x 4 sub-sample levels of each partly cut cell only
while one toolpath replays (`DexelGrid::toolpath_pools`, 64 B per partly
cut cell). If the stock keeps them, a rim cell is a 4 x 4 finer heightfield,
and the area-mean blur of the rim cells goes away. That blur is the reason
that the flat end mill needs `TOL + slope * CELL` in
`a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope`.

- A cheaper form: keep them only for cells next to a wall (an adaptive or
  quadtree refinement).
- Readers that then improve: wall position, rest machining near walls,
  the scallop and finish measures.

## Candidate 3: GPU stamping

A stamp is a per-cell minimum over a profile, which suits a GPU kernel. It
makes sense only after candidate 1, because a single-height cell is the
data that a GPU kernel wants. It is local to `dexel_stock/`, but it is a
large step (a new dependency, a CPU path to keep for the bit pins and the
machines without a GPU).

## Open item from the F4 fix

The replay record is not in the memory estimate
(`budget/estimate.rs`, `SimulationEstimate`).

2026-12-09: two exact changes made the record smaller (no ray bit moves;
sentry `the_replay_record_holds_only_the_edge_of_the_cut`):

- A cell whose 16 levels become equal gives its slot back
  (`stock::dexel::LevelPool`), so the pool holds only the cells at the edge
  of the cut. On the sentry raster (2926 cut cells): 319 slots at the peak
  and 98 at the end, against 669 and 669 before.
- The metric walk releases its record when it ends. Only the playback stock
  keeps one (for the scrub).

What is left: 8 B per cell for the one record that the playback stock keeps
(128 MB at the 16 M cell cap), plus 64 B for each cell at the edge of the
cut. A term for it changes when the preflight refuses a job and moves the
`memory_budget_core_b1_b2_b3` pins, so it is an operator decision for the
campaign. The 8 B per cell can go too: a sparse record per band, made only
when a stamp reaches the band.
