use super::diagnostics::build_inspect_spans_response;
use super::simulation::{CutTraceRequest, build_cut_trace_response};
use super::*;
use rs_cam_core::compute::tool_config::ToolFact;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::session::{AddToolpathArgs, Command, RemoveToolpathArgs};
use rs_cam_core::trace::toolpath_spans::{RegionSpanRole, Span, SpanKind, SpanPayload};

// ── B7 divergence 3: the wrong-tool fallback ────────────────────────
//
// Two tools with visibly different geometry, and a toolpath pointing at
// a THIRD id that does not exist. The parent revision's lookup is
// transcribed verbatim so the defect stays executable: checking out the
// parent was not available to this wave (the working tree is shared with
// another live lane), and a transcription keeps failing if anyone
// reintroduces the fallback, which a one-off checkout would not.

fn two_tool_fixture() -> Vec<ToolConfig> {
    let mut a = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    a.name = "Ø6 flat".to_owned();
    a.diameter = 6.0;
    a.set_flute_count(ToolFact::Stated(2));
    let mut b = ToolConfig::test_default(ToolId::from_raw(2), ToolType::BallNose);
    b.name = "Ø1 ball".to_owned();
    b.diameter = 1.0;
    b.set_flute_count(ToolFact::Stated(4));
    vec![a, b]
}

/// The parent revision's lookup, transcribed from
/// `mcp_narrate_toolpath` at parent `e925aef`.
fn parent_revision_tool_lookup(tools: &[ToolConfig], tool_id: usize) -> Option<&ToolConfig> {
    tools
        .iter()
        .find(|tool| tool.id.raw() == tool_id)
        .or_else(|| tools.first())
}

/// **The exhibit.** On an unresolvable tool id the parent silently
/// returned the FIRST tool — a Ø6 2-flute end mill standing in for a Ø1
/// 4-flute ball nose. That diameter sets narration's large-arc threshold
/// and every tool-scaled hint; the flute count sits under every chipload
/// sentence; and the same `ToolConfig` builds the cutter handed to
/// `narrate_toolpath_with_context`. Nothing in the emitted text said the
/// numbers were about another tool.
#[test]
fn narration_tool_lookup_refuses_where_the_parent_took_another_tool() {
    let tools = two_tool_fixture();
    const MISSING_ID: usize = 99;

    let parent = parent_revision_tool_lookup(&tools, MISSING_ID)
        .expect("the parent revision always found *a* tool — that is the defect");
    assert_eq!(
        parent.name, "Ø6 flat",
        "the transcribed parent must reproduce the fallback, or this exhibit proves \
         nothing",
    );
    assert!(
        (parent.diameter - 1.0).abs() > 4.0 && parent.flute_count_planning() != 4,
        "the fixture must make the substitution VISIBLE — a fallback to a tool with the \
         same geometry would be harmless and would not demonstrate the defect",
    );

    assert!(
        crate::app::RsCamApp::narration_tool_for(
            &tools,
            Some(rs_cam_core::ids::ToolId::from_raw(MISSING_ID))
        )
        .is_none(),
        "the shipped lookup must refuse an unresolvable tool id rather than narrate \
         with another tool's geometry",
    );
}

/// Non-vacuity: the refusal is not a blanket one. A resolvable id still
/// returns its OWN tool, and not the first one.
#[test]
fn narration_tool_lookup_still_finds_the_toolpaths_own_tool() {
    let tools = two_tool_fixture();
    let found = crate::app::RsCamApp::narration_tool_for(
        &tools,
        Some(rs_cam_core::ids::ToolId::from_raw(2)),
    )
    .expect("tool id 2 is configured");
    assert_eq!(found.name, "Ø1 ball");
    assert!((found.diameter - 1.0).abs() < 1e-9);
}

// ══ TD3 B-2 — bounded reads (Checkpoint L) ═════════════════════════
//
// The read these sentries guard emitted a **60,517,035-byte** JSON-RPC
// line on 2026-08-08 (56,225,225 bytes of tool text) against a
// 1,588,883-sample trace — 16,245x the median MCP response in the same
// census. 94 % of it was `span_summaries`, which had no cap and no way
// to say it had been shortened. Full evidence:
// `planning/review_2026-08-08/GLV2_CRASH_CAPTURE.md`.

/// A session with `n` toolpaths, each carrying `spans_per_tp` spans and
/// one cut sample per span, plus the matching runtime results.
///
/// Returns the state and the ids the session actually assigned — the
/// ids are NOT the indices, which is the whole point of the L-5 sentry
/// below and is exactly what was measured on a real project.
fn cut_trace_fixture(
    n: usize,
    spans_per_tp: usize,
) -> (
    crate::state::AppState,
    Vec<rs_cam_core::ToolpathId>,
    rs_cam_core::stock::simulation_cut::SimulationCutTrace,
) {
    use rs_cam_core::stock::simulation_cut::{SimulationCutSample, SimulationCutTrace};
    use rs_cam_core::trace::toolpath_spans::{AnnotatedToolpath, Span, SpanId, SpanKind};

    let mut state = crate::state::AppState::default();
    let mut ids = Vec::new();
    let mut samples = Vec::new();

    for t in 0..n {
        let operation = crate::state::toolpath::OperationConfig::new_default(
            rs_cam_core::compute::catalog::OperationType::Pocket,
        );
        let op_type = operation.op_type();
        let config = rs_cam_core::session::ToolpathConfig {
            shoe: Default::default(),
            feeds_lock: Default::default(),
            // Overwritten by `add_toolpath`, which assigns a fresh id —
            // which is precisely why ids and indices diverge.
            id: rs_cam_core::ToolpathId::from_raw(0),
            name: format!("tp {t}"),
            enabled: true,
            operation,
            dressups: crate::state::toolpath::DressupConfig::for_op(op_type),
            heights: crate::state::toolpath::HeightsConfig::default(),
            tool_id: Some(rs_cam_core::ids::ToolId::from_raw(0)),
            model_id: rs_cam_core::ids::ModelId::from_raw(0),
            pre_gcode: None,
            post_gcode: None,
            boundary: crate::state::toolpath::BoundaryConfig::default(),
            boundary_inherit: true,
            stock_source: crate::state::toolpath::StockSource::default(),
            coolant: rs_cam_core::gcode::CoolantMode::Off,
            debug_options: rs_cam_core::trace::debug_trace::ToolpathDebugOptions::default(),
            feeds_provenance: rs_cam_core::feeds::FeedsProvenance::default(),
            rest_analysis: crate::state::toolpath::RestAnalysisConfig::default(),
            planner_origin: None,
        };
        let index = state
            .apply(Command::AddToolpath(AddToolpathArgs {
                setup_index: 0,
                config: Box::new(config),
            }))
            .expect("setup 0 exists on a default session")
            .created
            .expect("the AddToolpath row reports the new toolpath index");
        let id = state
            .session()
            .toolpath_config_at(index)
            .expect("just added")
            .id;
        ids.push(id);

        // One Operation span plus `spans_per_tp - 1` refit spans — the
        // shape that produced 33,195 entries for a single operation.
        let mut spans = vec![Span::new(0, spans_per_tp, SpanKind::Operation)];
        for s in 1..spans_per_tp {
            spans.push(Span::new(s, s + 1, SpanKind::GeometryRefit));
        }
        let annotated =
            AnnotatedToolpath::with_spans(rs_cam_core::toolpath::Toolpath::new(), spans);
        let mut rt = crate::state::runtime::ToolpathRuntime::new(false);
        rt.run = crate::state::runtime::ToolpathRun::Done(crate::state::toolpath::ToolpathResult {
            annotated: std::sync::Arc::new(annotated),
            stats: rs_cam_core::compute::toolpath_stats::ToolpathStats::default(),
            debug_trace: None,
            semantic_trace: None,
            debug_trace_path: None,
            drill_op: None,
            lineage: std::sync::Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
        });
        state.gui.toolpath_rt.insert(id, rt);

        // One cutting sample per span, so every span has a non-zero
        // `sample_count` and therefore earns a summary row.
        for s in 0..spans_per_tp {
            samples.push(SimulationCutSample {
                toolpath_id: id,
                move_index: s,
                sample_index: s,
                is_cutting: true,
                segment_time_s: 0.01,
                span_path: vec![SpanId(s as u32)],
                ..SimulationCutSample::test_fixture()
            });
        }
    }

    let trace = SimulationCutTrace {
        sample_step_mm: 0.1,
        samples,
        ..SimulationCutTrace::test_fixture()
    };
    (state, ids, trace)
}

