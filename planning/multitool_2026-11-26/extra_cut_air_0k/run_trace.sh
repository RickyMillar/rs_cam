#!/usr/bin/env bash
# Stage 0K run 2: the whole R1 one-tier job with the per-sample cut trace
# (simulation.json, many GB) and the G-code. Output: ~/.cache/rs_cam_wide/0k/trace_r1
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
TOML="$REPO/planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r1.toml"
OUT="$HOME/.cache/rs_cam_wide/0k/trace_r1"
mkdir -p "$OUT"
avail=$(free -g | awk '/^Mem:/ {print $7}')
echo "available GiB: $avail"
if [ "$avail" -lt 20 ]; then echo "under 20 GiB available: wait"; exit 3; fi
/usr/bin/time -v timeout 3600 "$REPO/target/release/rs_cam_cli" project "$TOML" --output-dir "$OUT" \
  --summary --memory-limit 16GiB --sim-artifact --emit-gcode "$OUT/job.nc" >"$OUT/stdout.log" 2>"$OUT/stderr.log"
echo "exit $?"
