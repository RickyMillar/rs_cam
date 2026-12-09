//! The MCP dressup rows: `set_dressup_config` and `set_dressup_field`.
//!
//! The wire types are `rs_cam_mcp::server::SetDressupConfigParam` and
//! `SetDressupFieldParam`. The arm in `core_command_for` converts them here,
//! so a test reaches a field through the same conversion as the wire
//! (G-MAXDEPTH C3: `max_depth_of_cut`).

use rs_cam_core::compute::config::DressupConfig;
use rs_cam_core::session::{SetDressupConfigArgs, SetDressupFieldArgs};
use rs_cam_mcp::server::{SetDressupConfigParam, SetDressupFieldParam};

/// The core payload of one `set_dressup_config` request.
///
/// # Errors
///
/// The refusal text of the reply when `dressup` is not a dressup config.
pub(super) fn dressup_config_args(
    p: SetDressupConfigParam,
) -> Result<SetDressupConfigArgs, String> {
    let dressups: DressupConfig = serde_json::from_value(p.dressup)
        .map_err(|e| format!("Error: Invalid dressup config: {e}"))?;
    Ok(SetDressupConfigArgs {
        index: p.index,
        dressups: Box::new(dressups),
    })
}

/// The core payload of one `set_dressup_field` request.
pub(super) fn dressup_field_args(p: SetDressupFieldParam) -> SetDressupFieldArgs {
    SetDressupFieldArgs {
        index: p.index,
        key: p.key,
        value: p.value,
    }
}

#[cfg(test)]
mod tests {
    //! G-MAXDEPTH C3 and C5: the MCP rows reach `max_depth_of_cut`, and the
    //! three doors (the GUI inspector, MCP, the project file) give one
    //! toolpath. The fixture is the plate of the core sentry
    //! `a_finish_takes_depth_steps_through_the_session_g_maxdepth`
    //! (G-FINISHDEPTH: the Wanaka tapered ball in white oak, 5.75 mm of
    //! stock over a flat plate).