fn request(
    toolpath_id: Option<usize>,
    caps: rs_cam_mcp::response::CutTraceCaps,
) -> CutTraceRequest<'static> {
    CutTraceRequest {
        toolpath_id,
        max_hotspots: None,
        max_issues: None,
        span_kind: None,
        span_id: None,
        pass_index: None,
        include_drill_samples: false,
        caps,
    }
}

/// **The exhibit.** Uncapped, the shipped builder emits every span
/// summary — that is the pre-fix behaviour, still reachable through
/// `CutTraceCaps::unbounded()` so the red state stays executable. With
/// the ruled defaults the same trace answers bounded, and says so.
#[test]
fn an_unfiltered_read_answers_bounded_instead_of_emitting_everything() {
    let (state, _ids, trace) = cut_trace_fixture(4, 300);
    let population = 4 * 300;

    // Red: the parent behaviour, reproduced rather than remembered.
    let before = build_cut_trace_response(
        &state,
        &trace,
        &request(None, rs_cam_mcp::response::CutTraceCaps::unbounded()),
    )
    .expect("no filter, nothing to refuse");
    assert_eq!(
        before["span_summaries"].as_array().map(Vec::len),
        Some(population),
        "the uncapped build must still emit the whole population, or this \
         exhibit is not showing the behaviour the wave replaced",
    );
    let before_bytes = serde_json::to_string(&before).unwrap().len();

    // Green: the shipped defaults.
    let after = build_cut_trace_response(
        &state,
        &trace,
        &request(None, rs_cam_mcp::response::CutTraceCaps::default()),
    )
    .expect("no filter, nothing to refuse");
    let after_bytes = serde_json::to_string(&after).unwrap().len();

    assert_eq!(
        after["span_summaries"].as_array().map(Vec::len),
        Some(rs_cam_mcp::response::DEFAULT_MAX_SPAN_SUMMARIES),
    );
    assert_eq!(
        after["span_summaries_total_matching"],
        serde_json::json!(population),
        "total_matching must be the PRE-CAP population — a count taken from \
         what was emitted would report a truncated array as complete",
    );
    assert_eq!(after["span_summaries_truncated"], serde_json::json!(true));
    assert_eq!(
        after["span_summaries_returned"],
        serde_json::json!(rs_cam_mcp::response::DEFAULT_MAX_SPAN_SUMMARIES),
    );
    assert!(
        after_bytes < before_bytes,
        "the bounded response must be smaller ({after_bytes} vs {before_bytes})",
    );
    assert!(
        after_bytes < rs_cam_mcp::response::MAX_RESPONSE_BYTES,
        "the bounded response must fit the 8 MiB backstop: {after_bytes} B",
    );
    assert_eq!(
        after["complete"],
        serde_json::json!(true),
        "an array shortened by its own item cap is still a COMPLETE \
         response; `complete` reports dropped sections, not truncation",
    );
    assert_eq!(after["sections_not_computed"], serde_json::json!([]));
}

/// **L-5, red-first.** Before this wave an id matching no toolpath got a
/// full skeleton with every array empty — indistinguishable from a
/// toolpath that genuinely produced no samples, and printed next to a
/// project-wide issue count that made it read as a measurement. It is
/// now refused, and the refusal names the valid ids.
#[test]
fn an_unmatched_toolpath_id_is_refused_and_names_the_valid_ids() {
    let (mut state, ids, trace) = cut_trace_fixture(3, 4);
    // Drop the first toolpath so ids and indices diverge — the measured
    // condition on the real project, where 4/5/6 were simultaneously
    // valid indices and valid ids of DIFFERENT toolpaths.
    let _ = state
        .apply(Command::RemoveToolpath(RemoveToolpathArgs { index: 0 }))
        .expect("index 0 exists");
    let live: Vec<usize> = (0..state.session().toolpath_count())
        .filter_map(|i| state.session().toolpath_config_at(i).map(|tc| tc.id.raw()))
        .collect();
    let dead = ids[0].raw();
    assert!(
        !live.contains(&dead),
        "the fixture must actually orphan an id, or it proves nothing",
    );

    // Red: the parent returned a skeleton here. Assert the *shape* of
    // what made it dangerous — a well-formed, all-zero answer.
    let refusal =
        build_cut_trace_response(&state, &trace, &request(Some(dead), Default::default()))
            .expect_err("an id matching no toolpath is a caller error, not an empty result");
    assert!(
        refusal.contains("matches no toolpath"),
        "refusal must say what went wrong: {refusal}",
    );
    assert!(
        refusal.contains("NOT the index"),
        "refusal must correct the misreading that causes this: {refusal}",
    );
    for id in &live {
        assert!(
            refusal.contains(&id.to_string()),
            "refusal must list valid id {id}: {refusal}",
        );
    }

    // Non-vacuity: a VALID id still answers, and answers with data.
    let ok = build_cut_trace_response(
        &state,
        &trace,
        &request(Some(*live.first().unwrap()), Default::default()),
    )
    .expect("a valid id must still be served");
    assert!(
        ok["span_summaries"]
            .as_array()
            .is_some_and(|a| !a.is_empty()),
        "the refusal must not have become a blanket one",
    );
}

/// A section the byte backstop cannot fit is OMITTED and NAMED, never
/// emitted as an empty array — C25's standing rule, on the real
/// response builder rather than on the primitive.
#[test]
fn a_byte_starved_response_names_what_it_could_not_serve() {
    let (state, _ids, trace) = cut_trace_fixture(2, 200);
    let caps = rs_cam_mcp::response::CutTraceCaps {
        // Small enough that the always-kept scalars and `summary`
        // consume it outright, so `span_summaries` gets nothing.
        max_response_bytes: 200,
        ..Default::default()
    };
    let out = build_cut_trace_response(&state, &trace, &request(None, caps))
        .expect("a tight budget is not a refusal — it is a smaller answer");

    assert_eq!(
        out["complete"],
        serde_json::json!(false),
        "a response that dropped a section must not claim completeness",
    );
    let dropped = out["sections_not_computed"]
        .as_array()
        .expect("always present");
    assert!(
        !dropped.is_empty(),
        "the fixture must actually starve the budget, or it proves nothing",
    );
    for key in dropped {
        let name = key.as_str().expect("section names are strings");
        assert!(
            out.get(name).is_none(),
            "`{name}` did not fit and must be ABSENT; an empty array would be \
             indistinguishable from a real empty result (C25)",
        );
    }
    // Whatever the budget cost us, span_summaries still reports its true
    // population rather than a zero.
    assert_eq!(out["span_summaries_total_matching"], serde_json::json!(400),);
    assert!(
        out["span_summaries_returned"]
            .as_u64()
            .is_some_and(|r| r < 400),
        "the byte budget must bind here",
    );
    assert_eq!(out["span_summaries_truncated"], serde_json::json!(true));
}

