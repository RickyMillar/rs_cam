#!/usr/bin/env bash
# Start the browser UI: build the host and the page, then serve them.
#   scripts/web_ui.sh [PROJECT.toml] [--port N]
# The page:      http://127.0.0.1:8770/
# An agent:      http://127.0.0.1:8770/mcp  (MCP over HTTP)
# Ctrl+C stops the host. Save first: the host does not ask.
set -euo pipefail
FROM="$PWD"
cd "$(dirname "$0")/.."
scripts/cargo_lane.sh build --profile release-fast -p rs_cam_viz --features web --bin rs_cam_web
if [ ! -d web/node_modules ]; then npm --prefix web ci; fi
npm --prefix web run build
ROOT="$PWD"
cd "$FROM"
exec "$ROOT/target/release-fast/rs_cam_web" --page "$ROOT/web/dist" "$@"
