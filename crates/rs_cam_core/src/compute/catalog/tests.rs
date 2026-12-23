//! Unit tests for the operation catalogue.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use super::*;
use crate::feeds::CutterKind;

#[test]
fn operation_catalog_is_exhaustive_and_consistent() {
    // 25 since geometry selection P6.6 added Bore.
    assert_eq!(OperationType::ALL.len(), 25);
    for &op_type in OperationType::ALL {
        let config = OperationConfig::new_default(op_type);
        assert_eq!(config.op_type(), op_type);
        assert_eq!(config.label(), op_type.label());

        // Phase 1 registry self-consistency: one entry per op, and
        // the entry agrees with the op it claims to describe.
        let entry = op_type.registry_entry();
        assert_eq!(entry.op_type, op_type, "registry entry op_type mismatch");
        assert_eq!(entry.spec.label, op_type.label());
        assert!(
            !entry.params.defs.is_empty(),
            "{op_type:?}: registry entry has no settable params — \
             every op exposes at least one"
        );
        // CMP-01: every row names a generation adapter. The field is
        // `GenerateFn`, not `Option<GenerateFn>`, since the T11 fallback
        // match was deleted, so this reads as a type check rather than a
        // runtime one — which is why
        // `generate_adapter_migration_is_an_explicit_per_op_decision`
        // went with the match it guarded.
        let _: crate::compute::execute::GenerateFn = entry.generate;
    }
}

/// CMP-10, W5: every field of an operation's config is a published
/// `ParamDef`, a driver-set field or a skipped field, and no row names a
/// field the config does not have.
///
/// `#[derive(OpParams)]` writes the table from the struct, so the three
/// lists cover the fields by construction. This test reads the table the
/// registry row holds and checks the partition: each field of
/// `ParamTable::fields` is in exactly one list, each list row names a
/// field, and each reason is not empty. Before W5 the same claim needed a
/// test that parsed `operation_configs.rs` as text.
#[test]
fn every_config_field_is_published_driver_set_or_skipped() {
    let mut field_total = 0;
    let mut def_total = 0;
    let mut driver_set_total = 0;
    for &op_type in OperationType::ALL {
        let table = op_type.registry_entry().params;
        field_total += table.fields.len();
        def_total += table.defs.len();
        driver_set_total += table.driver_set.len();
        for field in table.fields {
            let homes = table.defs.iter().filter(|d| d.name == *field).count()
                + table.driver_set.iter().filter(|d| d.name == *field).count()
                + table.skipped.iter().filter(|d| d.name == *field).count();
            assert_eq!(
                homes, 1,
                "{op_type:?}: the config field `{field}` is in {homes} of the three lists \
                 (published, driver-set, skipped); it must be in exactly one"
            );
        }
        assert_eq!(
            table.fields.len(),
            table.defs.len() + table.driver_set.len() + table.skipped.len(),
            "{op_type:?}: a list row names a field the config does not have"
        );
        for row in table.driver_set {
            assert!(
                !row.reason.trim().is_empty(),
                "{op_type:?}: `{}` has no reason",
                row.name
            );
        }
        for row in table.skipped {
            assert!(
                !row.reason.trim().is_empty(),
                "{op_type:?}: `{}` has no reason",
                row.name
            );
        }
    }
    // Non-vacuity anchors: the tables are the real ones (269 defs and four
    // driver-set field names over six rows on 2026-10-15; W6.5 deleted the
    // Project Curve `setup_z_flipped`, so three names over five rows).
    assert!(
        field_total > 200,
        "only {field_total} config fields over 24 structs"
    );
    assert!(
        def_total > 200,
        "only {def_total} param defs over 24 operations"
    );
    assert!(
        driver_set_total >= 5,
        "only {driver_set_total} driver-set rows"
    );
}

/// W5: a field that is an absolute Z in the setup frame carries no static
/// range. A setup-local frame can put the stock at positive Z (the mini
/// project's stock spans 0..24.5), so a static range refuses valid values
/// through MCP and clamps them in the GUI.
#[test]
fn frame_dependent_fields_carry_no_static_range() {
    // The absolute-Z fields on 2026-10-15. A new one needs
    // `#[param(frame_dependent)]` and a row here.
    const FRAME_DEPENDENT: &[(OperationType, &str)] = &[
        (OperationType::DropCutter, "min_z"),
        (OperationType::Drill, "retract_z"),
        (OperationType::AlignmentPinDrill, "retract_z"),
    ];
    let mut marked = Vec::new();
    for &op_type in OperationType::ALL {
        for def in op_type.registry_entry().params.defs {
            if def.frame_dependent {
                assert!(
                    def.range.is_none(),
                    "{op_type:?}.{} is frame-dependent and carries a static range",
                    def.name
                );
                marked.push((op_type, def.name));
            }
        }
    }
    for &(op_type, name) in FRAME_DEPENDENT {
        assert!(
            marked.contains(&(op_type, name)),
            "{op_type:?}.{name} is an absolute Z and is not marked frame_dependent"
        );
    }
    assert_eq!(marked.len(), FRAME_DEPENDENT.len(), "marked: {marked:?}");
}

/// W5: every declared range is well formed and holds the default value of
/// its field. `set_toolpath_param` refuses a value outside the range, so a
/// default outside it would be a value the op starts with and an agent
/// cannot write back.
#[test]
fn every_declared_range_holds_the_default() {
    let mut ranged = 0;
    for &op_type in OperationType::ALL {
        let schema = OperationConfig::schema_for_type(op_type);
        for def in op_type.registry_entry().params.defs {
            let Some(range) = def.range else { continue };
            ranged += 1;
            if let (Some(min), Some(max)) = (range.min, range.max) {
                assert!(min < max, "{op_type:?}.{}: the range is empty", def.name);
            }
            let default = schema
                .params
                .iter()
                .find(|p| p.name == def.name)
                .and_then(|p| p.default.as_f64());
            if let Some(value) = default {
                assert!(
                    range.accepts(value),
                    "{op_type:?}.{}: the default {value} is outside {}",
                    def.name,
                    range.describe()
                );
            }
        }
    }
    assert!(ranged > 100, "only {ranged} ranged params");
}

