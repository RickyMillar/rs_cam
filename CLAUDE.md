# rs_cam agent index

`rs_cam` is a Rust CAM workspace for 3-axis wood routers.

## Read the instruction file closest to the work

| Area | Instruction file | Owns |
|---|---|---|
| Workspace-wide rules and this index | `CLAUDE.md` | architecture, discovery, quality gates |
| CAM engine / session / simulation / export | `crates/rs_cam_core/CLAUDE.md` | machining invariants and core tests |
| Desktop GUI / controller / embedded MCP server | `crates/rs_cam_viz/CLAUDE.md` | UI state, worker wiring, live control |
| Batch commands and job files | `crates/rs_cam_cli/CLAUDE.md` | CLI parity, replay and sweeps |
| MCP wire types | `crates/rs_cam_mcp/CLAUDE.md` | schema compatibility |
| MCP supervisor proxy (GUI restart) | `crates/rs_cam_mcp_proxy/CLAUDE.md` | stdio routing, handshake replay, GUI lifecycle |
| Plans, status and historical evidence | `planning/CLAUDE.md` | active-vs-archived planning material |

Read the relevant child file before changing that area. Do not load every
package instruction speculatively.

Folder-level `CLAUDE.md` files also exist under
`crates/rs_cam_core/src/<folder>/` and `crates/rs_cam_viz/src/<dir>/`. Read
the one for the folder you edit; each holds that folder's file map,
invariants, sentries and traps in 4,000 characters or fewer (dated history
belongs in `planning/`). They load by themselves when you read a file of the
folder.

## Workspace shape

- `crates/rs_cam_core`: CAM engine and shared data model.
- `crates/rs_cam_cli`: batch CLI.
- `crates/rs_cam_viz`: desktop application (`rs_cam_gui`) and embedded MCP
  server.
- `crates/rs_cam_mcp`: shared MCP parameter types; it is **not** the server.
- `crates/rs_cam_derive`: proc-macro derives (`OpParams`, `ParamEnum`) that
  write the operation parameter schema in core (W5).
- `crates/rs_cam_mcp_proxy`: stdio MCP supervisor in front of `rs_cam_gui --mcp`;
  the agent restarts the GUI through it (`gui_status`, `gui_restart`).

## Architecture and mutation contract

- Keep core independent of GUI concerns.
- Treat the toolpath IR as the boundary between planning and post-processing /
  output.
- Keep import, tool modelling, operation generation, dressups, simulation and
  export as distinct layers.
- Extend the existing core → worker → UI wiring path; do not add a parallel
  one-off flow.
- Every product surface mutates `ProjectSession` through
  `ProjectSession::apply(Command)`. Do not reintroduce public `*_mut` escape
  hatches.

## Sources of truth

- Manifests, not prose, define dependencies: root `Cargo.toml` and each crate's
  `Cargo.toml`.
- `FEATURE_CATALOG.md` defines shipped capability claims.
- `planning/PROGRESS.md` is the current status entry point; consult the
  relevant plan before acting on a package.
- Update visible-product docs with visible surface changes.
- Update `CREDITS.md` when adding external datasets, formulas or algorithm
  references.
- A `planning/…` path that no longer exists was deleted on 2026-09-17;
  `planning/CLAUDE.md` gives the retrieval tag and the index.

## Working preferences (operator)

- Constants are derived by math or printed in a source that is in the repo.
  No bench rig exists; never type a number from memory.
- Explain a model as an interactive HTML page plus a script that asserts
  each claim the page makes, not as prose alone.
- Before you trust a GUI or MCP number, check that the running
  `rs_cam_gui` binary was built from HEAD; a stale GUI fails silently.
- The lead session decides and verifies; agents implement and never commit.
  Review agent work by path.
- Benchmark projects live in `planning/fixtures/` (rivmap100: the roughing
  benchmark). Do not measure on a copy in a scratchpad.

## Codebase discovery

Search with `rg` (or the Grep tool) first, then read only the area that the
search finds, with a line range. Before a refactor, a deletion or an
import-graph change, measure the blast radius with `rg`. A lead session can
also use the SocratiCode index (`codebase_search`, the symbol tools); its
graph and impact tools under-report callers. Agents have no MCP tools.

## Agents and the Bash guard

Delegate code changes to `rs-cam-implementer` and designs or reviews to
`rs-cam-designer` (`.claude/agents/`). They hold the machine rules; a brief
states the goal, the owned files, the design (with line ranges), the proof
obligations and the stop rules. Give one stage to one agent.
`.claude/hooks/guard_bash.py` refuses the forbidden commands (cargo outside
the lane, a full core test build, `cargo clean`, `cargo fmt --all`, `pkill`,
`pgrep -f`, tree-wide git writes). `RS_CAM_GUARD=off` in front of a command
is the override; state the reason when you use it.

## Quality gates

`Cargo.toml` is the lint policy source of truth: zero warnings, including the
workspace's denied clippy lints and `unsafe_code`.

| Need | Command |
|---|---|
| Format | `cargo fmt --all -- --check` |
| One sentry | `cargo test -p <crate> -q --test <name>` |
| Focused crate tests | `cargo test -p <crate> -q` (viz, cli, mcp; core `--lib`) |
| Full lint | `cargo clippy --workspace --all-targets --features rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support -- -D warnings` |
| Core full gate | `cargo test -p rs_cam_core --features heavy-tests,research,test-support --no-fail-fast -- -q` |

Local loop: the folder sentries for the folders you touched, the focused
crate tests, then clippy. On the operator's PC, do not run the core full
gate without asking, and ask before any test run over about three minutes.
In the cloud environment (Claude Code on the web) run any test, the full
gate included, whenever it is needed (operator, 2026-09-27). The repository
has no CI (operator ruling 2026-10-19, F151): no remote job runs a gate.
Do not use workspace-wide `cargo test`; it can loop in this repository.

On a shared machine run every cargo command through `scripts/cargo_lane.sh
<cargo args>`. It runs at most two cargo jobs at once (`CARGO_LANE_SLOTS`)
and waits for free memory. Two jobs on one target directory still compile one
at a time; never give a job its own target directory to get past that. Two
concurrent builds have crashed the machine.

A lint exception is `#[expect(lint, reason = "..")]`; the workspace lints deny
`#[allow]` and a missing reason, so the compiler holds this rule (W16). An inner
`#![allow(.., reason = "..")]` stays only where the lint fires in some feature
sets or test binaries; the test-module rules are in `crates/rs_cam_core/CLAUDE.md`.
The workspace denies `clippy::wildcard_enum_match_arm` (feeds contract P1):
name every variant in the arm, or put `#[expect(clippy::wildcard_enum_match_arm,
reason = "..")]` on the `let` statement that holds the `match`, else on the
smallest enclosing `fn`. An attribute on an assignment `x = match ..` does
not compile (E0658).
