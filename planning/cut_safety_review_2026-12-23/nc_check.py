"""An independent check of emitted G-code: a small stock simulator that uses no code of rs_cam.

Run (repo root):
    uv run --offline --with numpy --with numba --with trimesh python \
        planning/cut_safety_review_2026-12-23/nc_check.py JOB.nc --stock x0,y0,z0,x1,y1,z1 \
        --tool "1:ball,d=6,cut=25,shank=6" [--tool "2:..."] [--stl M.stl --shift dx,dy,dz [--flip]] \
        [--leave 0.0] [--cell 0.2] [--out out.json]

All positions are in the frame of the G-code. `--shift` moves the model into that frame (after `--flip`, a half
turn on the X axis). `--stock` is the box before the first move of the file.

The tool shapes: flat; ball; bull (r = corner radius); vbit (a = full angle in degrees, tip = flat diameter);
taper (tip = ball diameter, a = angle of ONE side in degrees). `d` is the largest cutting diameter, `cut` the
cutting length, `shank` the diameter over the cutting length (0 = not checked).

What it measures for each toolpath (a program comment before the motion starts a new one):
  gouge        the cutter is lower than the model plus --leave, also when it is 0.05 mm smaller at the side (SIDE).
               Exact at each cell centre, so no grid error can make one
  rapid        a G0 that goes into the stock
  plunge       a straight-down feed into the stock: the depth in one move and the F word
  layer        the most stock that one pass of the cutter removes in a cell (mm), and the largest descent angle in stock
  shank        stock that stands beside the shank, over the cutting length
  low_z        the lowest tip Z
It also gives the stock that is left over the model at the end (--stl only).
Limits: height map only (no undercut); arcs in XY only; G81/G82/G83 drill cycles are read; a cell is a point
sample, so a wall that is thinner than one cell can be missed. A finding here is a lead, not a proof: open the
G-code at the given line and check it by hand.
"""
import argparse, json, math, re, sys
from pathlib import Path
import numpy as np
from numba import njit

FLAT, BALL, BULL, VBIT, TAPER = range(5)
SIDE = 0.05  # mm: a gouge must stay when the cutter is this much smaller at the side (a cliff turns 0.03 mm into 2 mm)
NAMES = {"flat": FLAT, "ball": BALL, "bull": BULL, "vbit": VBIT, "taper": TAPER}
WORD = re.compile(r"([A-Z])(-?[0-9.]+)")
SKIP = ("WARNING", "MSG", "LOAD", "feeds", "air leads", "Generated", "===", "DATUM", "DOWELS", "Dowel", "This file", "rs_cam")


@njit(cache=True)
def height(kind, r, R, p, q):
    """The height of the cutter surface over the tip at the distance r from the axis."""
    if r > R:
        return 1e9
    if kind == 0:
        return 0.0
    if kind == 1:
        return R - math.sqrt(max(R * R - r * r, 0.0))
    if kind == 2:  # p = corner radius
        e = r - (R - p)
        return 0.0 if e <= 0 else p - math.sqrt(max(p * p - e * e, 0.0))
    if kind == 3:  # p = tip radius, q = half angle
        return 0.0 if r <= p else (r - p) / math.tan(q)
    c = p * math.cos(q)  # p = ball radius, q = side angle: the ball meets the cone at r = p cos q
    if r <= c:
        return p - math.sqrt(max(p * p - r * r, 0.0))
    return p - p * math.sin(q) + (r - c) / math.tan(q)


