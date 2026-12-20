"""Classify the extra uncut stock of a 3-tier ladder against the tier regions.

Run: uv run --with numpy --with scipy --with matplotlib python classify.py <batch> <2-tier variant> <3-tier variant> [flip|noflip]
Reads the heavy deviations (~/.cache/rs_cam_wide/sweep/<batch>/) and the instrument output
(~/.cache/rs_cam_wide/tier3/<variant>/, from tier3_regions_instrument.rs).

Frame. The instrument works in the setup frame of "3 Front" (face up = bottom). The deviations are in
the stock-relative global frame. FaceUp::Bottom maps (x, y) to (x, D - y), D = stock y = 400
(crates/rs_cam_core/src/compute/transform.rs, transform_point), so the setup y of dev row r is r * cell.
The "noflip" argument tests the other registration as a control.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import numpy as np
from matplotlib.path import Path as MPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
from devmap import load  # noqa: E402

T3 = Path.home() / ".cache/rs_cam_wide/tier3"
STOCK_Y = 400.0


def setup_xy(shape, cell, flip=True):
    r, c = np.indices(shape)
    x = c * cell
    y = r * cell if flip else STOCK_Y - r * cell
    return x, y


def label_at(vdir: Path, x, y):
    m = json.loads((vdir / "map.json").read_text())
    g = m["grid"]
    lab = np.fromfile(vdir / "labels.u8", np.uint8).reshape(g["ny"], g["nx"])
    col = np.rint((x - g["origin_x"]) / g["cell_mm"]).astype(int)
    row = np.rint((y - g["origin_y"]) / g["cell_mm"]).astype(int)
    ok = (col >= 0) & (col < g["nx"]) & (row >= 0) & (row < g["ny"])
    out = np.full(x.shape, 255, np.uint8)
    out[ok] = lab[row[ok], col[ok]]
    owned = {}
    for t in m["tiers"]:
        o = np.fromfile(vdir / f"owned_{t['tier']}.u8", np.uint8).reshape(g["ny"], g["nx"])
        a = np.zeros(x.shape, bool)
        a[ok] = o[row[ok], col[ok]] > 0
        owned[t["tier"]] = a
    return m, out, owned


def raster(polys, x, y, cell):
    """Cells whose centre is inside a polygon (exterior minus holes)."""
    out = np.zeros(x.shape, bool)
    for p in polys:
        ext = np.array(p["exterior"])
        c0, c1 = int(max(ext[:, 0].min() / cell - 1, 0)), int(min(ext[:, 0].max() / cell + 2, x.shape[1]))
        ys = y[:, 0]
        rows = np.where((ys >= ext[:, 1].min() - cell) & (ys <= ext[:, 1].max() + cell))[0]
        if len(rows) == 0 or c1 <= c0:
            continue
        r0, r1 = rows.min(), rows.max() + 1
        pts = np.column_stack([x[r0:r1, c0:c1].ravel(), y[r0:r1, c0:c1].ravel()])
        inside = MPath(ext).contains_points(pts)
        for h in p["holes"]:
            inside &= ~MPath(np.array(h)).contains_points(pts)
        out[r0:r1, c0:c1] |= inside.reshape(r1 - r0, c1 - c0)
    return out


def machining(vdir: Path, x, y, cell):
    m = json.loads((vdir / "map.json").read_text())
    return {t["tier"]: raster(t["machining"], x, y, cell) for t in m["tiers"]}


def main() -> None:
    batch, two, three = sys.argv[1:4]
    flip = (sys.argv[4] if len(sys.argv) > 4 else "flip") == "flip"
    ja, ma, upa, ora = load(batch, two)
    jb, mb, upb, orb = load(batch, three)
    cell = ja["cell_mm"]
    k = cell * cell
    m = ma & mb
    ua, ub = (upa > 0.2) & m, (upb > 0.2) & m
    ra, rb = (ora > 0.2) & m, (orb > 0.2) & m
    x, y = setup_xy(m.shape, cell, flip)
    _, lab3, own3 = label_at(T3 / three, x, y)
    _, lab2, own2 = label_at(T3 / two, x, y)
    mach3 = machining(T3 / three, x, y, cell)
    mach2 = machining(T3 / two, x, y, cell)
    any3 = np.zeros(m.shape, bool)
    for v in mach3.values():
        any3 |= v
    any2 = np.zeros(m.shape, bool)
    for v in mach2.values():
        any2 |= v
    res = {"batch": batch, "two": two, "three": three, "flip": flip, "cell_mm": cell}
    for name, extra, base in (("uncut_0.2", ub & ~ua, ua), ("r1_reach_0.2", rb & ~ra, ra)):
        cls = {}
        cls["extra_mm2"] = round(float(extra.sum() * k), 1)
        cls["extra_by_3tier_label"] = {str(l): round(float((extra & (lab3 == l)).sum() * k), 1) for l in (0, 1, 2, 255)}
        cls["extra_by_2tier_label"] = {str(l): round(float((extra & (lab2 == l)).sum() * k), 1) for l in (0, 1, 255)}
        cls["extra_in_any_3tier_machining"] = round(float((extra & any3).sum() * k), 1)
        cls["extra_in_3tier_machining_by_tier"] = {str(t): round(float((extra & v).sum() * k), 1) for t, v in mach3.items()}
        cls["extra_in_3tier_owned_by_tier"] = {str(t): round(float((extra & v).sum() * k), 1) for t, v in own3.items()}
        cls["extra_outside_every_3tier_region"] = round(float((extra & ~any3).sum() * k), 1)
        cls["extra_in_2tier_machining"] = round(float((extra & any2).sum() * k), 1)
        cls["extra_in_2tier_machining_and_outside_3tier"] = round(float((extra & any2 & ~any3).sum() * k), 1)
        for l in (1, 2):
            sel = extra & (lab3 == l) & ~any3
            cls[f"extra_label{l}_outside_every_3tier_region"] = round(float(sel.sum() * k), 1)
        res[name] = cls
    # Label cells of each fine tier that no fine tier machines (they get the tier-0 tool only).
    lab_area = {}
    for l in (1, 2):
        sel = (lab3 == l) & m
        lab_area[str(l)] = {"label_mm2": round(float(sel.sum() * k)), "in_any_fine_machining_mm2": round(float((sel & any3).sum() * k)),
                            "only_tier0_mm2": round(float((sel & ~any3).sum() * k))}
    sel = (lab2 == 1) & m
    lab_area["2tier_1"] = {"label_mm2": round(float(sel.sum() * k)), "in_any_fine_machining_mm2": round(float((sel & any2).sum() * k)),
                           "only_tier0_mm2": round(float((sel & ~any2).sum() * k))}
    res["label_coverage"] = lab_area
    print(json.dumps(res, indent=1))
    out = T3 / f"classify_{three}_{'flip' if flip else 'noflip'}"
    np.savez_compressed(out, m=m, ua=ua, ub=ub, ra=ra, rb=rb, lab3=lab3, any3=any3, any2=any2,
                        **{f"mach3_{t}": v for t, v in mach3.items()})
    (Path(__file__).resolve().parent / f"classify_{three}_{'flip' if flip else 'noflip'}.json").write_text(json.dumps(res, indent=1) + "\n")


if __name__ == "__main__":
    main()
