# Folder notes: `crates/rs_cam_core`

This file holds the text of `crates/rs_cam_core/CLAUDE.md` at d5ace9489, before the
4,000-character trim of 2026-12-10. The folder file keeps the live map,
invariants, traps and sentries in short form. This file keeps the dated
history, the reasons, the layout detail and the phase tags. Each section
below is the original section, unchanged.

## rs_cam_core instructions

`rs_cam_core` owns the CAM engine, data model, generation, simulation, feeds,
diagnostics, session state and G-code export. Keep it GUI-free. Read the root
`CLAUDE.md` first.

### The folder map

`src/` holds 8 files and 29 folders. The 8 root files are the crate spine —
the vocabulary every layer names: `lib.rs`, `geo.rs`, `polygon.rs`, `mesh.rs`,
`toolpath.rs`, `ids.rs`, `interrupt.rs` and `measurement.rs`. Everything else
sits in a folder. Most folders carry their own `CLAUDE.md`; read that file
before you change the folder. It holds the folder's file map, invariants,
sentries and traps, which this file does not repeat.

| Folder | What it holds | Folder file |
|---|---|---|
| `io/` | Every door that reads a file: model, DXF, SVG, STEP, and the TOML tool and machine libraries | `io/CLAUDE.md` |
| `tool/` | Cutter geometry, holder and shank envelope, vendor metadata | `tool/CLAUDE.md` |
| `material/` | Material catalogue and the wood species library | `material/CLAUDE.md` |
| `machine/` | Machine profile, kinematics, utilisation, strategy advisor | `machine/CLAUDE.md` |
| `geometry/` | Regions, grids, distance fields, contours, the machining boundary | `geometry/CLAUDE.md` |
| `selection/` | The items of a model (loop, path, point, circle, face), their match keys, the stock source | `selection/CLAUDE.md` |
| `surface/` | Drop and push cutter, slope, rest field, flow routing, reach | `surface/CLAUDE.md` |
| `maps/` | Tier and reach maps, islands, and their bounded caches | `maps/CLAUDE.md` |
| `mesh/` | The children of `mesh.rs`: the ray-pick BVH | `mesh/CLAUDE.md` |
| `ops/` | 2.5D and drilling operations, and the depth-stepping helper | `ops/CLAUDE.md` |
| `adaptive/`, `adaptive3d/` | Adaptive clearing, 2D and 3D | `adaptive/CLAUDE.md`, `adaptive3d/CLAUDE.md` |
| `finish/` | 3D finishing strategies and the unified finish planner | `finish/CLAUDE.md` |
| `dressup/` | Post-generation transforms: entry, leads, arc fitting, conditioning, feed optimisation, feed modulation, TSP | `dressup/CLAUDE.md` |
| `dexel_stock/` | The tri-dexel simulation engine | `dexel_stock/CLAUDE.md` |
| `stock/` | The stock data model, the cut record, the triage and the stock meshes | `stock/CLAUDE.md` |
| `trace/` | The records that describe a generated toolpath | `trace/CLAUDE.md` |
| `gcode/` | G-code emit and the post-processors | `gcode/CLAUDE.md` |
| `export/` | Output that is not G-code: preview, fingerprints, the G-code validator | `export/CLAUDE.md` |
| `feeds/`, `tool_load/` | Feeds and speeds, the cutting load model and its gates | `feeds/CLAUDE.md`, `tool_load/CLAUDE.md` |
| `limits/` | One limit name (`LimitId`) and one check record (`Check`) for every limit of every surface (P29-2) | `limits/CLAUDE.md` |
| `compute/` | Operation dispatch, configuration catalogue, simulation orchestration | `compute/CLAUDE.md` |
| `session/` | `ProjectSession`, commands and effects | `session/CLAUDE.md` |
| `diagnostics/` | Diagnostic findings and their adapters | `diagnostics/CLAUDE.md` |
| `metrology/` | Measurement instruments | `metrology/CLAUDE.md` |
| `budget/` | The memory budget, the job guard, the estimators, the grid caps, the memory-limit text | `budget/CLAUDE.md` |
| `settings/` | The app settings file (`settings.toml`): loader, writer, the library and artifact folders | `settings/CLAUDE.md` |
| `util/` | Panic classification, crate build identity, checked step counts (`util::steps`, F195) | — |

### Core contracts

- Keep the crate GUI-free. Render and controller state are not part of the
  core model.
- The toolpath IR separates planning from dressups and export.

### Tests and evidence

- The F-024..F-040 acceptance findings are protected by tests under `tests/`,
  including `_litmatrix_*.rs`. When a change touches one of those behaviours,
  find and run its sentry.
- Test modules may expect only `unwrap_used`, `expect_used`, `panic`,
  `indexing_slicing` and `wildcard_enum_match_arm`. The last is only for a
  `_ => panic!(..)` arm, with the reason "test: an unexpected variant
  panics"; every other test arm names its variants (feeds contract P1,
  D1). `println!` / `eprintln!` stay denied unless a test has
  a specific `print_stderr` expectation. Write a lint exception as
  `#[expect(lint, reason = "..")]` on the smallest item; the workspace lints
  deny `allow` and a missing reason (F170). Keep `#![allow(.., reason)]`
  only where the lint fires in some feature sets or test binaries.
- Tests live close to the code they protect; `tests/CLAUDE.md` explains the
  integration-test naming and layout. The heavy core binaries sit behind
  `heavy-tests`. Run the smallest relevant sentry; each folder file
  names the sentries for its own folder.
- Current code and sentries outrank a historical description. Do not copy a
  retired measurement into a new product claim.
- Many sentries name a `planning/…` document as their pre-registration. A
  dead path there is expected; the root `CLAUDE.md` says how to retrieve it.
