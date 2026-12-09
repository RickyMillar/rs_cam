# P0: the memo miss is visible (2026-12-10)

Base: HEAD c1ba6c010. Not committed. P0 changes no result: no key input,
no match rule and no stored value changes.

## Paths

- `crates/rs_cam_core/src/compute/sim_prefix.rs`
- `crates/rs_cam_cli/src/project.rs` (only the `info!` line "S5 prefix memo
  over the generation plan")

No other file changed. `EntryKey` and `GroupKey` are private to
`sim_prefix.rs`, so no caller in another file needed `.is_ok()`.

## Code changes

1. `EntryKey::matches` returns `Result<(), EntryMiss>`.
   `EntryMiss` is `Scalar | Annotated | SemanticTrace | DrillOp`, in the
   check order.
2. `GroupKey::is_prefix_of` returns `Result<(), GroupMiss>`.
   `GroupMiss` is `Scalar | Count { key, request, exact } |
   StockChangeSources | Entry { entry, miss: EntryMiss }`, in the check
   order. The test `a_stock_change_edit_moves_the_group_key` uses
   `.is_ok()` / `.is_err()`, with the same expectations.
3. The global key is a struct `GlobalKey` in place of the `u64` of
   `hash_global_scalar` (the function is gone). The struct holds the
   `to_bits()` of the six stock bbox values, `stock_top_z`, `resolution`
   and `rapid_feed_mm_min`, plus `spindle_rpm`, `display_stride` and the
   group count. These are exactly the inputs that the hash wrote, and an
   `f64` goes in as its bits in both forms. So two requests match under
   the struct if and only if their hash inputs were equal. The struct also
   removes the hash collision case. `GlobalKey::of` keeps the `..`-free
   destructure (CMP-22) and the exclusion comment.
4. `take_match` logs one line before each `return None`.
5. `SimPrefixCache::store` logs one line when it keeps a snapshot.
6. The CLI line has three more counters.

## Log lines

All core lines use `tracing::debug!` with
`target: "rs_cam_core::sim_prefix"`. Enable them with
`RUST_LOG=info,rs_cam_core::sim_prefix=debug`.

Message "sim prefix cache miss", with the field `reason` and:

| `reason` | Other fields |
|---|---|
| `"no snapshot held"` | none |
| `"global key"` | `field` (the first field that differs: `stock_bbox`, `stock_top_z`, `resolution`, `rapid_feed_mm_min`, `spindle_rpm`, `display_stride` or `group_count`), `stored` and `request` (both `GlobalKey` values, `Debug`) |
| `"model mesh identity"` | `stored_has_mesh`, `stored_alive` (the stored `Weak` upgrades), `request_has_mesh` |
| `"fewer groups"` | `stored_groups`, `request_groups` |
| `"group"` | `group` (index), `miss` (the `GroupMiss`, `Debug`, for example `Entry { entry: 1, miss: Scalar }`) |
| `"tail phantom"` | `group`, `phantom_k` |

Message "sim prefix snapshot stored": `resume_group`, `resume_entry`,
`est_bytes`.

The existing lines stay: "sim prefix cache hit" and the two size-refusal
lines.

CLI `info!` "S5 prefix memo over the generation plan": `lookups`, `hits`,
`entries_reused`, `snapshots_stored`, `size_refusals`, `phantom_refusals`.

## Test

New lib test `each_miss_names_its_reason_p0` in `sim_prefix.rs`. It checks:

- no snapshot: `take_match` gives `None`, `lookups = 1`, `hits = 0`;
- a key matches its own group (`Ok(())`), exact and prefix;
- the entry count: `Count { key: 2, request: 1, exact: true }`, and the
  same with `exact: false`;
- an entry scalar (a new `operation_config_hash`):
  `Entry { entry: 1, miss: Scalar }`;
- an entry identity (an equal toolpath in a new `Arc`):
  `Entry { entry: 0, miss: Annotated }`;
- the group scalar (a new cut direction): `Scalar`;
- the global key: equal keys give `None`; a new resolution gives
  `Some("resolution")`; a new group count gives `Some("group_count")`.

No existing test changed its expectation.

## Results

```
scripts/cargo_lane.sh test -p rs_cam_core -q --lib -j 4 -- sim_prefix
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 2959 filtered out; finished in 0.00s

scripts/cargo_lane.sh test -p rs_cam_core -q --test sim_prefix_memo_s5 -j 4
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.86s

scripts/cargo_lane.sh test -p rs_cam_core -q --test a_rerun_releases_the_old_simulation_g_simmem -j 4
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s

scripts/cargo_lane.sh check -p rs_cam_cli -p rs_cam_viz --all-targets -j 4
Finished `dev` profile [unoptimized + debuginfo] target(s) in 32.61s

rustfmt --edition 2024 --check (both files): clean

scripts/cargo_lane.sh clippy --workspace --all-targets --features rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support -j 4 -- -D warnings
Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 59s
```

The first clippy run found one `clone_on_copy` in the new test
(`bbox.clone()`). The fix is `bbox`. Then clippy, the format check and the
lib test ran again, clean. The two integration sentries ran before that
fix; the fix touches only the lib test.

## Open points

- The benchmark run with the debug log is not done. The lead runs it
  (`HANDOVER.md` 7.6), with and without `--feed-modulation off`.
- The model-mesh line adds `stored_has_mesh` beside the two fields of the
  brief. It separates "no mesh stored" from "a stored mesh that dropped".
- The module doc table still says "global scalar" for the global inputs.
  The words are still true of the struct, so the table did not change.

## Lead run: the cause of the memo miss [M] (2026-12-10)

Benchmark job, `RUST_LOG=info,rs_cam_core::sim_prefix=debug`, logs in
`~/.cache/rs_cam_simperf/p0/` (`run_01`: default mode; `run_modoff`:
`--feed-modulation off`). Both modes give the same lines:

- lookup 1: `reason="no snapshot held"`;
- lookups 2, 3 and 4: `reason="model mesh identity" stored_has_mesh=true
  stored_alive=false request_has_mesh=true`;
- `snapshots_stored=4 size_refusals=0 phantom_refusals=0`.

So the cause is the one that `P_DESIGN.md` 1.3 reads in the code: the
session door builds a new model mesh `Arc` for each request, the request
drops, and the stored `Weak` is dead at the next lookup. The mesh check
runs before the entry checks, so it hides each later reason.

Identity of P0: `IDENTICAL` against `base_e2089b491` (default mode).
