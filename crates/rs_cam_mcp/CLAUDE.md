# rs_cam_mcp instructions

This crate owns shared MCP parameter/request-response types. It does **not**
run the server; the live server, GUI dispatch and session ownership are in
`crates/rs_cam_viz`.

`src/`: `lib.rs`, `server.rs` (the parameter types), `response.rs` (the reply
types and every response cap).

- Keep wire schemas explicit and typed. A value with a fixed set of
  legal tokens takes an enum, not a `String` with the tokens in prose:
  a client discovers the legal values from the schema. Mark such an enum
  `#[schemars(inline)]` — the published tool schema carries no `$defs`,
  so a `$ref` does not resolve for a client.
- The non-centre-cutting tool geometry is one measured object; do not split
  it into partial setters (`CentreCuttingParam`: `"yes"` or `{"no": geometry}`;
  an omitted fact is `Unknown`).
- A wire enum that mirrors a core enum converts with an exhaustive
  `match` in BOTH directions (`server.rs`, F166), so a variant that core
  gains does not compile until the wire carries it. A wire patch of a
  core struct converts by a full destructure with no `..` on both sides
  (`SetStockConfigParam` → `StockConfigPatch`, F118). Free text stays a
  `String`: names, paths, layers, the `material` name, overlay ids.
- Breaking a wire shape is allowed (no legacy support). State the break in
  the commit; do not add an alias. A `build_info().features` token records
  a shipped CAPABILITY, not a key name: add one when a reply gains a key,
  and keep the old one when a key is renamed.
- A `SetUiViewParam` view field (for example `sim_inspector_tab`,
  `card_limits`) is a string enum, so a client with an old schema still
  sends it.
- Every type that derives `Deserialize` in `server.rs` carries
  `#[serde(deny_unknown_fields)]` (F26). An unknown field gives an MCP
  error that names the field. Do not use `#[serde(flatten)]` with it.
  Sentry: `an_unknown_mcp_field_is_refused_f26` (it also scans the file).
- A cap on a response array is named here, in `response.rs`, never
  written as a number in a handler (for example
  `response::MAX_SAFE_ENVELOPE_GRID_POINTS`).
- Every limit row on the wire comes from one door,
  `ProjectSession::limit_rows` (`limits::CheckRow`).
- A schema change normally requires coordinated updates to this crate, the
  viz server/handler and MCP surface tests. A changed wire type re-blesses
  the wire snapshot; a reply key only does not move it.
- Do not put controller, GUI state or `ProjectSession` mutation logic here.
  Those belong in viz/core respectively.
- Verify with `cargo test -p rs_cam_mcp -q`; when a wire type changes, also run
  the relevant `rs_cam_viz` MCP integration tests.

History and reasons (the dated wire-change log): `planning/folder_notes/rs_cam_mcp.md`.
