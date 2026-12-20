#!/usr/bin/env python3
"""Tier band fix (2026-12-21): the op golden moves no row outside the
known-red baseline.

Claim: the (arm, field) rows that `every_op_keeps_its_toolpath_g_opgolden`
reports as changed are exactly the 43 rows of the known-red baseline in
`seedring_fix_report_2026-12-20.md` section 11.10. The golden has no
multitool arm, so the band rule of `extract_tier_islands` must move no row.

Usage: diff_golden.py GOLDEN_LOG
  GOLDEN_LOG: the output of the golden test (cargo test ... --test
  every_op_keeps_its_toolpath_g_opgolden).
Exit 0 when the claim holds; an AssertionError names the first break.
"""

import pathlib
import re
import sys

HERE = pathlib.Path(__file__).resolve().parent
REPORT = HERE.parent / "seedring_fix_report_2026-12-20.md"


def baseline():
    text = REPORT.read_text()
    start = text.index("New known-red baseline for later stages (43 rows")
    end = text.index("## 12.", start)
    rows = set(re.findall(r"^- `([^`]+)` `([^`]+)`$", text[start:end], re.M))
    assert len(rows) == 43, f"baseline parse: {len(rows)} rows, expected 43"
    return rows


def changed(log):
    text = pathlib.Path(log).read_text()
    m = re.search(r"the generated toolpaths moved \((\d+) changes\)", text)
    assert m, "no golden change header in the log"
    rows = set(re.findall(r"^(\S+/\S+)  (\S+)  .* -> .*$", text, re.M))
    assert len(rows) == int(m.group(1)), (
        f"parsed {len(rows)} rows, header says {m.group(1)}"
    )
    return rows


def main():
    base = baseline()
    now = changed(sys.argv[1])
    extra = sorted(now - base)
    gone = sorted(base - now)
    print(f"changed rows: {len(now)}; baseline rows: {len(base)}")
    print(f"new rows (not in baseline): {extra}")
    print(f"baseline rows now green: {gone}")
    assert not extra, f"rows outside the baseline: {extra}"
    assert not gone, f"baseline rows that no longer move: {gone}"
    print("OK: the changed rows equal the 43-row baseline")


if __name__ == "__main__":
    main()
