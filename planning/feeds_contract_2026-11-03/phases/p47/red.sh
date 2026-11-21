#!/bin/bash
# P47 red proofs. usage: red.sh <scratch dir> <hunk> <test name filter...>
# Reverts one hunk, runs the lib tests, restores the files, checks that the tree is as before.
H=$(cd "$(dirname "$0")" && pwd); S=$1; R=/home/ricky/personal_repos/rs_cam; k=$2; shift 2
cd $R; before=$(git diff | sha256sum); C=crates/rs_cam_core/src
FILES="compute/validate.rs session/eval_context.rs session/compute/toolpath_diagnostics.rs diagnostics/adapters/from_stale_default.rs"
for f in $FILES; do command cp -f $C/$f $S/keep_$(echo $f | tr / _); done
python3 $H/revert.py $k || { echo "revert failed"; exit 2; }
while [ "$(free -g | awk 'NR==2{print $7}')" -lt 18 ]; do sleep 20; done
timeout 3000 scripts/cargo_lane.sh test -p rs_cam_core -q --lib -j 2 -- "$@" > $S/red_$k.log 2>&1; echo "rc $?" >> $S/red_$k.log
for f in $FILES; do command cp -f $S/keep_$(echo $f | tr / _) $C/$f; done
after=$(git diff | sha256sum); [ "$before" = "$after" ] && echo "tree restored" || echo "TREE DIFFERS"
echo "== hunk $k reverted"; grep -a "^test \|test result\|^rc \|panicked\|^error" -A2 $S/red_$k.log | grep -av "^--$\|note: run with" | cut -c1-600 | head -40