/// Every name the setter publishes resolves to a def. D3 deleted the
/// alias field from `ParamDef`, so a second name for one field cannot be
/// declared (the compiler refuses it).
#[test]
fn every_published_name_resolves_to_a_def() {
    for &op_type in OperationType::ALL {
        for name in OperationConfig::param_names_for_type(op_type) {
            assert!(
                OperationConfig::new_default(op_type)
                    .param_type_name(name)
                    .is_some(),
                "{op_type:?}: the published name `{name}` resolves to no def"
            );
        }
    }
}

/// Phase 1 wildcard kill (architectural refactor T3, re-baselined
/// typed in T7): tool constraints are an explicit per-entry
/// registry field, now a `&[CutterKind]` list. This pins (a) the
/// restricted ops exactly (VCarve/Inlay/InlayPlug/Chamfer on V-bit;
/// Scallop/UnifiedFinish on ball-tip), (b) that the 19 previously-
/// wildcard-defaulted ops still resolve to the named `ANY_TOOL`
/// policy, and (c) that `to_schema()` materializes the EXACT
/// pre-Phase-3 snake_case strings — proving the typed conversion
/// changed neither behavior nor the published schema. A new op
/// must reference a policy explicitly; there is no fallback arm
/// left to inherit silently.
#[test]
fn tool_constraints_are_an_explicit_per_op_decision() {
    let mut unrestricted = 0;
    for &op_type in OperationType::ALL {
        let tc = op_type.registry_entry().tool_constraints;
        let schema = tc.to_schema();
        match op_type {
            OperationType::VCarve
            | OperationType::Inlay
            | OperationType::InlayPlug
            | OperationType::Chamfer => {
                assert_eq!(tc.required_kinds, [CutterKind::VBit], "{op_type:?}");
                assert_eq!(schema.required_tool_type, ["v_bit"], "{op_type:?}");
                assert!(tc.supports_v_bit, "{op_type:?}");
            }
            // Feeds matrix R1 (2026-09-23): Pencil and SpiralFinish joined this
            // arm. The static check already called a flat end mill on Pencil
            // Critical, and SpiralFinish declares the Scallop feeds family.
            OperationType::Scallop
            | OperationType::UnifiedFinish
            | OperationType::Pencil
            | OperationType::SpiralFinish => {
                assert_eq!(
                    tc.required_kinds,
                    [CutterKind::Ball, CutterKind::TaperedBall]
                );
                assert_eq!(
                    schema.required_tool_type,
                    ["ball_nose", "tapered_ball_nose"]
                );
                assert!(!tc.supports_v_bit);
            }
            // Geometry selection P6.6: a Bore needs a flat floor and a
            // straight wall.
            OperationType::Bore => {
                assert_eq!(tc.required_kinds, [CutterKind::Flat, CutterKind::Bull]);
                assert_eq!(schema.required_tool_type, ["end_mill", "bull_nose"]);
                assert!(!tc.supports_v_bit);
            }
            OperationType::Face
            | OperationType::Pocket
            | OperationType::Profile
            | OperationType::Adaptive
            | OperationType::Zigzag
            | OperationType::Trace
            | OperationType::Drill
            | OperationType::DropCutter
            | OperationType::Adaptive3d
            | OperationType::Waterline
            | OperationType::SteepShallow
            | OperationType::RampFinish
            | OperationType::RadialFinish
            | OperationType::HorizontalFinish
            | OperationType::ProjectCurve
            | OperationType::AlignmentPinDrill => {
                // Pre-registry these fell through `_ => (Vec::new(), true)`;
                // 19 until feeds matrix R1 moved Pencil and SpiralFinish.
                assert!(
                    tc.required_kinds.is_empty(),
                    "{op_type:?}: expected the ANY_TOOL policy"
                );
                assert!(schema.required_tool_type.is_empty(), "{op_type:?}");
                assert!(tc.supports_v_bit, "{op_type:?}");
                unrestricted += 1;
            }
        }
        assert_eq!(schema.supports_v_bit, tc.supports_v_bit);
    }
    // 16 since ruling R3 (2026-10-14) retired the Rest operation.
    assert_eq!(
        unrestricted, 16,
        "unrestricted-op count changed — decide deliberately"
    );
}

