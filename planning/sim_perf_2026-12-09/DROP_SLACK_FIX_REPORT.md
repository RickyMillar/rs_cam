# DROP_SLACK_FIX report (2026-12-12)

Stage: the whole edit list of `DROP_SLACK_DERIVATION.md`. HEAD f15314e0c.
The implementer did not commit. The lead reads the diff by path.

## Result

- Reproduced: yes. The four counter cases are red at HEAD in Rust.
- Fixed: each `Triangle` holds a private `slack_holds` flag. G3, `DropEnvelope::can_raise`
  and `CellCut` read it through `Triangle::drop_slack_holds`.
- Output: the benchmark gives `IDENTICAL`, and `job.nc` is byte-equal. No pin moved.
- Cost: none that the benchmark can measure (`generate_s` 20.42 s against 20.76 s).

## 1. The Rust reproduction (red at HEAD)

The new sentry `tests/the_drop_slack_covers_each_skipped_triangle_g_dropslack.rs`
ran against the HEAD code (only the test file was new):

```
test result: FAILED. 0 passed; 4 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
```

| Case | Path(s) red | Example (got, want, gap) |
|---|---|---|
| `Ill` sliver | g3, can_raise (717 points each, 1434 lines) | (191.71256381774128, 26.28000376557153): 1.22, 1.254064978353054 |
| steep `Within`, 1e3 mm | g3, can_raise, point_drop_cutter | 100.00082933124216, 100.00155866248433, 7.293e-4 mm |
| steep `Within`, 1e5 mm | g3, can_raise, point_drop_cutter | 100.00028197430738, 100.00046394861478, 1.8197e-4 mm |
| steep `Within`, 1e6 mm | g3, can_raise, point_drop_cutter | 101.72718503325454, 103.4542700665091, 1.727 mm |

The first failure line at HEAD (1e5):

```
g3 at (99997.9726990858, 99997.78844478208): got 100.00028197430738 want 100.00046394861478 (gap 1.8197430739519405e-4 mm)
```

The reference values equal the Python copy. The 1e6 case comes from
`case_within_g3.py 7 1e6 100 9e8` (margin 2.11e-5, nz 9.9e-11).

Difference from the Python copy: the `Ill` case is green at HEAD on the
`point_drop_cutter` path. The mesh query gives the sliver before the
plateau, so the sliver value is the seed and the early-out never skips it.
The case is red on the g3 path and on the `can_raise` path, which do not
depend on the query order. This is an order fact, not a failed
reproduction. The test asserts the worst point (1.254632710972891) and the
point count (2276) of the sliver case.

## 2. The operation count and the constant

`drop_slack_holds_of` (`geo.rs:294`) holds the count in its doc, with
`u = f64::EPSILON / 2`, to first order in `u`:

- `C2` (the cancellation in `Triangle::z_at_xy`): the coefficient of
  `(|nx| + |ny|) M / |nz|` is `4 + 3 + 4 = 11 <= 2 C2 = 16`. The coefficient
  of `|z0|` is `3 <= C2 = 8`.
- `C1` (the tilt of the computed normal): `4 u k dz` from the `nx`, `ny`
  errors plus `2 u k dz` from the `nz` error, `6 <= C1 = 8`.

My counts are below 8. So `C1 = C2 = 8` of the design holds, and stop rule
S5 does not apply. The flag is true only when every pad is at most
`DROP_CONTACT_SLACK_MM / 2`. False means "always evaluate".

`DROP_CONTACT_SLACK_MM` stays `1e-4` (`geo.rs:180`, now `pub(crate)` in
`geo`; the copy in `tool/mod.rs` is gone). Its doc gives the rule and
corrects "10 km" to 10 m: `1e-4 / 1e-8 = 1e4 mm`, and the edge part alone
covers about 5e3 mm.

The custom facet bodies (`tool/vbit.rs:275`, `tool/tapered_ball.rs:265`)
take the contact from `contains_point_xy` and the value from `z_at_xy` plus
a constant. The plane error enters one time, so the same pads cover them.

## 3. One owner and the closure

