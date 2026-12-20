"""Extract the compact numbers of one variant batch into metrics/<batch>.json.

Run:  uv run --with numpy --with scipy python extract.py <batch> [heavy dir]
The heavy output (G-code, deviations.bin, summary.json) stays in ~/.cache/rs_cam_wide/sweep/<batch>.
This script copies the numbers that RESULTS.md uses into this folder; tabulate.py reads only them.

Frame of deviations.bin (measured on a_base, see RESULTS.md "Traps"): for setup "3 Front"
(face up = bottom) the `dev` grid is model z minus column top z in the setup frame, so
uncut = -dev. A registration of the STL (x + 63, y + 21, z' = 24.75 - z, no mirror) gives
median(top - model) = +0.056 mm and corr(top - model, dev) = -0.76.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

import numpy as np
from scipy import ndimage as ndi

HERE = Path(__file__).resolve().parent
FRONT_OPS = (18, 20, 24)
CROSS = re.compile(r"crosses material an upstream op left standing: ([\d.]+)% of cutting samples remove more than "
                   r"([\d.]+) mm \(3x this pass's own ([\d.]+) mm median bite\), peaking at ([\d.]+) mm")
CROSS_CMD = re.compile(r"crosses standing material deeper than this pass was planned to cut: ([\d.]+)% .* commanded "
                       r"([\d.]+) mm depth per pass by over ([\d.]+) mm, peaking at ([\d.]+) mm")


def ball(radius: float, cell: float) -> np.ndarray:
    k = int(np.ceil(radius / cell))
    g = np.arange(-k, k + 1) * cell
    gx, gy = np.meshgrid(g, g)
    d2 = gx * gx + gy * gy
    return np.where(d2 <= radius * radius, np.sqrt(np.clip(radius * radius - d2, 0, None)) - radius, -1e6)


def surface(vdir: Path) -> dict:
    j = json.loads((vdir / "deviations.json").read_text())
    if not j.get("written"):
        return {"written": False, "reason": j.get("reason")}
    r, c, cell = j["rows"], j["cols"], j["cell_mm"]
    a = np.fromfile(vdir / "deviations.bin", "<f4")
    dev, top = a[: r * c].reshape(r, c), a[r * c:].reshape(r, c)
    m = np.isfinite(dev) & np.isfinite(top)
    # 3 mm in from the sampled edge: the outline cut and the grid rim are not the relief.
    m = ndi.binary_erosion(m, iterations=int(round(3.0 / cell)))
    up = np.where(np.isfinite(dev), -dev, 0.0)          # material over the model (setup frame)
    target = np.where(np.isfinite(top), top - up, np.nanmin(top))
    out = {"written": True, "cell_mm": cell, "relief_mm2": float(m.sum() * cell * cell)}
    area = lambda mask: round(float((mask & m).sum() * cell * cell), 1)
    for b in (0.05, 0.1, 0.2, 0.5, 1.0):
        out[f"over_model_{b}_mm2"] = area(up > b)
    out["gouge_0.05_mm2"] = area(up < -0.05)
    out["max_over_model_mm"] = round(float(up[m].max()), 3)
    out["min_over_model_mm"] = round(float(up[m].min()), 3)
    # The surface an ideal ball can reach (grey closing of the model with the ball);
    # material over it by more than the bar is material the ball could cut and did not.
    for name, rad in (("r1", 1.0), ("r05", 0.5)):
        reach = ndi.grey_closing(target, structure=ball(rad, cell))
        over = top - reach
        for b in (0.1, 0.2, 0.5):
            out[f"over_{name}_{b}_mm2"] = area(over > b)
        out[f"{name}_unreachable_0.2_mm2"] = area((reach - target) > 0.2)
    return out


def stderr_blocks(log: Path) -> dict:
    blocks, cur = {}, []
    for line in log.read_text(errors="replace").splitlines():
        if line.startswith("Output: "):
            blocks[Path(line[8:].strip()).name] = cur
            cur = []
        elif "INFO" not in line and "DEBUG" not in line:
            cur.append(line)
    return blocks


def main() -> None:
    batch = sys.argv[1]
    heavy = Path(sys.argv[2]) if len(sys.argv) > 2 else Path.home() / ".cache/rs_cam_wide/sweep" / batch
    vj = json.loads((heavy / "variants.json").read_text())
    blocks = stderr_blocks(heavy / "stderr.log")
    out = {"batch": batch, "keep_through": vj.get("keep_through"), "prefix": vj.get("prefix"), "variants": {}}
    for v in vj["variants"]:
        name = v["name"]
        row = {"status": v["status"], "wall_s": v.get("seconds", {}).get("total")}
        if v["status"] != "ok":
            row["error"] = {k: v[k] for k in v if k not in ("name", "project")}
            out["variants"][name] = row
            continue
        vdir = heavy / name
        s = json.loads((vdir / "summary.json").read_text())
        ops = {}
        tps = {json.loads(f.read_text())["toolpath_id"]: json.loads(f.read_text()) for f in vdir.glob("tp_*.json")}
        for t in s["per_toolpath"]:
            o = {"name": t["name"], "runtime_s": t["runtime_s"], "move_count": t["move_count"],
                 "collision_count": t["collision_count"], "findings": [f["id"] for f in t["lineage"]["findings"]]}
            pk = t["lineage"]["measured"].get("peak") if t["lineage"]["measured"] else None
            o["peak_power_sample_ap_mm"] = pk["point"]["ap_mm"] if pk else None
            for lr in t["limit_rows"]:
                ck = lr["check"]
                if ck["limit"] == "vendor_axial" and lr["subject"].get("headline"):
                    o["contact_height_mm"] = ck["value"]
                    o["vendor_row_mm"] = ck["bound"]
                    o["vendor_row_id"] = (ck.get("basis") or {}).get("row")
                if ck["limit"] == "chip_max" and lr["subject"].get("headline"):
                    o["chip_max"] = ck["value"]; o["chip_bound"] = ck["bound"]
            tp = tps.get(t["id"], {})
            for k in ("cutting_distance_mm", "rapid_distance_mm", "rapid_collision_count", "untouched_material_mm2",
                      "reached_uncut_estimate_mm2", "truncated_core_mm2", "tool"):
                o[k] = tp.get(k)
            ops[t["id"]] = o
        row["ops"] = ops
        row["collision_count"] = s["collision_count"]
        row["rapid_collision_count"] = s["rapid_collision_count"]
        row["generation_errors"] = s["generation_errors"]
        row["verdict_line"] = s["verdict_line"]
        lines = blocks.get(name, [])
        row["crosses_standing"] = [dict(zip(("pct", "bar_mm", "median_mm", "peak_mm"), map(float, m.groups())))
                                   for m in (CROSS.search(l) for l in lines) if m]
        row["crosses_commanded"] = [dict(zip(("pct", "step_mm", "tol_mm", "peak_mm"), map(float, m.groups())))
                                    for m in (CROSS_CMD.search(l) for l in lines) if m]
        row["safety_lines"] = [l.strip()[:300] for l in lines if l.startswith("  TP")]
        row["surface"] = surface(vdir)
        out["variants"][name] = row
        print(name, "ok", {k: round(o["runtime_s"] / 60, 1) for k, o in ops.items()}, row["crosses_standing"])
    d = HERE / "metrics"
    d.mkdir(exist_ok=True)
    (d / f"{batch}.json").write_text(json.dumps(out, indent=1) + "\n")


if __name__ == "__main__":
    main()
