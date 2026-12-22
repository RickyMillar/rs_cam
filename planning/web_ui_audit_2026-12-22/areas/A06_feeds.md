## Summary

- Surfaces: speed rows, the recommendation card and its Limits drawer, the Charts drawer (envelope plot or bar, nomogram), spindle policy, operating point, why-hovers, suggestion pills, the vendor data window, the project feeds rollup (Readiness) and the entry preview (Linking).
- All `ui/` paths are under `crates/rs_cam_viz/src/`.
- Writes: speed rows edit a panel copy that goes back as `Command::ReplaceToolpathConfig`. Apply buttons and pills go to `Command::ApplyFeeds`. Spindle policy goes to `Command::SetPostConfig`.
- The envelope candidate point is GUI state only (`state.panels.envelope_candidates`). It writes nothing until an apply.
- Numbers: core computes the recipe, envelope, limit rows and power. The UI also computes many shown numbers itself: advance per tooth, percent of band, MRR, power percent, pre-derate target, speed-up, ae as percent of D, headroom percent, entry ramp length and turns. See `## Notes`.
- Envelope hover and drag read the `SafeEnvelope` object locally. No recompute occurs. A web client needs the speeds grid and boundary laws, or a round trip per pointer move.
- Nomogram hover is pure local arithmetic. It makes no core call.
- `cut_efficiency` and `power_at_shipped_point` run every frame with no memo (card and nomogram). The calculator, envelope, funnel dry run and card build are memoized.
- The project rollup runs `feeds_preview_for_operation` for each enabled toolpath on each Readiness frame, with no memo.
- I found no `Query` or `UiQuery` row that gives a feeds result. MCP has its own handlers (`get_safe_envelope`, `get_suggest_rationale`).
- No measured frame cost exists. F216 says "Not measured as frame time".
- Speed edits and inspector applies make one coalesced undo step only when focus leaves the toolpath [C for the mechanism, I for applies]. A rollup apply makes none [I].

## Rows

