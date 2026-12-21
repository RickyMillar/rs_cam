"""Draw the tier map and the planned regions of each fine op (output of tier_regions_map_only.rs).

Run: uv run --with numpy --with matplotlib python plot_regions.py <out png> <title> <dir> [<dir> ...]
Each <dir> holds map.json, labels.u8 and op_<id>.json. One panel per dir.
"""
import json, sys
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.colors import ListedColormap
from matplotlib.patches import Patch

COLS = ["#9ecae1", "#fdae6b", "#a1d99b", "#bcbddc"]  # tier 0, 1, 2, 3
NONE = "#d9d9d9"


def panel(ax, d: Path) -> None:
    m = json.loads((d / "map.json").read_text())
    g = m["grid"]
    lab = np.fromfile(d / "labels.u8", dtype=np.uint8).reshape(g["ny"], g["nx"])
    n = m["tier_count"]
    img = np.where(lab == 255, n, lab).astype(float)
    cmap = ListedColormap(COLS[:n] + [NONE])
    ext = [g["origin_x"], g["origin_x"] + g["nx"] * g["cell_mm"], g["origin_y"], g["origin_y"] + g["ny"] * g["cell_mm"]]
    ax.imshow(img, origin="lower", extent=ext, cmap=cmap, vmin=-0.5, vmax=n + 0.5, interpolation="nearest")
    handles = []
    for k, name in enumerate(m["tool_names"]):
        a = m["label_area_mm2"][k]
        handles.append(Patch(color=COLS[k], label=f"{name.split(' (')[0][:22]}: reaches {m['tolerance_mm']} mm cusp first ({a / 100:.0f} cm2)"))
    handles.append(Patch(color=NONE, label="no tool reaches the cusp / outside"))
    edge = ["#08519c", "#a63603", "#006d2c"]
    for f in sorted(d.glob("op_*.json")):
        o = json.loads(f.read_text())
        tot = sum(r["area_mm2"] for r in o["regions"])
        for r in o["regions"]:
            for ring in [r["exterior"]] + r["holes"]:
                xy = np.array(ring + ring[:1])
                ax.plot(xy[:, 0], xy[:, 1], color="black", lw=0.6)
        handles.append(Patch(facecolor="none", edgecolor="black", label=f"op {o['op']}: {len(o['regions'])} planned regions, {tot / 100:.0f} cm2"))
    ax.set_title(f"{d.name}  (cusp {m['tolerance_mm']} mm)", fontsize=10)
    ax.set_aspect("equal"); ax.set_xlabel("x mm (setup frame)"); ax.set_ylabel("y mm")
    ax.legend(handles=handles, loc="upper right", fontsize=7, framealpha=0.9)


def main() -> None:
    out, title, dirs = sys.argv[1], sys.argv[2], [Path(p) for p in sys.argv[3:]]
    fig, axs = plt.subplots(len(dirs), 1, figsize=(13, 9 * len(dirs)))
    for ax, d in zip(np.atleast_1d(axs), dirs):
        panel(ax, d)
    fig.suptitle(title); fig.tight_layout(); fig.savefig(out, dpi=110)
    print(out)


if __name__ == "__main__":
    main()
