"""Per-variant G-code and border analysis of stage 1 (territory finish).

Run:  uv run --with ezdxf --with numpy --with shapely --with scipy --with matplotlib python analyse.py <out dir> [variant ...]
Reads <out dir>/<variant>/<variant>.nc, summary.json, deviations.{json,bin}. Writes
metrics/gcode_<out name>.json and pictures under figs/.

Frames (proof in STAGE1.md, section "The sea lands on the sea"):
- The sea outline (sea_pocket.dxf) is in the model frame. Stock-local = model - stock origin
  (origin_x -63, origin_y -21 in the fixture: + (63, 21)).
- Setup "3 Front" is flipped about the stock y axis: G-code (x, y) = stock-local (x, SY - y)
  (sea_share.py: myp = SY - y).
- deviations.bin: origin_xy (0, SY), col step +x, row step -y, in the stock-relative global frame
  (deviations.json "frame"), so cell (r, c) = stock-local (c * cell, SY - r * cell). uncut = -dev
  (extract.py, Trap 1 of the sweep).
Feed time = path length / programmed F (no acceleration); the share of it inside the sea scales
the summary.json runtime of the op.
"""
from __future__ import annotations

import json
import re
import sys
import tomllib
from pathlib import Path

import ezdxf
import matplotlib
import numpy as np
from scipy import ndimage as ndi
from shapely import contains_xy
from shapely.geometry import Polygon
from shapely.affinity import translate

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

HERE = Path(__file__).resolve().parent
P = tomllib.loads((HERE / "base_territory.toml").read_text())
SX, SY = P["job"]["stock"]["x"], P["job"]["stock"]["y"]
OX, OY = -P["job"]["stock"]["origin_x"], -P["job"]["stock"]["origin_y"]
CNC = Path("/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_wide")
(_e,) = list(ezdxf.readfile(CNC / "sea_pocket.dxf").modelspace())
SEA = translate(Polygon([(v.dxf.location.x, v.dxf.location.y) for v in _e.vertices]), OX, OY)
NUM = re.compile(r"([GXYZF])(-?[\d.]+)")


def op_sections(nc: Path, names: dict[str, int]):
    """Yield (op id, lines) per op section; a section starts at the comment line that names the op."""
    cur, buf = None, []
    for line in nc.open():
        s = line.strip()
        if s.startswith("(") and s[1:-1] in names:
            if cur is not None:
                yield cur, buf
            cur, buf = names[s[1:-1]], []
            continue
        if cur is not None:
            buf.append(s)
    if cur is not None:
        yield cur, buf


def moves(lines, state):
    """Moves (g, x0, y0, z0, x1, y1, z1, f) in G-code coordinates; arcs as chords."""
    x, y, z, f, g = state
    out = []
    for s in lines:
        if not s or s.startswith("(") or s.startswith("M") or s.startswith("T"):
            continue
        w = dict((k, float(v)) for k, v in NUM.findall(s))
        if "G" in w and int(w["G"]) in (0, 1, 2, 3):
            g = int(w["G"])
        if "F" in w:
            f = w["F"]
        nx, ny, nz = w.get("X", x), w.get("Y", y), w.get("Z", z)
        if (nx, ny, nz) != (x, y, z):
            out.append((g, x, y, z, nx, ny, nz, f))
        x, y, z = nx, ny, nz
    return np.array(out, float).reshape(-1, 8), (x, y, z, f, g)


def split(m: np.ndarray) -> dict:
    g = m[:, 0]
    L = np.linalg.norm(m[:, 4:7] - m[:, 1:4], axis=1)
    mx, my = (m[:, 1] + m[:, 4]) / 2, SY - (m[:, 2] + m[:, 5]) / 2
    ins = contains_xy(SEA, mx, my)
    cut = g >= 1
    t = np.where(cut, L / np.maximum(m[:, 7], 1e-9), 0.0)
    return {"feed_min_in_sea": round(float(t[ins].sum()), 2), "feed_min_out_sea": round(float(t[~ins].sum()), 2),
            "feed_len_in_sea_mm": round(float(L[cut & ins].sum()), 0), "feed_len_out_sea_mm": round(float(L[cut & ~ins].sum()), 0),
            "rapid_len_mm": round(float(L[~cut].sum()), 0)}


def path_png(name: str, op_id: int, m: np.ndarray, out: Path) -> None:
    cut = m[:, 0] >= 1
    fig, ax = plt.subplots(figsize=(9, 6), dpi=110)
    xs = np.stack([m[cut, 1], m[cut, 4], np.full(cut.sum(), np.nan)], 1).ravel()
    ys = SY - np.stack([m[cut, 2], m[cut, 5], np.full(cut.sum(), np.nan)], 1).ravel()
    ax.plot(xs, ys, lw=0.15, color="#1f6fb2")
    bx, by = SEA.exterior.xy
    ax.plot(bx, by, color="#d03b2f", lw=0.8, label="sea_pocket.dxf (stock-local)")
    ax.set_aspect("equal"); ax.set_xlim(0, SX); ax.set_ylim(0, SY)
    ax.set_title(f"{name}: op {op_id} feed moves, G-code (x, y) mapped to stock-local (x, {SY:g} - y)", fontsize=8)
    ax.legend(fontsize=7, loc="lower left")
    fig.savefig(out, bbox_inches="tight"); plt.close(fig)