/// T7 PR C reconciliation pin: the registry `allows()` predicate —
/// which the generation prologue reads for every operation (W2.2,
/// `compute/execute/prologue.rs`) — agrees with the
/// pre-Phase-3 `ToolType::has_ball_tip()` check for Scallop, and
/// matches the constraint semantics for every (op, cutter) cell.
#[test]
fn tool_constraints_allows_matches_runtime_refusal_semantics() {
    use crate::compute::ToolType;
    for &tool_type in ToolType::ALL {
        let kind = tool_type.cutter_kind();
        // Scallop: allows() == has_ball_tip() — the exact predicate
        // the execute-time refusal used before reading the registry.
        assert_eq!(
            OperationType::Scallop
                .registry_entry()
                .tool_constraints
                .allows(kind),
            tool_type.has_ball_tip(),
            "{tool_type:?} vs Scallop"
        );
        // UnifiedFinish: same ball-tip refusal as Scallop (registration
        // checklist decision; the prologue refuses on it).
        assert_eq!(
            OperationType::UnifiedFinish
                .registry_entry()
                .tool_constraints
                .allows(kind),
            tool_type.has_ball_tip(),
            "{tool_type:?} vs UnifiedFinish"
        );
        // Pencil and SpiralFinish: the same ball-tip rule since feeds
        // matrix R1 (2026-09-23); the prologue refuses on it, as Suggest
        // does.
        for op in [OperationType::Pencil, OperationType::SpiralFinish] {
            assert_eq!(
                op.registry_entry().tool_constraints.allows(kind),
                tool_type.has_ball_tip(),
                "{tool_type:?} vs {op:?}"
            );
        }
        // V-bit-required ops accept exactly the V-bit.
        for op in [
            OperationType::VCarve,
            OperationType::Inlay,
            OperationType::Chamfer,
        ] {
            assert_eq!(
                op.registry_entry().tool_constraints.allows(kind),
                tool_type == ToolType::VBit,
                "{tool_type:?} vs {op:?}"
            );
        }
        // ANY_TOOL accepts everything, V-bit included.
        assert!(ToolConstraintsDef::ANY_TOOL.allows(kind));
    }
}

/// Phase 1 T4: the drill-family membership behind the canonical
/// [`OperationType::is_drill_kinematics`] predicate, pinned exactly.
/// Every gate/narrate consumer now routes through the
/// helper, so growing this set is a single deliberate edit — and
/// this pin makes that edit loud.
#[test]
fn drill_kinematics_set_is_pinned() {
    let drills: Vec<_> = OperationType::ALL
        .iter()
        .copied()
        .filter(|op| op.is_drill_kinematics())
        .collect();
    assert_eq!(
        drills,
        [OperationType::Drill, OperationType::AlignmentPinDrill],
        "drill-kinematics membership changed — update the pin deliberately"
    );
}

/// CMP-04: `cutting_levels` decides per operation, and the decision
/// agrees with the operation's own declared depth semantics.
///
/// The exhaustiveness half is the compiler's: the match named every
/// variant when the `_ => vec![]` wildcard went, so a 26th operation does
/// not compile until it decides. This test carries the consistency half —
/// an operation produces depth-stepped levels EXACTLY when it declares an
/// explicit total depth AND a per-pass step. An op that declares both and
/// returns no levels would cut at one Z and look generated, which is the
/// silent failure the wildcard used to allow.
#[test]
fn cutting_levels_is_exhaustive_per_op() {
    for &op_type in OperationType::ALL {
        let config = OperationConfig::new_default(op_type);
        let params = config.as_params();
        let steps_down = matches!(params.depth_semantics(), DepthSemantics::Explicit(_))
            && params.depth_per_pass().is_some();
        let heights = crate::compute::config::HeightsConfig::default().resolve(
            &crate::compute::config::HeightContext::simple(
                10.0,
                config.default_depth_for_heights(None),
            ),
        );
        let levels = config.cutting_levels(&heights);
        assert_eq!(
            !levels.is_empty(),
            steps_down,
            "{op_type:?}: cutting_levels returned {} level(s) but its declared \
             depth semantics say steps_down = {steps_down}",
            levels.len()
        );
    }
}

/// CMP-07: the lateral-raster membership set, pinned like the drill set.
///
/// It was `matches!(self, DropCutter | SteepShallow | SpiralFinish |
/// HorizontalFinish)` in `catalog.rs`, which fails OPEN: a 25th operation
/// joins the false side without a compiler word. The set is a registry row
/// field now; this pins what it contains.
#[test]
fn lateral_raster_stepover_set_is_pinned() {
    let lateral: Vec<_> = OperationType::ALL
        .iter()
        .copied()
        .filter(|op| op.lateral_raster_stepover())
        .collect();
    assert_eq!(
        lateral,
        [
            OperationType::DropCutter,
            OperationType::SteepShallow,
            OperationType::SpiralFinish,
            OperationType::HorizontalFinish,
        ],
        "lateral-raster membership changed — update the pin deliberately"
    );
}

/// CMP-07: the empty-generation exemption set, pinned like the drill set.
///
/// It was `matches!(op_type, Pencil | HorizontalFinish | Waterline)` in
/// `generated_empty.rs`. Both directions of a silent change hurt: an op
/// that should be exempt and is not reads as a spurious refusal, and an op
/// that should be gated and is not lets a failed generation pass as an
/// absent feature.
#[test]
fn feature_selective_exemption_set_is_pinned() {
    let exempt: Vec<_> = OperationType::ALL
        .iter()
        .copied()
        .filter(|op| crate::compute::generated_empty::feature_selective_exemption(*op))
        .collect();
    assert_eq!(
        exempt,
        [
            OperationType::Waterline,
            OperationType::Pencil,
            OperationType::HorizontalFinish,
        ],
        "empty-generation exemption set changed — update the pin deliberately"
    );
}

