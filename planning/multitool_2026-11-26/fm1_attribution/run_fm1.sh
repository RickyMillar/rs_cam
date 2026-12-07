#!/usr/bin/env bash
# Run FM1 (write mode) at each commit in a private worktree; copy the written CSVs out.
set -u
S=/tmp/claude-1001/s/285534431969/scratchpad/fm1
WT=/home/ricky/personal_repos/rs_cam/.claude/worktrees/fm1-attrib
FX=crates/rs_cam_core/tests/fixtures/feeds_matrix_2026-09-23
export CARGO_TARGET_DIR=/home/ricky/personal_repos/rs_cam/target
cd "$WT" || exit 2
for c in "$@"; do
  git checkout -q -- "$FX" && git checkout -q --detach "$c" || { echo "CHECKOUT FAIL $c"; exit 3; }
  echo "=== $c $(git rev-parse --short HEAD) start $(date +%T)" 
  RS_CAM_UPDATE_FEEDS_MATRIX=1 scripts/cargo_lane.sh test -p rs_cam_core -q --features heavy-tests --test feeds_matrix_instrument_fm1 > "$S/out_$c.txt" 2>&1
  echo "=== $c exit $? end $(date +%T)"
  mkdir -p "$S/$c" && \cp -f "$FX"/* "$S/$c/"
  git diff --stat -- "$FX" | tail -1
done
git checkout -q -- "$FX"
echo ALL DONE
