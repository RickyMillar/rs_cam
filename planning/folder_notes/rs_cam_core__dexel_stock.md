# Folder notes: `crates/rs_cam_core/src/dexel_stock`

This file holds the text of `crates/rs_cam_core/src/dexel_stock/CLAUDE.md` at d5ace9489, before the
4,000-character trim of 2026-12-10. The folder file keeps the live map,
invariants, traps and sentries in short form. This file keeps the dated
history, the reasons, the layout detail and the phase tags. Each section
below is the original section, unchanged.

## `dexel_stock/` — the tri-dexel simulation engine

Stamps a tool along a toolpath into a tri-dexel stock. Entry point:
`TriDexelStock::simulate_*`.

### Files

- `mod.rs`, `simulation.rs` — the stock type, the facade, `simulate_*`.
- `stamping.rs`, `swept.rs` — the stamping helpers and swept-volume stamping; `swept_surface_skip_tests.rs` — K1 sentry: a cell that the swept surface cannot reach is skipped with equal bits (`--lib -- surface_skip`).
- `band.rs` (re-exports `BAND_ROWS` from `stock/dexel.rs`: one partition for bands, level pools, overflow pools), `band_batch.rs`, `tile_mip.rs` — row bands, the ONE batch
  dispatcher, the coarse mip. `cut_direction.rs` — `StockCutDirection`.
- `whole_path.rs`, `playback.rs` — each route's caps, job shape and serial tail.
- `sample_coalesce.rs` — the trace sample step (G-SIMMEM; its 28 B staging column is a pinned policy on `DexelRay`, not the grid cost). `stock_edit.rs` — S3 scans. `layer_query.rs` — G-MAXDEPTH `standing_layer_mm`: read-only, the ray top over the cutter surface (the stamp's `pre_fresh` on a solid column), full-coverage cells only; `LayerProbe` prunes it to the same bits.

### Invariants

- A 2D operation cuts at negative Z, so `StockConfig.origin_z` in
  `compute/stock_config.rs` is negative and the stock top sits at Z zero. A
  positive `origin_z` puts the retract plane INSIDE the stock.
- The simulation cell must be much smaller than the tool tip radius; `limits::resolution` states each measure the cell cannot resolve (width `w / (4 sqrt 2)`, depth `h(c / sqrt 2) <= c`).
- The metric route and the playback route must agree on the stamped volume (Playback = `MetricAuto` bit for bit). They share `band_batch.rs` and differ only in what they record.
- G-SIMSCAN F4 (2026-12-08): every cut site calls `stamping::cut_cell` with the stamp's 16-bit sub-sample mask; in a replay each sub-sample keeps its lowest cut (`stock::dexel::union_cut_height_above`; levels only for partly cut cells, one `LevelPool` per band; a cell whose 16 levels are equal gives its slot back, so the pool holds the edge of the cut) and the cell is their area mean: order-free, idempotent, the union. Never blend again per stamp. The metric walk releases its record when it ends; only the playback stock keeps one (the scrub).
- Production stamps the Z grid only; the side grids are test-reachable. Keep
  them: a global stock that shows every face needs them (STK-13).
- One axis permutation table, `DexelAxis::decompose` (STK-02), and one
  cell-scan driver, `for_each_covered_cell` (STK-01), on the one cell walk
  `walk_cell_box`, which `stock_edit.rs` also uses. Nothing copies either.
- G-SWEPTSLOPE (2026-12-08): ONE per-cell surface rule, `stamping::SegmentSurface`: every segment kernel writes the lowest cutter surface over the cell along the segment, never the tip at `t_center`; a level segment keeps its bits. The 0.02 mm Z subdivision now sets only the sample rate. A move keeps at most
  `⌈len/step⌉` samples (`sample_coalesce`); a sample per stamp was 20 GB.
- `playback.rs` is the NON-metric replay route. Do not read a metric from it. G-VDEPTH (2026-11-25): the axial depth of a stamp is the engaged span (`stamping::EngagedSpan`: the highest material top over a cut cell minus the lowest cutter surface over a cut cell), in both kernels; never the per-cell removal of one stamp (2.24 mm over 6.4 mm of wood on a 20 deg V). Sentry `--test a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth`. G-LAYER (2026-12-08): `axial_layer_mm` is the largest material of ONE cut cell (`StampPartial::layer_mm`), so it is at most the engaged depth; the bite of the `stock::sim_triage` rules; it reads low on short moves of a ball or a cone, so it is not a depth of cut and no limit row or load model reads it. Sentry `--test a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer`.
- G-SIMCORE: a non-centre-cutting tool cuts with its blade ring only (`point_coverage`, `swept_coverage`; the ring from `tool::body::cut_table`). P22-0c-3/4: every fed move and every rapid asks `stock::contact::StockContactCheck` (the mounted body: head bands too); it flushes only for a zone that meets the unflushed stock.

### Sentries

- `cargo test -p rs_cam_core -q --test dexel_stock_z_frame_f024` (and `playback_band_dispatch_s6`)
- `... --test swept_stamping_s1` (and `band_stamping_determinism_s3`, `sub_cell_stamping_fa`, `a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope`: the rule, the level pin; `a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan`: F4, F5)
- `cargo test -p rs_cam_core -q --test sim_trace_sample_rate_g_simmem`,
  `--test stock_changes_apply_to_the_stock_s3`, `--test a_helix_inside_the_core_leaves_a_post_g_simcore`, `--test a_split_descent_strikes_like_one_move_g_simcore`
- `cargo test -p rs_cam_core -q --lib -- the_six_cell_loops` — the STK-01 bit
  net. It runs ONLY under `--lib`.
