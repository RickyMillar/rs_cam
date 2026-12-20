# nz_wanaka_wide: the finish benchmark (two-sided white oak block, 2026-12-19)

A real job: 610 x 400 x 26 white oak, back (bulk rough, rest, channels, lake pockets, V),
clamp ring, epoxy pour (stock change), front (face, 18 mm rough, 3D finish, outline).
It is the benchmark for the FRONT FINISH: the max-depth extra cuts and their links.

## Files

- `nz_wanaka_wide_r1.toml`: the job as derived on 2026-12-20. Front finish = one tier, the
  R1 x 6 x 20 tapered ball, max depth of cut "auto" (2.0 mm).
- `nz_wanaka_wide_r3_r1_auto.toml`: the same job with two planner tiers [6 mm R3 ball, R1],
  max depth "auto" on both (the R3 row gives 0.8 mm). The extra cuts of the R3 tier are the
  stress case for the link policy (sweep `a_base`).

## The models are not in git (66 MB)

The TOMLs read absolute paths under `~/cnc_jobs/rivmap_block/nz_wanaka_wide/`. Make them from
the monorepo build (read only) with:

```
uv run --with ezdxf --with numpy --with shapely --with scikit-image --with tomli-w --with pillow \
    python planning/rivmap_block_job/derive_wanaka_wide.py
```

The derive also writes `planning/rivmap_block_job/nz_wanaka_wide.toml`; it must equal
`nz_wanaka_wide_r1.toml` here unless the derive changed after 2026-12-20.

## How to measure

The front finish on one shared prefix (setups 1, 1b, 2 and the front face and rough are
simulated once):

```
rs_cam_cli variants --memory-limit 16GiB --setup "3 Front" --keep-through 20 \
    --base planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml \
    --variants-file <variants.json> --output-dir <dir> --jobs 1 --emit-gcode --deviations --summary
```

`variants.json` is a list of `{"name", "project"}`. A variant keeps the base's op ids: an op
id that the base does not hold is refused (the CLI cannot set the id of a new op), so take the
base that holds the ops you change. Example:
`planning/rivmap_block_job/wide_finish_sweep_2026-12-19/run_batch.sh`.

Whole job: `rs_cam_cli project <toml> --output-dir <dir> --summary --memory-limit 16GiB`
(about 5 min, 5 GB peak). The GUI holds 8.6 to 10.4 GB with the job simulated; with every
move line drawn a frame takes about 2.6 s (turn the move overlays off).

## Reference numbers (HEAD + the 2026-12-19 core-entry fix, release CLI)

From `planning/rivmap_block_job/wide_finish_sweep_2026-12-19/RESULTS.md` (asserted there):

- R1 one tier: front 244.1 min; finish 202.4 min, of which 88.9 min are the extra cuts.
- [R3, R1] auto: front 511.7 min; the R3 tier 365.6 min (121.2 min with max depth off). Its
  rapid distance is 57 759 mm with "auto" and 3 785 mm with "off".
- Whole job (R1): 432.1 min, CLI and GUI equal.

Emitted-motion checks of the whole job: `planning/rivmap_block_job/check_wanaka_wide.py`.
