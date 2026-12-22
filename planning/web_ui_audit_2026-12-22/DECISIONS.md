# Decisions for the operator

## Ruled by the operator (2026-12-22)

| # | Ruling | Effect on the design |
|---|---|---|
| D1 | The browser interface replaces egui. One build serves the browser and a desktop shell (Tauri or similar) | The shell holds no rules and no second interface. egui stays only until the browser interface has equal function |
| D2 | One user and one AI. No multi-user work | No rights, presence or per-person undo. The user and the AI are still two clients of one project, so revisions and conflict checks stay |
| D3 | The cloud is out of scope. The app runs on the operator's PC | No sign-in, accounts, quotas or cloud storage. One local host process |

## Ruled by the operator (2026-12-23)

| # | Ruling | Effect on the design |
|---|---|---|
| D10 | A Setup edit applies at once, and `Ctrl Z` takes it back. Only the pins keep `Apply` | The engine host must give undo for each Setup edit. The pins add drills, so they stay one step |
| D11 | The simulation timeline shows the job by time, not by number of moves | The host gives the time of each move or sample to the client |
| D12 | Readiness counts one finding for each kind, not one for each operation | One function groups the findings. The row names the operations |
| D13 | During a new simulation run, only a picture of the old result stays on the screen | The host can release the old stock when a run starts. Measure the memory in the engine work |

## Open

The lead's recommendation is first in each row. The choice of shell (D9) waits
for proof P3.

| # | Question | Recommendation | Reason | If you choose the other |
|---|---|---|---|---|
| D4 | Which language for the browser client? | TypeScript, with types generated from Rust | Most 3D, form and test tools; an agent can review it easily | Rust client: shares types directly, with fewer ready components |
| D5 | What does undo cover? | Each project change, MCP included | Today delete and MCP writes have no undo | Keep today's scope: agents can change a project with no way back |
| D6 | Where do model files live? | Keep the local paths for now. The API names a file by id, and only the host knows the path | Local use needs no store, and a store can come later with no API change | Copy each model into the project now: a project moves between PCs, but a changed source file needs a manual update |
| D7 | How many simulation playheads? | One, shared by the user and the AI | It keeps one live stock in memory, as today | One for each window: up to 272 MB more for each |
| D8 | When a check finds a problem, does the app stop? | Warn and ask, the same in each client | Your ruling is "findings warn"; today the wizard blocks until an override and MCP refuses a coarse cell | Keep the differences: each client has its own rule |
| D9 | Which desktop shell? | Decide after P3. Use Chrome until then | Tauri on Linux uses WebKitGTK, and its 3D speed on this PC is not measured. Electron includes Chromium but is larger | Choose Tauri now: a 3D fault in WebKitGTK can appear late |

None of the open rows stops the engine host work.
