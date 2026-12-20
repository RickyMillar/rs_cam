#!/usr/bin/env bash
# Stage 0K run 1: the stock BEFORE op 45 (R1 one-tier job). A variant of
# nz_wanaka_wide_r1.toml with op 45 and op 24 disabled; --deviations writes
# the setup's final column tops (top_z) = the stock that op 45 starts from.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
BASE="$REPO/planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r1.toml"
OUT="$HOME/.cache/rs_cam_wide/0k/pre45"
mkdir -p "$OUT"
python3 "$HERE/make_variant.py" "$BASE" "$OUT/r1_pre45.toml" 45 24
cat >"$OUT/variants.json" <<J
[{"name": "r1_pre45", "project": "$OUT/r1_pre45.toml"}]
J
avail=$(free -g | awk '/^Mem:/ {print $7}')
echo "available GiB: $avail"
if [ "$avail" -lt 20 ]; then echo "under 20 GiB available: wait"; exit 3; fi
/usr/bin/time -v timeout 3600 "$REPO/target/release/rs_cam_cli" variants --memory-limit 16GiB \
  --base "$BASE" --setup "3 Front" --keep-through 20 --variants-file "$OUT/variants.json" \
  --output-dir "$OUT" --jobs 1 --deviations --summary >"$OUT/stdout.log" 2>"$OUT/stderr.log"
echo "exit $?"
