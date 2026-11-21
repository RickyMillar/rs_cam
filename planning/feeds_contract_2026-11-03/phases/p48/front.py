"""P48 instrument: the stock that the front G-code leaves, against the relief.

Frame: the node frame of p37/gapmap (setup local, cell 0.2 mm). Measured
2026-11-22: the front G-code X, Y ARE node coordinates (finish tips sit on the
target with p5 0.000 mm; the +(18.5, 8.5) shift gives p5 -2.97 mm).
Target: `relief_sheet_s1.stl` flipped by the FaceUp::Bottom row of
compute/transform.rs: (x, D - y, H - z) in stock-local coordinates.

Tools: gapmap.TOOLS plus T5, the R1 tapered ball (ball radius 1.0, taper
half angle 5.7106 deg from the [[tools]] row id 4), stamped as a ball of
radius 1.0 with a cone above the tangent ring.

usage:
  front.py target
  front.py replay <nc> <out.npz>          (a snapshot after each op)
  front.py replay_from <snap.npz> <key> <nc> <op prefixes> <out.npz>
  front.py report <out.npz> [op index ...]
"""
import math, os, struct, sys
import numpy as np
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "p37"))
import gapmap as g

H = os.path.dirname(os.path.abspath(__file__))
STL = "/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_21/relief_sheet_s1.stl"
SHIFT = (18.5, 8.5)   # stock origin: model -> stock-local for the target only
GSHIFT = (0.0, 0.0)  # G-code -> node (measured, see the docstring)
CELL, NX, NY, SX, SY, ZH = g.CELL, g.NX, g.NY, g.SX, g.SY, g.STOCK_TOP
FRONT_TOP = 25.0  # the face pass: "Face front to T" cuts the stock to Z 25.0 (top_z of the job)
g.TOOLS[5] = ("tball", 1.0, 5.7106)
g.TOOLS[43] = ("tball", 3.0, 0.0)


def target():
    out = os.path.join(H, "target_front.npy")
    if os.path.exists(out):
        return np.load(out)
    b = open(STL, "rb").read()
    n = struct.unpack("<I", b[80:84])[0]
    a = np.frombuffer(b, dtype=np.dtype([("n", "<f4", 3), ("v", "<f4", (3, 3)), ("a", "<u2")]), count=n, offset=84)
    v = a["v"].astype(np.float64).copy()
    lx = v[:, :, 0] + SHIFT[0]; ly = v[:, :, 1] + SHIFT[1]
    v[:, :, 0] = lx; v[:, :, 1] = SY - ly; v[:, :, 2] = ZH - v[:, :, 2]
    # gapmap.target() rasterises the highest triangle; reuse its body on these vertices
    top = np.full((NY, NX), -np.inf)
    x, y, z = v[:, :, 0], v[:, :, 1], v[:, :, 2]
    i0 = np.ceil(x.min(1) / CELL - 1e-9).astype(int); i1 = np.floor(x.max(1) / CELL + 1e-9).astype(int)
    j0 = np.ceil(y.min(1) / CELL - 1e-9).astype(int); j1 = np.floor(y.max(1) / CELL + 1e-9).astype(int)
    d = (y[:, 1] - y[:, 2]) * (x[:, 0] - x[:, 2]) + (x[:, 2] - x[:, 1]) * (y[:, 0] - y[:, 2])
    ok = (np.abs(d) > 1e-12) & (i1 >= i0) & (j1 >= j0)

    def put(idx, I, J):
        px, py = I * CELL, J * CELL
        w0 = ((y[idx, 1] - y[idx, 2]) * (px - x[idx, 2]) + (x[idx, 2] - x[idx, 1]) * (py - y[idx, 2])) / d[idx]
        w1 = ((y[idx, 2] - y[idx, 0]) * (px - x[idx, 2]) + (x[idx, 0] - x[idx, 2]) * (py - y[idx, 2])) / d[idx]
        w2 = 1 - w0 - w1
        e = -1e-7
        m = (w0 >= e) & (w1 >= e) & (w2 >= e) & (I >= 0) & (I < NX) & (J >= 0) & (J < NY)
        zz = w0 * z[idx, 0] + w1 * z[idx, 1] + w2 * z[idx, 2]
        np.maximum.at(top, (J[m], I[m]), zz[m])

    K = 6
    small = ok & (i1 - i0 < K) & (j1 - j0 < K)
    idx = np.nonzero(small)[0]
    for dj in range(K):
        for di in range(K):
            put(idx, i0[idx] + di, j0[idx] + dj)
    for t in np.nonzero(ok & ~small)[0]:
        I, J = np.meshgrid(np.arange(i0[t], i1[t] + 1), np.arange(j0[t], j1[t] + 1))
        put(np.full(I.size, t), I.ravel(), J.ravel())
    np.save(out, top)
    return top


