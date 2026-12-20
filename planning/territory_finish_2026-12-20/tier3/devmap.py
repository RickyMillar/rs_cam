"""Uncut maps of two variants and their difference (the deviations frame of
wide_finish_sweep_2026-12-19/extract.py: uncut = -dev, 3 mm rim eroded).

Run: uv run --with numpy --with scipy python devmap.py <batch> <variant A> <variant B> <out.npz>
Writes masks (uncut > 0.2 mm; R1-reachable over > 0.2 mm) of A and B to out.npz.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import numpy as np
from scipy import ndimage as ndi

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "rivmap_block_job" / "wide_finish_sweep_2026-12-19"))
from extract import ball  # noqa: E402  one owner of the reach kernel

HEAVY = Path.home() / ".cache/rs_cam_wide/sweep"


def load(batch: str, name: str):
    vdir = HEAVY / batch / name
    j = json.loads((vdir / "deviations.json").read_text())
    r, c, cell = j["rows"], j["cols"], j["cell_mm"]
    a = np.fromfile(vdir / "deviations.bin", "<f4")
    dev, top = a[: r * c].reshape(r, c), a[r * c:].reshape(r, c)
    m = np.isfinite(dev) & np.isfinite(top)
    m = ndi.binary_erosion(m, iterations=int(round(3.0 / cell)))
    up = np.where(np.isfinite(dev), -dev, 0.0)
    target = np.where(np.isfinite(top), top - up, np.nanmin(top))
    reach = ndi.grey_closing(target, structure=ball(1.0, cell))
    over_r1 = np.where(np.isfinite(top), top - reach, 0.0)
    return j, m, up, over_r1


def main() -> None:
    batch, a, b, out = sys.argv[1:5]
    ja, ma, upa, ora = load(batch, a)
    jb, mb, upb, orb = load(batch, b)
    cell = ja["cell_mm"]
    m = ma & mb
    ua, ub = (upa > 0.2) & m, (upb > 0.2) & m
    ra, rb = (ora > 0.2) & m, (orb > 0.2) & m
    k = cell * cell
    print(f"cell {cell}: uncut A {ua.sum()*k:.0f} B {ub.sum()*k:.0f}  B-only {(ub & ~ua).sum()*k:.0f}  A-only {(ua & ~ub).sum()*k:.0f}")
    print(f"R1-reach over: A {ra.sum()*k:.0f} B {rb.sum()*k:.0f}  B-only {(rb & ~ra).sum()*k:.0f}  A-only {(ra & ~rb).sum()*k:.0f}")
    np.savez_compressed(out, m=m, ua=ua, ub=ub, ra=ra, rb=rb, upa=upa.astype(np.float32), upb=upb.astype(np.float32),
                        origin=np.array(ja["origin_xy"]), cell=cell)


if __name__ == "__main__":
    main()