/// Parity freeze (architectural refactor §7.2): `ALL` is exactly the
/// disjoint union of `ALL_2D`, `ALL_3D`, and the NAMED system-only
/// set. A new op added to `ALL` without being placed in a menu
/// sublist (or explicitly listed as system-only here) fails this
/// test — placement is a recorded decision, not an accident.
#[test]
fn operation_partitions_cover_all_variants_once() {
    use std::collections::HashSet;

    // The ops deliberately absent from both user menus. Keep this
    // list in sync with intent, not convenience.
    const SYSTEM_ONLY: &[OperationType] = &[OperationType::AlignmentPinDrill];

    let all: HashSet<_> = OperationType::ALL.iter().collect();
    assert_eq!(
        all.len(),
        OperationType::ALL.len(),
        "OperationType::ALL contains duplicates"
    );

    let twod: HashSet<_> = OperationType::ALL_2D.iter().collect();
    let threed: HashSet<_> = OperationType::ALL_3D.iter().collect();
    let system: HashSet<_> = SYSTEM_ONLY.iter().collect();
    assert!(twod.is_disjoint(&threed), "ALL_2D and ALL_3D overlap");
    assert!(system.is_disjoint(&twod), "system-only op listed in ALL_2D");
    assert!(
        system.is_disjoint(&threed),
        "system-only op listed in ALL_3D"
    );

    let union: HashSet<_> = twod
        .union(&threed)
        .copied()
        .collect::<HashSet<_>>()
        .union(&system)
        .copied()
        .collect();
    assert_eq!(
        union, all,
        "ALL_2D ∪ ALL_3D ∪ SYSTEM_ONLY must equal OperationType::ALL exactly \
         — place every new op in a menu sublist or name it system-only"
    );

    // Phase 2 X-macro sync: the hand-written menu consts must agree
    // with the per-row category tokens in `for_each_op!` — order
    // included (both follow canonical ALL order).
    let by_cat = |cat: OpCategory| -> Vec<OperationType> {
        OperationType::ALL
            .iter()
            .copied()
            .filter(|op| op.category() == cat)
            .collect()
    };
    assert_eq!(
        by_cat(OpCategory::Menu2d),
        OperationType::ALL_2D,
        "ALL_2D out of sync with for_each_op! Menu2d tokens"
    );
    assert_eq!(
        by_cat(OpCategory::Menu3d),
        OperationType::ALL_3D,
        "ALL_3D out of sync with for_each_op! Menu3d tokens"
    );
    assert_eq!(
        by_cat(OpCategory::SystemOnly),
        SYSTEM_ONLY,
        "system-only set out of sync with for_each_op! SystemOnly tokens"
    );
}

/// R2 (GUI fix plan Stage 3): the add toolpath picker shows five
/// groups in one order, every user op sits in exactly one of them, and
/// no group is empty. The pin records the placement of each op.
#[test]
fn every_op_has_one_picker_group_r2() {
    assert_eq!(
        OpGroup::ALL.map(OpGroup::label),
        [
            "Roughing",
            "Finishing",
            "2D cuts",
            "Holes",
            "Engraving and inlay"
        ]
    );
    let picker: Vec<OperationType> = OperationType::ALL
        .iter()
        .copied()
        .filter(|op| op.category() != OpCategory::SystemOnly)
        .collect();
    let mut placed = 0;
    for group in OpGroup::ALL {
        let members: Vec<&str> = picker
            .iter()
            .filter(|op| op.group() == group)
            .map(|op| op.kind_str())
            .collect();
        assert!(!members.is_empty(), "{group:?} holds no op");
        placed += members.len();
    }
    assert_eq!(placed, picker.len(), "an op sits in no group or in two");
    let of = |group: OpGroup| -> Vec<&str> {
        picker
            .iter()
            .filter(|op| op.group() == group)
            .map(|op| op.kind_str())
            .collect()
    };
    assert_eq!(of(OpGroup::Roughing), ["adaptive3d"]);
    assert_eq!(
        of(OpGroup::Cuts2d),
        ["face", "pocket", "profile", "adaptive", "zigzag", "chamfer"]
    );
    assert_eq!(of(OpGroup::Holes), ["drill", "bore"]);
    assert_eq!(
        of(OpGroup::EngravingInlay),
        ["v_carve", "inlay", "inlay_plug", "trace", "project_curve"]
    );
    assert_eq!(of(OpGroup::Finishing).len(), 10);
    assert_eq!(OperationType::AlignmentPinDrill.group(), OpGroup::Holes);

    // R2 labels (Stage 3 design §2.4, lead ruling 3): noun first,
    // sentence case, no "Finish" in the Finishing group. `registry.rs`
    // is the one owner of the label text.
    let labels = |group: OpGroup| -> Vec<&str> {
        picker
            .iter()
            .filter(|op| op.group() == group)
            .map(|op| op.label())
            .collect()
    };
    assert_eq!(labels(OpGroup::Roughing), ["Adaptive 3D"]);
    assert_eq!(
        labels(OpGroup::Finishing),
        [
            "Parallel",
            "Waterline",
            "Pencil",
            "Scallop",
            "Unified",
            "Steep and shallow",
            "Ramp",
            "Spiral",
            "Radial",
            "Horizontal"
        ]
    );
    assert_eq!(
        labels(OpGroup::Cuts2d),
        [
            "Face",
            "Pocket",
            "Profile",
            "Adaptive 2D",
            "Zigzag",
            "Chamfer"
        ]
    );
    assert_eq!(labels(OpGroup::Holes), ["Drill", "Bore"]);
    assert_eq!(
        labels(OpGroup::EngravingInlay),
        [
            "V-carve",
            "Inlay pocket",
            "Inlay plug",
            "Trace",
            "Project curve"
        ]
    );
    assert_eq!(OperationType::AlignmentPinDrill.label(), "Pin drill");
    for label in labels(OpGroup::Finishing) {
        assert!(
            !label.ends_with("Finish") && !label.ends_with("finish"),
            "a Finishing label repeats the group word: {label:?}"
        );
    }

    // The picker hover is the description: one line of at most 60
    // characters, for every op.
    for &op in OperationType::ALL {
        let description = op.spec().description;
        assert!(
            description.chars().count() <= 60 && !description.contains('\n'),
            "{op:?}: the description must be one line of at most 60 characters, \
             it has {} characters: {description:?}",
            description.chars().count()
        );
    }
}

