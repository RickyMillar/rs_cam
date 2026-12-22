"""Compare the failing tests of a core full gate log with the known list of 2026-12-20.

Run: python3 planning/green_gate_2026-12-23/compare_reds.py GATE.log   (writes reds.json beside this file)
"""
import json, re, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
OLD = HERE.parent / "gate_baseline_2026-12-20/HEAD_096785660_core_full_gate_reds.md"
old = {}
for line in OLD.read_text().splitlines():
    m = re.match(r"- `([^`]+)`: (.*)", line)
    if m:
        for name in re.findall(r"`([^`]+)`", m.group(2)):
            if re.fullmatch(r"[A-Za-z0-9_:]+", name):
                old[f"{m.group(1)}::{name}"] = 1
new, target, ended, passed = {}, None, 0, 0
text = Path(sys.argv[1]).read_text(errors="replace")
# With -q cargo prints no target line for a passing program; a failing one gives "error: test failed, to rerun pass `..`".
for block in re.split(r"(?=^running \d+ tests?$)", text, flags=re.M):
    m = re.search(r"^test result: (\w+)\. (\d+) passed; (\d+) failed", block, re.M)
    if not m:
        continue
    ended += 1
    passed += int(m.group(2))
    if m.group(1) == "FAILED":
        r = re.search(r"to rerun pass `(?:-p \S+ )?(?:--test (\S+?)|(--lib)|--bin (\S+?)|(--doc))`", block)
        target = next((g for g in r.groups() if g), "?").replace("--", "") if r else "?"
        names = re.findall(r"^    (\S+)$", block.split("\nfailures:\n")[-1], re.M)
        assert len(names) == int(m.group(3)), (target, names, m.group(3))
        for n in names:
            why = re.search(rf"^thread '{re.escape(n)}'[^\n]*panicked at ([^\n]*)\n(.{{0,600}})", block, re.M | re.S)
            new[f"{target}::{n}"] = dict(at=why.group(1).rstrip(":") if why else "", text=why.group(2).split("\nnote:")[0].strip() if why else "")
out = dict(programs=ended, passed=passed, failed=len(new), new=sorted(set(new) - set(old)), gone=sorted(set(old) - set(new)), still=sorted(set(new) & set(old)), detail=new)
(HERE / "reds.json").write_text(json.dumps(out, indent=1))
print(f"{ended} programs, {passed} passed, {len(new)} failed; known list {len(old)}")
for k in ("new", "gone"):
    print(k, len(out[k]), *out[k], sep="\n  ")
