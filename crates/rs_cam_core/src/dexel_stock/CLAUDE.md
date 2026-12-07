# `dexel_stock/` — the tri-dexel simulation engine

Stamps a tool along a toolpath into a tri-dexel stock. Entry point:
`TriDexelStock::simulate_*`.

## Files

- `mod.rs`, `simulation.rs` — the stock type, the facade, `simulate_*`.
- `stamping.rs`, `swept.rs` — the stamping helpers and swept-volume stamping.
- `band.rs`, `band_batch.rs`, `tile_mip.rs` — row bands, the ONE batch
  dispatcher, the coarse mip. `cut_direction.rs` — `StockCutDirection`.
- `whole_path.rs`, `playback.rs` — each route's caps, job shape and serial tail.
- `sample_coalesce.rs` — the trace sample step (G-SIMMEM). `stock_edit.rs` — S3 scans. `layer_query.rs` — G-MAXDEPTH `standing_layer_mm`: read-only, the ray top over the cutter surface (the stamp's `pre_fresh` on a solid column), full-coverage cells only; `LayerProbe` prunes it to the same bits.

## Invariants

- A 2D operation cuts at negative Z, so `StockConfig.origin_z` in
  `compute/stock_config.rs` is negative and the stock top sits at Z zero. A
  positive `origin_z` puts the retract plane INSIDE the stock.
- The simulation cell must be much smaller than the tool tip radius; `limits::resolution` states each measure the cell cannot resolve (width `w / (4 sqrt 2)`, depth `h(c / sqrt 2) <= c`).
- The metric route and the playback route must agree on the stamped volume.
  They share `band_batch.rs` and differ only in what they record.
- Production stamps the Z grid only; the side grids are test-reachable. Keep
  them: a global stock that shows every face needs them (STK-13).
- One axis permutation table, `DexelAxis::decompose` (STK-02), and one
  cell-scan driver, `for_each_covered_cell` (STK-01), on the one cell walk
  `walk_cell_box`, which `stock_edit.rs` also uses. Nothing copies either.
- The 0.02 mm Z subdivision serves the STAMP. A move keeps at most
  `⌈len/step⌉` samples (`sample_coalesce`); a sample per stamp was 20 GB.
- `playback.rs` is the NON-metric replay route. Do not read a metric from it. G-VDEPTH (2026-11-25): the axial depth of a stamp is the engaged span (`stamping::EngagedSpan`: the highest material top over a cut cell minus the lowest cutter surface over a cut cell), in both kernels; never the per-cell removal of one stamp (2.24 mm over 6.4 mm of wood on a 20 deg V). Sentry `--test a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth`. G-LAYER (2026-12-08): `axial_layer_mm` is the largest material of ONE cut cell (`StampPartial::layer_mm`), so it is at most the engaged depth; the bite of the `stock::sim_triage` rules; it reads low on short moves of a ball or a cone, so it is not a depth of cut and no limit row or load model reads it. Sentry `--test a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer`.
- G-SIMCORE: a non-centre-cutting tool cuts with its blade ring only (`point_coverage`, `swept_coverage`; the ring from `tool::body::cut_table`). P22-0c-3/4: every fed move and every rapid asks `stock::contact::StockContactCheck` (the mounted body: head bands too); it flushes only for a zone that meets the unflushed stock.

## Sentries

- `cargo test -p rs_cam_core -q --test dexel_stock_z_frame_f024` (and `playback_band_dispatch_s6`)
- `... --test swept_stamping_s1` (and `band_stamping_determinism_s3`, `sub_cell_stamping_fa`)
- `cargo test -p rs_cam_core -q --test sim_trace_sample_rate_g_simmem`,
  `--test stock_changes_apply_to_the_stock_s3`, `--test a_helix_inside_the_core_leaves_a_post_g_simcore`, `--test a_split_descent_strikes_like_one_move_g_simcore`
- `cargo test -p rs_cam_core -q --lib -- the_six_cell_loops` — the STK-01 bit
  net. It runs ONLY under `--lib`.