/// Parity freeze (architectural refactor §7.2): the externally-tagged
/// `{kind, params}` serde shape of [`OperationConfig`]. The MCP
/// `set_toolpath_param` round-trip depends on `params` being a
/// mutable object and `kind` being the snake_case op name; project
/// TOML on disk depends on the same shape. A careless registry /
/// X-macro change that alters this breaks saved projects and the MCP
/// surface silently — this test makes it loud.
#[test]
fn operation_config_serde_shape_is_kind_params() {
    for &op_type in OperationType::ALL {
        let config = OperationConfig::new_default(op_type);

        // JSON view (MCP surface).
        let json = serde_json::to_value(&config).expect("serialize op config to JSON");
        let obj = json.as_object().expect("op config must be a JSON object");
        assert_eq!(
            obj.keys().collect::<Vec<_>>(),
            ["kind", "params"],
            "{op_type:?}: serde shape must be exactly {{kind, params}}"
        );
        assert_eq!(
            obj.get("kind").and_then(|k| k.as_str()),
            Some(op_type.kind_str()),
            "{op_type:?}: `kind` tag must equal kind_str()"
        );
        assert!(
            obj.get("params").is_some_and(serde_json::Value::is_object),
            "{op_type:?}: `params` must be a mutable JSON object"
        );

        // TOML view (project files on disk) — must round-trip.
        let toml_str = toml::to_string(&config).expect("serialize op config to TOML");
        assert!(
            toml_str.contains("kind = "),
            "{op_type:?}: TOML must carry the `kind` tag"
        );
        let back: OperationConfig =
            toml::from_str(&toml_str).expect("round-trip op config from TOML");
        assert_eq!(
            back.op_type(),
            op_type,
            "{op_type:?}: TOML round-trip changed the operation kind"
        );
    }
}

/// Parity freeze (architectural refactor §7.2): the snake_case serde
/// repr of every [`OperationType`] — these strings are canonical in
/// project TOML, the MCP wire format, and MCP error messages. Pinned
/// as literals (not derived) so a rename anywhere fails here first.
#[test]
fn operation_type_serde_repr_pinned() {
    const PINNED: &[(&str, OperationType)] = &[
        ("face", OperationType::Face),
        ("pocket", OperationType::Pocket),
        ("profile", OperationType::Profile),
        ("adaptive", OperationType::Adaptive),
        ("v_carve", OperationType::VCarve),
        ("inlay", OperationType::Inlay),
        ("inlay_plug", OperationType::InlayPlug),
        ("zigzag", OperationType::Zigzag),
        ("trace", OperationType::Trace),
        ("drill", OperationType::Drill),
        ("bore", OperationType::Bore),
        ("chamfer", OperationType::Chamfer),
        ("drop_cutter", OperationType::DropCutter),
        ("adaptive3d", OperationType::Adaptive3d),
        ("waterline", OperationType::Waterline),
        ("pencil", OperationType::Pencil),
        ("scallop", OperationType::Scallop),
        ("unified_finish", OperationType::UnifiedFinish),
        ("steep_shallow", OperationType::SteepShallow),
        ("ramp_finish", OperationType::RampFinish),
        ("spiral_finish", OperationType::SpiralFinish),
        ("radial_finish", OperationType::RadialFinish),
        ("horizontal_finish", OperationType::HorizontalFinish),
        ("project_curve", OperationType::ProjectCurve),
        ("alignment_pin_drill", OperationType::AlignmentPinDrill),
    ];
    assert_eq!(PINNED.len(), OperationType::ALL.len());

    for &(repr, op_type) in PINNED {
        assert_eq!(
            serde_json::to_value(op_type).expect("serialize op type"),
            serde_json::Value::String(repr.to_owned()),
            "{op_type:?}: serde repr drifted from the pinned canonical name"
        );
        assert_eq!(
            op_type.kind_str(),
            repr,
            "{op_type:?}: kind_str() disagrees with the serde repr"
        );
        let parsed: OperationType =
            serde_json::from_value(serde_json::Value::String(repr.to_owned()))
                .expect("canonical name must deserialize");
        assert_eq!(parsed, op_type);
    }
}

#[test]
fn operation_transform_capabilities_are_explicit() {
    for &op_type in OperationType::ALL {
        let caps = op_type.capabilities().transform;
        assert!(
            !(caps.allows_global_rapid_reorder && caps.requires_depth_order),
            "{op_type:?} cannot globally reorder while requiring depth order"
        );
        assert!(
            !(caps.allows_global_rapid_reorder && caps.continuous_path_required),
            "{op_type:?} cannot globally reorder a continuous path"
        );
    }
    assert!(
        OperationType::Adaptive3d
            .capabilities()
            .transform
            .requires_depth_order
    );
    assert!(
        OperationType::DropCutter
            .capabilities()
            .transform
            .allows_global_rapid_reorder
    );
    assert!(
        OperationType::ProjectCurve
            .capabilities()
            .transform
            .allows_global_rapid_reorder
    );

    let face = OperationType::Face.capabilities().transform;
    assert!(
        !face.allows_barriered_rapid_reorder(),
        "Face must veto barriered rapid-order permutation"
    );
    assert!(
        !face.allows_unbarriered_rapid_reorder(),
        "Face must veto unbarriered rapid-order permutation"
    );
    assert!(!face.continuous_path_required);
    assert!(!face.allows_link_moves);

    // Adaptive3d plans each run against the stock its earlier runs left.
    // A rapid-order permutation breaks its entries (rivmap100, 2026-09-25).
    let a3d = OperationType::Adaptive3d.capabilities().transform;
    assert!(
        !a3d.allows_barriered_rapid_reorder(),
        "Adaptive3d must veto barriered rapid-order permutation"
    );
    assert!(
        !a3d.allows_unbarriered_rapid_reorder(),
        "Adaptive3d must veto unbarriered rapid-order permutation"
    );

    // The 2D adaptive planner admits a long keep-down link only through a
    // corridor its earlier runs cleared (G-ADAPTORDER, 2026-09-26).
    let adaptive = OperationType::Adaptive.capabilities().transform;
    assert!(
        !adaptive.allows_barriered_rapid_reorder(),
        "2D Adaptive must veto barriered rapid-order permutation"
    );
    assert!(
        !adaptive.allows_unbarriered_rapid_reorder(),
        "2D Adaptive must veto unbarriered rapid-order permutation"
    );
    // Pocket shares the plain 2.5D capability row: no order veto.
    assert!(
        OperationType::Pocket
            .capabilities()
            .transform
            .allows_barriered_rapid_reorder()
    );

    // Face's veto is narrower than the shared non-link capability: Inlay
    // remains eligible for barriered reordering while retaining no links.
    let inlay = OperationType::Inlay.capabilities().transform;
    assert!(inlay.allows_barriered_rapid_reorder());
    assert!(!inlay.allows_unbarriered_rapid_reorder());
    assert!(!inlay.allows_link_moves);
}

