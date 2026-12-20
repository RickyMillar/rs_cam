#!/usr/bin/env bash
# Stage 0K run 4: the R3 + R1 job with op 44 max depth "off" (sweep a_t0off),
# whole job with simulation.json: the op 44 finish air with no extra cuts.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
OUT="$HOME/.cache/rs_cam_wide/0k/trace_r3_off"; mkdir -p "$OUT"
# line 1715 is the max depth of op 44 (id = 44, "Finish tier 0 scallop (R3.2)")
sed '1715s/^max_depth_of_cut = "auto"$/max_depth_of_cut = "off"/' \
  "$REPO/planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml" >"$OUT/r3_t0off.toml"
diff "$OUT/r3_t0off.toml" "$REPO/planning/rivmap_block_job/wide_finish_sweep_2026-12-19/variants/a/a_t0off.toml" | grep -v '^[<>] *#' | grep '^[<>] *[a-z]' || echo "same settings as a_t0off"
avail=$(free -g | awk '/^Mem:/ {print $7}'); echo "available GiB: $avail"
if [ "$avail" -lt 20 ]; then echo "under 20 GiB available: wait"; exit 3; fi
/usr/bin/time -v timeout 3600 "$REPO/target/release/rs_cam_cli" project "$OUT/r3_t0off.toml" --output-dir "$OUT" \
  --summary --memory-limit 16GiB --sim-artifact >"$OUT/stdout.log" 2>"$OUT/stderr.log"
echo "exit $?"
