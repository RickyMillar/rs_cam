#!/usr/bin/env bash
# Times the exported wanaka front R1 scallop finish (cut 2026-11-25) over a grid of
# X/Y acceleration and junction deviation. Z accel keeps today's ratio (550/1200).
# Rapid rates stay at today's 15000/15000/2500. Usage: run_grid.sh <finish.nc> <scratch dir>
set -euo pipefail
F=$1; S=$2; HERE=$(cd "$(dirname "$0")" && pwd); CLI=$HERE/../../target/release/rs_cam_cli
mkdir -p "$S/cfg/rs_cam/machines"
t() { XDG_CONFIG_HOME=$S/cfg "$CLI" nc-time --machine "$1" "$2" 2>&1 | awk '/\.nc$/{print $1}'; }
echo "accel,jd,time"
for a in 150 200 250 300 400 500 600 800 1000 1200; do for j in 0.005 0.01 0.02 0.05 0.1; do
  n=$(python3 "$HERE/mk_profile.py" $a $j "$S/cfg/rs_cam/machines"); echo "$a,$j,$(t $n "$F")"; done; done
python3 - "$F" "$S/finish_70pct.nc" <<'PY'
import re,sys
with open(sys.argv[2],'w') as o:
    for l in open(sys.argv[1]): o.write(re.sub(r'F(\d+(?:\.\d+)?)',lambda m:'F%.0f'%(float(m.group(1))*0.7),l))
PY
n=$(python3 "$HERE/mk_profile.py" 100000 50 "$S/cfg/rs_cam/machines"); echo "floor,$(t $n "$F")"
echo "as_run_70pct,$(t g_a1200_j0.1 "$S/finish_70pct.nc")"