```jsonl
{"t":"surface","id":"feeds.speed_controls","name":"Speed rows (Feed, Plunge, Spindle, Ramp feed, Chipload) with padlock and chips","kind":"row","opens_from":"Inspector, Passes tab of the selected toolpath","purpose":"Edit the stored speeds","states":["locked field","caution over machine limit","chipload unknown","read-only plunge on drill"],"size":"M","src":["ui/properties/feeds_speeds.rs:357","ui/properties/toolpath_panel/tabs/passes.rs:1"]}
{"t":"surface","id":"feeds.recommendation","name":"Recommendation card (inline)","kind":"panel","opens_from":"Passes tab","purpose":"Show the suggested recipe against the current one and apply it","states":["refused","no change","extrapolated"],"size":"L","src":["ui/properties/feeds_speeds.rs:165","ui/feeds/compare.rs:536"]}
{"t":"surface","id":"feeds.limits_drawer","name":"Limits drawer","kind":"drawer","opens_from":"Recommendation card header; MCP set_ui_view card_limits","purpose":"One row per core limit check","states":["quiet","stated outside"],"size":"M","src":["ui/feeds/compare.rs:230","ui/feeds/compare.rs:447","state/panels.rs:214"]}
{"t":"surface","id":"feeds.emitted_line","name":"Emitted feeds line","kind":"row","opens_from":"Passes tab; simulation inspector","purpose":"Say what feeds the program carries","states":["per core EmittedFeeds stage"],"size":"S","src":["ui/properties/feeds_speeds.rs:250"]}
{"t":"surface","id":"feeds.envelope_plot","name":"Safe envelope plot (width x depth) or bar (one axis)","kind":"chart","opens_from":"Passes tab, Charts drawer (open by default)","purpose":"Show safe cuts and pick a candidate point","states":["no envelope (refusal)","unsourced caution","outside","candidate set"],"size":"L","src":["ui/feeds/envelope.rs:944","ui/feeds/envelope.rs:1239","ui/feeds/envelope.rs:1649"]}
{"t":"surface","id":"feeds.nomogram","name":"Feed x RPM chart (explore)","kind":"chart","opens_from":"Passes tab, Charts drawer","purpose":"Show chipload iso lines, machine walls, current, candidate and recommended points","states":["off axis","candidate"],"size":"M","src":["ui/feeds/explore.rs:276","ui/properties/feeds_speeds.rs:128"]}
{"t":"surface","id":"feeds.operating_point","name":"Operating point block","kind":"panel","opens_from":"Passes tab, after a simulation load verdict exists","purpose":"Show simulated advance per tooth, modulation result and gate verdict","states":["absent without sim","modulated","verdict role"],"size":"M","src":["ui/properties/feeds_speeds.rs:1007","ui/properties/feeds_speeds.rs:1050"]}
{"t":"surface","id":"feeds.spindle_policy","name":"Spindle policy row (Match chart / Constant chip, RPM ceiling)","kind":"row","opens_from":"Recommendation card","purpose":"Set the project spindle strategy","states":["ceiling above spindle warning"],"size":"S","src":["ui/properties/feeds_speeds.rs:1272"]}
{"t":"surface","id":"feeds.why_hovers","name":"Why / explanation hover text per card row","kind":"notice","opens_from":"Hover on card rows","purpose":"Explain basis, derates, warnings and engaged diameter","states":["warning","problem"],"size":"L","src":["ui/feeds/why.rs:122","ui/feeds/why.rs:740"]}
{"t":"surface","id":"feeds.pills","name":"Suggestion pills","kind":"row","opens_from":"Operation parameter rows on Passes","purpose":"Show the suggested value and apply one field","states":["absent when refused"],"size":"S","src":["ui/properties/pills.rs:84","ui/properties/pills.rs:161"]}
{"t":"surface","id":"feeds.vendor_window","name":"Vendor cutting data window","kind":"modal","opens_from":"Vendor data button (AppEvent::OpenVendorData); MCP set_ui_view","purpose":"List vendor observations for the tool family","states":["no tool","empty"],"size":"L","src":["ui/feeds/vendor.rs:1","controller/events/mod.rs:1060"]}
{"t":"surface","id":"feeds.project_rollup","name":"Project feeds window and Readiness row","kind":"modal","opens_from":"Readiness workspace (UiCommand::SetProjectFeedsOpen)","purpose":"Compare all enabled toolpaths and apply in bulk","states":["all at recommendation","refused row"],"size":"L","src":["ui/readiness_panel.rs:253","ui/readiness_panel.rs:337","ui/readiness_panel.rs:486"]}
{"t":"surface","id":"feeds.entry_preview","name":"Entry preview diagram","kind":"chart","opens_from":"Linking tab","purpose":"Draw the ramp or helix entry to scale","states":["absent without heights"],"size":"S","src":["ui/properties/feeds_speeds.rs:1354","ui/properties/linking_dressup.rs:951"]}
{"t":"surface","id":"feeds.notices","name":"Feeds apply notifications","kind":"notice","opens_from":"Apply refusals and batch apply","purpose":"Name each toolpath that Suggest refused","states":["info","warning","error"],"size":"S","src":["controller/events/mod.rs:1186","controller/events/mod.rs:1310"]}
{"t":"surface","id":"feeds.project_scatter","name":"Project feed-RPM scatter","kind":"chart","opens_from":"Project feeds window (checkbox Show feed-RPM scatter; on by default at open)","purpose":"Show each toolpath move from current to recommended against the machine walls","states":["empty","row without current point"],"size":"S","src":["ui/readiness_panel.rs:519","ui/readiness_panel.rs:774"]}
{"t":"act","surface":"feeds.speed_controls","label":"Drag or type Feed, Plunge, Spindle, Ramp feed (4 rows)","input":"drag","writes":"local:ToolpathEntry then Command::ReplaceToolpathConfig","undo":true,"continuous":true,"src":["ui/properties/feeds_speeds.rs:357","ui/properties/mod.rs:1325","ui/properties/panel_apply.rs:537"]}
{"t":"act","surface":"feeds.speed_controls","label":"Drag or type Chipload (writes the field that the lock releases)","input":"drag","writes":"local:ToolpathEntry then Command::ReplaceToolpathConfig","undo":true,"continuous":true,"src":["ui/properties/feeds_speeds.rs:565","ui/properties/feeds_speeds.rs:837"]}
{"t":"act","surface":"feeds.speed_controls","label":"Set padlock","input":"toggle","writes":"local:ToolpathEntry.feeds_lock then Command::ReplaceToolpathConfig","undo":"unknown","continuous":false,"src":["ui/properties/feeds_speeds.rs:605","ui/properties/mod.rs:1331"]}
{"t":"act","surface":"feeds.recommendation","label":"Apply all - changes the cut","input":"button","writes":"AppEvent::ApplyFeedsAll -> Command::ApplyFeeds(pick=Proposal)","undo":true,"continuous":false,"src":["ui/feeds/compare.rs:1486","controller/events/mod.rs:1105"]}
{"t":"act","surface":"feeds.recommendation","label":"Speeds only - holds the cut","input":"button","writes":"AppEvent::ApplyFeedsSpeeds -> Command::ApplyFeeds(pick=None)","undo":true,"continuous":false,"src":["ui/feeds/compare.rs:1486","controller/events/mod.rs:1105"]}
{"t":"act","surface":"feeds.pills","label":"Apply one suggested field","input":"button","writes":"AppEvent::ApplyFeedsPick{PickRequest::Proposal} -> Command::ApplyFeeds; the Passes tab also stamps provenance","undo":true,"continuous":false,"src":["ui/properties/pills.rs:128","controller/events/mod.rs:1105"]}
{"t":"act","surface":"feeds.envelope_plot","label":"Click or drag a candidate point (plot and bar)","input":"drag","writes":"local:state.panels.envelope_candidates","undo":false,"continuous":true,"src":["ui/feeds/envelope.rs:1239","ui/feeds/envelope.rs:1649","state/panels.rs:262"]}
{"t":"act","surface":"feeds.envelope_plot","label":"Escape clears the candidate","input":"key","writes":"local:state.panels.envelope_candidates","undo":false,"continuous":false,"src":["ui/feeds/envelope.rs:944"]}
{"t":"act","surface":"feeds.envelope_plot","label":"Use suggested / Use picked cut","input":"button","writes":"AppEvent::ApplyFeedsPick{pick} -> Command::ApplyFeeds","undo":true,"continuous":false,"src":["ui/feeds/envelope.rs:944","controller/events/mod.rs:1105"]}
{"t":"act","surface":"feeds.envelope_plot","label":"Open or close the Charts drawer","input":"toggle","writes":"local:state.panels.passes_charts_open","undo":false,"continuous":false,"src":["ui/properties/toolpath_panel/tabs/passes.rs:1","state/panels.rs:214"]}
{"t":"act","surface":"feeds.limits_drawer","label":"Open or close Limits","input":"toggle","writes":"local:state.panels.card_limits_open","undo":false,"continuous":false,"src":["ui/feeds/compare.rs:447","ui/properties/mod.rs:2030"]}
{"t":"act","surface":"feeds.recommendation","label":"Scallop-driven stepover checkbox and height in um (DropCutter)","input":"number","writes":"AppEvent::SetDropCutterScallopHeight -> Command::ReplaceToolpathConfig","undo":true,"continuous":true,"src":["ui/feeds/compare.rs:1611","controller/events/mod.rs:1240"]}
{"t":"act","surface":"feeds.spindle_policy","label":"Choose strategy and RPM ceiling","input":"choice","writes":"AppEvent::SetSpindleStrategy -> Command::SetPostConfig","undo":"unknown","continuous":false,"src":["ui/properties/feeds_speeds.rs:1272","controller/events/mod.rs:738"]}
{"t":"act","surface":"feeds.recommendation","label":"Vendor data button","input":"button","writes":"AppEvent::OpenVendorData -> local:state.vendor_data","undo":false,"continuous":false,"src":["ui/properties/feeds_speeds.rs:306","controller/events/mod.rs:1060"]}
{"t":"act","surface":"feeds.vendor_window","label":"Close","input":"button","writes":"UiCommand::CloseVendorData -> local:state.vendor_data","undo":false,"continuous":false,"src":["ui/feeds/vendor.rs:1","controller/events/mod.rs:932"]}
{"t":"act","surface":"feeds.project_rollup","label":"Open or close the rollup (open selects all enabled rows and shows scatter)","input":"button","writes":"UiCommand::SetProjectFeedsOpen -> local:state.project_feeds","undo":false,"continuous":false,"src":["controller/events/mod.rs:936","ui/readiness_panel.rs:337"]}
{"t":"act","surface":"feeds.project_rollup","label":"Tick rows and Select all (2 controls)","input":"toggle","writes":"UiCommand::ToggleFeedsProjectRow / SetFeedsProjectSelectAll -> local:state.project_feeds.selected","undo":false,"continuous":false,"src":["controller/events/mod.rs:950","ui/readiness_panel.rs:486"]}
{"t":"act","surface":"feeds.project_rollup","label":"Sort by Order, Speedup, Name","input":"choice","writes":"UiCommand::SetFeedsProjectSort -> local:state.project_feeds.sort","undo":false,"continuous":false,"src":["controller/events/mod.rs:947","ui/readiness_panel.rs:486"]}
{"t":"act","surface":"feeds.project_rollup","label":"Apply one row","input":"button","writes":"AppEvent::ApplyFeedsAll -> Command::ApplyFeeds","undo":false,"continuous":false,"src":["ui/readiness_panel.rs:486","controller/events/mod.rs:1105"]}
{"t":"act","surface":"feeds.project_rollup","label":"Apply selected / Apply all toolpaths (2 buttons)","input":"button","writes":"AppEvent::ApplyFeedsProjectSelected / ApplyFeedsProject -> one Command::ApplyFeeds per toolpath","undo":false,"continuous":false,"src":["controller/events/mod.rs:1258","controller/events/mod.rs:1310"]}
{"t":"act","surface":"feeds.project_scatter","label":"Show feed-RPM scatter","input":"toggle","writes":"UiCommand::SetFeedsProjectScatter -> local:state.project_feeds.show_scatter","undo":false,"continuous":false,"src":["ui/readiness_panel.rs:521","controller/events/mod.rs:953"]}
{"t":"read","surface":"feeds.speed_controls","data":"Stored speeds, lock, param ranges, machine feed cap and RPM limit rows","source":"ToolpathEntry; core param_range_for_type; machine.op_steady_feed; entry.feeds_memo rpm rows","type":"ToolpathEntry, FeedsLock, Vec<CheckRow>","bulk":"small","when":"frame","query":null,"src":["ui/properties/feeds_speeds.rs:357","ui/properties/feeds_speeds.rs:669","ui/properties/feeds_speeds.rs:736"]}
{"t":"read","surface":"feeds.recommendation","data":"Preview, envelope, RPM rows, pill previews, refusal","source":"FeedsMemo::refresh (feeds_preview_for_operation, SafeEnvelope::for_cut, feeds_result_for_operation + dry_run)","type":"FeedsPreview, Option<SafeEnvelope>, Vec<CheckRow>","bulk":"list","when":"change","query":null,"src":["state/runtime.rs:469","ui/properties/feeds_speeds.rs:32"]}
{"t":"read","surface":"feeds.recommendation","data":"Card: suggest warnings and field apply previews","source":"compare::build_card (suggest_for_operation, preview_field_applies) via FeedsMemo::card","type":"card struct","bulk":"small","when":"change","query":null,"src":["ui/feeds/compare.rs:124","ui/properties/feeds_speeds.rs:89"]}
{"t":"read","surface":"feeds.recommendation","data":"Cut efficiency, power and force for the current and suggested cuts (2 each)","source":"core cut_efficiency; feeds::power_at_shipped_point; force_at_shipped_point; material.force_line","type":"efficiency and PowerReading values","bulk":"small","when":"frame","query":null,"src":["ui/feeds/compare.rs:536","ui/feeds/compare.rs:1266"]}
{"t":"read","surface":"feeds.nomogram","data":"Recommended point, machine walls, current values, cut efficiency","source":"FeedsPreview::explain/recommended; current_values_for_operation; core cut_efficiency (each frame)","type":"FeedsExplain, CurrentValues","bulk":"small","when":"frame","query":null,"src":["ui/feeds/explore.rs:125","ui/feeds/explore.rs:276"]}
{"t":"read","surface":"feeds.envelope_plot","data":"Axes, boundary laws, speeds grid (ENVELOPE_GRID_N=8), proposal, limit rows, marks, notes","source":"SafeEnvelope from FeedsMemo; ap_ceiling_at, depth_floor_at_width, ae_curve_at, placement_of, speeds_at","type":"SafeEnvelope","bulk":"list","when":"frame","query":null,"src":["ui/feeds/envelope.rs:696","ui/feeds/envelope.rs:1547","state/runtime.rs:469"]}
{"t":"read","surface":"feeds.operating_point","data":"Feed explanation, modulation summary, chipload verdict","source":"the toolpath load_verdict from the simulation","type":"load verdict","bulk":"small","when":"frame","query":null,"src":["ui/properties/feeds_speeds.rs:1007","ui/properties/feeds_speeds.rs:1183"]}
{"t":"read","surface":"feeds.vendor_window","data":"Vendor observations filtered by tool family","source":"rs_cam_core::feeds::embedded_vendor_lut().observations","type":"slice of observations","bulk":"bulk","when":"frame","query":null,"src":["ui/feeds/vendor.rs:43"]}
{"t":"read","surface":"feeds.project_rollup","data":"Per enabled toolpath: current values and preview","source":"read_current_values + compute_preview (feeds_preview_for_operation), no memo","type":"Vec<ProjectFeedsRow>","bulk":"list","when":"frame","query":null,"src":["ui/readiness_panel.rs:98","ui/readiness_panel.rs:465","ui/feeds/compare.rs:95"]}
{"t":"rule","surface":"feeds.speed_controls","rule":"UI ranges: feed fallback 1..50000, plunge 1..10000, ramp fallback 1..50000, spindle 1000..60000, with fixed drag speeds.","owner":"viz_ui","kind":"validation","sentry":null,"src":["ui/properties/feeds_speeds.rs:357","ui/properties/feeds_speeds.rs:558"]}
{"t":"rule","surface":"feeds.speed_controls","rule":"Core lock.resolve solves the edit; the UI clamps and rounds RPM, and with no flute count writes only the edited field.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/properties/feeds_speeds.rs:565"]}
{"t":"rule","surface":"feeds.speed_controls","rule":"A feed above the machine cutting ceiling or an RPM outside rpm_range shows Caution with UI reason text.","owner":"viz_ui","kind":"validation","sentry":null,"src":["ui/properties/feeds_speeds.rs:648","ui/properties/feeds_speeds.rs:773"]}
{"t":"rule","surface":"feeds.speed_controls","rule":"A z-only drill shows Plunge as a read-only mirror of Feed.","owner":"viz_ui","kind":"view","sentry":null,"src":["ui/properties/feeds_speeds.rs:357"]}
{"t":"rule","surface":"feeds.recommendation","rule":"The memo key is the operation, tool, material, machine, spindle strategy, slots, dressups and modulation (Debug text for several).","owner":"viz_state","kind":"freshness","sentry":"the_panel_feeds_run_once_per_input_f216","src":["state/runtime.rs:469"]}
{"t":"rule","surface":"feeds.recommendation","rule":"The UI builds the card cache key from Debug text; it omits modulation, which the memo key has.","owner":"viz_ui","kind":"freshness","sentry":null,"src":["ui/properties/feeds_speeds.rs:89"]}
{"t":"rule","surface":"feeds.recommendation","rule":"The panel fills the memo once per frame on every tab, for the selected toolpath only, and copies it back to the runtime.","owner":"viz_ui","kind":"order","sentry":"the_panel_feeds_run_once_per_input_f216","src":["ui/properties/feeds_speeds.rs:32","ui/properties/mod.rs:426","ui/properties/mod.rs:1373"]}
{"t":"rule","surface":"feeds.recommendation","rule":"The UI forms the applied cut by writing previews on an operation clone and computes MRR = ap*ae*feed.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/feeds/shared.rs:187","ui/feeds/compare.rs:701"]}
{"t":"rule","surface":"feeds.recommendation","rule":"A row is changed when its two formatted strings differ; apply buttons are enabled only if a row changes.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/feeds/compare.rs:536"]}
{"t":"rule","surface":"feeds.recommendation","rule":"The UI computes power utilisation, headroom percent (with past-bound and >99 % wording), percents and um, and sets the colour thresholds.","owner":"viz_ui","kind":"format","sentry":null,"src":["ui/feeds/compare.rs:1012","ui/feeds/compare.rs:1266","ui/feeds/compare.rs:1553"]}
{"t":"rule","surface":"feeds.recommendation","rule":"The UI maps each ChipVerdict to words and a role; Caution and Danger count as a problem.","owner":"viz_ui","kind":"view","sentry":null,"src":["ui/feeds/compare.rs:880"]}
{"t":"rule","surface":"feeds.limits_drawer","rule":"The UI picks the face row (minimum rank_cmp among stated exceeding rows), counts rows and groups them by cut.","owner":"viz_ui","kind":"order","sentry":"no_surface_matches_a_limit_p29_10","src":["ui/feeds/compare.rs:230"]}
{"t":"rule","surface":"feeds.recommendation","rule":"A refused recipe shows 'Feeds unavailable' or 'Cannot apply - Suggest refuses this recipe' and gives no apply.","owner":"viz_ui","kind":"refusal","sentry":null,"src":["ui/properties/feeds_speeds.rs:165","ui/feeds/compare.rs:1450"]}
{"t":"rule","surface":"feeds.recommendation","rule":"Scallop control: default 0.010 mm, range 1..500 um, stored value floored at 0.0001 mm.","owner":"viz_ui","kind":"default","sentry":null,"src":["ui/feeds/compare.rs:1611"]}
{"t":"rule","surface":"feeds.why_hovers","rule":"The UI computes effective advance, derate percent, lift, held advance as percent of band maximum, with its own tolerances.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/feeds/why.rs:330"]}
{"t":"rule","surface":"feeds.why_hovers","rule":"The UI owns the warning text for FeedsWarning variants, decides Problem or Detail, and decides which SuggestWarning shows.","owner":"viz_ui","kind":"refusal","sentry":null,"src":["ui/feeds/why.rs:740","ui/feeds/why.rs:1003","ui/feeds/why.rs:1055"]}
{"t":"rule","surface":"feeds.why_hovers","rule":"The UI routes rationale entries to rows by keywords in the headline text.","owner":"viz_ui","kind":"view","sentry":null,"src":["ui/feeds/why.rs:85","ui/feeds/why.rs:446"]}
{"t":"rule","surface":"feeds.why_hovers","rule":"Engaged diameter is a Problem when it reaches the maximum cut diameter or differs from the tip by more than 50 %.","owner":"viz_ui","kind":"validation","sentry":null,"src":["ui/feeds/why.rs:514","ui/feeds/shared.rs:351"]}
{"t":"rule","surface":"feeds.operating_point","rule":"The UI takes the most frequent binding constraint from the modulation distribution and labels it with its own text.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/properties/feeds_speeds.rs:1183"]}
{"t":"rule","surface":"feeds.nomogram","rule":"The UI sets axes (spindle max x1.15, max feed x1.05), computes iso lines, the pre-derate target and every chipload as feed/(rpm*flutes).","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/feeds/explore.rs:276","ui/feeds/explore.rs:762","ui/feeds/explore.rs:815"]}
{"t":"rule","surface":"feeds.nomogram","rule":"Hover notes (past spindle cap, past feed cap, below spindle min) and the Recommended hit ring are UI rules.","owner":"viz_ui","kind":"validation","sentry":null,"src":["ui/feeds/explore.rs:815"]}
{"t":"rule","surface":"feeds.envelope_plot","rule":"The UI picks the binding limit (minimum margin over non-frame limits), view ranges, hidden edges and the nearest point for an unsourced note.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/feeds/envelope.rs:442","ui/feeds/envelope.rs:696","ui/feeds/envelope.rs:861"]}
{"t":"rule","surface":"feeds.envelope_plot","rule":"The UI builds the safe region from 64 columns of core ceilings, and on the bar marks crossed by value > limit.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/feeds/envelope.rs:1547","ui/feeds/envelope.rs:1649"]}
{"t":"rule","surface":"feeds.envelope_plot","rule":"A candidate point writes nothing; only the apply button writes, and apply clears the candidate.","owner":"viz_state","kind":"order","sentry":null,"src":["state/panels.rs:262","controller/events/mod.rs:1105"]}
{"t":"rule","surface":"feeds.pills","rule":"A pill shows the funnel preview value, else the rounded calculator value.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/properties/pills.rs:48"]}
{"t":"rule","surface":"feeds.notices","rule":"A batch apply skips each refused toolpath and names it with the reason.","owner":"viz_controller","kind":"refusal","sentry":null,"src":["controller/events/mod.rs:1310"]}
{"t":"rule","surface":"feeds.speed_controls","rule":"The undo snapshot covers operation, dressups, boundary and provenance, and becomes one step when focus leaves the toolpath.","owner":"viz_ui","kind":"undo","sentry":null,"src":["ui/properties/mod.rs:1944","ui/properties/panel_apply.rs:537"]}
{"t":"rule","surface":"feeds.vendor_window","rule":"The UI maps ToolType to the vendor tool family and highlights rows with diameter within 0.1 mm of the tool.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/feeds/vendor.rs:43"]}
{"t":"rule","surface":"feeds.project_rollup","rule":"The UI computes speed-up (recommended/current), project speed-up from inverse feeds, the 1.05 threshold and the sort order.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/feeds/shared.rs:379","ui/readiness_panel.rs:486","ui/readiness_panel.rs:751"]}
{"t":"rule","surface":"feeds.project_rollup","rule":"Opening the rollup ticks every enabled toolpath and turns the scatter on.","owner":"viz_controller","kind":"default","sentry":null,"src":["controller/events/mod.rs:936"]}
{"t":"rule","surface":"feeds.project_scatter","rule":"The UI sets axes (max RPM x1.1, max feed x1.05), takes the machine envelope from the first row and draws an egui_plot with no drag or zoom.","owner":"viz_ui","kind":"view","sentry":null,"src":["ui/readiness_panel.rs:774"]}
{"t":"rule","surface":"feeds.entry_preview","rule":"The UI computes ramp run = drop/tan(angle), helix turns = drop/pitch and the Z margins.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/properties/feeds_speeds.rs:1354"]}
{"t":"hard","surface":"feeds.envelope_plot","what":"Pointer move and drag do hit tests and readouts on the live SafeEnvelope","why":"The client must hold the envelope and copy core lookups, or call the server on each pointer move","src":["ui/feeds/envelope.rs:822","ui/feeds/envelope.rs:1239"]}
{"t":"hard","surface":"feeds.recommendation","what":"cut_efficiency and power run on each frame","why":"A web client needs them in the response; the nomogram also draws from them","src":["ui/feeds/compare.rs:536","ui/feeds/explore.rs:125"]}
{"t":"hard","surface":"feeds.speed_controls","what":"A drag edits continuously and each change moves the memo key","why":"Each step would be a round trip with a calculator, envelope and dry run","src":["ui/properties/feeds_speeds.rs:357","state/runtime.rs:469"]}
{"t":"hard","surface":"feeds.project_rollup","what":"One preview per enabled toolpath per frame","why":"Cost grows with the toolpath count; no memo exists","src":["ui/readiness_panel.rs:465"]}
{"t":"hard","surface":"feeds.vendor_window","what":"Virtualized table over the embedded vendor LUT","why":"Bulk list; the client needs paging or a full transfer","src":["ui/feeds/vendor.rs:43"]}
```

