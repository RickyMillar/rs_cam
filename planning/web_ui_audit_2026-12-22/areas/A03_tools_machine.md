# A03 tools and machine: fact audit

## Summary

- The area has four inspector pages (tool, machine with head, post, shoe row), two library windows, one dust shoe run sheet and the GUI state for panel drafts.
- Project data goes to core through `Command`. Library files go from the controller straight to `core::io`. No `Command` and no session holds them.
- The numeric fields use five write mechanisms (see Notes). A browser client cannot assume one mechanism.
- The post page sends `Command::SetPostConfig` in each frame of a drag. It has no draft.
- The tool draft commits by itself when the focus leaves the tool. An invalid draft is then dropped with only a `tracing` warning.
- Machine and post undo steps are pushed only when the focus leaves the page.
- A head Apply pushes `HeadChange`, and the later flush also pushes `MachineChange` for the same act (read in code, not run).
- Library writes are whole-file read, modify, write with `std::fs::write`. There is no lock, no atomic replace and no version check.
- The library acts address a tool by index in a snapshot. Another writer can move that index.
- Save of a machine with an existing name overwrites the file with no question.
- The machine library window reads and parses disk in each frame. The open catalog lists and the Setup rail library menu also read disk while open.
- A project load resets undo history, `pending_setup_removal` and `import_dialog`. `install_project` does not reset the other panel drafts.
- The tool preview builds a cutter and its profile in each frame. The GUI has no query for this.
- GUI-only rules: tool type change default fill, head part order and seeds, kinematics scalar and jerk default, post field ranges, shoe run line grouping and words.
- MCP reads the libraries. I found no MCP, CLI or other non-GUI production writer of library files.

## Rows

