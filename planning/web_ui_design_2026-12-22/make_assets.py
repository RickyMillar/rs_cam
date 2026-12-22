#!/usr/bin/env python3
"""Make terrain.js and fonts.css for the design sketches.

The pages need no build step. Run this script only to change the data grid or
the font set. It reads the rivmap100 fixture and local font files.
"""
import base64, io, pathlib
import numpy as np
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

HERE = pathlib.Path(__file__).parent
REPO = HERE.parent.parent
FIX = REPO / "crates/rs_cam_core/tests/fixtures"
STEP = 0.4  # mm, the grid of the sketch, not of the product

raw = (FIX / "rivmap100_rough_2026-11-04_7effc804/terrain.stl").read_bytes()
n = int.from_bytes(raw[80:84], "little")
tri = np.frombuffer(raw[84:], np.dtype([("n", "<f4", 3), ("v", "<f4", (3, 3)), ("a", "<u2")]), count=n)["v"]
M = round(100 / STEP) + 1
z = np.full((M, M), -1.0)
for t in tri:
    lo = np.maximum(np.ceil(t[:, :2].min(0) / STEP - 1e-6), 0).astype(int)
    hi = np.minimum(np.floor(t[:, :2].max(0) / STEP + 1e-6), M - 1).astype(int)
    if (hi < lo).any():
        continue
    (x0, y0, z0), (x1, y1, z1), (x2, y2, z2) = t.tolist()
    d = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2)
    if abs(d) < 1e-12:
        continue
    for j in range(lo[1], hi[1] + 1):
        for i in range(lo[0], hi[0] + 1):
            x, y = i * STEP, j * STEP
            a = ((y1 - y2) * (x - x2) + (x2 - x1) * (y - y2)) / d
            b = ((y2 - y0) * (x - x2) + (x0 - x2) * (y - y2)) / d
            c = 1 - a - b
            if min(a, b, c) > -1e-4:
                z[j, i] = max(z[j, i], a * z0 + b * z1 + c * z2)
print("grid", z.shape, "missing cells", int((z < 0).sum()), "z", z.min(), z.max())
z = np.clip(z, 0, 12)
q = np.round(z / 12 * 65535).astype("<u2").tobytes()

lines, cur, px = [], None, None
tok = [s.strip() for s in (FIX / "rivmap100_dxf_2026-10-20_c3808eb0/rivers_aligned.dxf").read_text().split("\n")]
for code, val in zip(tok[0::2], tok[1::2]):
    if code == "0":
        cur = [] if val == "LWPOLYLINE" else None
        if cur is not None:
            lines.append(cur)
    elif cur is not None and code == "10":
        px = float(val)
    elif cur is not None and code == "20":
        cur += [round(px, 2), round(float(val), 2)]
print("rivers", len(lines), "points", sum(len(l) // 2 for l in lines))
(HERE / "terrain.js").write_text(
    "// Made by make_assets.py from the rivmap100 fixture (terrain.stl, rivers_aligned.dxf).\n"
    f"window.TERRAIN={{step:{STEP},m:{M},zmax:12,b64:\"{base64.b64encode(q).decode()}\"}};\n"
    f"window.RIVERS={str(lines).replace(' ', '')};\n")

F = REPO / "crates/rs_cam_viz/assets/fonts"
S = pathlib.Path("/usr/share/fonts/truetype")
US = S / "ubuntu/UbuntuSans[wdth,wght].ttf"
JOBS = [("Inter", 400, F / "Inter-Regular.ttf", None), ("Inter", 500, F / "Inter-Medium.ttf", None),
        ("Inter", 600, F / "Inter-SemiBold.ttf", None),
        ("UbuntuCond", 400, US, dict(wdth=75, wght=400)), ("UbuntuCond", 600, US, dict(wdth=75, wght=600)),
        ("UbuntuS", 400, US, dict(wdth=100, wght=400)), ("UbuntuS", 600, US, dict(wdth=100, wght=600)),
        ("LatoX", 400, S / "lato/Lato-Regular.ttf", None), ("LatoX", 600, S / "lato/Lato-Semibold.ttf", None),
        ("LatoX", 700, S / "lato/Lato-Bold.ttf", None),
        ("OpenX", 400, S / "open-sans/OpenSans-Regular.ttf", None), ("OpenX", 600, S / "open-sans/OpenSans-Semibold.ttf", None)]
css = ["/* Made by make_assets.py. Subsets of open fonts, embedded so that file:// works. */"]
for fam, wt, path, axes in JOBS:
    f = TTFont(path)
    if axes and "fvar" in f:
        f = instancer.instantiateVariableFont(f, axes)
    o = subset.Options(); o.flavor = "woff2"; o.layout_features = ["kern", "tnum", "liga", "mark", "ccmp", "case", "zero"]
    s = subset.Subsetter(o)
    s.populate(unicodes=[*range(32, 127), 0xB0, 0xB1, 0xB7, 0xD7, 0xD8, 0xF7, 0x2013, 0x2014, 0x2018, 0x2019, 0x201C, 0x201D, 0x2026, 0x2192, 0x2190, 0x2191, 0x2193, 0x2212, 0x2264, 0x2265, 0xB2, 0xB3])
    s.subset(f); buf = io.BytesIO(); f.flavor = "woff2"; f.save(buf)
    feats = {r.FeatureTag for r in f["GSUB"].table.FeatureList.FeatureRecord} if "GSUB" in f and f["GSUB"].table.FeatureList else set()
    print(fam, wt, len(buf.getvalue()), sorted(feats))
    css.append(f"@font-face{{font-family:'{fam}';font-weight:{wt};src:url(data:font/woff2;base64,{base64.b64encode(buf.getvalue()).decode()}) format('woff2')}}")
(HERE / "fonts.css").write_text("\n".join(css) + "\n")