/// G-B: `get_cut_trace` carries the feed caps of the trace. With caps it
/// gives the count, the lowest cap and the bounded rows; with none it
/// gives a zero count, a null lowest cap and no `capped_moves` key.
#[test]
fn the_cut_trace_reports_the_capped_moves_g_b() {
    use rs_cam_core::stock::simulation_cut::CappedMove;
    let (state, ids, plain) = cut_trace_fixture(2, 3);
    let none = build_cut_trace_response(&state, &plain, &request(None, Default::default()))
        .expect("no filter, nothing to refuse");
    assert_eq!(none["capped_move_count"], serde_json::json!(0));
    assert_eq!(none["capped_min_feed_mm_min"], serde_json::Value::Null);
    assert!(
        none.get("capped_moves").is_none(),
        "no cap, no rows: {none}"
    );

    let cap = |id, move_index, feed_cap_mm_min| CappedMove {
        toolpath_id: id,
        move_index,
        feed_cap_mm_min,
    };
    let trace = rs_cam_core::stock::simulation_cut::SimulationCutTrace {
        capped_moves: vec![
            cap(ids[0], 4, 900.0),
            cap(ids[0], 5, 600.0),
            cap(ids[0], 9, 750.0),
            cap(ids[1], 2, 300.0),
        ],
        ..plain
    };
    let caps = rs_cam_mcp::response::CutTraceCaps {
        capped_moves: 2,
        ..Default::default()
    };
    let all = build_cut_trace_response(&state, &trace, &request(None, caps)).unwrap();
    assert_eq!(all["capped_move_count"], serde_json::json!(4));
    assert_eq!(all["capped_min_feed_mm_min"], serde_json::json!(300.0));
    let rows = all["capped_moves"].as_array().expect("the rows");
    assert_eq!(rows.len(), 2, "the cap binds: {all}");
    assert_eq!(rows[1]["move_index"], serde_json::json!(5));
    assert_eq!(all["capped_moves_truncated"], serde_json::json!(true));

    let one = build_cut_trace_response(
        &state,
        &trace,
        &request(Some(ids[0].raw()), Default::default()),
    )
    .unwrap();
    assert_eq!(one["capped_move_count"], serde_json::json!(3));
    assert_eq!(one["capped_min_feed_mm_min"], serde_json::json!(600.0));
}

/// Ordering is a documented contract, so a cap is reproducible: the same
/// request twice gives the same rows, and they are the leading ones.
#[test]
fn the_span_summary_cap_is_deterministic_and_documented() {
    let (state, _ids, trace) = cut_trace_fixture(3, 50);
    let caps = rs_cam_mcp::response::CutTraceCaps {
        span_summaries: 12,
        ..Default::default()
    };
    let a = build_cut_trace_response(&state, &trace, &request(None, caps)).unwrap();
    let b = build_cut_trace_response(&state, &trace, &request(None, caps)).unwrap();
    assert_eq!(
        a["span_summaries"], b["span_summaries"],
        "an unreproducible cap is not a contract",
    );
    let span_ids: Vec<u64> = a["span_summaries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["span_id"].as_u64())
        .collect();
    assert_eq!(
        span_ids,
        (0..12).collect::<Vec<u64>>(),
        "the cap must take the leading entries of the documented order: {}",
        rs_cam_mcp::response::ORDERING_SPAN_SUMMARIES,
    );
    assert_eq!(
        a["span_summaries_order"],
        serde_json::json!(rs_cam_mcp::response::ORDERING_SPAN_SUMMARIES),
        "the response must carry the order it was capped by",
    );
}

/// `inspect_spans` summary mode gets the same bound. Stated honestly:
/// this one is LATENT — B-1 measured summary mode at 685 bytes on a
/// 33,195-span operation, so nothing here fixed a measured cost.
#[test]
fn inspect_spans_summary_mode_is_capped_and_says_so() {
    use rs_cam_core::trace::toolpath_spans::{Span, SpanKind};
    let spans: Vec<Span> = (0..500)
        .map(|i| Span::new(i, i + 1, SpanKind::Operation))
        .collect();
    let out = build(&spans, None, None, None, None, Some(7));
    assert_eq!(out["top_level"].as_array().map(Vec::len), Some(7));
    assert_eq!(out["top_level_total_matching"], serde_json::json!(500));
    assert_eq!(out["top_level_returned"], serde_json::json!(7));
    assert_eq!(out["top_level_truncated"], serde_json::json!(true));
    assert_eq!(out["top_level_cap"], serde_json::json!(7));

    // Default cap, and an unbounded population under it reports clean.
    let small: Vec<Span> = (0..3)
        .map(|i| Span::new(i, i + 1, SpanKind::Operation))
        .collect();
    let out = build(&small, None, None, None, None, None);
    assert_eq!(out["top_level_truncated"], serde_json::json!(false));
    assert_eq!(
        out["top_level_cap"],
        serde_json::json!(rs_cam_mcp::response::DEFAULT_MAX_TOP_LEVEL_SPANS),
    );
}

/// Build a representative span tree:
/// - Operation 0..30
///   - DepthPass 0..15 (pass_index=0)
///     - Region 0..7 (region_id=0)
///     - Region 7..15 (region_id=1)
///   - DepthPass 15..30 (pass_index=1)
///     - Region 15..22 (region_id=2)
///     - Region 22..30 (region_id=3)
fn fixture_spans() -> Vec<Span> {
    vec![
        Span::new(0, 30, SpanKind::Operation),
        Span::new(0, 15, SpanKind::DepthPass).with_payload(SpanPayload::DepthPass {
            z_level: -2.0,
            pass_index: 0,
        }),
        Span::new(0, 7, SpanKind::Region).with_payload(SpanPayload::Region {
            region_id: 0,
            role: RegionSpanRole::GeneratorPass,
        }),
        Span::new(7, 15, SpanKind::Region).with_payload(SpanPayload::Region {
            region_id: 1,
            role: RegionSpanRole::GeneratorPass,
        }),
        Span::new(15, 30, SpanKind::DepthPass).with_payload(SpanPayload::DepthPass {
            z_level: -4.0,
            pass_index: 1,
        }),
        Span::new(15, 22, SpanKind::Region).with_payload(SpanPayload::Region {
            region_id: 2,
            role: RegionSpanRole::GeneratorPass,
        }),
        Span::new(22, 30, SpanKind::Region).with_payload(SpanPayload::Region {
            region_id: 3,
            role: RegionSpanRole::GeneratorPass,
        }),
    ]
}

fn build(
    spans: &[Span],
    kind: Option<&str>,
    parent_id: Option<u32>,
    pass_index: Option<u32>,
    region_id: Option<u32>,
    max_spans: Option<usize>,
) -> serde_json::Value {
    build_inspect_spans_response(
        rs_cam_core::ToolpathId::from_raw(42),
        0,
        "tp",
        "pocket",
        30,
        spans,
        true,
        kind,
        parent_id,
        pass_index,
        region_id,
        max_spans,
    )
    .expect("valid filter")
}

#[test]
fn default_returns_summary_with_kind_counts_and_top_level() {
    let spans = fixture_spans();
    let v = build(&spans, None, None, None, None, None);

    assert_eq!(v["span_count"], 7);
    assert_eq!(v["move_count"], 30);
    assert_eq!(v["spans_valid"], true);
    // Spans array must NOT be present in summary mode.
    assert!(v.get("spans").is_none());

    let kc = &v["kind_counts"];
    assert_eq!(kc["Operation"], 1);
    assert_eq!(kc["DepthPass"], 2);
    assert_eq!(kc["Region"], 4);

    let top_level = v["top_level"].as_array().expect("top_level array");
    // Operation + 2 DepthPass = 3 entries, no Region leaves.
    assert_eq!(top_level.len(), 3);
    let kinds: Vec<&str> = top_level
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, vec!["Operation", "DepthPass", "DepthPass"]);

    // Operation has 6 contained spans (2 DepthPass + 4 Region).
    assert_eq!(top_level[0]["child_count"], 6);
    // Each DepthPass has 2 Region children.
    assert_eq!(top_level[1]["child_count"], 2);
    assert_eq!(top_level[2]["child_count"], 2);

    assert!(v["hint"].as_str().unwrap().contains("kind"));
}

