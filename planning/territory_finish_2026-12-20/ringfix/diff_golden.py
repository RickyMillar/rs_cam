#!/usr/bin/env python3
"""G-RINGCAP: the golden diff proof of the ring fix.

Claims:

1. The red rows of the op golden after the fix are exactly the known-red
   baseline (43 rows, `seedring_fix_report_2026-12-20.md` section 11.10).
2. For each arm, the dumped program (`<op>__<arm>.nc`) and moves
   (`<op>__<arm>.moves.tsv`) of the HEAD emulation and of the fix are
   byte-equal, so no arm moved. (A moved arm needs the full proof of the
   brief: its inverted rings counted, the removed moves on those rings, no
   new move under the drop surface. With no moved arm that proof is empty.)
3. The event log of the HEAD emulation names every loop that the fix drops,
   closes or does not attach. With no event, no golden arm met the defect.

Inputs (the temporary instrument of the ring fix, deleted after the run):
- HEAD_DIR, AFTER_DIR: `RS_CAM_OPGOLDEN_DUMP_GCODE` of a golden run with
  `RS_CAM_TMP_RINGFIX_HEAD=1` (the fallback and no loop check) and of a run
  of the fix;
- HEAD_EVENTS: `RS_CAM_TMP_RINGFIX_LOG` of the HEAD run (absent: no event);
- HEAD_LOG, AFTER_LOG: the cargo output of the two runs;
- BASELINE: the report with section 11.10.

Usage: diff_golden.py HEAD_DIR AFTER_DIR HEAD_EVENTS HEAD_LOG AFTER_LOG BASELINE
Exit 0 when every claim holds; an AssertionError names the first break.
"""

import pathlib
import re
import sys

ROW = re.compile(r"^([a-z_0-9]+/[a-z_0-9]+)  ([a-z_]+)  ")
BASE_ROW = re.compile(r"^- `([^`]+)` `([^`]+)`")


def red_rows(log):
    return sorted({m.groups() for m in map(ROW.match, log.read_text().splitlines()) if m})


def baseline_rows(report):
    text = report.read_text()
    start = text.index("New known-red baseline")
    end = text.index("\n## 12", start)
    return sorted(
        m.groups() for m in map(BASE_ROW.match, text[start:end].splitlines()) if m
    )


def main():
    head_dir, after_dir, events, head_log, after_log, base = (
        pathlib.Path(a) for a in sys.argv[1:7]
    )
    base_rows = baseline_rows(base)
    assert len(base_rows) == 43, f"baseline has {len(base_rows)} rows, not 43"
    for name, log in (("head", head_log), ("after", after_log)):
        rows = red_rows(log)
        assert rows == base_rows, f"{name}: red rows differ from the baseline: " + str(
            sorted(set(rows) ^ set(base_rows))
        )
    head_files = sorted(p.name for p in head_dir.iterdir())
    after_files = sorted(p.name for p in after_dir.iterdir())
    assert head_files == after_files, "the two dump sets name different arms"
    assert head_files, "non-vacuity: the dumps hold files"
    moved = [n for n in head_files if (head_dir / n).read_bytes() != (after_dir / n).read_bytes()]
    assert not moved, f"moved arms: {moved}"
    n_events = len(events.read_text().splitlines()) if events.exists() else 0
    assert n_events == 0, f"{n_events} HEAD events with no moved arm: explain them"
    arms = len({n.split(".")[0] for n in head_files})
    print(
        f"ALL HOLD: {len(base_rows)} red rows = baseline (both runs); "
        f"{len(head_files)} dump files over {arms} arms byte-equal; {n_events} HEAD events"
    )


if __name__ == "__main__":
    main()
