"""Compare batch i_rb (the derived ring bound, 2026-12-21) with batch i (metrics/i.json, HEAD da4ed5efd code).

Run: python3 compare_rb.py   (from any folder). It prints one markdown table and asserts that every
variant has the same status, and the same numbers in each op and in the surface: the ring bound is
a limit only, so a cascade that ended inside the old cap must end at the same ring.
Wall time (`wall_s`) and op generation time are not compared: they change from run to run.
"""
from __future__ import annotations

import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
OLD = HERE.parents[1] / "rivmap_block_job" / "wide_finish_sweep_2026-12-19" / "metrics" / "i.json"
NEW = HERE / "metrics" / "i_rb.json"
# Keys that are a clock, not a result.
CLOCK = {"wall_s"}


def strip(x, path=""):
    """The row without the clock keys."""
    if isinstance(x, dict):
        return {k: strip(v, f"{path}.{k}") for k, v in x.items() if k not in CLOCK}
    if isinstance(x, list):
        return [strip(v, path) for v in x]
    return x


def diffs(a, b, path=""):
    """Each leaf path where a and b differ."""
    if isinstance(a, dict) and isinstance(b, dict):
        out = []
        for k in sorted(set(a) | set(b)):
            out += diffs(a.get(k), b.get(k), f"{path}.{k}")
        return out
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        out = []
        for i, (x, y) in enumerate(zip(a, b)):
            out += diffs(x, y, f"{path}[{i}]")
        return out
    return [] if a == b else [(path, a, b)]


old = json.loads(OLD.read_text())["variants"]
new = json.loads(NEW.read_text())["variants"]
assert set(old) == set(new), (sorted(old), sorted(new))
print("| variant | status | front min (old -> new) | over 0.5 mm2 | gouge 0.05 mm2 | differing result keys |")
print("|---|---|---|---|---|---|")
bad = []
for name in sorted(new):
    o, n = strip(old[name]), strip(new[name])
    d = diffs(o, n)
    # `runtime_s` is the machine time of the op (a result), so it is compared.
    front = lambda v: sum(op["runtime_s"] for op in v["ops"].values()) / 60.0 if v.get("ops") else float("nan")
    so, sn = o.get("surface", {}), n.get("surface", {})
    print(f"| {name} | {o['status']} -> {n['status']} | {front(o):.1f} -> {front(n):.1f} | "
          f"{so.get('over_model_0.5_mm2')} -> {sn.get('over_model_0.5_mm2')} | "
          f"{so.get('gouge_0.05_mm2')} -> {sn.get('gouge_0.05_mm2')} | {len(d)} |")
    for p, a, b in d[:10]:
        print(f"|   | `{p}` | {a} | {b} | | |")
    if d:
        bad.append(name)
print("variants with a changed result:", bad or "none")
assert not bad, bad
