# P1: the model mesh of the memo is keyed by content (2026-12-10)

Base: HEAD 532d2b23b. Not committed. Logs and copies are in
`~/.cache/rs_cam_simperf/p1/`.

## Paths

- `crates/rs_cam_core/src/compute/sim_prefix.rs`
- `crates/rs_cam_core/tests/sim_prefix_memo_s5.rs` (four new tests)

`mesh.rs` did not change: `vertices`, `triangles`, `faces` and `bbox` are
`pub`, so the digest lives in `sim_prefix.rs`. No caller changed: the
signatures of `take_match` and `store` are the same.

## Code changes

1. `MeshContent { vertex_count, triangle_count, digest }`. The digest is
   `digest::Fnv1a` over, in order: `hash_f64_bits` of x, y, z of each
   vertex; each triangle index as `write_u64(u64::from(i))`; `faces.len()`;
   `hash_f64_bits` of the six `bbox` values. `MeshContent::of` destructures
   `TriangleMesh` with no `..`, so a new mesh field stops the build.
2. `MeshKey { source: Weak<TriangleMesh>, content: MeshContent }`.
   `SimPrefixSnapshot::model_mesh` is `Option<MeshKey>`.
3. `match_mesh(stored, live)` checks in this order:
   - `None`/`None`: match. `Some`/`None` and `None`/`Some`: miss.
   - The fast path: the `Weak` upgrades and is `ptr_eq` with the request
     `Arc`. Match, no digest.
   - The counts differ: miss, no digest.
   - Else digest the request mesh once and compare `MeshContent`.
   It also returns the request key when it knows it.
4. `SimPrefixCache::request_mesh` holds that request key from the lookup.
   `store` uses it when it `is_of` the request `Arc`; else `store` digests
   the mesh. So one run digests the request mesh at most once (session
   door: once at the lookup; the store reuses it). `take_match` and
   `clear` empty the field. `store` digests after the size refusal.
5. The miss line keeps the target `rs_cam_core::sim_prefix`. Its reason is
   now `"model mesh content"`, with the fields `miss` (`StoredOnly`,
   `RequestOnly`, `Counts` or `Digest`), `stored_has_mesh`,
   `stored_alive` and `request_has_mesh`. (`digest_equal` is false only for
   `Digest`; for the other kinds no digest compare failed.)
6. Module doc: the key table row, a new section "The reference model mesh
   is keyed by content (P1)", the comment in `GlobalKey::of`, and the doc
   of `StockChangeSourceKey`.
7. Lib test `the_mesh_key_matches_by_content_p1`: the `None`/`Some` table,
   the fast path, an equal mesh in a new `Arc`, a digest miss, a count miss
   with no digest, and a dead `Weak` that still matches by content.

## Proof for design point 1: what the simulation reads from the mesh

Readers of `SimulationRequest::model_mesh` in `compute/simulate.rs`:

- `SpatialIndex::build_auto` / `build` (`mesh.rs`): reads `mesh.bbox`,
  `mesh.triangles.len()` (the cell size) and `mesh.faces` (the bbox of each
  `Triangle`).
- `with_point_candidates` (`mesh.rs`) and `fold_model_z_range`
  (`simulate.rs`): read `mesh.faces[i]` (`contains_point_xy`, `z_at_xy`).
- `collect_column_deviations` and `compute_deviations`: read `bbox.min.z`
  and `bbox.max.z` (the relevance threshold), and the two items above.

A grep of `mesh.(vertices|triangles|faces|bbox)` in these bodies finds
only those reads. So the simulation reads `faces`, `bbox` and the count of
`triangles`; it does not read a vertex or an index value direct. The key
holds:

- `bbox`: hashed by its bits. No proof is necessary.
- `faces`: only the count is hashed. The content is a function of
  `vertices` and `triangles`:
  1. Every constructor is in `mesh.rs` (`from_stl_scaled`, `from_raw`,
     `z_flipped`). Each one sets `faces[i] = Triangle::new(vertices[t[0]],
     vertices[t[1]], vertices[t[2]])` for `t = triangles[i]`.
     `Triangle::new` is a pure function of its three points.
  2. `fix_winding` is the only `&mut self` method that writes the fields.
     It swaps two indices of a triangle and then writes
     `faces[fi] = Triangle::new(..)` for that triangle (lines 290-302). So
     the pair stays consistent. `from_stl_scaled` then writes
     `bbox = from_points(vertices)` again; `fix_winding` does not move a
     vertex, so the value does not change.
  3. No struct literal of `TriangleMesh` exists outside `mesh.rs`
     (`rg -U "TriangleMesh\s*\{\s*(vertices|triangles|faces|bbox)"`: no
     hit), and the only `impl TriangleMesh` blocks are in `mesh.rs`
     (`rg "impl\b.*\bTriangleMesh\b"`, full output read). A scan for field writes (`.faces[..] =`, `.triangles[..] =`,
     `&mut` loops, `.swap`, `.push`, `.extend`, `iter_mut`, `mem::swap`)
     finds no production writer outside `mesh.rs`. The hits are in tests:
     `selection/flat_regions.rs` (a lib test swaps indices; it does not
     simulate), `tests/adaptive3d_lift_bridge_b1.rs` (it moves vertices and
     leaves `faces` stale; that mesh goes into a session, and the session
     door rebuilds it with `translate_mesh` = `from_raw`, so the request
     mesh is consistent), and tests that rebuild with `from_raw`.
  4. The session door always gives a `from_raw` mesh (`translate_mesh`).
     The GUI builder gives the model `Arc` itself; that mesh comes from a
     loader through the constructors of (1).

  The limit: the fields are `pub`, so this is "no writer exists today", not
  a rule that the compiler holds. A new writer that changes `faces` and
  not `vertices`/`triangles` would break the proof. The destructure in
  `MeshContent::of` catches a new field, not a new writer.