## Notes

### Numbers: who computes them
Core computes and the UI prints: the recipe (feed, plunge, RPM, ramp feed, DOC, WOC), envelope ceilings, floors, grid and proposal, limit rows, emitted feeds text, efficiency, power and force.

UI arithmetic beyond unit format (under `ui/`):
- `feeds/shared.rs`: chipload feed/(rpm x flutes), 0.0 when missing (135); two scales multiplied (29); MRR ap x ae x feed (257, also `compare.rs:701`); rounded RPM (264); speed-up (379).
- `feeds/compare.rs`: power percent (1266, 1355); headroom, efficiency percents, um (1012, 1028, 1553).
- `feeds/why.rs:330`: advance, derate percent, lift, held percent.
- `feeds/explore.rs`: target, iso lines, suggested advance, hover chipload (276, 762, 777, 815).
- `feeds/envelope.rs:822`: ae as share of D.
- `properties/feeds_speeds.rs`: percent of band, modulation percents (1099, 1183); ramp run and turns (1354).
- `readiness_panel.rs:751`: project speed-up.

GUI and MCP parity [I]: MCP serializes core results. I did not find the GUI-side derived numbers above in the two MCP tool descriptions that I read. I did not compare the MCP handlers field by field. I did not check the CLI.

### Memo and cost
- `FeedsMemo` lives on `ToolpathRuntime` and `ToolpathEntry` (`state/runtime.rs:469-607`). It counts builds. The panel copies it in and out each frame.
- Invalidation: the key moves. There is no explicit clear. The vendor LUT is static and is not in the key.
- F216 in `planning/tech_debt_2026-10-19/REVIEW.md:2334` named the per-frame calculator. Commit 4609f9ac added the memo (`REVIEW.md:2708`). That line says the card still ran three calculations per frame. The code now memoizes the card [C].
- No campaign file gives a frame time in ms.