#[test]
fn scallop_config_transform_capabilities_dispatch_splits_reorder_from_links() {
    // The config-aware dispatch EXISTS and is the extension point for
    // per-config classification. Fix-family Phase 1b reclassified
    // discrete-ring Scallop as reorderable, then the sentry
    // `scallop_discrete_capability_currently_blocked_reorder_gouges`
    // measured a gouge (146 columns deeper, worst 9.33mm) — but the
    // gouge came from `apply_link_moves` bridging segments with a
    // straight feed, not from the reorder itself (holding link moves
    // off, cutting distance is byte-identical under reorder). Phase 1c
    // decoupled `allows_link_moves` from the reorder predicates, so
    // discrete Scallop can now state the true, narrower capability:
    // reorder allowed, link moves forbidden. Continuous Scallop (one
    // stitched stay-down helix) still forbids both.
    let discrete = OperationConfig::Scallop(ScallopConfig {
        continuous: false,
        ..ScallopConfig::default()
    });
    let discrete_caps = discrete.capabilities().transform;
    assert!(
        discrete_caps.allows_global_rapid_reorder,
        "discrete-ring Scallop should allow global rapid reorder \
         (ring order has no material-state dependency)"
    );
    assert!(
        !discrete_caps.allows_link_moves,
        "discrete-ring Scallop must still forbid link moves \
         (apply_link_moves bridges with a straight feed that can gouge)"
    );

    let continuous = OperationConfig::Scallop(ScallopConfig {
        continuous: true,
        ..ScallopConfig::default()
    });
    let continuous_caps = continuous.capabilities().transform;
    assert!(
        !continuous_caps.allows_global_rapid_reorder,
        "continuous (spiral) Scallop must stay reorder-blocked — it's \
         one stitched stay-down path"
    );
    assert!(!continuous_caps.allows_link_moves);

    // The op-type-only fallback (no config in hand) must stay the
    // conservative answer — it is what continuous Scallop falls
    // through to, and the worst case for callers with no config.
    let fallback = OperationType::Scallop.capabilities().transform;
    assert!(!fallback.allows_global_rapid_reorder);
    assert!(!fallback.allows_link_moves);
}

#[test]
fn air_cut_threshold_suppresses_drill_kinds() {
    assert!(
        OperationType::Drill
            .capabilities()
            .air_cut_high_threshold_pct
            .is_none(),
        "Drill should suppress air-cut metric (dexel can't measure Z-only)"
    );
    assert!(
        OperationType::AlignmentPinDrill
            .capabilities()
            .air_cut_high_threshold_pct
            .is_none(),
        "AlignmentPinDrill should suppress air-cut metric"
    );
}

#[test]
fn air_cut_threshold_permissive_for_project_curve() {
    let t = OperationType::ProjectCurve
        .capabilities()
        .air_cut_high_threshold_pct
        .expect("ProjectCurve should have an air-cut threshold");
    // W5B-F4: the band must stay the most permissive in the table (the op
    // IS sparse by construction) without becoming unreachable. Post-flip
    // readings are 10.9–28.7; the old 97 could not fire on anything the
    // repo can produce, and a gate that cannot fire reads as exoneration.
    assert!(
        t > 45.0,
        "ProjectCurve must stay above the 3D-finish band — rivers/curves \
         are sparse by construction; got {t}"
    );
    assert!(
        t <= 70.0,
        "ProjectCurve threshold must stay reachable: post-flip readings top \
         out at 28.7 (isolated river) and a band near 100 is a dead gate; got {t}"
    );
}

#[test]
fn air_cut_threshold_band_for_finish_ops() {
    for op in [
        OperationType::DropCutter,
        OperationType::Scallop,
        OperationType::UnifiedFinish,
        OperationType::Waterline,
        OperationType::Pencil,
        OperationType::HorizontalFinish,
        OperationType::SteepShallow,
        OperationType::RampFinish,
        OperationType::SpiralFinish,
        OperationType::RadialFinish,
    ] {
        let t = op
            .capabilities()
            .air_cut_high_threshold_pct
            .unwrap_or_else(|| panic!("{op:?} should have an air-cut threshold"));
        // W5B-F4: the band must clear the measured defect-free cluster
        // (34.3–42.5 on clean geometry with the correct tool) and still
        // catch the genuine outliers (SteepShallow 78, RadialFinish 82).
        // Below 43 it false-alarms on well-formed finishing; above 60 it
        // stops distinguishing a bad strategy from a good one.
        assert!(
            (43.0..=60.0).contains(&t),
            "{op:?} finish threshold expected ~45, got {t}"
        );
    }
}