- No BVH, normal cache or per-face data is stored on the mesh. The
  simulation builds its `SpatialIndex` from the request mesh in each run.

The digest also covers `vertices` and `triangles`, which the simulation
does not read direct. That makes the key stricter than necessary, not
weaker.

## Design point 5: the other `Weak` keys (report only, no change)

Session door: `ProjectSession::simulation_groups`
(`session/compute/simulation.rs`).

| Key | Session source | Same `Arc` between two calls with no change? |
|---|---|---|
| `annotated` | `Arc::clone(result.annotated())` (`OpData::annotated` returns the stored `&Arc`) | Yes. A new `Arc` comes only from a new generation or from the feed modulation pass (known; P2 owns it). |
| `semantic_trace` | `result.semantic_trace.clone()` (`Option<Arc<..>>` on the result) | Yes. |
| `drill_op` | `result.drill_op().cloned()` (`OpData::drill_op` returns the stored `&Arc<DrillOp>`) | Yes. |
| stock change `Mesh` | `group_stock_changes`: `m.mesh.clone()` of the `LoadedModel` | Yes. The model `Arc` changes only at a model refresh. |
| stock change `Outlines` | `group_stock_changes`: `m.items.closed_regions()`, an `Arc` that a `OnceLock` in `ItemSet` holds | Yes, while the `ItemSet` lives. A model refresh builds a new `ItemSet`. |

So no further defect of the P1 kind: each of these keys hits when nothing
changed. The reference mesh was the only key that the session built new
for each call.

## Results

RED on the code of today (the new tests, before the change):

```
CARGO_LANE_SLOTS=1 timeout 900 scripts/cargo_lane.sh test -p rs_cam_core -q --test sim_prefix_memo_s5 -j 4
an_equal_mesh_in_a_new_arc_hits_p1: an equal mesh in a new Arc must hit. stats = SimPrefixStats { lookups: 2, hits: 0, entries_reused: 0, snapshots_stored: 2, .. }
a_session_with_a_mesh_model_hits_on_its_second_round_p1: a session with a mesh model must hit on round two. stats = SimPrefixStats { lookups: 2, hits: 0, entries_reused: 0, snapshots_stored: 2, .. }
test result: FAILED. 19 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.87s
```

(b) and (c) passed before the change, as expected: a miss was the old
behaviour. The injection gives them their force.

GREEN, after the change:

```
CARGO_LANE_SLOTS=1 timeout 900 scripts/cargo_lane.sh test -p rs_cam_core -q --lib -j 4 -- sim_prefix
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 2959 filtered out; finished in 0.00s

... test -p rs_cam_core -q --test sim_prefix_memo_s5 -j 4
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.92s

... --test a_rerun_releases_the_old_simulation_g_simmem -j 4
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s

... --test rest_stock_identity_g_restres -j 4
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s

... --test a_plan_resimulates_after_an_upstream_change_w1_5b -j 4
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s

... --test generation_plan_is_the_edge_walk_w0b -j 4
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

... --test sim_peak_memory_g_simmem -j 4
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.46s

... check -p rs_cam_cli -p rs_cam_viz --all-targets -j 4
Finished `dev` profile [unoptimized + debuginfo] target(s) in 29.12s

... test -p rs_cam_cli -q -j 4   (timeout 900)
21 binaries, each "test result: ok."; all 21 lines are in
~/.cache/rs_cam_simperf/p1/cli.log. The largest:
test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.89s

rustfmt --edition 2024 --check (both files): clean

... clippy --workspace --all-targets --features rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support -j 4 -- -D warnings
Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 59s
```

All five named sentries exist. None has `required-features` in
`crates/rs_cam_core/Cargo.toml`. No write-mode format ran;
`git status --short -- crates/` shows only the two files of this item.

