# `ui/feeds/` — the envelope plot, the nomogram and the card of the Passes tab, and the vendor data window

## Files

- `mod.rs`: the facade. No feeds window holds the chart.
- `envelope.rs`: `draw_envelope`, the (ae, ap) plot on `components::chart::PlaneChart` (`EnvelopeScene`; x = share of D, scene in mm), or a one-row bar for a one-axis op.
- `explore.rs`: the nomogram, in the Passes "Charts" drawer (`draw_inline`, `draw_chart_c`); `explore_tests.rs`: the label fit test (`PlaneChart::show_with_labels`). The label kit is `ui/components/chart/labels.rs`.
- `compare.rs`: the card (`draw_recommendation`, `CardLimits`, `face_row`, `draw_limits_drawer`). `why.rs`: the lines behind each number.
- `vendor.rs`: the `Vendor data…` window.
- `shared.rs`: `OpFeeds`, the tab's inputs.

## Invariants

- No background lock: core seeds an EMPTY feed field from Suggest (⚡). The operator's padlock (core `FeedsLock`) holds one of Feed/Spindle/Chipload; an edit writes the dependent field in the same frame.
- The chart and the card read `FeedsMemo::preview` / `::card` / `FeedsMemo::envelope`; a frame only reads the memo (F216). The host fills it on every tab (`refresh_feeds_memo`).
- The apply goes through `Command::ApplyFeeds`; the write stales the result. A plot click writes nothing (`state.panels.envelope_candidates`); ⚡ sends `AppEvent::ApplyFeedsPick`.
- The recommended column is what `⚡ Apply all` writes; the hover has the raw value.
- Plot frame = hard stops; the depth range never follows the candidate. Every limit in view draws, ONE label ON its line (`LabelAt::line_end`). Limit names come from core (`LimitKind::chart_name`); no viz match on a limit. No DANGER on the plot.
- Card limit rows are `ProjectSession::limit_rows` rows; the face row is the worst STATED row by `CheckRow::rank_cmp`, only when it exceeds; a proposal row never.
- The card is `DataTable` rows. The face holds one status row per problem (`why::Placement`); buttons, recipe rows, stages and basis go in its ONE `Details`. Every stage that moves a number is ONE row with its source (`why::suggest_rows`, `why::row_basis_rows`). Envelope notes are a caution on the SAFE CUT header (`EnvelopeNote::face`, full text on hover).
- One mark rule on both charts: white dot = the setpoint ⚡ writes; hollow ghost = the stored value, during a draft only; quiet ACCENT (`recommendation_color`) = the recommendation, never moves.
- A nomogram readout outside the axes abstains; the nomogram draws lines only, band lines only where the row publishes both limits. The envelope paints ONE soft fill.
- Power and the verdict read the cut Apply writes (`power_at_shipped_point`); the power bar is a `Details` row.

## Sentries

`cargo test -p rs_cam_viz -q --test <name>`: the_feeds_modal_holds_one_scope_dc5a, the_corridor_bounds_the_band_g_corridor, the_recommendation_explains_each_row_g_whyrow, the_nomogram_readout_abstains_g_hoverbound, the_speeds_apply_holds_the_cut_g_speedsonly, the_chipload_verdict_is_one_row_g_chipverdict, feeds_charts_draw_lines_not_shading_g_chartlines, every_stage_that_moves_a_number_is_on_the_card_g_visible, the_recommended_column_is_what_apply_writes_g_recomapplied, a_claimed_row_states_its_claim_on_the_card_g_claimcard, the_card_names_every_entry_rule_g10, the_envelope_plot_marks_the_operator_and_the_proposal_k2b, the_envelope_hover_abstains_outside_k2b, a_plot_click_writes_nothing_until_apply_k2b, a_one_axis_op_draws_a_bar_k2b, the_envelope_plot_shows_only_what_limits_the_cut_p5c, every_limit_is_drawn_and_named_p5d, the_card_states_the_width_assumptions_p13c, the_card_shows_one_planned_row_and_a_drawer_p29_10, no_limit_reads_the_op_type_p29_last (a feeds surface reads no op type but by an allow entry), the_chart_kit_draws_the_envelope_p17. `--lib`: `_w3i`, `_w3k`, `the_feeds_memo_fills_on_every_tab_w3i`, `the_feeds_lock_holds_one_field_w3k`.
Trap: an input can lose focus mid-typing.

History and reasons: `planning/folder_notes/rs_cam_viz__ui_feeds.md`.
