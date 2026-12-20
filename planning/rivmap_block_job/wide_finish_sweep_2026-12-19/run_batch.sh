#!/usr/bin/env bash
# Run one batch of variants with the HEAD CLI. Heavy output goes to ~/.cache/rs_cam_wide/sweep/<batch>.
# Use: run_batch.sh <batch> <keep-through op id> [base.toml]
# A ladder variant adds no op id: its base must hold ops 44 and 45 (fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml,
# or variants/j/j_base_ladder_01.toml for the 0.1 mm cell).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
CLI="${CLI:-/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_head}"
B="$1"; KEEP="$2"; BASE="${3:-$HERE/../nz_wanaka_wide.toml}"
OUT="$HOME/.cache/rs_cam_wide/sweep/$B"
mkdir -p "$OUT"
avail=$(free -g | awk '/^Mem:/ {print $7}')
echo "available GiB: $avail"
if [ "$avail" -lt 20 ]; then echo "under 20 GiB available: wait"; exit 3; fi
/usr/bin/time -v timeout 14400 "$CLI" variants --memory-limit 16GiB --base "$BASE" --setup "3 Front" \
  --keep-through "$KEEP" --variants-file "$HERE/variants/$B/variants.json" --output-dir "$OUT" \
  --jobs 1 --emit-gcode --deviations --summary >"$OUT/stdout.log" 2>"$OUT/stderr.log"
echo "exit $?"