#[test]
fn kind_filter_returns_only_matching_spans() {
    let spans = fixture_spans();
    let v = build(&spans, Some("depth_pass"), None, None, None, None);

    assert_eq!(v["spans_total_matching"], 2);
    assert_eq!(v["spans_truncated"], false);
    let arr = v["spans"].as_array().expect("spans array");
    assert_eq!(arr.len(), 2);
    for s in arr {
        assert_eq!(s["kind"], "DepthPass");
    }
}

#[test]
fn parent_id_filter_narrows_to_contained_children() {
    let spans = fixture_spans();
    // parent_id=1 is the first DepthPass (covers 0..15).
    let v = build(&spans, None, Some(1), None, None, None);
    let arr = v["spans"].as_array().expect("spans array");
    // Children: Region 0..7 (id=2) and Region 7..15 (id=3). The parent
    // itself is excluded.
    let ids: Vec<u64> = arr.iter().map(|s| s["id"].as_u64().unwrap()).collect();
    assert_eq!(ids, vec![2, 3]);
}

#[test]
fn parent_id_combined_with_kind_filters_correctly() {
    let spans = fixture_spans();
    // parent_id=0 (Operation), kind=region → all 4 regions.
    let v = build(&spans, Some("region"), Some(0), None, None, None);
    assert_eq!(v["spans_total_matching"], 4);
}

#[test]
fn pass_index_filters_to_matching_depth_pass() {
    let spans = fixture_spans();
    let v = build(&spans, None, None, Some(1), None, None);
    let arr = v["spans"].as_array().expect("spans array");
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["kind"], "DepthPass");
    assert_eq!(arr[0]["start_move"], 15);
}

#[test]
fn region_id_filters_to_matching_region() {
    let spans = fixture_spans();
    let v = build(&spans, None, None, None, Some(2), None);
    let arr = v["spans"].as_array().expect("spans array");
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["start_move"], 15);
    assert_eq!(arr[0]["end_move"], 22);
}

#[test]
fn max_spans_truncates_and_reports_total() {
    let spans = fixture_spans();
    let v = build(&spans, Some("region"), None, None, None, Some(2));
    assert_eq!(v["spans_total_matching"], 4);
    assert_eq!(v["spans_truncated"], true);
    assert_eq!(v["spans_cap"], 2);
    let arr = v["spans"].as_array().expect("spans array");
    assert_eq!(arr.len(), 2);
}

