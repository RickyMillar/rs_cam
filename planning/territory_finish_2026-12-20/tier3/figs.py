"""Figures and the ring-sweep check of the tier-3 diagnosis.

Run: uv run --with numpy --with scipy --with matplotlib python figs.py <batch> <2-tier> <3-tier> <fine ops, comma separated>
Reads classify_<3-tier>_flip.npz (classify.py) and the instrument rings (rings_<op>.f32, op_<op>.json).
Writes figs/tier3_<3-tier>_*.png and ringsweep_<3-tier>.json here.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402
from scipy import ndimage as ndi  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from classify import raster, setup_xy  # noqa: E402

HERE = Path(__file__).resolve().parent
T3 = Path.home() / ".cache/rs_cam_wide/tier3"


def main() -> None:
    batch, two, three, ops = sys.argv[1], sys.argv[2], sys.argv[3], [int(s) for s in sys.argv[4].split(",")]
    z = np.load(T3 / f"classify_{three}_flip.npz")
    m, ua, ub, lab3, any3, any2 = z["m"], z["ua"], z["ub"], z["lab3"], z["any3"], z["any2"]
    cell = 0.2 if m.shape[1] < 4000 else 0.1
    k = cell * cell
    x, y = setup_xy(m.shape, cell, True)
    mach = {int(n.split("_")[1]): z[n] for n in z.files if n.startswith("mach3_")}
    extra = ub & ~ua
    out = {"cell_mm": cell, "ops": {}}
    # Ring sweep: a region cell counts as swept when a kept ring point lies within one flat stepover.
    for op in ops:
        doc = json.loads((T3 / three / f"op_{op}.json").read_text())
        rows = np.fromfile(T3 / three / f"rings_{op}.f32", "<f4").reshape(-1, 5)
        hit = np.zeros(m.shape, bool)
        kept = rows[rows[:, 4] > 0]
        c = np.clip(np.rint(kept[:, 2] / cell).astype(int), 0, m.shape[1] - 1)
        r = np.clip(np.rint(kept[:, 3] / cell).astype(int), 0, m.shape[0] - 1)
        hit[r, c] = True
        # The rings are point samples; the chords between them are under one flat stepover long
        # (the sample bound), so a distance of one flat stepover covers each chord too.
        dist = ndi.distance_transform_edt(~hit) * cell
        swept = dist <= doc["flat_stepover"]
        per = []
        for reg in doc["regions"]:
            msk = raster([reg["polygon"]], x, y, cell)
            a = float(msk.sum() * k)
            s = float((msk & swept).sum() * k)
            per.append({"region": reg["region"], "area_mm2": round(a, 1), "swept_mm2": round(s, 1),
                        "unswept_mm2": round(a - s, 1), "rings": reg.get("rings"),
                        "ringcap_warns": reg["ringcap_warns"]})
        tier = [t for t, v in mach.items()]
        out["ops"][op] = {"flat_stepover_mm": doc["flat_stepover"], "regions": per,
                          "area_mm2": round(sum(p["area_mm2"] for p in per), 1),
                          "unswept_mm2": round(sum(p["unswept_mm2"] for p in per), 1),
                          "regions_with_ringcap_warn": [p["region"] for p in per if p["ringcap_warns"]],
                          "extra_uncut_in_swept_mm2": round(float((extra & swept).sum() * k), 1)}
    if len(mach) == 2:
        out["extra_in_tier1_band_only_label2_mm2"] = round(float((extra & mach[1] & ~mach[2] & (lab3 == 2)).sum() * k), 1)
        out["extra_in_tier1_machining_label1_mm2"] = round(float((extra & mach[1] & (lab3 == 1)).sum() * k), 1)
        out["extra_in_tier2_machining_mm2"] = round(float((extra & mach[2]).sum() * k), 1)
    (HERE / f"ringsweep_{three}.json").write_text(json.dumps(out, indent=1) + "\n")
    print(json.dumps({o: {kk: vv for kk, vv in d.items() if kk != "regions"} for o, d in out["ops"].items()}, indent=1))
    print({kk: vv for kk, vv in out.items() if kk.startswith("extra")})

    # Figure: setup frame (x right, y up = setup y). Image rows are setup y, so origin="lower".
    rgb = np.ones(m.shape + (3,))
    rgb[m] = (0.93, 0.93, 0.93)
    fine_lab = m & ((lab3 == 1) | (lab3 == 2))
    rgb[fine_lab & ~any3] = (1.0, 0.85, 0.55)        # fine label, no fine tier machines it
    if 1 in mach:
        rgb[mach[1] & m] = (0.70, 0.82, 1.0)          # tier 1 machining
    if 2 in mach:
        rgb[mach[2] & m] = (0.72, 0.93, 0.72)         # tier 2 machining
    if 1 in mach and 2 in mach:
        rgb[mach[1] & mach[2] & m] = (0.62, 0.85, 0.85)
    rgb[ub & ua] = (0.45, 0.45, 0.45)                 # uncut in both ladders
    rgb[extra] = (0.85, 0.0, 0.0)                     # uncut only in the 3-tier ladder
    rgb[ua & ~ub] = (0.0, 0.0, 0.0)                   # uncut only in the 2-tier ladder
    ext = (0, m.shape[1] * cell, 0, m.shape[0] * cell)
    names = json.loads((T3 / three / "map.json").read_text())["tool_names"]
    short = [n.split(" x ")[0].split(" (")[0] for n in names]
    leg = [("#b3d1ff", f"tier 1 machining ({short[1]})"), ("#b8edb8", f"tier 2 machining ({short[2]})"),
           ("#9ed9d9", "tier 1 and 2"), ("#ffd98c", "fine label, in no fine region (tier 0 only)"),
           ("#d90000", f"uncut > 0.2 mm only in {three}"), ("#737373", "uncut > 0.2 mm in both"),
           ("#000000", f"uncut > 0.2 mm only in {two}")]
    for tag, win in (("board", None), ("zoom", (250, 370, 180, 280))):
        fig, ax = plt.subplots(figsize=(16, 11) if win is None else (14, 12), dpi=110)
        ax.imshow(rgb, origin="lower", extent=ext, interpolation="nearest")
        if win:
            ax.set_xlim(win[0], win[1]); ax.set_ylim(win[2], win[3])
        else:
            ax.set_xlim(90, 540); ax.set_ylim(30, 370)
        ax.contour(np.arange(m.shape[1]) * cell, np.arange(m.shape[0]) * cell, any2.astype(float), levels=[0.5],
                   colors="k", linewidths=0.4)
        for col, txt in leg:
            ax.plot([], [], "s", color=col, ms=10, label=txt)
        ax.plot([], [], "-", color="k", lw=0.6, label=f"{two} tier 1 machining (outline)")
        ax.legend(loc="upper left", fontsize=9, framealpha=0.9)
        ax.set_title(f"{three} vs {two}: extra uncut stock and the planned tier regions (setup frame '3 Front', mm)")
        ax.set_xlabel("x (mm)"); ax.set_ylabel("y (mm, setup frame)")
        (HERE.parent / "figs").mkdir(exist_ok=True)
        fig.savefig(HERE.parent / "figs" / f"tier3_{three}_{tag}.png", bbox_inches="tight")
        plt.close(fig)


if __name__ == "__main__":
    main()