## Injection

The digest ignored the triangle indices (the index loop replaced by
`let _ = triangles;`):

```
a_mesh_with_swapped_indices_misses_p1: a mesh with swapped indices must miss. stats = SimPrefixStats { lookups: 2, hits: 1, entries_reused: 3, .. }
test result: FAILED. 20 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.91s
```

Restored with `command cp -f` from
`~/.cache/rs_cam_simperf/p1/sim_prefix.rs.p1`; `cmp` gives no difference.
Every result above ran after the restore. The lib line ran first before
the injection and then again after the restore, with the same result:

```
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 2959 filtered out; finished in 0.00s
```

## The new tests

- (a) `an_equal_mesh_in_a_new_arc_hits_p1`: round one over 3 passes with a
  new `Arc` of a wavy plate, round one drops, round two over 5 passes with
  a new `Arc` of an equal plate. `hits == 1`, `entries_reused == 3`, and
  the `fingerprint` of round two equals a cold run (the S5 helper). It
  also checks that the vertex deviations hold a non-zero value and that
  the column deviations are not empty, so the mesh is read.
- (b) `a_mesh_one_ulp_away_misses_p1`: one vertex z one ulp up. Miss;
  result equals a cold run.
- (c) `a_mesh_with_swapped_indices_misses_p1`: two indices of one triangle
  swapped (same vertices, same counts). Miss; result equals a cold run.
- (d) `a_session_with_a_mesh_model_hits_on_its_second_round_p1`: a
  `ProjectSessionBuilder` session with the pocket polygon model, a second
  model with a mesh, and two pockets. Two rounds through
  `ProjectSession::run_simulation_memoized` with one cache and
  `adaptive_feed_modulation: false`: `lookups == 2`, `hits == 1`. It is
  about 95 lines, a little over the limit of the brief. I kept it because
  it is the only test of the session door with a mesh, and it went RED.

## Open points

- Not run: `rs_cam_viz --lib` and the `rs_cam_mcp` tests. They are not in
  the brief, but the standing note asks for them after a core change.
  The viz crate compiles (`check --all-targets`). The lead decides.
- The digest takes `faces.len()` and the six `bbox` values in addition to
  the decided input (vertex bits, indices). This makes the key stricter.

- The key is a 64-bit digest, not a full compare of the content. Two
  different meshes with equal counts and an equal digest would give a
  wrong hit. The design accepts this.
- The face content is not hashed; the proof above is "no writer exists
  today". If the lead wants a key that the compiler holds, `mesh.rs` must
  make the fields private, or the digest must also hash each `Triangle`
  (about 144 bytes per triangle).
- The miss reason text changed from `"model mesh identity"` to
  `"model mesh content"`. A log reader that matches the old text must
  change.
- In the default mode (feed modulation on), the memo can still miss at an
  entry: the modulation pass puts a new `annotated` `Arc` in a slot
  (`P_DESIGN.md` 1.3). P1 does not change this. The lead's benchmark run
  shows whether the memo now hits with `--feed-modulation off`.
- Observation outside the scope: the GUI builder
  (`rs_cam_viz/src/controller/events/simulation.rs` line 395) passes the
  model mesh in the world frame. The session door translates it by
  `-stock origin` (the frame of `SimulationRequest::model_mesh`). For a
  stock with a non-zero origin the two surfaces then compare deviations
  in two frames. I did not check this further.

## Lead review and gates (2026-12-10)

- The lead read the production diff. The lead removed the log field
  `digest_equal` (the `miss` field already names the case).
- Job identity: `IDENTICAL` against `base_e2089b491` in the default mode
  (two runs), and `IDENTICAL` against the P0 run with
  `--feed-modulation off` (`p0/run_modoff`).
- The memo and the time, quiet machine:

| Mode | Reading | P0 | P1 |
|---|---|---|---|
| default (cap only) | memo | 4 lookups, 0 hits | 4 lookups, 1 hit, 1 entry reused |
| | `simulate_s` | 32.7 | 30.5 |
| | plan simulations | 0.84, 7.1, 9.8 s | 0.84, 6.4, 9.2 s |
| `--feed-modulation off` | memo | 4 lookups, 0 hits | 4 lookups, 3 hits, 6 entries reused |
| | `simulate_s` | 31.5 | 15.0 |
| | plan simulations | 0.63, 7.1, 9.6 s | 0.64, 6.7, 2.7 s |
| | peak RSS | 1.512 GB | 1.606 GB |

  In the default mode the modulation pass replaces the `Arc` of a toolpath
  whose feed changed, so the entry check misses there. That is item P2.
- Nets of 6.1: green. `rs_cam_core --lib`: 2941 passed, the same 8 red as
  at HEAD. `rs_cam_viz --lib`, `rs_cam_mcp`, format and the full lint: green.
