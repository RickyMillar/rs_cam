#!/usr/bin/env bash
# Finish preparation, step 0: run the prototype jobs of make_prep_proto.py and read the samples.
#
# CAUTION: stop the GUI first when it holds a simulated project. This script and the GUI
# together can use more memory than the machine has.
#
#   1. `variants` (one shared prefix through the big ball): each job and its `_pre` twin, with
#      the cut files and the deviations.
#   2. `project --sim-artifact` for each job. `simulation.json` is a FIFO, so the 2.7 GB file
#      never touches the disk; sim_samples.py reads the stream.
#
# Use: run_prep_proto.sh <cli binary copied out of target/> <root>     (root holds jobs/)
set -u
CLI=$1; R=$2; J=$R/jobs
HERE=$(cd "$(dirname "$0")" && pwd)
OPS="44 45 46 47 48"
mkdir -p "$R/samples" "$R/variants" "$R/project"
exec 9>"$R/heavy.lock"; flock 9

if [ ! -f "$R/variants/variants.json" ]; then
  echo "=== variants start $(date +%T)"
  "$CLI" variants --base "$J/base.toml" --setup "3 Front" --keep-through 44 \
    --variant base="$J/base.toml" --variant base_pre="$J/base_pre.toml" \
    --variant prep_a="$J/prep_a.toml" --variant prep_a_pre="$J/prep_a_pre.toml" \
    --variant prep_b="$J/prep_b.toml" --variant prep_b_pre="$J/prep_b_pre.toml" \
    --output-dir "$R/variants" --jobs 1 --emit-gcode --deviations --summary --memory-limit 16GiB \
    > "$R/variants.log" 2>&1
  echo "=== variants exit $? end $(date +%T)"
fi

for v in base prep_a prep_b; do
  [ -f "$R/samples/$v.npz" ] && continue
  out=$R/project/$v; mkdir -p "$out"; rm -f "$out/simulation.json"; mkfifo "$out/simulation.json"
  echo "=== project $v start $(date +%T)"
  python3 "$HERE/sim_samples.py" "$out/simulation.json" "$R/samples/$v.npz" $OPS > "$R/samples/$v.txt" 2>&1 &
  reader=$!
  "$CLI" project "$J/$v.toml" --setup "3 Front" --output-dir "$out" --summary --sim-artifact --memory-limit 16GiB \
    > "$R/project_$v.log" 2>&1
  rc=$?
  # A run that wrote no artifact leaves the reader at the FIFO: open and close it to send the end.
  if [ $rc -ne 0 ]; then ( : > "$out/simulation.json" ) & fi
  wait $reader
  rm -f "$out/simulation.json"
  echo "=== project $v exit $rc end $(date +%T); $(tail -5 "$R/samples/$v.txt" | tr '\n' ';')"
  df -h / | tail -1
done
echo ALL DONE