#[test]
fn default_max_spans_is_50() {
    // Build 60 region spans.
    let mut spans = vec![Span::new(0, 60, SpanKind::Operation)];
    for i in 0..60 {
        spans.push(
            Span::new(i, i + 1, SpanKind::Region).with_payload(SpanPayload::Region {
                region_id: i as u32,
                role: RegionSpanRole::GeneratorPass,
            }),
        );
    }
    let v = build_inspect_spans_response(
        rs_cam_core::ToolpathId::from_raw(1),
        0,
        "tp",
        "pocket",
        60,
        &spans,
        true,
        Some("region"),
        None,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(v["spans_total_matching"], 60);
    assert_eq!(v["spans_truncated"], true);
    assert_eq!(v["spans_cap"], 50);
    assert_eq!(v["spans"].as_array().unwrap().len(), 50);
}

#[test]
fn invalid_kind_returns_error() {
    let spans = fixture_spans();
    let res = build_inspect_spans_response(
        rs_cam_core::ToolpathId::from_raw(1),
        0,
        "tp",
        "pocket",
        30,
        &spans,
        true,
        Some("garbage"),
        None,
        None,
        None,
        None,
    );
    assert!(res.is_err());
}

#[test]
fn invalid_parent_id_returns_error() {
    let spans = fixture_spans();
    let res = build_inspect_spans_response(
        rs_cam_core::ToolpathId::from_raw(1),
        0,
        "tp",
        "pocket",
        30,
        &spans,
        true,
        None,
        Some(999),
        None,
        None,
        None,
    );
    assert!(res.is_err());
}

/// `set_ui_view` takes the workspace as a wire enum (F166). Every
/// `Workspace` echo key parses as that enum and maps back to the same
/// variant, and no alias parses.
#[test]
fn workspace_keys_round_trip() {
    // `Workspace::ALL`, not a hand-written list beside it: the list this
    // used to carry was a fourth copy of the same enumeration, and it is
    // exactly that kind of copy that left Readiness out of the Workspace
    // menu (G-WSMENU).
    for ws in Workspace::ALL {
        let wire: rs_cam_mcp::server::WorkspaceParam =
            serde_json::from_value(serde_json::json!(ws.wire_key())).unwrap();
        assert_eq!(workspace_of(wire), ws);
    }
    // The "sim" alias is gone (no-legacy ruling 2026-09-16).
    for token in ["sim", "not_a_workspace"] {
        assert!(
            serde_json::from_value::<rs_cam_mcp::server::WorkspaceParam>(serde_json::json!(token))
                .is_err()
        );
    }
}

// ── By Area regions on inspect_spans ─────────────────────────────────

/// `inspect_spans` carries `area_regions`: `null` without a map, and the
/// region list (order, cell count, box, Z ranges) with one.
#[test]
fn inspect_spans_area_regions_field_is_present() {
    use rs_cam_core::adaptive3d::{AreaRegion, AreaRegionMap};
    assert_eq!(
        super::diagnostics::area_regions_json(None),
        serde_json::Value::Null
    );
    let map = AreaRegionMap {
        origin_x: 0.0,
        origin_y: 0.0,
        cell_mm: 0.5,
        rows: 2,
        cols: 2,
        labels: vec![1, 1, 0, 2],
        top_z: 10.0,
        regions: vec![
            AreaRegion {
                order: 1,
                cell_count: 2,
                bbox_xy: [-0.25, -0.25, 0.75, 0.25],
                surface_z_range: [0.0, 1.0],
                level_z_range: Some([8.0, 2.0]),
                level_count: 4,
                anchor_xy: [0.0, 0.0],
            },
            AreaRegion {
                order: 2,
                cell_count: 1,
                bbox_xy: [0.25, 0.25, 0.75, 0.75],
                surface_z_range: [0.5, 0.5],
                level_z_range: None,
                level_count: 0,
                anchor_xy: [0.5, 0.5],
            },
        ],
    };
    let v = super::diagnostics::area_regions_json(Some(&map));
    assert_eq!(v["region_count"], 2);
    assert_eq!(v["regions"][0]["order"], 1);
    assert_eq!(v["regions"][0]["cell_count"], 2);
    assert_eq!(v["regions"][0]["bbox_xy"][2], 0.75);
    assert_eq!(v["regions"][0]["level_z_range"][1], 2.0);
    assert!(v["regions"][1]["level_z_range"].is_null());
    assert!(v["note"].as_str().unwrap().contains("bbox_xy"));
}

// ── B6: basis.force_line (plan §6) ──────────────────────────────────

/// Generic hardwood: the Curti 2021 density law, with every §6 field filled.
#[test]
fn force_line_json_names_the_curti_line_for_hardwood() {
    let material = rs_cam_core::material::Material::SolidWood {
        species: rs_cam_core::material::WoodSpecies::GenericHardwood,
    };
    let line = material.force_line().expect("hardwood has a force line");
    let v = super::generation::force_line_json(&material, Some(line.at_mean_chip(0.05)));
    assert_eq!(v["form"], "curti2021_density_law_helix0_envelope");
    assert_eq!(v["source_id"], "g7_curti2021_generalized_wood_model");
    assert!((v["ks_n_per_mm2"].as_f64().unwrap() - 51.92).abs() < 0.01);
    assert!((v["f_edge_n_per_mm"].as_f64().unwrap() - 4.077).abs() < 0.001);
    assert_eq!(v["grain_factor"], 1.0);
    assert_eq!(v["chip_range_mm"], serde_json::json!([0.04, 0.10]));
    assert!((v["specific_gravity"].as_f64().unwrap() - 0.6033).abs() < 1e-4);
    assert!(v["basic_specific_gravity"].is_null());
    assert!((v["density_kg_m3"].as_f64().unwrap() - 675.7).abs() < 0.1);
    assert!(
        v["density_source"]
            .as_str()
            .unwrap()
            .starts_with("FPL Table 5-3a")
    );
    assert_eq!(v["evaluated_at"]["chip_regime"], "measured");
    assert!((v["evaluated_at"]["mean_chip_mm"].as_f64().unwrap() - 0.05).abs() < 1e-12);
    assert!(v["refused"].is_null());
    assert!(
        v["headline"]
            .as_str()
            .unwrap()
            .starts_with("Force line: Curti 2021 density law"),
        "headline {}",
        v["headline"]
    );
}

/// MDF: the Goli 2018 printed line, with no density.
#[test]
fn force_line_json_names_the_goli_line_for_mdf() {
    let material = rs_cam_core::material::Material::SheetGood {
        kind: rs_cam_core::material::SheetGoodKind::Mdf,
    };
    let line = material.force_line().expect("MDF has a force line");
    let v = super::generation::force_line_json(&material, Some(line.at_mean_chip(0.03)));
    assert_eq!(v["form"], "goli2018_mdf_affine");
    assert_eq!(v["source_id"], "g7_goli2018_round_shape_ks");
    assert_eq!(v["ks_n_per_mm2"], 31.44);
    assert_eq!(v["f_edge_n_per_mm"], 3.36);
    assert_eq!(v["chip_range_mm"], serde_json::json!([0.041, 0.091]));
    assert!(v["density_kg_m3"].is_null() && v["specific_gravity"].is_null());
    assert_eq!(v["evaluated_at"]["chip_regime"], "below_measured_range");
    assert_eq!(v["headline"], "Force line: Goli 2018 MDF, printed");
    assert!(v["refused"].is_null());
}

/// Plywood refuses: the §3 headline, every number null, `refused` named.
#[test]
fn force_line_json_refuses_plywood() {
    let material = rs_cam_core::material::Material::Plywood {
        grade: rs_cam_core::material::PlywoodGrade::BalticBirch,
    };
    let v = super::generation::force_line_json(&material, None);
    assert_eq!(v["refused"], "Plywood");
    assert_eq!(v["headline"], "No force line: plywood (ruling B6)");
    assert!(v["detail"].as_str().unwrap().contains("Goli 2023"));
    for key in [
        "source_id",
        "form",
        "ks_n_per_mm2",
        "f_edge_n_per_mm",
        "grain_factor",
        "chip_range_mm",
        "specific_gravity",
        "basic_specific_gravity",
        "density_kg_m3",
        "density_source",
        "evaluated_at",
    ] {
        assert!(
            v[key].is_null(),
            "{key} must be null on a refusal, got {}",
            v[key]
        );
    }
}

// ── U4: an MCP generate_all leaves the saved debug options alone ────

/// A backend that accepts every submission and returns nothing. The U4
/// test reads what the MCP entry writes into the session, not what a lane
/// does with a job.
pub(crate) struct U4SilentBackend;

impl crate::compute::ComputeBackend for U4SilentBackend {
    fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
        rs_cam_core::budget::MemoryRoom::UNLIMITED
    }
    fn submit_toolpath(
        &mut self,
        _request: crate::compute::ComputeRequest,
    ) -> crate::compute::ToolpathSubmitOutcome {
        crate::compute::ToolpathSubmitOutcome::Queued
    }
    fn submit_simulation(&mut self, _request: crate::compute::SimulationRequest) {}
    fn submit_collision(&mut self, _request: crate::compute::CollisionRequest) {}
    fn cancel_lane(&mut self, _lane: crate::compute::ComputeLane) {}
    fn drain_results(&mut self) -> Vec<crate::compute::ComputeMessage> {
        Vec::new()
    }
    fn lane_snapshot(&self, lane: crate::compute::ComputeLane) -> crate::compute::LaneSnapshot {
        crate::compute::LaneSnapshot::idle(lane)
    }
    fn generation_control(&self) -> crate::compute::GenerationControl {
        crate::compute::GenerationControl::detached()
    }
}

