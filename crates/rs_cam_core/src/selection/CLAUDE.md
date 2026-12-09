# `selection/` — items, selections, resolution

The items of every source and the selection of an op.

## Files
- `mod.rs` facade; `stock.rs` `stock_items`; `key.rs` `MatchKey`, `matches`, `CAD_ROUNDING_MM`; `item.rs` `Item`, `ItemKind`, `SourceRef`, `ItemSet` (`has_selectable_item`: the 2D gate).
- `rule.rs` `Selection` (private fields, NO `Default`), `Rule`, `Filter`, `SelectionEdit`; `Selection::apply` holds THE replace-under-default rule. `near.rs` THE pick rule (`polyline_distance`).
- `join.rs` THE join (`CLOSE_TOL_MM`); `drawing_edit.rs` the ledger; `flat_regions.rs` STL flat regions as faces; `outline.rs` `part_outline_item`.
- `resolve.rs` `resolve` (pure; reports, never refuses), `to_setup_frame` (THE frame door; `face_top_z` exists only on `ResolvedSelection<SetupFrame>`); `view.rs` `view`, `OpItems`, `Regions`, `Curves`, `Holes`; `refusal.rs` `RefusalCause`; `hole_fit.rs` `hole_fit` (THE size rule), `fit_holes`; `extend.rs` `extend_to_stock`.
- `op_items.rs` THE item pipeline `op_items`. Every reader calls it (the prologue, `selection_status`, the drill-op view, `pin_drill_holes`); add no step in a reader.

## Invariants
- `Item::new`/`Item::at_z` build every item and its key. A circle is ONE item. Items keep import order. Equal keys stay two items; a pick on them is ambiguous.
- Stored keys stay unchanged: a STEP item key holds `z`; drawing, stock and STEP face keys hold `None`; an STL face key holds its `plane_z`. `Item::model_edge`, `Item::model_hole` and `Item::part_outline` are not in the key; `keep_edge` and `scaled` keep them.
- `served_by_default(item, ResolveScope.item_use)`: on a Z item only a Loop serves, except `ItemUse::Edges` (Chamfer: convex top chains and rims). The part outline serves only the `Default` outline use (Profile Outside); `view` refuses a pick of it (`PartOutlineIsThePart`). A Drill default serves rim circles with a depth; `view` refuses a picked floor circle (`HoleFloorNotRim`) and any hole in a turned setup (`HoleInTurnedSetup`).
- `ItemSet::rim_of` is THE rim/floor pairing. `OpItems::replace_edge_lines` and `OpItems::grow_regions` are the one writers of trimmed runs and grown areas.
- `resolve` compares geometry only (`KEY_MATCH_EPS_MM`); a key and a click are one pick. Read no file here.
- `view` nests the selected rings only. A face keeps its holes; an open path its direction.
- `KindFilter::Served` admits no `Face`. A default item the op cannot cut is left out; a named one refuses `KindNotCut`.
- A face reads the SETUP frame; the frame door does not move a stock item. `Facing::admits` is THE facing rule; `OperationConfig::down_faces` is THE down-face answer. Only `compute::floor::region_floors` gives `NoFaceForFloor` and `FloorAboveTop`; only the session `floor_face_z` gives `FloorFaceLost`.
- `fit_holes` runs after `view` (it needs the tool). A default misfit circle is `Skipped` with one note; a named one refuses `HoleDoesNotFit`.
- An open path extended to the stock reads `ResolvedSelection::stock_xy` (SETUP frame only); a mirroring door flips the side.
- A cold face set gives `faces_not_ready` (no lost pick, no build).
- The ledger is in FILE units; `DrawingEdit::scaled` converts. A failed edit is an `EditLost` outcome, never dropped.

## Sentries
`cargo test -p rs_cam_core -q --lib selection`; `--lib p4_5`; `--lib p4_9`; `--test every_import_door_gives_items_p2_1` (also `--features step`); `--test default_selection_equals_the_old_lists_p2_2` (frozen), `--test selection_refusals_name_the_item_p2_4` (status = generation, except `NoSuchRule`, `FacesNotReady`, `PickNamesNoItem`, `NoKey`), `--test a_pick_replaces_the_default_rule_o_pick`, `--test selection_round_trips_p2_6`. About 35 more, many `--features step`: history file.

History and reasons: `planning/folder_notes/rs_cam_core__selection.md`.
