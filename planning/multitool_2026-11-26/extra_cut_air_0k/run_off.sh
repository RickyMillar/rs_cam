#!/usr/bin/env bash
# Stage 0K run 3: the R1 one-tier job with max depth "off" (sweep d_r1only_off),
# whole job with simulation.json: the finish air with no extra cuts.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
OUT="$HOME/.cache/rs_cam_wide/0k/trace_r1_off"; mkdir -p "$OUT"
sed 's/^max_depth_of_cut = "auto"$/max_depth_of_cut = "off"/' \
  "$REPO/planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r1.toml" >"$OUT/r1_off.toml"
grep -c 'max_depth_of_cut = "off"' "$OUT/r1_off.toml"
avail=$(free -g | awk '/^Mem:/ {print $7}'); echo "available GiB: $avail"
if [ "$avail" -lt 20 ]; then echo "under 20 GiB available: wait"; exit 3; fi
/usr/bin/time -v timeout 3600 "$REPO/target/release/rs_cam_cli" project "$OUT/r1_off.toml" --output-dir "$OUT" \
  --summary --memory-limit 16GiB --sim-artifact >"$OUT/stdout.log" 2>"$OUT/stderr.log"
echo "exit $?"