/// U4 (memory programme 2026-10-01). The MCP `generate_all` entry set
/// `debug_options.enabled = true` on every enabled toolpath, and the
/// project file saved it. An MCP call must not change a saved project
/// setting as a side effect.
#[test]
fn mcp_generate_all_leaves_the_saved_debug_options_unchanged_u4() {
    let mut controller = crate::controller::AppController::with_backend(U4SilentBackend);
    let operation = crate::state::toolpath::OperationConfig::new_default(
        rs_cam_core::compute::catalog::OperationType::Pocket,
    );
    let op_type = operation.op_type();
    let config = rs_cam_core::session::ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: rs_cam_core::ToolpathId::from_raw(0),
        name: "Pocket".to_owned(),
        enabled: true,
        operation,
        dressups: crate::state::toolpath::DressupConfig::for_op(op_type),
        heights: crate::state::toolpath::HeightsConfig::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(0)),
        model_id: rs_cam_core::ids::ModelId::from_raw(0),
        pre_gcode: None,
        post_gcode: None,
        boundary: crate::state::toolpath::BoundaryConfig::default(),
        boundary_inherit: true,
        stock_source: crate::state::toolpath::StockSource::default(),
        coolant: rs_cam_core::gcode::CoolantMode::Off,
        debug_options: rs_cam_core::trace::debug_trace::ToolpathDebugOptions::default(),
        feeds_provenance: rs_cam_core::feeds::FeedsProvenance::default(),
        rest_analysis: crate::state::toolpath::RestAnalysisConfig::default(),
        planner_origin: None,
    };
    let index = controller
        .state
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(config),
        }))
        .expect("setup 0 exists on a default session")
        .created
        .expect("the AddToolpath row reports the new toolpath index");
    // Without the tracking slot the entry refuses before the old write,
    // and the test would pass on the defect.
    controller.pending_mcp = Some(crate::mcp_bridge::PendingMcpCompute::new());

    let (tx, mut rx) = tokio::sync::oneshot::channel();
    controller.mcp_start_generate_all(false, None, tx, None);

    // Non-vacuity: the call must reach past every early refusal, which is
    // where the old write sat.
    if let Ok(reply) = rx.try_recv() {
        let payload = reply.result.unwrap_or_else(|error| error);
        for early in ["No enabled toolpaths", "already running", "not initialized"] {
            assert!(
                !payload.contains(early),
                "the call refused early ({early}), so it proves nothing: {payload}"
            );
        }
    }
    let tc = controller
        .state
        .session()
        .toolpath_config_at(index)
        .expect("the toolpath is still there");
    assert!(
        !tc.debug_options.enabled,
        "an MCP generate_all must not switch on the saved generator-trace option"
    );
}

// ── F3: get_ui_view reads the focus summary and the camera echo ─────

/// `get_ui_view` gives `selection.kind` = `Selection::wire_kind` for a
/// toolpath focus (and its index), and `camera` = the camera echo that the
/// `set_ui_view` reply carries.
#[test]
fn get_ui_view_reads_the_focus_kind_and_the_camera_echo_f3() {
    let mut state = crate::state::AppState::new();
    let operation = crate::state::toolpath::OperationConfig::new_default(
        rs_cam_core::compute::catalog::OperationType::Pocket,
    );
    let op_type = operation.op_type();
    let config = rs_cam_core::session::ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: rs_cam_core::ToolpathId::from_raw(0),
        name: "Pocket".to_owned(),
        enabled: true,
        operation,
        dressups: crate::state::toolpath::DressupConfig::for_op(op_type),
        heights: crate::state::toolpath::HeightsConfig::default(),
        tool_id: None,
        model_id: rs_cam_core::ids::ModelId::from_raw(0),
        pre_gcode: None,
        post_gcode: None,
        boundary: crate::state::toolpath::BoundaryConfig::default(),
        boundary_inherit: true,
        stock_source: crate::state::toolpath::StockSource::default(),
        coolant: rs_cam_core::gcode::CoolantMode::Off,
        debug_options: rs_cam_core::trace::debug_trace::ToolpathDebugOptions::default(),
        feeds_provenance: rs_cam_core::feeds::FeedsProvenance::default(),
        rest_analysis: crate::state::toolpath::RestAnalysisConfig::default(),
        planner_origin: None,
    };
    let index = state
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(config),
        }))
        .expect("setup 0 exists on a default session")
        .created
        .expect("the AddToolpath row reports the new toolpath index");
    let id = state
        .session()
        .toolpath_config_at(index)
        .expect("the toolpath")
        .id;
    let _ = state.set_focus(Selection::Toolpath(id));
    state.camera.preset(
        crate::render::camera::ViewPreset::Top,
        crate::state::camera::CameraWrite::Instant,
    );

    let answer: serde_json::Value =
        serde_json::from_str(&super::view::get_ui_view_json(&state)).expect("JSON");
    assert_eq!(answer["selection"]["kind"], state.focus().wire_kind());
    assert_eq!(answer["selection"]["kind"], "toolpath");
    assert_eq!(answer["selection"]["toolpath_index"], index);
    assert_eq!(answer["selection"]["workspace"], state.workspace.wire_key());
    assert_eq!(
        answer["camera"],
        super::view::camera_echo_json(&crate::state::camera::camera_echo(&state))
    );
    assert_eq!(answer["camera"]["view_preset"], "top");
    assert!(answer["camera"]["fit"].is_null());

    // Non-vacuity: a stock focus gives its own kind, not "toolpath".
    let _ = state.set_focus(Selection::Stock);
    let answer: serde_json::Value =
        serde_json::from_str(&super::view::get_ui_view_json(&state)).expect("JSON");
    assert_eq!(answer["selection"]["kind"], "stock");
    assert!(answer["selection"]["toolpath_index"].is_null());
}

// ── P29-10: the MCP rows are the session rows ─────────────────────

/// P29-10 (10d): `get_tool_load_report` `limit_rows` and
/// `get_suggest_rationale` `limit_rows` are the rows of the one door
/// (`ProjectSession::limit_rows`), and the `get_safe_envelope` reply holds
/// the envelope rows of the same door in `envelope.limit_rows`. The three
/// P29-2b `checks` keys are gone.
#[test]
fn the_mcp_rows_are_the_session_rows_p29_10() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_core/tests/fixtures/rivmap100_rough_2026-11-04_7effc804/rivmap100.toml");
    let session = rs_cam_core::session::ProjectSession::load(&fixture).expect("the fixture loads");
    let count = session.toolpath_configs().len();
    assert!(count > 0, "non-vacuity: the fixture has toolpaths");
    // The load report rows: one entry per toolpath with a verdict.
    let load = super::generation::load_report_limit_rows_json(&session, None);
    let entries = load.as_array().expect("an array");
    let mut verdict_rows = 0;
    for entry in entries {
        let id = entry["toolpath_id"].clone();
        let (index, _) = session
            .toolpath_configs()
            .iter()
            .enumerate()
            .find(|(_, tc)| serde_json::json!(tc.id) == id)
            .expect("the entry names a toolpath");
        let door = session.limit_rows(index, None).expect("the toolpath");
        assert_eq!(
            entry["rows"],
            serde_json::to_value(door.verdict()).expect("the rows serialise"),
            "the load rows of toolpath {index}"
        );
        verdict_rows += entry["rows"].as_array().map_or(0, Vec::len);
    }
    assert!(verdict_rows > 0, "non-vacuity: verdict rows");
    let mut envelope_rows = 0;
    for index in 0..count {
        let door = session.limit_rows(index, None).expect("the toolpath");
        // The RPM rows.
        let rpm = super::generation::rpm_limit_rows_json(&session, index);
        assert_eq!(
            rpm,
            serde_json::to_value(door.rpm()).expect("the rows serialise"),
            "the rpm rows of toolpath {index}"
        );
        // The envelope rows: the serialised envelope holds the door rows.
        let tc = session.toolpath_config_at(index).expect("the toolpath");
        if let Some(Ok(envelope)) = session.safe_envelope(tc) {
            let value = serde_json::to_value(&envelope).expect("the envelope serialises");
            let rows = door
                .envelope()
                .expect("a tool")
                .expect("the envelope builds");
            assert_eq!(
                value["limit_rows"],
                serde_json::to_value(&rows).expect("the rows serialise"),
                "the envelope rows of toolpath {index}"
            );
            assert!(value.get("cut_checks").is_none(), "the old key is gone");
            envelope_rows += rows.len();
        }
    }
    assert!(envelope_rows > 0, "non-vacuity: envelope rows");
}