def border(vdir: Path, name: str, figdir: Path) -> dict:
    j = json.loads((vdir / "deviations.json").read_text())
    if not j.get("written"):
        return {}
    r, c, cell = j["rows"], j["cols"], j["cell_mm"]
    assert abs(j["origin_xy"][1] - SY) < 1e-6 and abs(j["origin_xy"][0]) < 1e-6 and j["row_step_xy"][1] < 0
    a = np.fromfile(vdir / "deviations.bin", "<f4")
    dev = a[: r * c].reshape(r, c)
    up = -dev
    xs = np.arange(c) * cell
    ys = SY - np.arange(r) * cell
    gx, gy = np.meshgrid(xs, ys)
    insea = contains_xy(SEA, gx, gy)
    valid = np.isfinite(dev)
    # Signed distance to the sea edge (mm, + inside the sea), from the 0.2 mm grid.
    din = ndi.distance_transform_edt(insea) * cell
    dout = ndi.distance_transform_edt(~insea) * cell
    sd = np.where(insea, din, -dout)
    out = {}
    for lo, hi, key in ((-6, 0, "land_band_0_6"), (0, 6, "sea_band_0_6"), (6, 1e9, "sea_inner"), (-1e9, -6, "land_far")):
        mk = valid & (sd > lo) & (sd <= hi)
        out[key] = {"area_mm2": round(float(mk.sum() * cell * cell), 0),
                    "over_0.2_mm2": round(float((mk & (up > 0.2)).sum() * cell * cell), 1),
                    "over_0.5_mm2": round(float((mk & (up > 0.5)).sum() * cell * cell), 1),
                    "gouge_0.05_mm2": round(float((mk & (up < -0.05)).sum() * cell * cell), 1),
                    "p50_mm": round(float(np.nanmedian(up[mk])), 3) if mk.any() else None,
                    "p95_mm": round(float(np.nanpercentile(up[mk], 95)), 3) if mk.any() else None}
    # The mean uncut against the signed distance (1 mm bins, -10..10): a step line shows as a jump.
    prof = []
    for d0 in range(-10, 10):
        mk = valid & (sd > d0) & (sd <= d0 + 1)
        prof.append([d0 + 0.5, round(float(np.nanmean(up[mk])), 3) if mk.any() else None])
    out["profile_mean_uncut_by_distance"] = prof
    # Picture: a window over a part of the sea border.
    fig, axs = plt.subplots(1, 2, figsize=(13, 6), dpi=110)
    for ax, (x0, x1, y0, y1) in zip(axs, ((200, 300, 280, 350), (430, 530, 150, 250))):
        cs = slice(int(x0 / cell), int(x1 / cell)); rs = slice(int((SY - y1) / cell), int((SY - y0) / cell))
        im = ax.imshow(np.clip(up[rs, cs], -0.1, 0.5), extent=(x0, x1, y0, y1), cmap="viridis", vmin=-0.1, vmax=0.5)
        bx, by = SEA.exterior.xy
        ax.plot(bx, by, color="#ff4040", lw=0.6)
        ax.set_xlim(x0, x1); ax.set_ylim(y0, y1)
    fig.colorbar(im, ax=axs, shrink=0.8, label="uncut mm (material over the model; clip -0.1..0.5)")
    fig.suptitle(f"{name}: uncut depth around the sea border (red, stock-local)", fontsize=9)
    fig.savefig(figdir / f"border_{name}.png", bbox_inches="tight"); plt.close(fig)
    return out


def main() -> None:
    heavy = Path(sys.argv[1])
    names = sys.argv[2:] or [v["name"] for v in json.loads((heavy / "variants.json").read_text())["variants"] if v["status"] == "ok"]
    figdir = HERE / "figs"; figdir.mkdir(exist_ok=True)
    res = {}
    mfile = HERE / "metrics" / f"gcode_{heavy.name}.json"
    if mfile.exists():
        res = json.loads(mfile.read_text())
    for name in names:
        vdir = heavy / name
        nc = vdir / f"{name}.nc"
        if not nc.exists():
            print(name, "no G-code"); continue
        s = json.loads((vdir / "summary.json").read_text())
        ops = {t["name"].replace("(", "[").replace(")", "]"): t["id"] for t in s["per_toolpath"]}
        rt = {t["id"]: t["runtime_s"] / 60 for t in s["per_toolpath"]}
        row = {"ops": {}}
        state = (0.0, 0.0, 0.0, 1000.0, 0)
        for oid, lines in op_sections(nc, ops):
            m, state = moves(lines, state)
            sp = split(m)
            ft = sp["feed_min_in_sea"] + sp["feed_min_out_sea"]
            sp["runtime_min"] = round(rt[oid], 2)
            sp["runtime_min_in_sea_scaled"] = round(rt[oid] * sp["feed_min_in_sea"] / ft, 2) if ft > 0 else 0.0
            row["ops"][str(oid)] = sp
            if oid in (20, 44, 45):
                path_png(name, oid, m, figdir / f"path_{name}_op{oid}.png")
        row["border"] = border(vdir, name, figdir)
        res[name] = row
        print(name, {k: (v["feed_min_in_sea"], v["feed_min_out_sea"]) for k, v in row["ops"].items()})
    mfile.write_text(json.dumps(res, indent=1) + "\n")


if __name__ == "__main__":
    main()
