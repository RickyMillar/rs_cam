#!/usr/bin/env bash
# Stage 0K, the R3 tier (op 44 of nz_wanaka_wide_r3_r1_auto.toml = sweep a_base):
# (1) the stock before op 44 (ops 44, 45, 24 disabled; --deviations top_z);
# (2) the whole job with simulation.json. Output: ~/.cache/rs_cam_wide/0k/{pre44,trace_r3}
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
BASE="$REPO/planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml"
CLI="$REPO/target/release/rs_cam_cli"
check() { avail=$(free -g | awk '/^Mem:/ {print $7}'); echo "available GiB: $avail";
  if [ "$avail" -lt 20 ]; then echo "under 20 GiB available: wait"; exit 3; fi; }
OUT="$HOME/.cache/rs_cam_wide/0k/pre44"; mkdir -p "$OUT"
python3 "$HERE/make_variant.py" "$BASE" "$OUT/r3_pre44.toml" 44 45 24
printf '[{"name": "r3_pre44", "project": "%s"}]\n' "$OUT/r3_pre44.toml" >"$OUT/variants.json"
check
/usr/bin/time -v timeout 3600 "$CLI" variants --memory-limit 16GiB --base "$BASE" --setup "3 Front" \
  --keep-through 20 --variants-file "$OUT/variants.json" --output-dir "$OUT" --jobs 1 --deviations \
  --summary >"$OUT/stdout.log" 2>"$OUT/stderr.log"
OUT="$HOME/.cache/rs_cam_wide/0k/trace_r3"; mkdir -p "$OUT"
check
/usr/bin/time -v timeout 3600 "$CLI" project "$BASE" --output-dir "$OUT" --summary --memory-limit 16GiB \
  --sim-artifact --emit-gcode "$OUT/job.nc" >"$OUT/stdout.log" 2>"$OUT/stderr.log"
echo "exit $?"
