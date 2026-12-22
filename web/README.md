# rs_cam in the browser

The page of the program `rs_cam_web`. Start both from the root of the repository:

```
scripts/web_ui.sh [PROJECT.toml] [--port N]
```

The page is at `http://127.0.0.1:8770/`. An agent uses `http://127.0.0.1:8770/mcp`.

| Folder | Content |
|---|---|
| `src/api` | the calls to the engine and their types |
| `src/state` | the state of the engine, the state of the page, and the writes |
| `src/setup`, `toolpaths`, `run`, `sim`, `findings`, `ready` | the four workspaces |
| `src/view` | the 3D view |
| `src/ui`, `charts`, `styles` | shared controls, charts and styles |
| `checks` | the checks in a real browser with a real engine |

- `npm run build`: types and the files in `dist`.
- `npm test`: unit tests.
- `npm run check [part]`: the checks. They need the `release-fast` build of `rs_cam_web` and Chrome. They use a
  temporary home folder.

The contract of the wire is `planning/web_ui_build_2026-12-23/API.md`. `OPEN.md` lists what the page does not have yet.