def stamp_tball(top, R, half, p0, p1):
    """Ball of radius R (tip at z), cone of half angle `half` above the tangent ring."""
    x0, y0, z0 = p0; x1, y1, z1 = p1
    ca = math.cos(math.radians(half)); sa = math.sin(math.radians(half))
    rt = R * ca                                   # tangent ring radius
    zt = R - R * sa                               # tangent ring height over the tip
    RR = rt + (6.0 - 2 * rt) if half > 0 else R   # reach used for the window (cone to 6 mm shank)
    RR = min(RR, 3.0) if half > 0 else R
    ia = max(0, int(math.ceil((min(x0, x1) - RR) / CELL))); ib = min(NX - 1, int(math.floor((max(x0, x1) + RR) / CELL)))
    ja = max(0, int(math.ceil((min(y0, y1) - RR) / CELL))); jb = min(NY - 1, int(math.floor((max(y0, y1) + RR) / CELL)))
    if ib < ia or jb < ja:
        return
    X = np.arange(ia, ib + 1) * CELL; Y = (np.arange(ja, jb + 1) * CELL)[:, None]
    dx, dy = x1 - x0, y1 - y0; L2 = dx * dx + dy * dy
    sub = top[ja:jb + 1, ia:ib + 1]

    def prof(dist):
        ball = R - np.sqrt(np.maximum(R * R - dist * dist, 0.0))
        cone = zt + (dist - rt) / math.tan(math.radians(half)) if half > 0 else np.full(dist.shape, np.inf)
        return np.where(dist <= rt, ball, np.where(dist <= RR, cone, np.inf))

    if L2 < 1e-18:
        dist = np.sqrt((X - x0) ** 2 + (Y - y0) ** 2)
        np.minimum(sub, min(z0, z1) + prof(dist), out=sub)
        return
    t = ((X - x0) * dx + (Y - y0) * dy) / L2
    perp2 = ((X - x0) * dy - (Y - y0) * dx) ** 2 / L2
    best = np.full(t.shape, np.inf)
    tc = np.clip(t, 0.0, 1.0)
    # sample the move: the ends, the foot, and 6 inner points (moves of the finish are short)
    for tt in [np.zeros_like(tc), np.ones_like(tc), tc] + [np.full(tc.shape, f) for f in (1/7, 2/7, 3/7, 4/7, 5/7, 6/7)]:
        dist = np.sqrt(perp2 + ((tt - t) ** 2) * L2)
        best = np.minimum(best, z0 + tt * (z1 - z0) + prof(dist))
    np.minimum(sub, best, out=sub)


def stamp(top, tool, p0, p1):
    kind, R, half = g.TOOLS[tool]
    if kind == "tball":
        stamp_tball(top, R, half, p0, p1)
    else:
        g.stamp(top, tool, p0, p1)


def replay(nc, out):
    top = np.full((NY, NX), ZH)
    snaps = {}; names = []; cur = None; n = 0
    for op, tool, p0, p1 in g.moves(nc):
        p0 = (p0[0] + GSHIFT[0], p0[1] + GSHIFT[1], p0[2]); p1 = (p1[0] + GSHIFT[0], p1[1] + GSHIFT[1], p1[2])
        if op != cur:
            if cur is not None:
                snaps[len(names) - 1] = top.astype(np.float32).copy()
                print("op done", cur, n, flush=True)
            names.append(op); cur = op
        stamp(top, tool, p0, p1); n += 1
    snaps[len(names) - 1] = top.astype(np.float32).copy()
    np.savez_compressed(out, names=np.array(names), **{f"s{k}": v for k, v in snaps.items()})
    print("fed pieces", n, "ops", names)


def replay_from(snap, key, nc, prefixes, out):
    """Start from a cached stock (snapshot `key` of `snap`) and stamp only the ops
    whose name starts with one of `prefixes` (comma-separated)."""
    top = np.load(snap)[key].astype(np.float64)
    pre = tuple(prefixes.split(","))
    n = 0
    for op, tool, p0, p1 in g.moves(nc):
        if op is None or not op.startswith(pre):
            continue
        stamp(top, tool, p0, p1); n += 1
    np.savez_compressed(out, names=np.array([prefixes]), s0=top.astype(np.float32))
    print("fed pieces", n)


def report(path, which):
    z = np.load(path)
    T = target()
    m = np.isfinite(T)
    names = list(z["names"])
    for k in (which or range(len(names))):
        s = z[f"s{k}"].astype(np.float64)
        left = s - T
        L = left[m]
        print(f"after op {k} '{names[k][:50]}': relief nodes {m.sum()}")
        print(f"   left over the relief: mean {L.mean():.3f}, p50 {np.percentile(L,50):.3f}, p90 {np.percentile(L,90):.3f}, p99 {np.percentile(L,99):.3f}, max {L.max():.3f} mm; under the relief (gouge) min {L.min():.3f}")
        for b in (0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 3.0):
            print(f"      area left > {b:4.2f} mm: {np.count_nonzero(L > b) * CELL * CELL:10.1f} mm2 ({100*np.mean(L > b):5.1f} %)")
        print(f"      volume left: {L[L > 0].sum() * CELL * CELL / 1000:.1f} cm3; gouge > 0.05 mm: {np.count_nonzero(L < -0.05) * CELL * CELL:.1f} mm2")


if __name__ == "__main__":
    if sys.argv[1] == "target":
        t = target(); f = np.isfinite(t)
        print(t.shape, f.sum(), t[f].min(), t[f].max())
    elif sys.argv[1] == "replay":
        replay(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "replay_from":
        replay_from(*sys.argv[2:7])
    elif sys.argv[1] == "report":
        report(sys.argv[2], [int(v) for v in sys.argv[3:]])
