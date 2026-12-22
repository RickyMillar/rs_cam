# Coverage of the audit surfaces

Each `surface` row of the audit has one row here. `shown` gives the place in `r3.html`. `later` gives the reason.
The script `checks/coverage.mjs` compares this table with `planning/web_ui_audit_2026-12-22/areas/`. It fails on a missing, a double or an unknown id.

Areas in this table: A01, A02, A03, A04, A05, A06, A07, A08, A09

| Surface | State | Place in the page, or the reason |
|---|---|---|
| setup.rail | shown | Setup workspace, strip at the bottom: setup cards, then Project, Models and Tools |
| setup.setup_card | shown | Setup workspace, strip: one card for each setup, with a picture of the stock in its real orientation. The hover text has the orientation, the work zero and the workholding |
| setup.remove_modal | shown | Setup inspector, "Delete setup", then the dialog |
| setup.stock | shown | Strip, Project, "Stock" |
| setup.setup | shown | A click on a setup card |
| setup.stock_changes | shown | Setup inspector, "Stock changes". A click on a row opens its editor |
| setup.obstacle_list | shown | Setup inspector, "Obstacles" |
| setup.obstacle | shown | A click on an obstacle, in the list or in the 3D view |
| setup.model | shown | Strip, "Models", one row |
| setup.import_dialog | shown | Strip, "Models", the plus button. The files are samples |
| setup.pin_wizard | shown | Strip, Project, "Pins", or Stock inspector, "Set up pins". Steps "1. Dowels" and "2. Place" |
| setup.pins_block | shown | Stock inspector, "Alignment pins" |
| setup.pin_plan_view | shown | Pin inspector, step 2, and its larger view |
| setup.pin_flip_view | shown | Pin inspector, step 1, and Stock inspector |
| setup.pin_marks | shown | 3D view of the Setup workspace: dowels, sizes, flip axis and the wrong place of the pins |
| setup.obstacle_marks | shown | 3D view of the Setup workspace: solid obstacles with a clearance line |
| setup.getting_started | shown | Strip, "Getting started", then the dialog |
| setup.load_warnings | shown | Strip, "1 warning", then the dialog (sample data, 14 operations). The same dialog opens from the mark in the top bar |
| tool.editor | shown | Strip, "Tools", one row |
| machine.panel | shown | Strip, Project, "Machine" |
| machine.head | shown | Machine inspector, "Head and dust shoe" |
| machine.grbl_import | shown | Machine inspector, "Import GRBL $$" |
| post.panel | shown | Strip, Project, "Output" |
| toolpath.shoe_row | shown | Inspector of an operation, "Heights", "Dust shoe". The head of the real project has no shoe: the row then has a link to the machine |
| shoe.run_sheet | shown | Readiness panel, "Run sheet": one row for each tool or shoe change, with its toolpaths, the shoe setting and the word "low" |
| library.tools | shown | Strip, "Tools", "Library" |
| library.machines | shown | Machine inspector, "Library" |
| toolpaths.list | shown | Toolpaths workspace, "Run order" at the bottom: a picture for each operation, setups, states and dependency lines |
| toolpaths.row_menu | shown | A right click on a picture in the run order, `Shift F10`, or the button "More acts" in the inspector |
| toolpaths.add_menu | shown | Run order, the plus button. 25 operations in five groups, each with a small picture of the cut |
| inspector.toolpath | shown | Inspector of an operation: name, tool, state and findings, "Generate" |
| inspector.toolpath.geometry | shown | Inspector, "Geometry". The model has no flat face, so the page has no list of faces |
| inspector.toolpath.passes | shown | Inspector, "Passes". Four operations have their own fields. The others show the fields of the nearest one, with the mark "sample data" |
| inspector.toolpath.heights | shown | Inspector, "Heights" |
| inspector.toolpath.linking | shown | Inspector, "Linking" |
| inspector.selection_list | shown | Inspector, "Geometry", "Items to cut", and "Boundary" with the choice "Selection" |
| viewport.pick_bar | shown | Inspector, "Geometry", "Pick". The bar takes the place of the view bar |
| viewport.pick_menu | shown | A right click on an item while the pick is on |
| viewport.tab_bar | shown | Inspector of a Profile, "Geometry", "Tabs", "Place by hand" |
| feeds.speed_controls | shown | Inspector, "Passes", below the feed rate chart |
| feeds.recommendation | shown | Inspector, "Passes", "Recommendation": now and suggested, "Speeds only" and "Apply all" |
| feeds.limits_drawer | shown | Inspector, "Passes", the row with the number of limits |
| feeds.emitted_line | shown | Inspector, "Passes", the line "Program", and Simulation, "Metrics" |
| feeds.envelope_plot | shown | Inspector, "Passes", "Safe cut" or "Safe width", and its larger view |
| feeds.nomogram | shown | Inspector, "Passes", "Feed rate and spindle", and its larger view |
| feeds.operating_point | shown | Simulation inspector, "Metrics": the playhead in the chart of width and depth, and the values at the playhead |
| feeds.spindle_policy | shown | Inspector, "Passes", "Recommendation", "Spindle policy" and "RPM ceiling" |
| feeds.why_hovers | shown | Hover text on the rows of "Recommendation" and of the limits. The page has the texts of four operations |
| feeds.pills | shown | The small bolt beside a field in "Passes" |
| feeds.vendor_window | shown | Inspector, "Passes", "Vendor data" |
| feeds.project_rollup | shown | "Recommendation", "Project feeds", then the dialog |
| feeds.entry_preview | shown | Inspector, "Linking" |
| feeds.notices | shown | The message after "Apply". It names each operation that has no suggestion |
| feeds.project_scatter | shown | The dialog "Feeds of the project", on the left |
| project.lifecycle | shown | The project menu at the left of the top bar: "New project", "Open…", the last projects, "Save", "Save as…" |
| project.unsaved | shown | The dot beside the project name, then the dialog "Save the changes to …?" before a new or another project |
| project.load_warnings | shown | Setup workspace, the warning row at the top of the strip, then the dialog with one button for each cause |
| project.load_refusal | shown | The dialog "… is not opened". To see it: project menu, "old_tray" |
| io.import_dialog | shown | Setup workspace, "Import model", then a drawing: units and stock Z |
| export.readiness_panel | shown | Readiness, on the right: the verdict with its one button, the findings, the checks, the run sheet |
| export.feeds_window | shown | Readiness, "Feed rates", "Open": the chart, the table, sort, and "Apply" for one, for the selected and for all |
| export.preflight | shown | The checks in Readiness. "Export G-code" asks for confirmation and lists each open point. The button is red then, and never disabled |
| export.wizard | shown | Readiness, the panel "Export": controller, files, coordinates, tool change, setup pauses. The G-code is always visible, and the button exports |
| export.menu_outputs | shown | The panel "Export": "One file", "Per setup" and "Per toolpath" in "Files"; the buttons "Setup sheet" and "SVG preview" |
| export.run_book | shown | The panel "Export", "Run book" |
| planner.dialog | shown | Toolpaths, "+", "Plan several finishing tools…" |
| shell.window | shown | The browser tab. Its title has the project name, a star for unsaved changes, and the step of a run |
| shell.menu | shown | The project menu for File, Edit and Help. The acts of Toolpath, Tools, Simulation and View are in their workspaces and in the view bar. Not here: "Quit", "Save a screenshot" |
| shell.shortcuts_keys | shown | The keys in the window "Keyboard and mouse". Not here: the overlay keys S, P, R and X, the colour keys, and F12 |
| shell.workspace_bar | shown | Top bar: four workspaces, the findings, the state of the toolpaths and of the simulation. A run has its step, time and "Cancel" in the title row of the strip |
| shell.status_bar | shown | The top bar and the title row of the strip hold its rows: verdict, warnings, unsaved dot, step of the run. There is no bar at the bottom |
| shell.layout.setup | shown | Setup workspace |
| shell.layout.toolpaths | shown | Toolpaths workspace |
| shell.layout.simulation | shown | Simulation workspace |
| shell.layout.readiness | shown | Readiness workspace. It has the 3D view also |
| shell.shortcuts_window | shown | Project menu, "Keyboard and mouse", or the key ? |
| shell.unsaved_guard | shown | The dialog before "New project" and "Open". When the tab closes, the browser must ask: the page does not do this yet |
| shell.load_warnings | shown | The dialog after "Open", and the mark in the top bar until the warnings are closed |
| shell.load_refusal | shown | The dialog "… is not opened": each old setting with its fix, "Copy the text", "Close" |
| shell.plan_resolution | shown | The dialog "The simulation needs smaller cells" before a run. To see it: Test states |
| shell.toasts | shown | The messages at the top right of the 3D view, with a button to close each one |
| shell.status_message | shown | The black message at the bottom. It stays 2.2 s, not 5 s |
| shell.preferences | shown | Project menu, "Preferences…": seven groups. Not here: the size of the window and the present mode, because a web page has none |
| shell.file_dialog | shown | The dialogs "Open a project", "Save the project as" and "Import a model". The lists are samples: the page reads no file |
| toolpath.passes.op_editor | shown | Inspector, "Passes". Face, Adaptive 3D, Scallop and Project Curve have their own fields. The other 21 kinds show the nearest one, with the mark "sample data" |
| toolpath.passes.op_diagram | shown | Inspector, "Passes": the pattern of Face and the cut of four kinds. The plus menu has a small picture for each kind |
| toolpath.passes.profile_tabs | shown | Inspector of a Profile, "Geometry", "Tabs" |
| toolpath.passes.claims | later | No project here has a Unified Finish, and `data/` has no reply for one. The page has "Stock it reads" and "Rest regions" only |
| toolpath.passes.area_regions | later | The order by area is not a field in the page. `data/` has no region map |
| toolpath.heights.diagram | shown | Inspector, "Heights": drag a line. The planes are in the 3D view also |
| toolpath.heights.rows | shown | Inspector, "Heights": each line has its value, "Auto" and its reference |
| toolpath.linking | shown | Inspector, "Linking" |
| toolpath.linking.diagrams | shown | Inspector, "Linking": each diagram opens with its switch |
| toolpath.geometry.boundary | shown | Inspector, "Geometry", "Boundary". "Reach of the tool" is in "Input" there |
| sim.run_controls | shown | "Run Simulation" in the top bar and in the inspector. Resolution, trace and feed modulation: "Project", "Settings of the run" |
| sim.run_order | shown | The names in the timeline. During a run, the pictures of the run order take their place |
| sim.outline | later | A tool for the generator, not for the cut. "Navigate" names the span at the playhead, and the timeline has the depth passes. The tree is not drawn |
| sim.timeline.hud | shown | The pills above the timeline: a click goes to the first place |
| sim.timeline.transport | shown | The buttons, the time and the speed above the timeline |
| sim.timeline.track | shown | The timeline: names, depth passes and marks. **The scale is time. The app uses the move number** |
| sim.inspector | shown | Inspector of the Simulation workspace, with the same four tabs |
| sim.inspector.focus_card | shown | "Warnings": the open row has the details, "Previous place" and "Next place" |
| sim.metrics | shown | "Metrics" |
| sim.cut_chart | shown | "Metrics", "Width and depth of the cut". A click on a cell moves the playhead |
| sim.cut_groups | shown | "Metrics", the table of the limits by cut group |
| sim.warnings | shown | "Warnings" |
| sim.navigate | shown | "Navigate" |
| sim.project | shown | "Project" |
| sim.trace_modal | shown | The wave button on each of the four load charts. The line is sample data |
| sim.view.stock | shown | The stock in the 3D view at the playhead |
| sim.view.tool | shown | The tool in the 3D view at the playhead. Its colour does not show the deflection |
| sim.view.collisions | later | No project here has a collision, so no place is known. The count is in the timeline and in Readiness |
| sim.view.notices | shown | The line below the view bar says what the view shows |
| sim.view.semantic | later | A tool for the generator, with the same reason as `sim.outline` |
| viewport.canvas | shown | The 3D view in all four workspaces |
| viewport.view_cube | shown | Top left. The keys 1 to 4 also set the view |
| viewport.projection_toggle | later | The 3D view of the sketch has perspective only |
| viewport.dock | shown | The view bar at the top. Not here: the switches for the grid and for each guide, and the opacity of the stock. Their start values are in the preferences |
| viewport.legend | shown | Below the view bar when the colour is Deviation or Height. Not here: the legends for moves, engagement and rest |
| viewport.rest_confirm | shown | Inspector, "Geometry", "Rest regions it gives", "Calculate". It starts at once: no question comes first |
| viewport.drawing_popover | shown | Setup, a drawing in "Models", "Open shapes": join one gap or all gaps. It is in the panel, not in the 3D view |
| viewport.hover_tips | shown | The name and the size of an item during a pick, and the name of an obstacle. Not here: the text for one move |
| viewport.screen_labels | shown | 3D view: axes, pin numbers and sizes, height planes, names of the items. Not here: the names of the regions |
