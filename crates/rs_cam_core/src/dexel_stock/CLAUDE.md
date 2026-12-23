# `dexel_stock/` — the tri-dexel simulation engine

Stamps a tool along a toolpath into a tri-dexel stock. Entry: `TriDexelStock::simulate_*`.

## Files

- `mod.rs`, `simulation.rs`: the stock type, the facade, `simulate_*`.
- `stamping.rs`, `swept.rs`: stamping helpers, swept-volume stamping. `swept_surface_skip_tests.rs`: K1 sentry; a cell the swept surface cannot reach is skipped with equal bits (`--lib -- surface_skip`).
- `band.rs` (re-exports `BAND_ROWS` from `stock/dexel.rs`: one partition for bands, level pools, overflow pools), `band_batch.rs` (the ONE batch dispatcher), `tile_mip.rs` (coarse mip). `cut_direction.rs`: `StockCutDirection`.
- `whole_path.rs`, `playback.rs`: each route's caps, job shape, serial tail.
- `sample_coalesce.rs`: the trace sample step. `stock_edit.rs`: stock-change scans. `layer_query.rs`: `standing_layer_mm`, full-coverage cells only; `LayerProbe` prunes it. `front_query.rs`: `front_width_mm`. Read-only.

## Invariants

- A 2D op cuts at negative Z: `StockConfig.origin_z` (`compute/stock_config.rs`) is negative, the stock top at Z zero. A positive `origin_z` puts the retract plane INSIDE the stock.
- The cell must be much smaller than the tool tip radius; `limits::resolution` states each measure the cell cannot resolve.
- The metric and playback routes agree on the stamped volume (Playback = `MetricAuto` bit for bit). They share `band_batch.rs` and differ only in what they record.
- Every cut site calls `stamping::cut_cell` with the 16-bit sub-sample mask; in a replay each sub-sample keeps its lowest cut (`stock::dexel::union_cut_height_above`; one `LevelPool` per band; a cell of 16 equal levels gives its slot back) and the cell is their area mean: order-free, idempotent. Never blend per stamp. Only the playback stock keeps a record.
- Space below the block is unknown until THIS op cuts it (the board): no air, no rapid. `rapid_limit_z` is the ONE owner; a planner grid states its block (`with_block_bottom`).
- Production stamps the Z grid only; keep the side grids.
- One axis permutation table, `DexelAxis::decompose`, and one cell-scan driver, `for_each_covered_cell`, on the one walk `walk_cell_box` (`stock_edit.rs` uses it too). Nothing copies either.
- ONE per-cell surface rule, `stamping::SegmentSurface`: every segment kernel writes the lowest cutter surface over the cell, never the tip at `t_center`; a level segment keeps its bits. A move keeps at most `⌈len/step⌉` samples (`sample_coalesce`); a sample per stamp was 20 GB.
- `playback.rs` is the NON-metric route; read no metric from it.
- The axial depth of a stamp is the engaged span (`stamping::EngagedSpan`), in both kernels, never the per-cell removal of one stamp. `axial_layer_mm` (`StampPartial::layer_mm`) is the bite of the `stock::sim_triage` rules; it is not a depth of cut and no limit row or load model reads it.
- A non-centre-cutting tool cuts with its blade ring only (`point_coverage`, `swept_coverage`; ring from `tool::body::cut_table`). Every fed move and rapid asks `stock::contact::StockContactCheck`; it flushes only for a zone that meets the unflushed stock.

## Sentries (`cargo test -p rs_cam_core -q <args>`)

- `--test` dexel_stock_z_frame_f024, playback_band_dispatch_s6, swept_stamping_s1, band_stamping_determinism_s3, sub_cell_stamping_fa, a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope, a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan, sim_trace_sample_rate_g_simmem, stock_changes_apply_to_the_stock_s3, a_helix_inside_the_core_leaves_a_post_g_simcore, a_split_descent_strikes_like_one_move_g_simcore, a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth, a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer, a_vbit_cut_meets_the_exact_cone_g_vbitcone (`--lib -- vbitcone`), a_flat_tip_vbit_cuts_a_flat_floor_g_vflattip.
- `--lib -- the_six_cell_loops`: the STK-01 bit net. It runs ONLY under `--lib`. `--lib -- surface_skip`: K1.

History and reasons: `planning/folder_notes/rs_cam_core__dexel_stock.md`.