/// P29-10 (10x): the `get_tool_load_report` rows read the trace the caller
/// passes. A small fixture (the first op of the S6 stock changes) is
/// generated and simulated; the reply rows equal the door rows on the same
/// trace, the gates judged samples, and the disabled rest op keeps its entry.
#[test]
fn the_mcp_rows_read_a_real_trace_p29_10() {
    use rs_cam_core::session::{SimulationOptions, SimulationResolution};
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_core/tests/fixtures/stock_change_cut_as_s6/project.toml");
    let mut session =
        rs_cam_core::session::ProjectSession::load(&fixture).expect("the fixture loads");
    // The second op is a rest op on the first op's stock: disable it, so
    // its entry holds its no-simulation rows (lead ruling 6).
    let _ = session
        .apply(rs_cam_core::session::Command::SetToolpathEnabled(
            rs_cam_core::session::SetToolpathEnabledArgs {
                index: 1,
                enabled: false,
            },
        ))
        .expect("disable the rest op");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let _ = session
        .generate_toolpath(0, &cancel)
        .expect("the op generates");
    session
        .run_simulation(
            &SimulationOptions {
                resolution: SimulationResolution::Fixed(0.5),
                ..SimulationOptions::default()
            },
            &cancel,
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the session simulates");
    let trace = session
        .simulation_result()
        .and_then(|s| s.cut_trace.clone());
    assert!(trace.is_some(), "non-vacuity: a trace");
    let load = super::generation::load_report_limit_rows_json(&session, trace.as_ref());
    let entries = load.as_array().expect("an array");
    assert_eq!(
        entries.len(),
        session.toolpath_configs().len(),
        "one entry per toolpath"
    );
    let mut judged = 0;
    for (index, entry) in entries.iter().enumerate() {
        let door = session
            .limit_rows(index, trace.as_ref())
            .expect("the toolpath");
        let rows = door.verdict();
        assert_eq!(
            entry["rows"],
            serde_json::to_value(&rows).expect("the rows serialise"),
            "the load rows of toolpath {index}"
        );
        judged += rows
            .iter()
            .filter(|r| r.check().population.is_some_and(|p| p.contributing > 0))
            .count();
    }
    assert!(judged > 0, "non-vacuity: rows over measured samples");
}

// ── P30-1: one feed record on every surface ───────────────────────

/// P30-1 ("print what runs"): the GUI panel input (the Passes tab and the
/// simulation inspector line), MCP `get_tool_load_report` `emitted_feeds`
/// and the export reply give the record of the one door
/// (`ProjectSession::emitted_feeds`), before and after a simulation with
/// feed modulation. The CLI twin is
/// `rs_cam_cli/tests/the_summary_prints_the_emitted_feeds_p30_1.rs`.
#[test]
fn one_feed_record_on_every_surface_p30_1() {
    use rs_cam_core::session::{SimulationOptions, SimulationResolution};
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_core/tests/fixtures/stock_change_cut_as_s6/project.toml");
    let mut session =
        rs_cam_core::session::ProjectSession::load(&fixture).expect("the fixture loads");
    let _ = session
        .apply(rs_cam_core::session::Command::SetToolpathEnabled(
            rs_cam_core::session::SetToolpathEnabledArgs {
                index: 1,
                enabled: false,
            },
        ))
        .expect("disable the rest op");
    // P32: the default switch is cap only; this test asserts a feed above
    // the stated feed from the modulation, so it states the full mode.
    let _ = session
        .apply(rs_cam_core::session::Command::SetFeedModulation(
            rs_cam_core::session::SetFeedModulationArgs {
                switch: rs_cam_core::session::FeedModulationSwitch::Full,
            },
        ))
        .expect("the full mode applies");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let _ = session
        .generate_toolpath(0, &cancel)
        .expect("the op generates");
    let gui = crate::state::runtime::GuiState::new();
    let id = session.toolpath_configs()[0].id;
    let check = |session: &rs_cam_core::session::ProjectSession, state: &str| {
        let door = session.emitted_feeds(0).expect("a record");
        let trace = session
            .simulation_result()
            .and_then(|s| s.cut_trace.clone());
        let panel = crate::ui::properties::toolpath_panel_inputs(
            id,
            session,
            &gui,
            trace.as_ref(),
            None,
            false,
        );
        assert_eq!(panel.emitted_feeds.as_ref(), Some(&door), "{state}: GUI");
        // P30-2: the GUI feeds memo builds its rows with the modulation of
        // the session constructor, the value every session door reads.
        assert_eq!(
            panel.run_modulation,
            session.run_modulation_of(0),
            "{state}: GUI modulation"
        );
        let mcp = super::generation::emitted_feeds_json(session);
        let entry = mcp
            .as_array()
            .and_then(|rows| {
                rows.iter()
                    .find(|r| r["toolpath_id"] == serde_json::json!(id))
            })
            .expect("the MCP entry");
        assert_eq!(
            entry["feeds"],
            serde_json::to_value(&door).expect("the record serialises"),
            "{state}: MCP"
        );
        assert_eq!(entry["line"], door.line(), "{state}: MCP line");
        // Operator ruling 2026-11-15 (P31 C): the warning of a feed above
        // the stated feed is the one core text on every surface.
        let warning = door.above_stated_warning();
        assert_eq!(
            entry["warning"],
            serde_json::json!(warning),
            "{state}: MCP warning"
        );
        let (colour, glyph) = crate::ui::properties::feeds_line_mark(&door);
        assert_eq!(
            (colour, glyph),
            if warning.is_some() {
                (
                    crate::ui::tokens::CAUTION,
                    crate::ui::properties::FEEDS_WARNING_PREFIX,
                )
            } else {
                (crate::ui::tokens::TEXT_MUTED, "")
            },
            "{state}: the GUI line takes the warning colour and glyph only with a warning"
        );
        let exported = session
            .export_gcode_checked(trace.as_deref())
            .expect("exports");
        let name = &session.toolpath_configs()[0].name;
        let export_details: Vec<&str> = exported
            .warnings
            .iter()
            .filter(|w| w.id == rs_cam_core::diagnostics::ids::EXPORT_FEED_ABOVE_STATED)
            .map(|w| w.detail.as_str())
            .collect();
        let expected_detail = warning
            .as_ref()
            .map(|text| format!("Toolpath '{name}': {text}"));
        assert_eq!(
            export_details,
            expected_detail
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            "{state}: the export warning"
        );
        assert_eq!(
            crate::ui::readiness::feeds_above_stated_rows(&exported.warnings).len(),
            usize::from(warning.is_some()),
            "{state}: the Readiness line counts the same rows"
        );
        assert_eq!(
            exported.gcode.lines().any(|l| l.contains("WARNING")
                && l.contains(rs_cam_core::diagnostics::ids::EXPORT_FEED_ABOVE_STATED)),
            warning.is_some(),
            "{state}: the header line"
        );
        let row = exported
            .emitted_feeds
            .iter()
            .find(|r| r.toolpath == session.toolpath_configs()[0].name)
            .expect("the export record");
        assert_eq!(row.feeds, door, "{state}: export");
        let reply = crate::io::export::export_reply_text("G-code exported".to_owned(), &exported);
        assert!(reply.contains(&door.line()), "{state}: the reply: {reply}");
        if let Some(detail) = expected_detail.as_ref() {
            assert!(reply.contains(detail), "{state}: the reply: {reply}");
        }
        door
    };
    let before = check(&session, "before");
    session
        .run_simulation(
            &SimulationOptions {
                resolution: SimulationResolution::Fixed(0.5),
                ..SimulationOptions::default()
            },
            &cancel,
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the session simulates");
    let after = check(&session, "after");
    assert_eq!(before.stage, rs_cam_core::session::FeedStage::Planned);
    assert!(
        matches!(
            after.stage,
            rs_cam_core::session::FeedStage::ModulatedCurrent { .. }
        ),
        "non-vacuity: the run modulates: {after:?}"
    );
    // P31 C non-vacuity: the modulated record warns, and its text names the
    // run. The switch off puts the planned feeds back: the record of the
    // first state on every surface again.
    let run = session.simulation_run().expect("a run");
    let text = after.above_stated_warning().expect("the record warns");
    assert!(
        text.ends_with(&format!("; feed modulation of simulation run {run}")),
        "{text}"
    );
    let effects = session
        .apply(rs_cam_core::session::Command::SetFeedModulation(
            rs_cam_core::session::SetFeedModulationArgs {
                switch: rs_cam_core::session::FeedModulationSwitch::Off,
            },
        ))
        .expect("the switch applies");
    assert_eq!(effects.modulated, std::collections::BTreeSet::from([0]));
    let off = check(&session, "switch off");
    assert_eq!(off, before, "the planned record is back");
    assert_eq!(
        session.run_modulation_of(0),
        rs_cam_core::dressup::feed_modulation::RunModulation::Off
    );
}

/// The simulation jump reads the `list_toolpaths` index: the boundary is
/// found by the toolpath's id. The boundaries hold only the simulated ops in
/// run order, so a positional lookup went to the wrong op when an earlier op
/// was disabled or reordered (2026-12-06: index 21, the first planner tier,
/// jumped to the outline profile).
#[test]
fn a_sim_jump_finds_the_toolpath_by_id_not_by_position() {
    use crate::state::simulation::ToolpathBoundary;
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_core/tests/fixtures/stock_change_cut_as_s6/project.toml");
    let session = rs_cam_core::session::ProjectSession::load(&fixture).expect("the fixture loads");
    let configs = session.toolpath_configs();
    assert!(configs.len() >= 2, "non-vacuity: two toolpaths");
    // Toolpath 0 is disabled: only toolpath 1 was simulated, at position 0.
    let only = ToolpathBoundary {
        id: configs[1].id,
        name: configs[1].name.clone(),
        tool_name: String::new(),
        start_move: 10,
        end_move: 20,
        direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
    };
    let boundaries = vec![only];
    let found = super::simulation::boundary_for_list_index(configs, &boundaries, 1)
        .expect("toolpath 1 was simulated");
    assert_eq!(found.id, configs[1].id);
    assert!(
        super::simulation::boundary_for_list_index(configs, &boundaries, 0).is_err(),
        "the disabled toolpath is not in the simulation; position 0 is another op"
    );
}

/// Row 63: the simulation calls of the MCP door on a window that does not
/// paint (a locked screen, a hidden window). `run_simulation` put its run in
/// the event queue, and only a painted frame reads that queue, so the call
/// waited without end. The jump calls answered, and the playhead stayed.
///
/// The test sends each request through the door and calls only
/// `off_frame_pump`, never `handle_events`.
#[test]
fn the_simulation_calls_answer_with_no_painted_frame() {
    use crate::app::RsCamApp;
    use crate::mcp_bridge::{McpRequest, McpRequestKind, RequestAuthor};
    use crate::ui_command::{NoArgs, SimJumpToMoveArgs, SimJumpToToolpathEndArgs, UiCommand};
    use std::time::{Duration, Instant};

    // No settings file: the test writes nothing for the operator.
    let settings = crate::io::app_settings::LoadedSettings::default();
    let ctx = egui::Context::default();
    let mut app = RsCamApp::build(&ctx, false, settings, None);
    let (door, requests) = crate::app::open_mcp_door(&mut app.controller, &ctx, &app.mcp_reads);
    app.mcp_receiver = Some(requests);

    let call = |app: &mut RsCamApp, name: &str, kind: McpRequestKind| -> serde_json::Value {
        let (response_tx, mut response_rx) = tokio::sync::oneshot::channel();
        door.tx
            .send(McpRequest {
                kind,
                response_tx,
                progress_tx: None,
                author: RequestAuthor::default(),
            })
            .expect("the door is open");
        let start = Instant::now();
        loop {
            app.off_frame_pump();
            match response_rx.try_recv() {
                Ok(response) => {
                    return match response.result {
                        Ok(text) => serde_json::from_str(&text).expect("a JSON answer"),
                        Err(error) => serde_json::json!({ "refused": error }),
                    };
                }
                Err(error) => assert_eq!(
                    error,
                    tokio::sync::oneshot::error::TryRecvError::Empty,
                    "{name}: the call lost its answer"
                ),
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "{name}: no answer without a painted frame"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let run = || McpRequestKind::RunSimulation {
        resolution: Some(0.5),
        feed_modulation: None,
    };

    // A job with no toolpath: the refusal answers the call.
    let refused = call(&mut app, "run_simulation on an empty job", run());
    let text = "No computed toolpaths to simulate";
    assert!(refused.to_string().contains(text), "{refused}");

    // A job with toolpaths: the run starts and its result answers the call.
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_core/tests/fixtures/stock_change_cut_as_s6/project.toml");
    app.controller
        .open_job_from_path(&fixture)
        .expect("the fixture loads");
    let generated = call(
        &mut app,
        "generate_all",
        McpRequestKind::GenerateAll {
            fixpoint: None,
            simulation_resolution_mm: Some(0.5),
        },
    );
    assert_eq!(generated["ok"], true, "{generated}");
    let answer = call(&mut app, "run_simulation", run());
    assert!(answer.get("refused").is_none(), "{answer}");
    assert!(answer.get("error").is_none(), "{answer}");
    let total = app.controller.state().simulation.total_moves();
    assert!(total > 2, "non-vacuity: the run holds moves: {answer}");

    // A jump moves the playhead in the same call. A jump back asks the next
    // painted frame for the stock there.
    let playhead = |app: &RsCamApp| app.controller.state().simulation.playback.current_move;
    let end = UiCommand::SimJumpToEnd(NoArgs);
    call(&mut app, "sim_jump_to_end", McpRequestKind::Ui(end));
    assert_eq!(playhead(&app), total);
    app.pending_checkpoint_load = false;
    let back = UiCommand::SimJumpToMove(SimJumpToMoveArgs { move_index: 1 });
    call(&mut app, "sim_jump_to_move", McpRequestKind::Ui(back));
    assert_eq!(playhead(&app), 1);
    assert!(app.pending_checkpoint_load, "a jump back loads the stock");
    let start = UiCommand::SimJumpToStart(NoArgs);
    call(&mut app, "sim_jump_to_start", McpRequestKind::Ui(start));
    assert_eq!(playhead(&app), 0);
    app.pending_checkpoint_load = false;
    let of_toolpath = UiCommand::SimJumpToToolpathEnd(SimJumpToToolpathEndArgs { index: 0 });
    let jumped = call(
        &mut app,
        "sim_jump_to_toolpath_end",
        McpRequestKind::Ui(of_toolpath),
    );
    assert!(playhead(&app) > 0, "{jumped}");
    assert_eq!(serde_json::json!(playhead(&app)), jumped["move_index"]);
    assert!(!app.pending_checkpoint_load, "a jump forward loads nothing");
}
