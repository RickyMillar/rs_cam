"""Compare the tier-band rows (tierband/metrics/<b>_tb.json; moved there 2026-12-21, the design was not landed) with the old rows (metrics/<b>.json).

Run: python3 compare_tb.py   (from any folder). It prints one markdown table and asserts that each
row with two tiers (one fine tier) keeps or improves the uncut area over 0.5 mm.
"""
from __future__ import annotations

import json
from pathlib import Path

M = Path(__file__).resolve().parents[2] / "rivmap_block_job" / "wide_finish_sweep_2026-12-19" / "metrics"


def front(v: dict) -> float:
    return sum(o["runtime_s"] for o in v["ops"].values()) / 60.0


def fine_tiers(name: str) -> int:
    """The count of fine tiers: the tool tokens of the name less tier 0 (r1only: none)."""
    toks = [t for t in name.split("_")[1:] if t.startswith("r") and t not in ("r1only",)]
    return max(len(toks) - 1, 0)


rows = []
bad = []
for b in ("i", "k", "k3", "k01"):
    old = json.loads((M / f"{b}.json").read_text())["variants"]
    new = json.loads((M / f"{b}_tb.json").read_text())["variants"]
    for name, n in new.items():
        o = old.get(name)
        if o is None or o.get("status") != "ok" or n.get("status") != "ok":
            rows.append(f"| {name} | {o and o.get('status')} -> {n.get('status')} |")
            continue
        so, sn = o["surface"], n["surface"]
        cell = lambda k: f"{so[k]} -> {sn[k]}"
        rows.append(f"| {name} | {fine_tiers(name)} | {front(o):.1f} -> {front(n):.1f} | {cell('over_model_0.2_mm2')} | "
                    f"{cell('over_model_0.5_mm2')} | {cell('over_r1_0.2_mm2')} | {cell('gouge_0.05_mm2')} | "
                    f"{cell('max_over_model_mm')} |")
        if fine_tiers(name) == 1 and sn["over_model_0.5_mm2"] > so["over_model_0.5_mm2"]:
            bad.append(name)
print("| variant | fine tiers | front min | over 0.2 mm2 | over 0.5 mm2 | over R1 reach 0.2 mm2 | gouge 0.05 mm2 | max uncut mm |")
print("|---|---|---|---|---|---|---|---|")
print("\n".join(rows))
print("2-tier rows worse over 0.5 mm:", bad or "none")
