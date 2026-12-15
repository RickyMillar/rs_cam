# `ui/overlays/` — the overlay registry, the row renderer and the legend

One registry for every viewport overlay; the dock (`../viewport_overlay.rs`),
the legend, View ▸ Display and MCP read it. Entry: `ui::overlays::mod`.

## Files

- `registry.rs` — every overlay, its `DockGroup`, exclusivity, the legends. P4.4: `selection_states`, `open_path_ends`, `boundary_outline` (drawn). The model look is no row: `set_display_mode` (THE write: dock Look `panel::draw_display_mode` and `set_ui_view`) and `display_mode_refusal`; the Stock control: `set_stock_display` (`panel::draw_stock_display`).
- `live.rs` — computing, stale and failed per analysis, from live fields.
- `panel.rs` — the shared row renderer (`draw_control`: a check, its reason on hover, `row_hover`; `colour_choice`), `RowState` (seven arms), Compute versus Compute & show, the Compute rest confirm.
- `legend_rail.rs` — the bottom-right legend: a chip per encoding; a click opens the chip popover (its switches, the full key, every caveat). Moves: the four span rows are one line of switch chips under Palette (`legend.moves.span_*`); the key does not repeat them.

## Invariants

- Registration, MCP, the dock, the legend and View ▸ Display read the SAME
  registry, and every default reader asks `effective_default`
  (`[display.overlays]`).
- Stage 6 §2.1: each row has ONE primary home (an eye, a legend chip, an
  inspector map row, the dock bar, the dock simulation block or
  `Guides ▾`), plus its View ▸ Display item. A row has a `RowScope`; read
  `OverlayRow::precondition` (own condition, then scope; the field is
  private); a surface shows a row only where `listed_in`. No row without a
  renderer.
- Every dock control works: a control that cannot apply is disabled, and
  its reason is the hover, never a second line.
- A workspace keeps the operator's value (L11): an exit records in
  `overlays.kept` each row away from its default; the entry applies it
  after the defaults, through `set_overlay`.
- An unavailable overlay is refused with a reason, never silently accepted.
- A row state is derived each frame; never store a computing, stale or
  failed flag. `live.rs` names the field that answers.
- A `Compute & show` result applies only when the target and the mode still
  match (`settle_pending_show`). Never switch a row on at submit.
- A legend describes the rendered result, not the flag. A render colour
  with no public source is mirrored in `legend_rail::mirrored`, and the
  vpstate sentry pins the render literal.
- The dock and the legend float over the 3D view and take no width. The
  legend never covers the dock or the view cube corner (`GIZMO_CLEARANCE`
  from `view_cube::corner_rect`); a caveat moves to the chip popover.
- The reach map is an UPPER estimate (`rs_cam_core/src/maps/CLAUDE.md`).

## Sentries

- `cargo test -p rs_cam_viz -q --test overlays_registry` and `reach_overlay_p5`
- `cargo test -p rs_cam_viz -q --test the_dock_states_read_live_state_g_vpstate` and `the_viewport_dock_reaches_every_option_g_vpdock`
- `a_legend_chip_is_its_switch_and_shows_its_scale_e6` (every popover text lies inside the popover)

## Do not

- Draw an overlay without a registry row, or put dock state in a
  `pub … : bool` on `ViewportState` (use `state/overlays.rs`).
- Size an `egui::Area`'s scroll area from its max rect (last frame's rect;
  400 pt in the first frame). Set the max height first, as
  `legend_rail::draw_popover` does.
