#!/usr/bin/env bash
# Run one batch of stage-1 variants with the frozen CLI. Heavy output: ~/.cache/rs_cam_wide/territory/<out>.
# Use: run.sh <batch> <keep-through op id> [out name] [variants.json]
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
CLI=/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_fix
B="$1"; KEEP="$2"; OUTN="${3:-$B}"; VJ="${4:-$HERE/variants/$B/variants.json}"
OUT="$HOME/.cache/rs_cam_wide/territory/$OUTN"
mkdir -p "$OUT"
avail=$(free -g | awk '/^Mem:/ {print $7}')
echo "available GiB: $avail"
if [ "$avail" -lt 20 ]; then echo "under 20 GiB available: wait"; exit 3; fi
/usr/bin/time -v timeout 14400 "$CLI" variants --memory-limit 16GiB --base "$HERE/base_territory.toml" --setup "3 Front" \
  --keep-through "$KEEP" --variants-file "$VJ" --output-dir "$OUT" \
  --jobs 1 --emit-gcode --deviations --summary >"$OUT/stdout.log" 2>"$OUT/stderr.log"
echo "exit $?"
