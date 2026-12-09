# Folder notes: `crates/rs_cam_viz/src/ui/feeds`

This file holds the text of `crates/rs_cam_viz/src/ui/feeds/CLAUDE.md` at d5ace9489, before the
4,000-character trim of 2026-12-10. The folder file keeps the live map,
invariants, traps and sentries in short form. This file keeps the dated
history, the reasons, the layout detail and the phase tags. Each section
below is the original section, unchanged.

## `ui/feeds/` — the envelope plot, the chart and the card of the Passes tab, and the vendor data window

### Files

- `mod.rs` — the facade and the map. No feeds window holds the chart (W3i deleted Explore). P5b: the Feeds tab merged into Passes.
- `envelope.rs` (K2b, P5b–P5d, P17) — `draw_envelope`: header `SAFE CUT` + ⚡ chip, the (ae, ap) plot on the chart kit (`components::chart::PlaneChart`, no `egui_plot`; the x axis is the width as a share of D, `0..=100 %`, the scene stays in mm; `EnvelopeScene`; frame = hard stops: width 0..D, depth ≤ cutting length/flute guard, D ("100 %") and a hard top get a named edge tick + `TEXT_FAINT` edge (D5); depth range D2 = `min(hard top, VIEW_HEADROOM × max(flat depth ceilings, marks))`, never the candidate; P17 (operator 2026-11-06): the safe region is ONE soft fill, `safe_region_quads` in `histogram::WASH_OK` on `OK`, behind every line (P19b: an `AeCurve` floor raises each column bottom, `Limit::depth_floor_at_width`; the curve line stops at the view top so its label sits on it); P5d D1: every limit in view draws (`drawn_edges` drops one within `MARK_CLEARANCE` px of the frame), ONE `limit_name` label each (P17b item 2: ON the line at its end, `LabelAt::line_end` on a `LabelGround::Ground` chip, the frame-top name too; the vendor depth and the P11b "Depth table" add `k×D` on a flat edge); binding `TEXT_BODY` 2 pt, crossed `CAUTION`, others `TEXT_MUTED` 1.5 pt; no DANGER) or a one-row bar (`SAFE DEPTH`/`SAFE WIDTH`, same marks, the kit's caption font); click/drag sets the candidate (`state.panels.envelope_candidates`, no write; held on the frame edge); ⚡ sends `AppEvent::ApplyFeedsPick` (candidate, else proposal; P29-7 7c: its hover names the binding limit and the declared cut, `Limit::binding_cut`); Esc drops it; hover = law, mm, basis + `readout` (the share of D). P29-10 10g: limit names come from core (`LimitKind::chart_name`, `frame`; no viz match on a limit); the planned cuts at the proposal are hollow squares in the tone of their rows (`planned_marks`, `mark_hover` with each row's own bound); an outside dot's hover names the limit and the cut (`outside_hover`, `SafeEnvelope::outside_cut`).
- `explore.rs` (P17b) — the nomogram, inline on the Passes tab (`draw_inline`, `draw_chart_c`), on the chart kit (`components::chart::PlaneChart`, no `egui_plot`: RPM across `0..1.15 x cap`, feed up `0..1.05 x cap` plus `with_wall_label_room` for the one wall label; the kit's 1-2-5 ticks and small-caps titles `RPM`, `FEED (mm/min)`); the label kit lives in `ui/components/chart/labels.rs` (P17); W3k: no navigation (the kit keeps no state; `Sense::hover`), every limit named ON its line at its end (`LabelAt::line_end` on `LabelGround::Ground`: the walls, the corridor, the band lines; a mark keeps its mark label, plain text; ≤ `MAX_LABELS`), no past-cap axis marks, Min RPM = an amber wall, hover = one line on the frame only (on the ring: "Recommended" above it, no painted label); `explore_tests.rs` the label fit test (reads `PlaneChart::show_with_labels`; a label may cross its own line, no other).
- `compare.rs` — the recommendation (`draw_recommendation`): problem rows, ONE `Details` "Recommended" with `⚡ Apply all` / `⚡ Speeds only` at its top (W3k); P29-10 10f: `CardLimits` (the memo rows of `ProjectSession::limit_rows`: envelope rows, `FeedsMemo::rpm_rows`), ONE face limit row (`face_row`: the worst STATED row by `CheckRow::rank_cmp`, only when it exceeds; a proposal row never), `draw_limits_drawer` ("Limits · n · k over", closed, on one row with `Vendor data…`; part one "As the op stands" (10i: the stated point rows under the core title `STATED_POINT_TITLE` (10z ruling T), then each declared cut at the stated point with the folds of part two; every stated row ranks for the face (10z)), part two "If you apply ⚡ · proposal · k over" by cut; rows print `face_in_group`, a cut title carries `cut_words`, the rows with no number fold into ONE "no number · n" line (`holds_a_number`)); `why.rs` — the lines behind each number.
- `vendor.rs` — the vendor cutting data window (`Vendor data…`, MCP `set_ui_view modal: vendor_data`).
- `shared.rs` — what more than one feeds job needs; `OpFeeds` is the tab's inputs.

### Invariants

- No background lock: R1 core seeds an EMPTY feed field from Suggest (⚡). W3k: the operator's padlock (core `FeedsLock`, default Chipload) holds one of Feed/Spindle/Chipload; an edit writes the dependent field in the same frame.
- W3i: the Chipload row reads core `AdvancePerToothMm`. The chart and the card read
  `FeedsMemo::preview` / `::card` (F216); the panel host fills the memo on every tab (`refresh_feeds_memo`).
- The apply writes through the core command path (`Command::ApplyFeeds`, F114); the write stales the result.
- The recommended column is what `⚡ Apply all` writes; the hover has the raw value.
- The card is `DataTable` rows (IC2). The face holds one status row per problem (and
  a refusal); the apply buttons, every recipe row, the stages and the basis are in its ONE `Details`.
- Every stage that moves a number is ONE row with its source (ruling R4, in
  `Details`): `why::suggest_rows`, `why::row_basis_rows` (P16 item 8: the "Vendors: .. (ships the lowest)" row reads `FeedsResult::vendor_band()`). A problem is one
  status row on the face (`why::Placement`). P13c: the envelope notes (`SafeEnvelope::notes`, the computed-width assumptions) are a caution on the SAFE CUT header row (`envelope::header`; no added row; the short core face `EnvelopeNote::face` of the first note (P29-10 10b), which fits at 340 points, the core text of every note on hover) and `ComputedWidthAssumptions` a caution stage in Details (the same face and hover); the plot names `LimitKind::CornerCoverage` "Corner width".
- A nomogram readout outside the axes abstains; the hover opens only on the plot. P5d D3, one mark rule on both charts: white dot = the setpoint ⚡ writes (`candidate_speeds` on the nomogram during a draft); hollow `TEXT_MUTED` ghost = the stored value, only during a draft; quiet ACCENT (`recommendation_color`, 1 pt) = the recommendation, never moves. The memo builds the envelope (`FeedsMemo::envelope`); a frame only reads it (F216).
- The nomogram draws one line at the suggested value, and band lines only where the
  row publishes both limits; no shading. The envelope plot paints ONE soft fill of the safe region (operator 2026-11-06); the nomogram keeps lines only.
- Power and the verdict read the cut Apply writes (`power_at_shipped_point`); the power bar is a `Details` row, never a face row (10f: no viz share; it differs from the body power row, see `power_row`).

### Sentries

Run each with `cargo test -p rs_cam_viz -q --test <name>`:
`the_feeds_modal_holds_one_scope_dc5a`, `the_corridor_bounds_the_band_g_corridor`,
`the_recommendation_explains_each_row_g_whyrow`, `the_nomogram_readout_abstains_g_hoverbound`,
`the_speeds_apply_holds_the_cut_g_speedsonly`, `the_chipload_verdict_is_one_row_g_chipverdict`,
`feeds_charts_draw_lines_not_shading_g_chartlines`, `every_stage_that_moves_a_number_is_on_the_card_g_visible`,
`the_recommended_column_is_what_apply_writes_g_recomapplied`,
`a_claimed_row_states_its_claim_on_the_card_g_claimcard`, `the_card_names_every_entry_rule_g10`; P5b: `the_envelope_plot_marks_the_operator_and_the_proposal_k2b`, `the_envelope_hover_abstains_outside_k2b`, `a_plot_click_writes_nothing_until_apply_k2b`, `a_one_axis_op_draws_a_bar_k2b`; P5c: `the_envelope_plot_shows_only_what_limits_the_cut_p5c`; P5d: `every_limit_is_drawn_and_named_p5d`; P13c: `the_card_states_the_width_assumptions_p13c`; P29-10: `the_card_shows_one_planned_row_and_a_drawer_p29_10`; P29-last: `no_limit_reads_the_op_type_p29_last` (a feeds surface reads no op type but by an allow entry; the sim surfaces read none);
P17: `the_chart_kit_draws_the_envelope_p17`; `--lib _w3i _w3k` (lock × edit, label fit), `the_feeds_memo_fills_on_every_tab_w3i`, `the_feeds_lock_holds_one_field_w3k`. Trap: an input can lose focus mid-typing.