    #![expect(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        reason = "test code: a panic is how a test reports a failure"
    )]

    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use rs_cam_core::compute::catalog::OperationConfig;
    use rs_cam_core::compute::config::{DressupConfig, MaxDepthOfCut, StockSource};
    use rs_cam_core::compute::operation_configs::DropCutterConfig;
    use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits, StockConfig};
    use rs_cam_core::compute::tool_config::{ToolConfig, ToolFact, ToolType};
    use rs_cam_core::geo::P3;
    use rs_cam_core::material::{Material, WoodSpecies};
    use rs_cam_core::session::{
        Command, LoadedModel, ProjectSession, ProjectSessionBuilder, SetSimulationResolutionArgs,
        SimulationOptions, SimulationResolution, ToolpathConfig,
    };
    use rs_cam_core::toolpath::{Move, MoveIntent, MoveType};
    use rs_cam_mcp::server::{SetDressupConfigParam, SetDressupFieldParam};

    use super::{dressup_config_args, dressup_field_args};

    /// The plate top (mm), the core sentry value.
    const PLATE_Z_MM: f64 = 10.0;
    /// The half width of the plate (mm).
    const HALF_MM: f64 = 6.0;
    /// The stock over the plate, the Wanaka peak depth (G-FINISHDEPTH).
    const THICK_MM: f64 = 5.75;
    /// The stated depth: `ceil(5.75 / 2) - 1 = 2` extra levels.
    const D_MM: f64 = 2.0;
    /// The simulation cell (mm), the core sentry value.
    const CELL_MM: f64 = 0.25;

    /// The Wanaka R1 x 6 x 20 mm 2F tapered ball (G-FINISHDEPTH).
    fn wanaka_tool() -> ToolConfig {
        let mut t = ToolConfig::test_default(
            rs_cam_core::compute::ToolId::from_raw(1),
            ToolType::TaperedBallNose,
        );
        t.diameter = 2.0;
        t.set_flute_count(ToolFact::Stated(2));
        t.set_cutting_length(ToolFact::Stated(20.0));
        t.set_taper_half_angle(ToolFact::Stated(5.7106));
        t.set_shank_diameter(ToolFact::Stated(6.0));
        t.shaft_diameter = 6.0;
        t.set_stickout(ToolFact::Stated(28.0));
        t
    }

    /// The two triangles of the plate.
    fn plate() -> (Vec<P3>, Vec<[u32; 3]>) {
        let h = HALF_MM;
        let z = PLATE_Z_MM;
        (
            vec![
                P3::new(-h, -h, z),
                P3::new(h, -h, z),
                P3::new(h, h, z),
                P3::new(-h, h, z),
            ],
            vec![[0, 1, 2], [0, 2, 3]],
        )
    }

    /// A binary STL of the plate, so the project file door loads it.
    fn write_plate_stl(path: &std::path::Path) {
        let (vertices, triangles) = plate();
        let mut bytes = vec![0_u8; 80];
        bytes.extend_from_slice(&u32::try_from(triangles.len()).unwrap().to_le_bytes());
        for tri in &triangles {
            for value in [0.0_f32, 0.0, 1.0] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            for &i in tri {
                let p = vertices[i as usize];
                for value in [p.x, p.y, p.z] {
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "test: an STL stores f32; the plate values are exact in f32"
                    )]
                    let value = value as f32;
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
            }
            bytes.extend_from_slice(&0_u16.to_le_bytes());
        }
        std::fs::write(path, bytes).unwrap();
    }

    /// The fixture project, with the option off. Its model is the plate
    /// STL at `stl`.
    fn plate_project(stl: &std::path::Path) -> ProjectSession {
        let (vertices, triangles) = plate();
        let mut builder = ProjectSessionBuilder::new()
            .tool(wanaka_tool())
            .stock(StockConfig {
                x: 2.0 * HALF_MM + 4.0,
                y: 2.0 * HALF_MM + 4.0,
                z: Some(PLATE_Z_MM + THICK_MM),
                origin_x: -HALF_MM - 2.0,
                origin_y: -HALF_MM - 2.0,
                origin_z: 0.0,
                auto_from_model: false,
                material: Material::SolidWood {
                    species: WoodSpecies::WhiteOak,
                },
                ..StockConfig::default()
            });
        let model_id = builder.add_model(LoadedModel {
            id: rs_cam_core::ids::ModelId::from_raw(0),
            path: stl.to_path_buf(),
            name: "plate".to_owned(),
            kind: Some(ModelKind::Stl),
            mesh: Some(Arc::new(rs_cam_core::mesh::TriangleMesh::from_raw(
                vertices, triangles,
            ))),
            items: Default::default(),
            enriched_mesh: None,
            units: Some(ModelUnits::Millimeters),
            winding_report: None,
            load_error: None,
            import_options: Default::default(),
            import_report: None,
            drawing: Default::default(),
        });
        let _ = builder
            .add_toolpath(
                0,
                ToolpathConfig {
                    shoe: Default::default(),
                    feeds_lock: Default::default(),
                    id: rs_cam_core::compute::ToolpathId::from_raw(0),
                    name: "Finish".to_owned(),
                    enabled: true,
                    operation: OperationConfig::DropCutter(DropCutterConfig {
                        stepover: Some(0.5),
                        feed_rate: Some(3657.0),
                        plunge_rate: Some(240.0),
                        spindle_rpm: Some(24_000),
                        ..DropCutterConfig::default()
                    }),
                    dressups: DressupConfig::default(),
                    heights: Default::default(),
                    tool_id: Some(rs_cam_core::ids::ToolId::from_raw(1)),
                    model_id,
                    pre_gcode: None,
                    post_gcode: None,
                    boundary: Default::default(),
                    boundary_inherit: true,
                    stock_source: StockSource::FromRemainingStock,
                    coolant: Default::default(),
                    debug_options: Default::default(),
                    feeds_provenance: Default::default(),
                    rest_analysis: Default::default(),
                    planner_origin: None,
                },
            )
            .expect("the fixture toolpath is addable");
        let mut session = builder.build();
        let _ = session
            .apply(Command::SetSimulationResolution(
                SetSimulationResolutionArgs {
                    resolution: SimulationResolution::Fixed(CELL_MM),
                },
            ))
            .expect("the resolution is in its domain");
        session
    }

    /// A scratch folder for one test, under the system temp folder.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rs_cam_viz_g_maxdepth_{name}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Generate every op in plan order (a rest op simulates first), the
    /// order of every surface (`session::generation_plan`).
    fn generate(session: &mut ProjectSession) -> Vec<Move> {
        use rs_cam_core::session::generation_plan::{Scope, Step, plan};
        let cancel = AtomicBool::new(false);
        for step in plan(session, Scope::Project) {
            match step {
                Step::Simulate { .. } => {
                    let options = SimulationOptions {
                        resolution: session.simulation_resolution(),
                        ..SimulationOptions::default()
                    };
                    session
                        .run_simulation(
                            &options,
                            &cancel,
                            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
                        )
                        .expect("the session simulates");
                }
                Step::Generate { index, .. } => {
                    session
                        .generate_toolpath(index, &cancel)
                        .expect("the op generates");
                }
            }
        }
        session
            .result_at(0)
            .expect("the op has a result")
            .toolpath()
            .moves
            .clone()
    }

    fn same_move(a: &Move, b: &Move) -> bool {
        a.target == b.target
            && a.move_type == b.move_type
            && a.intent == b.intent
            && a.feed_cap == b.feed_cap
    }

    fn same_moves(a: &[Move], b: &[Move]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_move(x, y))
    }

    fn wire_field(value: &serde_json::Value) -> SetDressupFieldParam {
        serde_json::from_value(serde_json::json!({
            "index": 0,
            "key": "max_depth_of_cut",
            "value": value,
        }))
        .expect("the wire request parses")
    }

    fn setting(session: &ProjectSession) -> MaxDepthOfCut {
        session.toolpath_configs()[0].dressups.max_depth_of_cut
    }

    /// C3: `set_dressup_field` and `set_dressup_config` reach
    /// `max_depth_of_cut` through the conversion of the MCP arm
    /// (`core_command_for`). Each JSON form of the field sets its value and
    /// stales the toolpath. The config reply (`serde_json::to_value` of the
    /// dressups) has no key for Off, a number for a value, and "auto" for
    /// Auto; a config with no key sets Off. A bad value refuses.
    #[test]
    fn the_mcp_rows_reach_the_max_depth_g_maxdepth() {
        let dir = scratch("mcp");
        let stl = dir.join("plate.stl");
        write_plate_stl(&stl);
        let mut session = plate_project(&stl);

        for (value, want) in [
            (serde_json::json!(D_MM), MaxDepthOfCut::Stated(D_MM)),
            (serde_json::json!("auto"), MaxDepthOfCut::Auto),
            (serde_json::json!("1.5"), MaxDepthOfCut::Stated(1.5)),
            (serde_json::json!("off"), MaxDepthOfCut::Off),
            (serde_json::json!(3), MaxDepthOfCut::Stated(3.0)),
            (serde_json::Value::Null, MaxDepthOfCut::Off),
        ] {
            let effects = session
                .apply(Command::SetDressupField(dressup_field_args(wire_field(
                    &value,
                ))))
                .expect("the field takes the value");
            assert_eq!(setting(&session), want, "{value}");
            assert!(effects.stale.contains(&0), "{value} stales the toolpath");
        }
        for bad in [serde_json::json!(-1.0), serde_json::json!("deep")] {
            assert!(
                session
                    .apply(Command::SetDressupField(dressup_field_args(wire_field(
                        &bad
                    ))))
                    .is_err(),
                "{bad} refuses"
            );
            assert_eq!(
                setting(&session),
                MaxDepthOfCut::Off,
                "{bad} writes nothing"
            );
        }

        // set_dressup_config: the whole table, as a client sends it after a
        // read of the reply.
        let off_json = serde_json::to_value(&session.toolpath_configs()[0].dressups).unwrap();
        assert!(
            off_json.get("max_depth_of_cut").is_none(),
            "Off is an absent key: {off_json}"
        );
        for (value, want, reply) in [
            (
                serde_json::json!(D_MM),
                MaxDepthOfCut::Stated(D_MM),
                serde_json::json!(D_MM),
            ),
            (
                serde_json::json!("auto"),
                MaxDepthOfCut::Auto,
                serde_json::json!("auto"),
            ),
        ] {
            let mut dressup = off_json.clone();
            dressup["max_depth_of_cut"] = value.clone();
            let wire: SetDressupConfigParam =
                serde_json::from_value(serde_json::json!({ "index": 0, "dressup": dressup }))
                    .expect("the wire request parses");
            let args = dressup_config_args(wire).expect("the config converts");
            let effects = session
                .apply(Command::SetDressupConfig(args))
                .expect("the config applies");
            assert_eq!(setting(&session), want, "{value}");
            assert!(effects.stale.contains(&0), "{value} stales the toolpath");
            let back = serde_json::to_value(&session.toolpath_configs()[0].dressups).unwrap();
            assert_eq!(back["max_depth_of_cut"], reply, "the reply form");
        }
        // A config with no key is Off.
        let wire: SetDressupConfigParam =
            serde_json::from_value(serde_json::json!({ "index": 0, "dressup": off_json })).unwrap();
        let _ = session
            .apply(Command::SetDressupConfig(
                dressup_config_args(wire).expect("the config converts"),
            ))
            .expect("the config applies");
        assert_eq!(setting(&session), MaxDepthOfCut::Off);
        // A bad value refuses at the conversion, with the reply text.
        let mut dressup = serde_json::to_value(DressupConfig::default()).unwrap();
        dressup["max_depth_of_cut"] = serde_json::json!("deep");
        let wire: SetDressupConfigParam =
            serde_json::from_value(serde_json::json!({ "index": 0, "dressup": dressup })).unwrap();
        let refusal = dressup_config_args(wire).expect_err("a bad value refuses");
        assert!(refusal.contains("max depth of cut"), "{refusal}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// C5: THE three-door sentry. The value 2 mm goes in through:
    ///
    /// - the GUI inspector door (`write_entry_config_to_session` of a
    ///   draft built by `build_entry_from_session_and_gui`);
    /// - the MCP door (the `set_dressup_field` wire request through the
    ///   conversion of the arm);
    /// - the project file door (the key in the dressups table of the
    ///   toolpath, read by `ProjectSession::load`, the door of
    ///   `rs_cam_cli project`).
    ///
    /// The three toolpaths are equal move for move. Each is the S-TAIL
    /// shape: extra cuts, the last a retract, then the option-off toolpath
    /// move for move.
    #[test]
    fn three_doors_give_one_max_depth_toolpath_g_maxdepth() {
        let dir = scratch("doors");
        let stl = dir.join("plate.stl");
        write_plate_stl(&stl);

        // Off: the finish alone.
        let off = generate(&mut plate_project(&stl));
        assert!(!off.is_empty(), "non-vacuity: the finish cuts");

        // GUI.
        let mut state = crate::state::AppState::new();
        state.replace_session(plate_project(&stl));
        let id = state.session().toolpath_configs()[0].id;
        let mut entry = crate::ui::properties::build_entry_from_session_and_gui(
            id,
            state.session(),
            &state.gui,
        )
        .expect("the toolpath has an entry");
        entry.dressups.max_depth_of_cut = MaxDepthOfCut::Stated(D_MM);
        let effects = crate::ui::properties::write_entry_config_to_session(&entry, &mut state)
            .expect("the GUI write applies");
        assert!(effects.stale.contains(&0));
        let mut gui_session = state.session().clone();
        assert_eq!(setting(&gui_session), MaxDepthOfCut::Stated(D_MM));
        let gui = generate(&mut gui_session);

        // MCP.
        let mut mcp_session = plate_project(&stl);
        let _ = mcp_session
            .apply(Command::SetDressupField(dressup_field_args(wire_field(
                &serde_json::json!(D_MM),
            ))))
            .expect("the MCP write applies");
        let mcp = generate(&mut mcp_session);

        // The project file: the key in the dressups table of the toolpath.
        let path = dir.join("project.toml");
        plate_project(&stl).save(&path).expect("the project saves");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("max_depth_of_cut"), "Off writes no key");
        let mut doc: toml::Table = toml::from_str(&text).expect("the project is TOML");
        let toolpath = doc
            .get_mut("setups")
            .and_then(|s| s.as_array_mut())
            .and_then(|s| s.first_mut())
            .and_then(|s| s.get_mut("toolpaths"))
            .and_then(|t| t.as_array_mut())
            .and_then(|t| t.first_mut())
            .and_then(|t| t.as_table_mut())
            .expect("the file holds the toolpath");
        let dressups = toolpath
            .entry("dressups")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()))
            .as_table_mut()
            .expect("the dressups are a table");
        let _ = dressups.insert("max_depth_of_cut".to_owned(), toml::Value::Float(D_MM));
        std::fs::write(&path, toml::to_string(&doc).unwrap()).unwrap();
        let mut file_session = ProjectSession::load(&path).expect("the edited project loads");
        assert_eq!(setting(&file_session), MaxDepthOfCut::Stated(D_MM));
        let file = generate(&mut file_session);

        assert!(same_moves(&gui, &mcp), "GUI and MCP give one toolpath");
        assert!(
            same_moves(&gui, &file),
            "GUI and the file give one toolpath"
        );

        // S-TAIL: extra cuts, then the option-off toolpath unchanged.
        let k = gui
            .len()
            .checked_sub(off.len())
            .expect("the option adds moves");
        assert!(k > 0, "the thick stock takes extra cuts");
        assert!(
            same_moves(&gui[k..], &off),
            "the toolpath ends with the option-off toolpath"
        );
        let last = &gui[k - 1];
        assert_eq!(last.move_type, MoveType::Rapid);
        assert_eq!(last.intent, MoveIntent::Retract);
        assert!(
            gui[..k].iter().any(|m| m.move_type.is_cutting()),
            "the extra moves hold cuts"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