### Hover and drag: core calls
- Envelope plot and bar: hover and drag call only lookups on `SafeEnvelope` (`placement_of`, `speeds_at`, `margin`). They do not build an envelope.
- Nomogram: hover only (`Sense::hover`), no zoom or pan, no core call for the reading. `cut_efficiency` runs each frame with or without hover.
- Card rows and pills: hover builds strings from the memoized result (`proposal_writes`, `row_explanation`).
- Speed drag: each value change moves the memo key, so the next frame rebuilds.

### Chart data and interaction
| Chart | Data in | Interaction | Hit test |
|---|---|---|---|
| Envelope plot | `SafeEnvelope`, candidate | hover, click, drag, Esc | 8 px near segment, 6 px planned mark, dot outside region |
| Envelope bar | same, one axis | hover, click, drag | along the bar |
| Nomogram | preview explain, current, candidate | hover | ring radius plus clearance on Recommended |
| Project scatter | current and recommended per row | none (drag, zoom, scroll off) | none of its own |
| Entry preview | dressup config, heights | hover sense only | none |

### Other facts
- `ApplyFeeds` is one core funnel for GUI and MCP (`controller/events/mod.rs:1167`, `app/mcp.rs:463`). A refusal returns text; a no-op stales nothing.
- `apply_feeds_through_funnel` calls `mark_edited` also for a no-op (`controller/events/mod.rs:1141`).
- `AppEvent::ApplyFeedsExplore` has no emitter in `src`. Only `tests/apply_contract_a3.rs:918,970` sends it.
- The speed rows also go through the per-frame `ReplaceToolpathConfig` write of the inspector (F217); it now returns early when the config does not change (`ui/properties/mod.rs:1325`).
- The doc on `project_rows` says the maths runs once per frame. It runs on each Readiness frame, also with the window closed (`ui/readiness_panel.rs:98`) [C].

## Not covered

- `ui/feeds/explore_tests.rs`: tests only; not read.
- `ui/properties/feeds_speeds.rs:1590-1856`: tests; seen only by `rg`.
- `ui/properties/pills.rs:230-675`: end of the pill impl and tests; only item names seen by `rg`.
- `ui/readiness_panel.rs`: not in the area file list; I read only the feeds rollup parts.
- `state/runtime.rs`, `state/panels.rs`, `controller/events/undo.rs`: read only the feeds parts.
- `app/mcp*.rs`, `mcp_server.rs`: not in the area; only located the feeds handlers.
- Core `feeds/` internals: not read, except what the UI calls by name.