- One function decides: private `geo::drop_slack_holds_of(v, normal)`.
- One constructor sets it: `Triangle::new` (the only constructor).
- One accessor: `pub fn Triangle::drop_slack_holds(&self) -> bool` (`geo.rs:384`).
- Readers:
  - G3, `tool/mod.rs:175`: the first test. A false flag returns "can contact".
  - `can_raise`, `tool/mod.rs:391`: after G3, before the floor `match`.
  - `CellCut`, through `CellTop::all_slack_holds` (`mesh.rs:418`, set in
    pass 4 at `mesh.rs:545` and `mesh.rs:633`), read at `tool/mod.rs:270-272`.

The closure: the flag field is private, so no struct literal can set it.
`v`, `normal` and `bbox` stay `pub`, because about 890 readers use them.

What stays open:

- An in-place write of `v` or `normal` makes the flag stale. Two such writes
  exist:
  - `geo.rs:757`, in a unit test.
  - `tests/the_drop_floor_changes_no_bit_g_dropfloor.rs:834`, the I5 fixture.
    I5 keeps it on purpose: a hand normal with a stale true flag is the case
    that I5 checks. A new comment at that line says this.
- Design item E4 missed the second write (S4). I did not add a constructor
  with a hand normal, because a false flag from it makes I5 vacuous.
- The `Triangle` doc says: "Do not write a `pub` field of a `Triangle` in
  place; build a new one."
- Fact 2 of the `maps/tier_map.rs:38` doc (the bit identity of the
  max-radius query) does not hold for a flag-false triangle, because G3 no
  longer rejects it by XY. The fixtures hold 0 such triangles in that path
  (`oak_block_s1.stl` has 19 flag-false triangles in total).
  `tier_map.rs` is not in my edit list.

## 4. Files and lines

| File | Change |
|---|---|
| `crates/rs_cam_core/src/geo.rs` | `DROP_CONTACT_SLACK_MM` (180), `PointAcceptance` (185, moved from `mesh.rs`), `point_acceptance` (233), `drop_slack_holds_of` (294), field `slack_holds` (349), `drop_slack_holds` (384), unit test `drop_slack_holds_follows_the_rule` (972) |
| `crates/rs_cam_core/src/mesh.rs` | enum and function removed; `CellTop.all_within` renamed `all_slack_holds` (418); `face_flags` reads the flag (545); `query_rect_into` doc |
| `crates/rs_cam_core/src/tool/mod.rs` | local constant removed; G3 (175); `CellCut` docs and `skips` (253-272); `can_raise` (391); docs |
| `crates/rs_cam_core/src/surface/CLAUDE.md` | the new sentry in the sentry list (2859 characters) |
| `crates/rs_cam_core/tests/the_drop_floor_changes_no_bit_g_dropfloor.rs` | `full_drop` oracle with no early-out; I5 comment; `far_cases`, `far_mesh`, `the_skips_keep_every_bit_at_large_coordinates` |
| `crates/rs_cam_core/tests/the_drop_slack_covers_each_skipped_triangle_g_dropslack.rs` | NEW: the four counter cases on three paths |

The oracle note: the dropfloor oracle had a G3 test before 2026-12-12. So
it skipped the same triangles as the code under test and shared the fault.
The new `full_drop` evaluates the facet, then 3 vertex drops and 3 edge
drops, for every triangle. The test time goes from about 22.9 s to 41 s.

Breaks (no shim, no alias):

- `CellTop.all_within` is now `CellTop.all_slack_holds`.
- `mesh::point_acceptance` and `mesh::PointAcceptance` are now in `geo`.
- `Triangle` has no struct literal any more. None existed.

## 5. Moved pins

None. Opgolden gives the same output as the base log, line for line (71
lines each, the same 36 change lines). No golden file changed.

## 6. Benchmark and wanaka

Profiling build: `gates.sh` lines 9-12, exit 0, 109 GB free.

Benchmark (`BASE=$HOME/.cache/rs_cam_simperf/band/wlwin bench.sh .../slackfix/run_01`):

- `IDENTICAL`; `cmp band/wlwin/job.nc slackfix/run_01/job.nc` gives no difference.
- Wall 0:43.66, `generate_s=20.419235096` (before 20.76), `simulate_s=10.2155`.
- `uptime` before: load 3.41, 2.28, 1.77. After: load 6.23, 3.20, 2.11.
- The cost of the flag test is below the noise of one run.