```jsonl
{"t":"surface","id":"tool.editor","name":"Tool inspector","kind":"inspector page","opens_from":"focus Selection::Tool (Setup rail row, add tool, duplicate)","purpose":"Edit one project tool in a draft","states":["not applied","invalid draft","tool gone","preview error"],"size":"L","src":["ui/properties/mod.rs:1621","ui/properties/tool.rs:38","ui/properties/tool.rs:174"]}
{"t":"surface","id":"machine.panel","name":"Machine inspector","kind":"inspector page","opens_from":"focus Selection::Machine","purpose":"Pick a machine, edit dials, collet, kinematics","states":["edited preset","kinematics not set (defaults)"],"size":"L","src":["ui/properties/mod.rs:1602","ui/properties/machine_panel.rs:37","ui/properties/machine_panel.rs:363"]}
{"t":"surface","id":"machine.head","name":"Head and dust shoe editor","kind":"collapsing section","opens_from":"Machine inspector","purpose":"Edit the head parts and the dust shoe","states":["not applied","refusal","no head"],"size":"L","src":["ui/properties/machine_panel.rs:290","ui/properties/head.rs:151","ui/properties/head.rs:243"]}
{"t":"surface","id":"machine.grbl_import","name":"Import GRBL $$","kind":"collapsing section","opens_from":"Machine inspector","purpose":"Paste or load a $$ dump, preview, apply","states":["empty","not recognized","read failed","preview"],"size":"S","src":["ui/properties/machine_panel.rs:503","ui/properties/machine_panel.rs:588","app/file_dialog.rs:318"]}
{"t":"surface","id":"post.panel","name":"Post processor inspector","kind":"inspector page","opens_from":"focus Selection::PostProcessor","purpose":"Edit PostConfig","states":["safe Z raised"],"size":"S","src":["ui/properties/mod.rs:1563","ui/properties/post.rs:6"]}
{"t":"surface","id":"toolpath.shoe_row","name":"Dust shoe row","kind":"rows in toolpath inspector","opens_from":"toolpath inspector when the head has a shoe","purpose":"Set the shoe mode of one toolpath","states":["hidden (no shoe)","auto","gap too low finding","refused"],"size":"S","src":["ui/properties/mod.rs:635","ui/properties/shoe_row.rs:58"]}
{"t":"surface","id":"shoe.run_sheet","name":"Dust shoe run sheet","kind":"table section","opens_from":"export wizard and readiness panel","purpose":"Show the shoe setting for each tool run","states":["no shoe","plan error","empty","unplanned toolpaths","low"],"size":"S","src":["ui/shoe_list.rs:50","ui/export_wizard.rs:596","ui/readiness_panel.rs:218"]}
{"t":"surface","id":"library.tools","name":"Tool Library","kind":"window","opens_from":"ActionId::ToolLibrary, Setup rail, tab badges, getting started","purpose":"Manage catalogs and tools on disk; add a tool to the project","states":["no catalogs","nothing selected","editing","confirm delete"],"size":"L","src":["ui/tool_library_modal.rs:48","controller/events/model.rs:88","controller/events/model.rs:107"]}
{"t":"surface","id":"library.machines","name":"Machine Library","kind":"window","opens_from":"machine list Manage","purpose":"Save, import, rename, delete machine profiles","states":["empty","load error","renaming","confirm delete"],"size":"M","src":["ui/machine_library_modal.rs:27","ui/properties/machine_panel.rs:80"]}
{"t":"act","surface":"tool.editor","label":"Numbers: diameter, cutting length, flutes, helix, corner radius, angles, tip and shaft diameter, centre core, protrusion, shank, stickout (about 14)","input":"drag","writes":"local:history.tool_draft","undo":false,"continuous":true,"src":["ui/properties/tool.rs:265","ui/properties/tool.rs:282","ui/properties/tool.rs:518"]}
{"t":"act","surface":"tool.editor","label":"Name, vendor, product ID","input":"text","writes":"local:history.tool_draft","undo":false,"continuous":true,"src":["ui/properties/tool.rs:181","ui/properties/tool.rs:556"]}
{"t":"act","surface":"tool.editor","label":"Type, size units, material, cut direction, cuts at centre","input":"choice","writes":"local:history.tool_draft","undo":false,"continuous":false,"src":["ui/properties/tool.rs:201","ui/properties/tool.rs:337","ui/properties/tool.rs:448"]}
{"t":"act","surface":"tool.editor","label":"Apply","input":"button","writes":"Command::ReplaceTool","undo":true,"continuous":false,"src":["ui/properties/mod.rs:1621","ui/properties/panel_apply.rs:30"]}
{"t":"act","surface":"tool.editor","label":"Leave the tool with a changed draft (automatic commit)","input":"click-3d","writes":"Command::ReplaceTool","undo":true,"continuous":false,"src":["ui/properties/panel_apply.rs:14","ui/properties/panel_apply.rs:30"]}
{"t":"act","surface":"tool.editor","label":"Revert","input":"button","writes":"local:history.tool_draft","undo":false,"continuous":false,"src":["ui/properties/mod.rs:1621"]}
{"t":"act","surface":"tool.editor","label":"Save to library (existing or new catalog)","input":"choice","writes":"UiCommand::SaveToolToLibrary -> core::io::tool_library::add_or_replace_tool","undo":false,"continuous":false,"src":["ui/properties/tool.rs:99","ui/properties/tool.rs:159","controller/events/model.rs:177"]}
{"t":"act","surface":"tool.editor","label":"Add tool (from Setup rail, per type)","input":"menu","writes":"AppEvent::AddTool -> Command::AddTool","undo":false,"continuous":false,"src":["controller/events/model.rs:57","ui/setup_panel.rs:381"]}
{"t":"act","surface":"tool.editor","label":"Duplicate tool","input":"menu","writes":"AppEvent::DuplicateTool -> Command::AddTool","undo":false,"continuous":false,"src":["controller/events/model.rs:256","ui/setup_panel.rs:360"]}
{"t":"act","surface":"tool.editor","label":"Delete tool (row menu, Delete key)","input":"key","writes":"AppEvent::RemoveTool -> Command::RemoveTool","undo":false,"continuous":false,"src":["controller/events/model.rs:277","ui/actions.rs:807"]}
{"t":"act","surface":"machine.panel","label":"Pick preset","input":"choice","writes":"Command::SetMachine","undo":true,"continuous":false,"src":["ui/properties/machine_panel.rs:37","ui/properties/panel_apply.rs:417","ui/properties/panel_apply.rs:514"]}
{"t":"act","surface":"machine.panel","label":"Pick library machine in the list","input":"choice","writes":"AppEvent::ImportMachineFromLibrary -> Command::SetMachine","undo":true,"continuous":false,"src":["ui/properties/machine_panel.rs:68","controller/events/model.rs:209"]}
{"t":"act","surface":"machine.panel","label":"Save as, name, Save","input":"text","writes":"UiCommand::SaveMachineToLibrary -> core::io::machine_library::save","undo":false,"continuous":false,"src":["ui/properties/machine_panel.rs:96","ui/properties/machine_panel.rs:111","controller/events/model.rs:226"]}
{"t":"act","surface":"machine.panel","label":"Manage","input":"button","writes":"UiCommand::OpenMachineLibrary","undo":false,"continuous":false,"src":["ui/properties/machine_panel.rs:80"]}
{"t":"act","surface":"machine.panel","label":"Max feed, max shank (2 dials)","input":"drag","writes":"local:history.machine_draft, then Command::SetMachine on release or focus loss","undo":true,"continuous":true,"src":["ui/properties/machine_panel.rs:151","ui/properties/machine_panel.rs:200","ui/properties/mod.rs:209"]}
{"t":"act","surface":"machine.panel","label":"Collet system and nut","input":"choice","writes":"Command::SetMachineCollet","undo":true,"continuous":false,"src":["ui/properties/machine_panel.rs:220","ui/properties/panel_apply.rs:429"]}
{"t":"act","surface":"machine.panel","label":"Accel X/Y/Z, junction deviation, jerk limit and jerk","input":"drag","writes":"local:history.machine_draft, then Command::SetMachineKinematics on release or focus loss","undo":true,"continuous":true,"src":["ui/properties/machine_panel.rs:189","ui/properties/machine_panel.rs:363","ui/properties/panel_apply.rs:446"]}
{"t":"act","surface":"machine.head","label":"Preset button","input":"button","writes":"Command::SetMachineHead","undo":true,"continuous":false,"src":["ui/properties/machine_panel.rs:290","ui/properties/panel_apply.rs:366"]}
{"t":"act","surface":"machine.head","label":"Name, mount, part fields, shoe gap and travel","input":"drag","writes":"local:panels.head_editor","undo":false,"continuous":true,"src":["ui/properties/head.rs:151","ui/properties/head.rs:348","ui/properties/machine_panel.rs:290"]}
{"t":"act","surface":"machine.head","label":"Add part, add or remove shoe, remove part, open part row","input":"button","writes":"local:panels.head_editor / panels.head_part_open","undo":false,"continuous":false,"src":["ui/properties/head.rs:120","ui/properties/head.rs:303"]}
{"t":"act","surface":"machine.head","label":"Apply head","input":"button","writes":"Command::SetMachineHead","undo":true,"continuous":false,"src":["ui/properties/machine_panel.rs:290","ui/properties/panel_apply.rs:366"]}
{"t":"act","surface":"machine.head","label":"Cancel","input":"button","writes":"local:panels.head_editor","undo":false,"continuous":false,"src":["ui/properties/machine_panel.rs:290"]}
{"t":"act","surface":"machine.grbl_import","label":"Paste or type the dump","input":"text","writes":"local:panels.grbl.buffer","undo":false,"continuous":true,"src":["ui/properties/machine_panel.rs:540"]}
{"t":"act","surface":"machine.grbl_import","label":"Load from file","input":"file","writes":"local:panels.grbl.buffer","undo":false,"continuous":false,"src":["ui/properties/machine_panel.rs:528","app/file_dialog.rs:318"]}
{"t":"act","surface":"machine.grbl_import","label":"Clear","input":"button","writes":"local:panels.grbl","undo":false,"continuous":false,"src":["ui/properties/machine_panel.rs:534"]}
{"t":"act","surface":"machine.grbl_import","label":"Apply import","input":"button","writes":"Command::ImportMachineSettings","undo":true,"continuous":false,"src":["ui/properties/machine_panel.rs:564","ui/properties/panel_apply.rs:470"]}
{"t":"act","surface":"post.panel","label":"Spindle speed, safe Z, high feed (3 numbers)","input":"drag","writes":"Command::SetPostConfig (each changed frame)","undo":true,"continuous":true,"src":["ui/properties/post.rs:6","ui/properties/mod.rs:1586","ui/properties/panel_apply.rs:489"]}
{"t":"act","surface":"post.panel","label":"Format, safe rapids","input":"choice","writes":"Command::SetPostConfig","undo":true,"continuous":false,"src":["ui/properties/post.rs:6","ui/properties/mod.rs:1586"]}
{"t":"act","surface":"toolpath.shoe_row","label":"Dust shoe mode Auto/Gap/Raised/Off","input":"choice","writes":"AppEvent::SetToolpathShoe -> Command::SetToolpathShoe","undo":true,"continuous":false,"src":["ui/properties/shoe_row.rs:82","controller/events/toolpath.rs:490"]}
{"t":"act","surface":"toolpath.shoe_row","label":"Gap","input":"drag","writes":"AppEvent::SetToolpathShoe -> Command::SetToolpathShoe (each changed frame, one merged undo step)","undo":true,"continuous":true,"src":["ui/properties/shoe_row.rs:123","controller/events/toolpath.rs:490"]}
{"t":"act","surface":"library.tools","label":"Close","input":"button","writes":"UiCommand::CloseToolLibrary","undo":false,"continuous":false,"src":["ui/tool_library_modal.rs:67"]}
{"t":"act","surface":"library.tools","label":"Select catalog and tool, filter, search all","input":"text","writes":"local:ToolLibraryView (egui temp memory)","undo":false,"continuous":true,"src":["ui/tool_library_modal.rs:71","ui/tool_library_modal.rs:135"]}
{"t":"act","surface":"library.tools","label":"Create catalog","input":"text","writes":"UiCommand::CreateToolCatalog -> tool_library::create_library","undo":false,"continuous":false,"src":["ui/tool_library_modal.rs:160","controller/events/model.rs:144"]}
{"t":"act","surface":"library.tools","label":"Rename catalog","input":"text","writes":"UiCommand::RenameToolCatalog -> tool_library::rename_library","undo":false,"continuous":false,"src":["ui/tool_library_modal.rs:207","controller/events/model.rs:158"]}
{"t":"act","surface":"library.tools","label":"Dedupe catalog","input":"button","writes":"UiCommand::DedupeToolCatalog -> tool_library::dedupe_library","undo":false,"continuous":false,"src":["ui/tool_library_modal.rs:221","controller/events/model.rs:165"]}
{"t":"act","surface":"library.tools","label":"Delete catalog (confirm)","input":"button","writes":"UiCommand::DeleteToolCatalog -> tool_library::delete_library","undo":false,"continuous":false,"src":["ui/tool_library_modal.rs:228","controller/events/model.rs:151"]}
{"t":"act","surface":"library.tools","label":"Add to project","input":"button","writes":"AppEvent::AddToolFromLibrary -> Command::AddToolFromLibrary","undo":false,"continuous":false,"src":["ui/tool_library_modal.rs:399","controller/events/model.rs:70"]}
{"t":"act","surface":"library.tools","label":"Edit form (draft_tool_fields)","input":"drag","writes":"local:ToolLibraryView.draft (egui temp memory)","undo":false,"continuous":true,"src":["ui/tool_library_modal.rs:527"]}
{"t":"act","surface":"library.tools","label":"Save edited tool","input":"button","writes":"UiCommand::UpdateLibraryTool -> tool_library::update_tool_at","undo":false,"continuous":false,"src":["ui/tool_library_modal.rs:565","controller/events/model.rs:129"]}
{"t":"act","surface":"library.tools","label":"Delete tool (confirm)","input":"button","writes":"UiCommand::DeleteLibraryTool -> tool_library::remove_tool_at","undo":false,"continuous":false,"src":["ui/tool_library_modal.rs:410","controller/events/model.rs:122"]}
{"t":"act","surface":"library.tools","label":"Move tool to catalog","input":"choice","writes":"UiCommand::MoveLibraryTool -> tool_library::move_tool","undo":false,"continuous":false,"src":["ui/tool_library_modal.rs:459","controller/events/model.rs:136"]}
{"t":"act","surface":"library.machines","label":"Close","input":"button","writes":"UiCommand::CloseMachineLibrary","undo":false,"continuous":false,"src":["ui/machine_library_modal.rs:44"]}
{"t":"act","surface":"library.machines","label":"Select, save-as name","input":"text","writes":"local:MachineLibraryView (egui temp memory)","undo":false,"continuous":true,"src":["ui/machine_library_modal.rs:87"]}
{"t":"act","surface":"library.machines","label":"Save current machine","input":"button","writes":"UiCommand::SaveMachineToLibrary -> machine_library::save","undo":false,"continuous":false,"src":["ui/machine_library_modal.rs:141","controller/events/model.rs:226"]}
{"t":"act","surface":"library.machines","label":"Import into project","input":"button","writes":"AppEvent::ImportMachineFromLibrary -> Command::SetMachine","undo":"unknown","continuous":false,"src":["ui/machine_library_modal.rs:203","controller/events/model.rs:209","ui/properties/panel_apply.rs:514"]}
{"t":"act","surface":"library.machines","label":"Rename","input":"text","writes":"UiCommand::RenameMachineInLibrary -> machine_library::rename","undo":false,"continuous":false,"src":["ui/machine_library_modal.rs:246","controller/events/model.rs:240"]}
{"t":"act","surface":"library.machines","label":"Delete (confirm)","input":"button","writes":"UiCommand::DeleteMachineFromLibrary -> machine_library::delete","undo":false,"continuous":false,"src":["ui/machine_library_modal.rs:215","controller/events/model.rs:233"]}
{"t":"read","surface":"tool.editor","data":"tool draft and committed tool","source":"history.tool_draft, session tools","type":"ToolConfig","bulk":"small","when":"frame","query":null,"src":["ui/properties/mod.rs:1621"]}
{"t":"read","surface":"tool.editor","data":"draft validation","source":"ToolConfig::validate","type":"Result<(), _>","bulk":"small","when":"frame","query":null,"src":["ui/properties/tool.rs:60"]}
{"t":"read","surface":"tool.editor","data":"field ranges and missing geometry","source":"ToolDimension::ui_range, missing_defining_geometry","type":"RangeInclusive<f64>","bulk":"small","when":"frame","query":null,"src":["ui/properties/tool.rs:209","ui/properties/tool.rs:265"]}
{"t":"read","surface":"tool.editor","data":"tool body preview with head and shoe","source":"compute::worker::helpers::build_cutter, profile_points(32), ToolBodyDraw::of","type":"ToolBodyDraw","bulk":"list","when":"frame","query":null,"src":["ui/properties/tool.rs:575"]}
{"t":"read","surface":"tool.editor","data":"catalog names (while the list is open)","source":"core::io::tool_library::list_libraries","type":"Vec<String>","bulk":"list","when":"frame","query":"UiQuery ListToolLibrary","src":["ui/properties/tool.rs:115","app/mcp/project.rs:82"]}
{"t":"read","surface":"machine.panel","data":"machine profile, preset match, RPM range, power, rigidity","source":"session.machine(), matching_preset_index, rpm_range, rigidity.values()","type":"MachineProfile","bulk":"small","when":"frame","query":null,"src":["ui/properties/machine_panel.rs:37","ui/properties/machine_panel.rs:139","ui/properties/machine_panel.rs:262"]}
{"t":"read","surface":"machine.panel","data":"effective kinematics","source":"MachineProfile::effective_kinematics","type":"MachineKinematics","bulk":"small","when":"frame","query":null,"src":["ui/properties/machine_panel.rs:363"]}
{"t":"read","surface":"machine.panel","data":"library machine names (while the list is open)","source":"core::io::machine_library::list","type":"Vec<String>","bulk":"list","when":"frame","query":"UiQuery ListMachineLibrary","src":["ui/properties/machine_panel.rs:63","app/mcp/project.rs:625"]}
{"t":"read","surface":"machine.head","data":"head presets and stored head","source":"MachineHead::PRESETS, session.machine().head","type":"MachineHead","bulk":"small","when":"frame","query":null,"src":["ui/properties/head.rs:151","ui/properties/machine_panel.rs:290"]}
{"t":"read","surface":"machine.grbl_import","data":"parsed dump","source":"panels.grbl.parsed() -> GrblImport::from_grbl_settings","type":"GrblImport","bulk":"small","when":"change","query":null,"src":["state/panels.rs:34","ui/properties/machine_panel.rs:564"]}
{"t":"read","surface":"post.panel","data":"post config, stock top, effective safe Z","source":"session.post_config(), effective_safe_z","type":"PostConfig","bulk":"small","when":"frame","query":null,"src":["ui/properties/post.rs:6","ui/properties/mod.rs:1563"]}
{"t":"read","surface":"toolpath.shoe_row","data":"setting, auto text, needed gap, finding","source":"gui.shoe_plan.plan, ShoePlanRow::gap_too_low_verdict","type":"ShoeRowInputs","bulk":"small","when":"frame","query":null,"src":["ui/properties/mod.rs:635","state/shoe_plan.rs:53"]}
{"t":"read","surface":"shoe.run_sheet","data":"shoe plan rows (solver over all moves on a key change; key hashed each frame)","source":"ShoePlanMemo::plan -> ProjectSession::shoe_plan","type":"Arc<ShoePlanView>","bulk":"list","when":"frame","query":"MCP shoe_plan_wire (app/mcp/project.rs)","src":["state/shoe_plan.rs:53","state/shoe_plan.rs:77","ui/shoe_list.rs:50"]}
{"t":"read","surface":"library.tools","data":"all catalogs, snapshot","source":"load_tool_library_snapshot; AppState::tool_library_modal","type":"Vec<(String, ToolCatalog)>","bulk":"list","when":"demand","query":"UiQuery ListToolLibrary","src":["controller/events/model.rs:88","state/mod.rs:344"]}
{"t":"read","surface":"library.machines","data":"names and one profile from disk","source":"machine_library::list, machine_library::load","type":"Vec<String>, MachineProfile","bulk":"list","when":"frame","query":"UiQuery ListMachineLibrary (names)","src":["ui/machine_library_modal.rs:52","ui/machine_library_modal.rs:157"]}
{"t":"read","surface":"library.tools","data":"catalogs for the Setup rail add menu (while open)","source":"tool_library::list_libraries, load_library","type":"ToolCatalog","bulk":"list","when":"frame","query":"UiQuery ListToolLibrary","src":["ui/setup_panel.rs:385","ui/setup_panel.rs:391"]}
{"t":"rule","surface":"tool.editor","rule":"A type change normalizes the geometry and fills missing defining geometry from ToolConfig::new_default.","owner":"viz_ui","kind":"default","sentry":null,"src":["ui/properties/tool.rs:209"]}
{"t":"rule","surface":"tool.editor","rule":"An invalid draft disables Apply and shows the core validate message.","owner":"viz_ui","kind":"validation","sentry":null,"src":["ui/properties/tool.rs:60"]}
{"t":"rule","surface":"tool.editor","rule":"A changed draft commits when the focus leaves the tool; an invalid one is dropped with a tracing warning.","owner":"viz_ui","kind":"undo","sentry":null,"src":["ui/properties/panel_apply.rs:14","ui/properties/panel_apply.rs:30"]}
{"t":"rule","surface":"tool.editor","rule":"Save to library is disabled while the draft is modified.","owner":"viz_ui","kind":"refusal","sentry":"unknown","src":["ui/properties/tool.rs:99"]}
{"t":"rule","surface":"tool.editor","rule":"A duplicate tool takes the name suffix ' (copy)'.","owner":"viz_controller","kind":"default","sentry":null,"src":["controller/events/model.rs:256"]}
{"t":"rule","surface":"tool.editor","rule":"Core refuses the removal of a tool that a toolpath uses; the controller shows a warning.","owner":"core","kind":"refusal","sentry":null,"src":["controller/events/model.rs:277"]}
{"t":"rule","surface":"machine.panel","rule":"SetMachine is sent only if max feed or max shank moved.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/properties/panel_apply.rs:406","ui/properties/machine_panel.rs:200"]}
{"t":"rule","surface":"machine.panel","rule":"An edited kinematics block stores per-axis accel and sets the scalar to the mean of the axes.","owner":"viz_ui","kind":"derivation","sentry":null,"src":["ui/properties/machine_panel.rs:474"]}
{"t":"rule","surface":"machine.panel","rule":"The jerk field defaults to 500 and the scalar accel is at least 1.","owner":"viz_ui","kind":"default","sentry":null,"src":["ui/properties/machine_panel.rs:394"]}
{"t":"rule","surface":"machine.panel","rule":"A machine undo step is pushed when the focus leaves the panel, if MachineProfile::same_as is false.","owner":"viz_ui","kind":"undo","sentry":"unknown","src":["ui/properties/panel_apply.rs:514"]}
{"t":"rule","surface":"machine.head","rule":"A successful head apply pushes HeadChange at once; the machine flush does not update its snapshot, so it also pushes MachineChange.","owner":"viz_ui","kind":"undo","sentry":null,"src":["ui/properties/panel_apply.rs:366","ui/properties/panel_apply.rs:514","ui/properties/mod.rs:1602"]}
{"t":"rule","surface":"machine.head","rule":"A new part goes below a trailing shelf, is Hard, has height 0 and a diameter from the last part or the unmodelled head diameter.","owner":"viz_ui","kind":"default","sentry":"a_new_part_goes_below_the_shelf_and_a_shelf_goes_last_h2","src":["ui/properties/head.rs:110","ui/properties/head.rs:120","ui/properties/head.rs:432"]}
{"t":"rule","surface":"machine.head","rule":"A part that becomes a shelf moves to the end of the list.","owner":"viz_ui","kind":"order","sentry":"a_new_part_goes_below_the_shelf_and_a_shelf_goes_last_h2","src":["ui/properties/head.rs:138"]}
{"t":"rule","surface":"machine.head","rule":"The part row summary text names width, height and kind.","owner":"viz_ui","kind":"format","sentry":"the_part_summary_names_the_width_height_and_kind_h2","src":["ui/properties/head.rs:94","ui/properties/head.rs:454"]}
{"t":"rule","surface":"machine.grbl_import","rule":"The parser needs all of $120-$122 for per-axis accel, takes max feed as max($110,$111) and counts ignored lines.","owner":"core","kind":"derivation","sentry":null,"src":["../../rs_cam_core/src/machine/kinematics.rs:498"]}
{"t":"rule","surface":"machine.grbl_import","rule":"Apply writes only the stated settings.","owner":"core","kind":"derivation","sentry":null,"src":["../../rs_cam_core/src/machine/kinematics.rs:288"]}
{"t":"rule","surface":"machine.grbl_import","rule":"The preview table lists only stated values and adds its own cautions (advisory arc tolerance, M6 ignored).","owner":"viz_ui","kind":"view","sentry":"the_grbl_preview_paints_every_fact_p6b","src":["ui/properties/machine_panel.rs:588","ui/properties/machine_panel.rs:743"]}
{"t":"rule","surface":"post.panel","rule":"Spindle speed is limited to 0..=60000 (existing values are clamped), safe Z to 0..=500, high feed to 500..=20000.","owner":"viz_ui","kind":"validation","sentry":null,"src":["ui/properties/post.rs:6"]}
{"t":"rule","surface":"post.panel","rule":"The shown safe Z is raised above the stock top by core effective_safe_z.","owner":"core","kind":"derivation","sentry":null,"src":["ui/properties/post.rs:6"]}
{"t":"rule","surface":"toolpath.shoe_row","rule":"A switch to Gap seeds the needed gap, else the normal gap of the head.","owner":"viz_ui","kind":"default","sentry":null,"src":["ui/properties/shoe_row.rs:58"]}
{"t":"rule","surface":"toolpath.shoe_row","rule":"Core refuses a gap below 0; the controller writes its own warning text.","owner":"viz_controller","kind":"refusal","sentry":null,"src":["controller/events/toolpath.rs:490"]}
{"t":"rule","surface":"shoe.run_sheet","rule":"The GUI groups plan rows into tool runs, picks names and marks a run low if a row is low.","owner":"viz_state","kind":"derivation","sentry":null,"src":["state/shoe_plan.rs:134"]}
{"t":"rule","surface":"toolpath.shoe_row","rule":"The GUI builds the auto text words from the plan row.","owner":"viz_state","kind":"format","sentry":"the_auto_text_reads_core_label_and_names_a_missing_row_h2","src":["state/shoe_plan.rs:190","state/shoe_plan.rs:227"]}
{"t":"rule","surface":"shoe.run_sheet","rule":"The plan is stale when a hash of head, setups, stock, tools, toolpath results and meshes changes.","owner":"viz_state","kind":"freshness","sentry":null,"src":["state/shoe_plan.rs:77"]}
{"t":"rule","surface":"library.tools","rule":"The name filter is a lower-case substring match done in the GUI.","owner":"viz_ui","kind":"view","sentry":null,"src":["ui/tool_library_modal.rs:245"]}
{"t":"rule","surface":"library.tools","rule":"Core checks each tool on load and write; one invalid tool refuses the whole catalog.","owner":"core","kind":"validation","sentry":"a_tool_outside_its_domain_is_refused_at_every_door_f029","src":["../../rs_cam_core/src/io/tool_library.rs:113"]}
{"t":"rule","surface":"library.tools","rule":"A catalog that fails to load is left out of the window with no message.","owner":"viz_controller","kind":"refusal","sentry":null,"src":["controller/events/model.rs:88"]}
{"t":"rule","surface":"library.machines","rule":"Save overwrites an existing machine file with no question.","owner":"core","kind":"default","sentry":null,"src":["../../rs_cam_core/src/io/machine_library.rs:124","controller/events/model.rs:226"]}
{"t":"hard","surface":"library.tools","what":"Local TOML files, whole-file rewrite, no lock or version","why":"Server data with many clients needs concurrency control; the GUI acts use an index from a snapshot.","src":["../../rs_cam_core/src/io/tool_library.rs:198","controller/events/model.rs:122"]}
{"t":"hard","surface":"library.machines","what":"Disk read and TOML parse in each frame","why":"Over a network this is a request in each frame.","src":["ui/machine_library_modal.rs:52","ui/machine_library_modal.rs:157"]}
{"t":"hard","surface":"tool.editor","what":"Cutter build and body profile in each frame","why":"The call is in core and the GUI worker helper; a draft is not in the session.","src":["ui/properties/tool.rs:575"]}
{"t":"hard","surface":"machine.grbl_import","what":"Native file dialog and local read","why":"A browser uses its own file input.","src":["ui/properties/machine_panel.rs:528","app/file_dialog.rs:318"]}
{"t":"hard","surface":"shoe.run_sheet","what":"Plan key uses Arc pointers and Debug strings; solver runs on the UI thread","why":"Pointer identity does not exist for a remote client.","src":["state/shoe_plan.rs:53","state/shoe_plan.rs:77"]}
{"t":"hard","surface":"post.panel","what":"One command for each frame of a drag","why":"Each frame is a server write.","src":["ui/properties/mod.rs:1563","ui/properties/mod.rs:1586"]}
```