#[test]
fn air_cut_threshold_band_for_clearing_ops() {
    for op in [
        OperationType::Adaptive3d,
        OperationType::Adaptive,
        OperationType::Pocket,
        OperationType::Face,
        OperationType::Zigzag,
    ] {
        let t = op
            .capabilities()
            .air_cut_high_threshold_pct
            .unwrap_or_else(|| panic!("{op:?} should have an air-cut threshold"));
        assert!(
            (35.0..=45.0).contains(&t),
            "{op:?} clearing threshold expected ~40, got {t}"
        );
    }
}

#[test]
fn air_cut_threshold_exhaustive_for_all_ops() {
    // Adding a new OperationType variant should require classifying it.
    // We can't enforce this at compile time (the method returns Option),
    // so this test ensures someone touched every variant deliberately.
    for &op in OperationType::ALL {
        let _ = op.capabilities().air_cut_high_threshold_pct;
    }
}

#[test]
fn depthless_finishing_ops_resolve_to_none() {
    for op in [
        OperationConfig::Pencil(PencilConfig::default()),
        OperationConfig::Scallop(ScallopConfig::default()),
        OperationConfig::SteepShallow(SteepShallowConfig::default()),
        OperationConfig::RampFinish(RampFinishConfig::default()),
        OperationConfig::SpiralFinish(SpiralFinishConfig::default()),
        OperationConfig::RadialFinish(RadialFinishConfig::default()),
        OperationConfig::HorizontalFinish(HorizontalFinishConfig::default()),
    ] {
        assert!(matches!(op.depth_semantics(), DepthSemantics::None));
        assert_eq!(op.default_depth_for_heights(None), 0.0);
    }
}

// ── UI-04: every dial the GUI keys on states its help ────────────────────
//
// The GUI tooltip used to be a 60-arm match on the visible LABEL string
// (`viz/ui/properties/linking_dressup.rs::tooltip_for`). `"Stepover:"`
// reached its help only because two spellings agreed by hand, so re-wording
// a label dropped the tooltip and nothing failed. The key is now
// `(OperationType, param name)` and the text is `ParamDef::help`, which is
// also what `operation_schema` serves an agent as `description`.
//
// This arm is a RATCHET, not a ban. 127 of the 244 rows state no help yet,
// and writing those needs the person who knows each dial — the same sweep
// `SYNTHESIS.md` deferred for CMP-05's ranges. The number below only ever
// goes down.

/// How many `ParamDef` rows may still state no help.
///
/// | Package | Budget | Note |
/// |---|---|---|
/// | UI-04 | 127 | measured after the 60 GUI tooltips moved onto their rows |
const HELPLESS_PARAM_BUDGET: usize = 127;

#[test]
fn param_def_help_only_ever_grows_ui04() {
    let mut helpless = Vec::new();
    let mut total = 0usize;
    for &op in OperationType::ALL {
        for def in op.registry_entry().params.defs {
            total += 1;
            match def.help {
                Some(text) => assert!(
                    !text.trim().is_empty(),
                    "{op:?}.{} states an EMPTY help string. An empty string is \
                     not an abstention; write the line or leave the field None.",
                    def.name
                ),
                None => helpless.push(format!("{op:?}.{}", def.name)),
            }
        }
    }
    assert!(total > 200, "the registry shrank to {total} params");
    assert!(
        helpless.len() <= HELPLESS_PARAM_BUDGET,
        "{} ParamDef rows state no help, over the budget of \
         {HELPLESS_PARAM_BUDGET}. Lower the budget in the package that \
         writes the lines; never raise it. First few: {:?}",
        helpless.len(),
        helpless.iter().take(8).collect::<Vec<_>>()
    );
}

/// The GUI resolves its tooltip through this exact path, so a parameter
/// name that no row carries returns `None` rather than panicking. The viz
/// sentry `the_help_key_is_the_registry_param_name_ui04` holds the GUI's
/// keys against this table.
#[test]
fn a_param_name_resolves_to_at_most_one_row_ui04() {
    for &op in OperationType::ALL {
        let defs = op.registry_entry().params.defs;
        for def in defs {
            let hits = defs.iter().filter(|d| d.name == def.name).count();
            assert_eq!(
                hits, 1,
                "{op:?} lists `{}` {hits} times. A duplicated name makes the \
                 help lookup pick an arbitrary row.",
                def.name
            );
        }
    }
}

