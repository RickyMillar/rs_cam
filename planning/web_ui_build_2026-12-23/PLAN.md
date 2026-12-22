# Web interface: the real build

Date: 2026-12-23, start 01:20. Goal, in the operator's words: "you have till
the morning to see if you can make this into a real implimentation and test it
well". The operator has no time to test the sketch and trusts the lead.

## Scope of this night

- A browser interface that drives the real engine: `Setup`, `Toolpaths`,
  `Simulation`, `Readiness` with export. Look and content of the sketch
  `../web_ui_design_2026-12-22/r3.html`.
- egui stays and does not change its behaviour. Nothing is removed.
- No commit. No desktop shell yet (D9 waits for proof P3).

## Design

1. **Host.** One new program, `rs_cam_web`. It builds the present application
   type with no window (`RsCamApp::headless`) and runs its off-frame pump on
   one thread. So the browser, the AI and egui use the same controller,
   workers and `ProjectSession::apply`. No CAM rule is copied.
2. **Place.** The code is in `crates/rs_cam_viz/src/web/` behind the feature
   `web`. The move to a crate without egui (map section 2) comes later. It does
   not change the wire.
3. **AI.** The same program serves the present MCP tools at `/mcp`. The AI in
   the terminal and the browser then work on one open project.
4. **Undo.** The host keeps one snapshot for each changed step, for each
   author (D5, D10). A snapshot shares the large data by `Arc`.
5. **Client.** `web/`: TypeScript, React, Vite, three.js (D4). The program
   serves the built files from one address.

## Files and owners

| Part | Owner |
|---|---|
| `crates/**`, `API.md`, this file | lead |
| `web/**` | agent `design-directions`, then the lead |

## Log

- The engine program, the page and the agent door run. How to start: `scripts/web_ui.sh PROJECT.toml`.
- Real jobs: rivmap100 (the G-code is equal to the CLI, md5 `59341e595eec3b048dc92a6681282ee2`), a job made from
  zero in the browser (equal to the CLI), and the wide wanaka block (18 toolpaths, 1.34 million moves).
- The wanaka job showed costs that the small jobs hide. The G-code of this job is equal to the CLI (46.5 MB).

  | Cost | Before | After | Change |
  |---|---|---|---|
  | One answer of the idle engine | 3 s | 1 ms | core keeps each placement of the run against its envelope and each path hash (`PlacementMemo`); the periodic copy of the agent answers takes at most 2 % of the thread |
  | The stock after one toolpath | 586 MB, 3.3 s | 119 MB, 0.4 s | the view asks for at most 2 million cells, a thumbnail for 60,000 (`fineness`); the mesh is made away from the engine thread |
  | The load charts, second read | 3.7 s | from the cache | `LoadCharts` |
  | One picture of the playback | 238 MB, 0.5 s | 30 MB, 0.12 s | the live mesh is coarser while the playhead moves |
  | No answer after a simulation | 51 s | 35 s | the rows of the load report build in parallel. The rest is the feed modulation and the grading on the engine thread; the desktop has the same wait |

  The first two changes in core also help the desktop.
- Defects of the product that this work found and corrected: a project opened by a relative path saved wrong model
  paths; a change of the tool type could give an invalid tapered ball or bull nose tool.
- Defect of this work, corrected: an undo in the middle of a run left the plan open for ever
  (`a_restored_project_closes_the_plan_in_flight`).
- Defect of this work, corrected: `Model` in Toolpaths kept the old place after a change of the stock corner
  (`project.stock_origin`). The check part `setupRest` covers it and the Setup controls that had no check.
- Known limits: undo drops the simulation; a killed engine loses the edits that are not saved; the picture tools of
  the agent (`screenshot_gui`, `ui_input`) need the desktop window. Gaps to the desktop: `web/OPEN.md`.
- Not run: the core full gate (it needs the go-ahead of the operator).