## Notes

Marks: [C] read in the code, [I] inferred. Nothing was measured or run.

### Numeric write mechanisms [C]

1. Draft with a button: tool editor (`history.tool_draft`, Apply or navigate-away), head editor (`panels.head_editor`, Apply or Cancel), library tool edit (`ToolLibraryView.draft`, Save or Cancel).
2. Draft with commit on release or focus loss: machine dials and kinematics (`history.machine_draft`, `PanelEdit::committed`, `ui/properties/mod.rs:209`).
3. Command in each changed frame, no merge: post page. Undo is one step on leaving the page.
4. Command in each changed frame, with undo merge: shoe gap (`merge` = dragged and not the drag start).
5. Local text only: GRBL buffer.

A third draft type, `NumberDrafts` with `committed_number` (`ui/import_modal.rs:50`), exists but no surface in this area uses it.

### Library files [C]

- Format: one `<name>.toml` for each catalog (`[[tools]]`) and for each machine (`MachineProfile`). Names with `/`, `\`, `..` or empty are refused (`core/io/named_toml_library.rs`).
- Folder, in order (`core/settings/paths.rs:110`): env `RS_CAM_TOOL_DIR` or `RS_CAM_MACHINE_DIR`; settings `[paths] tool_library` or `machine_library`; `<config>/tools` or `<config>/machines`.
- `<config>` (`core/settings/paths.rs:63`): `XDG_CONFIG_HOME/rs_cam`, else `HOME/.config/rs_cam`, else `APPDATA/rs_cam`, else `USERPROFILE/.config/rs_cam`.
- The paths sit in a process-global `RwLock` cache (`paths.rs:174`). Preferences edits them.
- Readers: GUI controller and panels, MCP (`app/mcp/project.rs`, `app/mcp/commands.rs`), CLI. Production writers: only the GUI controller (`controller/events/model.rs:122-245`). Tests also write.
- Two writers: each operation reads the whole file, changes it and writes it. The last write wins. `rename` checks `exists()` and then renames. `move_tool` is two writes and is not transactional. A second process does not refresh the window snapshot.
- A project stores a copy of the tool or machine. It has no live link to the library.

### GRBL `$$` import [C]

- Text in: paste, type, or file (filter txt, nc, gcode, cfg). A read failure goes to `grbl.status`.
- Parse: `GrblImport::from_grbl_settings` (`core/machine/kinematics.rs:498`), cached until the text changes. Known keys: 11, 12, 30, 31, 32, 110-112, 120-122, 340-342, 394. It also detects firmware, mist output and spindle drive.
- Preview: `grbl_preview`, a table of stated values only. `is_recognized` false gives "No GRBL settings recognised in this text.".
- Apply: `imp.apply_to(draft)` then `Command::ImportMachineSettings`; the buffer clears and the status says "Imported $$ settings".

### `state/panels.rs` drafts [C]

| Field | Holds | Writers | Commits or clears |
|---|---|---|---|
| machine_save_name | Save-as name | machine_panel.rs:89-113 | cleared on Save or toggle |
| grbl | dump text, status, parse cache | machine_panel.rs:528-579, app/file_dialog.rs:318 | Clear or Apply |
| tool_new_catalog | new catalog name | tool.rs:131-155 | Save or toggle |
| pending_setup_removal | setup delete confirm | events/model.rs, events/mod.rs:441 | confirm, cancel, project load |
| stock_change_editor | stock change draft and refusal | properties/mod.rs:1835, events/model.rs, MCP stock_changes | apply, cancel, MCP edit |
| obstacle_editor | obstacle draft and refusal | properties/mod.rs:1795, events/model.rs, MCP obstacles | apply, cancel, forget_obstacle |
| head_editor | head draft and refusal | machine_panel.rs:290-355 | Apply, Cancel, draft equals stored, undo |
| head_part_open | open part row | machine_panel.rs:302-349 | row click |
| selected_pin | pin index | app/viewport.rs:820, properties/mod.rs:1484 | click elsewhere |
| pin_wizard | wizard state | properties/mod.rs:1507, pin_wizard.rs | wizard close |
| import_dialog | import choices and preview model | controller/io.rs:125-156, import_modal.rs | cancel, commit, project load |
| join_all_mm | join tolerance (default 0.5) | model_sim_panels.rs:442 | set value stays |
| drawing_popover | 2D item popover | app/viewport.rs, controller/io.rs:341 | close |
| pick_menu | pick candidate menu | app/viewport.rs:1108 | pick or close |
| number_drafts | value in flight | import_modal.rs, model_sim_panels.rs | on release or focus loss |
| heights_refusal | timed refusal text (4 s) | toolpath panel | times out |
| containment_autocorrect | correction note state | toolpath panel | panel logic |
| envelope_candidates | feeds plot candidates | toolpath panel, events/mod.rs:1208 | cleared on apply |
| card_limits_open, passes_charts_open | drawer toggles | toolpath panel, MCP view.rs | view state |
| focus_name | focus the Name field once | events/mod.rs:505 | consumed by the panel |

`install_project` (`controller/io.rs:586-611`) clears the history, `pending_setup_removal` and `import_dialog`. It does not set `panels` to the default. So `head_editor`, `stock_change_editor`, `obstacle_editor`, `grbl` and `pin_wizard` can stay after an open or a new project [C]. The effect on each surface was not run [I].

### Other facts [C]

- Add, duplicate and remove of a tool push no undo step.
- The library tool form calls no `validate()` and shows no banner. Core refuses an invalid tool and the controller shows an error.
- `ImportMachineFromLibrary` pushes no step itself. Undo exists only if the Machine page holds a snapshot; from the window with another focus there is possibly no step.
- `state/job.rs` has no tool or machine surface. It holds `SetupFrame` transforms and `obstacle_display_extent` (a GUI derivation for picking, `state/job.rs:169`).

## Not covered

- `controller.rs`: not read in full. I searched the event names; the handlers of this area are in `controller/events/`.
- `ui/setup_panel.rs`, `ui/setup_deletion_modal.rs`, `ui/pin_wizard.rs`, `ui/import_modal.rs`, `app/viewport.rs`: other areas; I read or searched only the draft and tool entry points.
- MCP handlers for machine, head and tool writes: located in `app/mcp/commands.rs`, not audited.
- The sentry test files were not read, except the names found by search.
- The GUI was not started. No behaviour was observed.