@njit(cache=True)
def walk(H, M, B, N, P, Q, no, way, x0, y0, c, a, b, kind, R, p, q, cut, shank, leave, step, res):
    """Move the cutter from a to b.

    res: 0 gouge, 1-2 its xy, 3 the stock over the tip, 4 the stock that this move removes, 5 shank, 6 the stock that
    this PASS removes. B, N: the height before this move and the number of the move. P, Q: the height before this pass
    and the path length at the last visit; a cell that the cutter left for more than its diameter starts a new pass.
    Returns the path length at the end.
    """
    n = max(1, int(math.ceil(math.sqrt((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2 + (b[2] - a[2]) ** 2) / step)))
    S = max(R, shank / 2)
    long = math.sqrt((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2 + (b[2] - a[2]) ** 2)
    ny, nx = H.shape
    for k in range(n + 1):
        t = k / n
        x, y, z = a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), a[2] + t * (b[2] - a[2])
        i0, i1 = max(0, int((x - S - x0) / c)), min(nx - 1, int((x + S - x0) / c) + 1)
        j0, j1 = max(0, int((y - S - y0) / c)), min(ny - 1, int((y + S - y0) / c) + 1)
        for j in range(j0, j1 + 1):
            for i in range(i0, i1 + 1):
                px, py = x0 + (i + 0.5) * c, y0 + (j + 0.5) * c
                r = math.sqrt((px - x) ** 2 + (py - y) ** 2)
                h = H[j, i]
                if N[j, i] != no:
                    N[j, i], B[j, i] = no, h
                if shank > 0 and r <= shank / 2 and h > z + cut + 1e-6 and r > R - 1e-9:
                    res[5] = max(res[5], h - z - cut)
                s = z + height(kind, r, R, p, q)
                if s > 1e8:
                    continue
                g = M[j, i] + leave - z - height(kind, r + SIDE, R, p, q)
                if g > res[0]:
                    res[0], res[1], res[2] = g, px, py
                now = way + t * long
                if now - Q[j, i] > 2 * R:
                    P[j, i] = h
                Q[j, i] = now
                if h - s > 1e-9:
                    res[4] = max(res[4], B[j, i] - s)
                    res[3] = max(res[3], B[j, i] - z)
                    res[6] = max(res[6], P[j, i] - s)
                    H[j, i] = s
    return way + long


def tool(text):
    n, rest = text.split(":")
    kind, *kv = rest.split(",")
    v = {k: float(x) for k, x in (e.split("=") for e in kv)}
    R = v["d"] / 2
    p, q = {"flat": (0, 0), "ball": (R, 0), "bull": (v.get("r", 0), 0), "vbit": (v.get("tip", 0) / 2, math.radians(v.get("a", 90) / 2)), "taper": (v.get("tip", 0) / 2, math.radians(v.get("a", 0)))}[kind]
    return int(n), (NAMES[kind], R, float(p), float(q), v.get("cut", 1e9), v.get("shank", 0.0))


def moves(path):
    """Yield (line number, toolpath, tool number, G word, start, end, feed). Arcs come as chords of 0.02 mm sagitta."""
    pos, g, f, t, name, moved = [None] * 3, 0, 0.0, 1, "start", True
    cyc = None
    for no, raw in enumerate(Path(path).read_text().splitlines(), 1):
        line = raw.strip()
        if line.startswith("("):
            text = line.strip("()")
            if moved and not text.startswith(SKIP):
                name, moved = text, False
            continue
        w = {}
        for k, v in WORD.findall(line.split("(")[0]):
            if k == "G":
                n = int(float(v))
                if n in (0, 1, 2, 3, 81, 82, 83, 73):
                    g = n
                    cyc = None if n < 4 else (cyc or {})
                elif n == 80:
                    g, cyc = 0, None
                elif n in (91, 20):
                    sys.exit(f"line {no}: G{n} is not supported")
            else:
                w[k] = float(v)
        t = int(w.get("T", t))
        f = w.get("F", f)
        if not w.keys() & set("XYZ"):
            continue
        new = [w.get(k, p) for k, p in zip("XYZ", pos)]
        if g > 3:
            cyc.update({k: w[k] for k in "ZR" if k in w})
            top = max(pos[2], cyc["R"])
            a = (new[0], new[1], top)
            yield no, name, t, 0, (*pos[:2], top), a, f
            yield no, name, t, 0, a, (new[0], new[1], cyc["R"]), f
            yield no, name, t, 1, (new[0], new[1], cyc["R"]), (new[0], new[1], cyc["Z"]), f
            yield no, name, t, 0, (new[0], new[1], cyc["Z"]), a, f
            pos, moved = [new[0], new[1], top], True
            continue
        if None not in pos and None not in new:
            moved = True
            if g < 2:
                yield no, name, t, g, tuple(pos), tuple(new), f
            else:
                cx, cy = pos[0] + w.get("I", 0), pos[1] + w.get("J", 0)
                r = math.hypot(pos[0] - cx, pos[1] - cy)
                a0, a1 = math.atan2(pos[1] - cy, pos[0] - cx), math.atan2(new[1] - cy, new[0] - cx)
                s = (a1 - a0) % (2 * math.pi) if g == 3 else -((a0 - a1) % (2 * math.pi))
                if abs(s) < 1e-9:
                    s = 2 * math.pi if g == 3 else -2 * math.pi
                n = max(1, math.ceil(abs(s) / (2 * math.acos(max(-1.0, 1 - 0.02 / max(r, 0.02))))))
                last = tuple(pos)
                for k in range(1, n + 1):
                    u = k / n
                    q = tuple(new) if k == n else (cx + r * math.cos(a0 + s * u), cy + r * math.sin(a0 + s * u), pos[2] + u * (new[2] - pos[2]))
                    yield no, name, t, 1, last, q, f
                    last = q
        pos = new


def model_top(stl, shift, flip, x0, y0, c, shape):
    """The top of the model at each cell centre: each triangle is drawn in the height map (exact on its plane)."""
    import trimesh
    tri = np.asarray(trimesh.load(stl, force="mesh").triangles, dtype=float)
    if flip:
        tri = tri * np.array([1, -1, -1])
    tri = tri + np.asarray(shift, dtype=float)
    M = np.full(shape, -1e9)
    draw(M, tri, x0, y0, c)
    return M


@njit(cache=True)
def draw(M, tri, x0, y0, c):
    ny, nx = M.shape
    for k in range(tri.shape[0]):
        ax, ay, az = tri[k, 0]
        bx, by, bz = tri[k, 1]
        cx, cy, cz = tri[k, 2]
        det = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy)
        if abs(det) < 1e-12:
            continue
        i0, i1 = max(0, int((min(ax, bx, cx) - x0) / c) - 1), min(nx - 1, int((max(ax, bx, cx) - x0) / c) + 1)
        j0, j1 = max(0, int((min(ay, by, cy) - y0) / c) - 1), min(ny - 1, int((max(ay, by, cy) - y0) / c) + 1)
        for j in range(j0, j1 + 1):
            for i in range(i0, i1 + 1):
                px, py = x0 + (i + 0.5) * c, y0 + (j + 0.5) * c
                u = ((by - cy) * (px - cx) + (cx - bx) * (py - cy)) / det
                v = ((cy - ay) * (px - cx) + (ax - cx) * (py - cy)) / det
                if u >= -1e-9 and v >= -1e-9 and u + v <= 1 + 1e-9:
                    M[j, i] = max(M[j, i], u * az + v * bz + (1 - u - v) * cz)