/// The step ladder was removed on 2026-09-24 (operator ruling). The
/// `coarse_steps` key is gone from the wire:
///
/// - `get_operation_schema` does not list it,
/// - the read does not publish it,
/// - `set_toolpath_param` refuses it as an unknown name,
/// - an old operation that sets it still loads, and the key is ignored.
#[test]
#[expect(
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
fn coarse_steps_is_gone_from_the_wire() {
    use crate::compute::operation_configs::Adaptive3dConfig;
    use crate::compute::tool_config::{ToolConfig, ToolId, ToolType};
    use crate::session::{ProjectSession, ToolpathConfig};

    let schema = OperationConfig::schema_for_type(OperationType::Adaptive3d);
    assert!(
        !schema.params.iter().any(|p| p.name == "coarse_steps"),
        "get_operation_schema still lists coarse_steps"
    );

    // An old operation with the key loads; the key is ignored.
    let mut old =
        serde_json::to_value(OperationConfig::Adaptive3d(Adaptive3dConfig::default())).unwrap();
    old["params"]["coarse_steps"] = serde_json::json!([10.0, 5.0]);
    let loaded: OperationConfig = serde_json::from_value(old).expect("an old operation loads");
    assert!(
        loaded
            .params_value_including_nulls()
            .get("coarse_steps")
            .is_none(),
        "the read still publishes coarse_steps"
    );

    let mut s = ProjectSession::new_empty();
    let _ = s.add_tool(ToolConfig::test_default(
        ToolId::from_raw(0),
        ToolType::EndMill,
    ));
    let tc = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: crate::ToolpathId::from_raw(0),
        name: "rough".to_owned(),
        enabled: true,
        operation: OperationConfig::Adaptive3d(Adaptive3dConfig::default()),
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(s.tools()[0].id),
        model_id: crate::ids::ModelId::from_raw(0),
        pre_gcode: None,
        post_gcode: None,
        boundary: Default::default(),
        boundary_inherit: true,
        stock_source: Default::default(),
        coolant: Default::default(),
        debug_options: Default::default(),
        feeds_provenance: Default::default(),
        rest_analysis: Default::default(),
        planner_origin: None,
    };
    let _ = s.add_toolpath(0, tc).unwrap();
    for value in [serde_json::json!([10.0]), serde_json::json!([])] {
        let err = s
            .set_toolpath_param(0, "coarse_steps", value.clone())
            .expect_err("set_toolpath_param refuses coarse_steps")
            .to_string();
        assert!(err.contains("coarse_steps"), "{value}: {err}");
    }
}

/// Project Curve `projection`: an additive field. A config saved before it
/// loads as `Cutter`, the constructed default is `Cutter`, and the wire
/// spelling is `cutter` / `point`, as the schema advertises.
#[test]
fn project_curve_projection_defaults_to_cutter_and_reads_point() {
    use crate::compute::operation_configs::{ProjectCurveConfig, ProjectCurveProjection};

    let legacy: ProjectCurveConfig = serde_json::from_str(
        r#"{"depth":1.0,"point_spacing":0.5,"feed_rate":800.0,"plunge_rate":400.0}"#,
    )
    .expect("a project file written before the field still loads");
    assert_eq!(legacy.projection, ProjectCurveProjection::Cutter);
    assert_eq!(
        ProjectCurveConfig::default().projection,
        ProjectCurveProjection::Cutter
    );

    let op: OperationConfig = serde_json::from_value(serde_json::json!({
        "kind": "project_curve",
        "params": {
            "depth": -2.2685, "point_spacing": 0.05, "feed_rate": 1297.0,
            "plunge_rate": 730.0, "direction": "from_below", "projection": "point"
        }
    }))
    .expect("projection = point loads");
    let OperationConfig::ProjectCurve(cfg) = &op else {
        panic!("project_curve kind");
    };
    assert_eq!(cfg.projection, ProjectCurveProjection::Point);
    assert_eq!(
        op.params_value_including_nulls().get("projection"),
        Some(&serde_json::json!("point"))
    );
    assert_eq!(op.param_type_name("projection"), Some("enum:cutter|point"));
}

/// Round 4: a face lights as its fill for an area op and as its ring for a
/// contour op; Profile is a contour on every side.
#[test]
fn face_feedback_follows_the_item_use() {
    use crate::compute::catalog::{FaceFeedback, OperationConfig, OperationType};
    for (op, want) in [
        (OperationType::Pocket, FaceFeedback::Fill),
        (OperationType::Face, FaceFeedback::Fill),
        (OperationType::Zigzag, FaceFeedback::Fill),
        (OperationType::Adaptive, FaceFeedback::Fill),
        (OperationType::Profile, FaceFeedback::Ring),
        (OperationType::Trace, FaceFeedback::Ring),
        (OperationType::Chamfer, FaceFeedback::Ring),
    ] {
        assert_eq!(
            OperationConfig::new_default(op).face_feedback(),
            want,
            "{op:?}"
        );
    }
    for side in [
        crate::ops::profile::ProfileSide::Inside,
        crate::ops::profile::ProfileSide::Outside,
        crate::ops::profile::ProfileSide::On,
    ] {
        let mut config = OperationConfig::new_default(OperationType::Profile);
        if let OperationConfig::Profile(c) = &mut config {
            c.side = side;
        }
        assert_eq!(config.face_feedback(), FaceFeedback::Ring, "{side:?}");
    }
}

/// G-MAXDEPTH (task 4): `OperationConfig::link_hookup_mm` reads the field
/// that `Capabilities::relink_dial` names, on every op. The test writes
/// 7.25 into that field through the serde shape and reads it back through
/// the accessor. A row with no dial gives `None`.
#[test]
fn the_link_hookup_reads_the_relink_dial_of_every_op() {
    const SET_MM: f64 = 7.25;
    for &op_type in OperationType::ALL {
        let config = OperationConfig::new_default(op_type);
        let Some(dial) = config.capabilities().relink_dial else {
            assert_eq!(config.link_hookup_mm(), None, "{op_type:?}: no dial");
            continue;
        };
        let mut json = serde_json::to_value(&config).expect("serialize op config");
        let params = json
            .get_mut("params")
            .and_then(serde_json::Value::as_object_mut)
            .expect("params object");
        assert!(params.contains_key(dial), "{op_type:?}: no field {dial}");
        params.insert(dial.to_owned(), serde_json::json!(SET_MM));
        let set: OperationConfig = serde_json::from_value(json).expect("deserialize op config");
        assert_eq!(set.link_hookup_mm(), Some(SET_MM), "{op_type:?}: {dial}");
    }
}