Wanaka (`wanaka_rss.sh .../wanaka_l 24G 20GiB`, one run, no cargo job;
`free` showed 32 GiB available, and the two GUIs held 1.7 and 0.9 GiB):

- `run exit=0`. `cmp wanaka_l/summary.json wanaka_k/summary.json`: equal.
- Wall 6:28.16 (before 6:27.39). Peak RSS 9836184 kB (before 9857884 kB).
- `uptime` before: load 1.90, 3.17, 3.72. After: load 14.25, 10.85, 6.96.
- The one `cavalier_contours` panic warning (op 22, a ring that collapses
  to a point) is also in the base run `wanaka_k`. It is not new.

## 7. Injections

Each injection was restored with `command cp -f` from
`/tmp/claude-1001/s/707812270604/scratchpad/inj/` and checked with `cmp`.
"slack" is the new sentry; "floor" is the far-coordinate dropfloor test.

| Injection | slack | floor |
|---|---|---|
| a: `Ill => true` | 3 passed, 1 failed (sliver: 1434 lines) | far_1e3 red at the precondition "the sliver is not covered by the slack" |
| b: the pads are ignored | 1 passed, 3 failed (the steep cases) | far_1e3 flat red on bits |
| c: `0.0 * cancel` (C2 term off) | 3 passed, 1 failed (1e5 only) | far_1e5 flat red on bits |
| d: `face_flags` without the flag | 1 passed, 3 failed (point_drop_cutter path only) | far_1e3 red |
| e: the `can_raise` check removed | 1 passed, 3 failed (can_raise and point_drop_cutter) | far_1e3 red |
| I5 again (`is_level` without the normal tests) | - | `a_bad_level_triangle_is_evaluated` red (1.5, want 1.50004000000005) |

Notes:

- a: the dropfloor sliver test stays green, from the query order (section 1).
  The far test is red through its flag precondition, not through bits.
- c: `C1` covers the 1e3 and 1e6 cases, so only 1e5 goes red.
- d: only the `CellCut` path goes red, as expected. Stop rule S2 does not apply.

## 8. Gate lines

```
dropslack   test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
dropfloor   test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 41.40s
perf1       test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.60s
perf5       test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.51s
tierburial  test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
g8          test result: ok. 7 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.54s
pr8b        test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.11s
f140        test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
pr2         test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
bullcusp    test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
taperedcusp test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
f029        test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
hygiene     test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.30s
p22_0c body test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.89s
p22_0c turn test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.76s
off_mesh    test result: ok. 1 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.00s
flutetop    test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.26s
opgolden    test result: FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 6.15s   (equal to the base log)
core --lib  test result: FAILED. 2981 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 184.38s
geo:: (after the last edit) test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 2984 filtered out; finished in 0.04s
viz --lib   test result: ok. 735 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 61.69s
mcp         test result: ok. 41 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.36s
cli         test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.58s  (and 22 more binaries, all ok)
```

- The core `--lib` red set equals the 8 names in
  `base_nets/core_lib_red_at_head.txt`. The one extra pass is the new geo test.
- `check -p rs_cam_core --tests --features heavy-tests,research,test-support`: exit 0.
- Full clippy: exit 0 on the third run. The first two runs found three lints
  in my files: one `doc_lazy_continuation` (a doc line that started with `+`)
  and two `inconsistent_digit_grouping` (`1000.584_…` to `1_000.584_…`). The
  fixes change no value. The two drop sentries and `geo::` ran green again
  after them.
- `rustfmt --edition 2024 --check`: ok on the five Rust files.
- Folder files: `surface/CLAUDE.md` 2859 characters, `tool/CLAUDE.md` 3999 (unchanged).

Logs: `/home/ricky/.cache/rs_cam_simperf/slackfix/gates/`.

## 9. Open points

1. The pub-field trap stays open for in-place writes (section 3).
2. Fact 2 of the `maps/tier_map.rs:38` doc needs a correction for
   flag-false triangles. The file is not in my edit list.
3. The dropfloor test is about 18 s slower, because the oracle has no
   early-out.
4. The `Ill` case is red at HEAD only on two paths, from the query order.