def check(nc, stock, tools, stl=None, shift=(0, 0, 0), flip=False, leave=0.0, cell=0.2, tol=0.02):
    x0, y0, z0, x1, y1, z1 = stock
    shape = (int(round((y1 - y0) / cell)), int(round((x1 - x0) / cell)))
    H = np.full(shape, float(z1))
    M = model_top(stl, shift, flip, x0, y0, cell, shape) if stl else np.full(shape, -1e9)
    B, N, P, Q = H.copy(), np.zeros(shape, np.int64), H.copy(), np.full(shape, -1e9)
    out, order, way, count = {}, [], 0.0, 0
    res = np.zeros(7)
    for no, name, t, g, a, b, f in moves(nc):
        if t not in tools:
            sys.exit(f"line {no}: tool T{t} has no --tool")
        kind, R, p, q, cut, shank = tools[t]
        key = f"{name} [T{t}]"
        if key not in out:
            out[key] = dict(moves=0, feed_min=1e9, feed_max=0, low_z=1e9, gouge_mm=0, gouge_at=None, gouge_moves=0, rapid_mm=0, rapid_at=None, rapid_moves=0,
                            plunge_mm=0, plunge_at=None, plunge_feed_max=0, layer_mm=0, layer_at=None, descent_deg=0, descent_at=None, shank_mm=0, shank_at=None)
            order.append(key)
        r = out[key]
        res[:] = 0
        count += 1
        way = walk(H, M, B, N, P, Q, count, way, x0, y0, cell, np.array(a, float), np.array(b, float), kind, R, p, q, cut, shank, leave, cell / 2, res)
        r["moves"] += 1
        r["low_z"] = min(r["low_z"], b[2])
        at = lambda *e: [no, *[round(float(v), 3) for v in e]]
        if res[0] > tol:
            r["gouge_moves"] += 1
            if res[0] > r["gouge_mm"]:
                r["gouge_mm"], r["gouge_at"] = float(res[0]), at(res[1], res[2])
        if res[5] > max(tol, r["shank_mm"]):
            r["shank_mm"], r["shank_at"] = float(res[5]), at(*b)
        if g == 0:
            if res[4] > tol:
                r["rapid_moves"] += 1
                if res[4] > r["rapid_mm"]:
                    r["rapid_mm"], r["rapid_at"] = float(res[4]), at(*b)
            continue
        r["feed_min"], r["feed_max"] = min(r["feed_min"], f), max(r["feed_max"], f)
        if res[6] > r["layer_mm"]:
            r["layer_mm"], r["layer_at"] = float(res[6]), at(*b)
        flat, dz = math.hypot(b[0] - a[0], b[1] - a[1]), a[2] - b[2]
        if res[4] > tol and dz > 1e-6:
            if flat < 1e-3:
                r["plunge_feed_max"] = max(r["plunge_feed_max"], f)
                d = min(dz, float(res[3]))
                if d > r["plunge_mm"]:
                    r["plunge_mm"], r["plunge_at"] = d, at(*b)
            else:
                e = math.degrees(math.atan2(dz, flat))
                if e > r["descent_deg"]:
                    r["descent_deg"], r["descent_at"] = e, at(*b)
    end = {}
    if stl:
        over = (H - M)[M > -1e8]
        end = dict(left_p50=float(np.percentile(over, 50)), left_p95=float(np.percentile(over, 95)), left_max=float(over.max()), under_min=float(over.min()))
    for r in out.values():
        for k, v in r.items():
            if isinstance(v, float):
                r[k] = round(v, 3)
    return dict(toolpaths={k: out[k] for k in order}, end={k: round(v, 3) for k, v in end.items()}), H, M


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("nc")
    ap.add_argument("--stock", required=True)
    ap.add_argument("--tool", action="append", required=True)
    ap.add_argument("--stl")
    ap.add_argument("--shift", default="0,0,0")
    ap.add_argument("--flip", action="store_true")
    ap.add_argument("--leave", type=float, default=0.0)
    ap.add_argument("--cell", type=float, default=0.2)
    ap.add_argument("--out")
    o = ap.parse_args()
    nums = lambda s: [float(v) for v in s.split(",")]
    result, _, _ = check(o.nc, nums(o.stock), dict(tool(t) for t in o.tool), o.stl, nums(o.shift), o.flip, o.leave, o.cell)
    text = json.dumps(result, indent=1)
    if o.out:
        Path(o.out).write_text(text)
    print(text)
