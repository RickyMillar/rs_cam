#!/usr/bin/env bash
# Development only: put a built host in place of the one on port 8770.
#   restart_host.sh [release-fast|release] [PROJECT.toml]
set -eu
cd "$(dirname "$0")/../../.."
W=planning/web_ui_build_2026-12-23/work
mkdir -p "$W/bin"
PID=$(ss -ltnpH 'sport = :8770' | sed -n 's/.*pid=\([0-9]*\).*/\1/p' | head -1)
if [ -n "$PID" ]; then kill "$PID"; while kill -0 "$PID" 2>/dev/null; do sleep 0.1; done; fi
command cp -f "target/${1:-release-fast}/rs_cam_web" "$W/bin/rs_cam_web" </dev/null
setsid nohup "$W/bin/rs_cam_web" "${2:-$W/rivmap100/rivmap100.toml}" > "$W/host.log" 2>&1 </dev/null &
for _ in $(seq 60); do curl -sf -o /dev/null http://127.0.0.1:8770/api/state && break; sleep 0.2; done
tail -1 "$W/host.log"
