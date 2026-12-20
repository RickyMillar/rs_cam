"""Stage 0K: S-RULE check in cut order (with same-level credit).

The upper-bound check of analyze.py reads all points of a level before it
stamps any of them. This check stamps in a cut order: the levels from the top
down (all points of level k before level k - 1), and inside a level the points
in the finish order of the trace (ring by ring). Before it stamps a point, it
reads the layer over the cutter surface (r <= RFULL) on the stock that all the
earlier points left. That layer is the depth at the leading front of the
cutter. Level 0 (the finish) is checked and stamped the same way.
The real kernel cuts area by area (depth_steps.rs); the model order also cuts
every higher level of a point before its lower levels.

Use: uv run --with numpy --with scipy --with numba python rule_ordered.py <op.npz> <M0> <d>
     <pre dir> <tp json> <ball R> <taper deg> <shaft R> <scallop h> <out.json>
"""
import sys, json, numpy as np
from numba import njit
from scipy.spatial import cKDTree
npz, M0, d, gdir, tpj, RB, TAPER, RS, SCH, OUT = sys.argv[1:11]
M0 = int(M0); d = float(d); RB = float(RB); TAPER = float(TAPER); RS = float(RS); SCH = float(SCH)
if TAPER > 0:
    a = np.radians(TAPER); TA = np.tan(a); RC = RB * np.cos(a); OFF = RB * (1 - np.sin(a)) - RC / TA
else:
    TA = 1.0; RC = 1e9; OFF = 0.0

@njit(cache=False)
def h1(r, RB, RS, RC, TA, OFF):
    # tool/tapered_ball.rs height_at_radius (plain ball when RC is huge)
    if r <= RC:
        rr = min(r, RB)
        return RB - np.sqrt(max(RB * RB - rr * rr, 0.0))
    return min(r, RS) / TA + OFF

@njit(cache=False)
def walk(top, seq_pts, seq_lvz, px, py, pz, o0, o1, cs, rsx, rad, RFULL, RB, RS, RC, TA, OFF):
    R, C = top.shape
    out = np.full(len(seq_pts), -1e9)
    for s in range(len(seq_pts)):
        i = seq_pts[s]; base = pz[i] + seq_lvz[s]
        r0 = int(np.rint((400.0 - py[i] - o1) / rsx)); c0 = int(np.rint((px[i] - o0) / cs))
        worst = -1e9
        for dr in range(-rad, rad + 1):
            row = r0 + dr
            if row < 0 or row >= R: continue
            cy = 400.0 - (o1 + row * rsx)
            for dc in range(-rad, rad + 1):
                col = c0 + dc
                if col < 0 or col >= C: continue
                cx = o0 + col * cs
                r = np.hypot(cx - px[i], cy - py[i])
                if r > RS: continue
                surf = base + h1(r, RB, RS, RC, TA, OFF)
                if r <= RFULL:
                    v = top[row, col] - surf
                    if v > worst: worst = v
                if top[row, col] > surf: top[row, col] = surf
        out[s] = worst
    return out

s = np.load(npz)['s']
mv, x, y, z, t, cut, kin, tr = s[:, 0], s[:, 1], s[:, 2], s[:, 3], s[:, 4], s[:, 5], s[:, 6], s[:, 12]
fin = (cut == 1) & ((kin == 0) | (kin == 3)) & (mv >= M0) & (tr == 0)
fx, fy, fz, ft = x[fin], y[fin], z[fin], t[fin]
meta = json.load(open(gdir + '/deviations.json')); R, C = meta['rows'], meta['cols']
top0 = np.fromfile(gdir + '/deviations.bin', dtype='<f4')[R * C:].reshape(R, C).astype(float)
top0 = np.where(np.isnan(top0), -1e9, top0)
o = meta['origin_xy']; cs = meta['col_step_xy'][0]; rsx = meta['row_step_xy'][1]; cell = abs(cs)
RFULL = RS - 1.24 * cell
rad = int(np.ceil(RS / cell)) + 1
args = (o[0], o[1], cs, rsx, rad, RFULL, RB, RS, RC, TA, OFF)

# footprint layers at the radii of analyze.py, on the stock before the op
oy, ox = np.mgrid[-rad:rad + 1, -rad:rad + 1]; oy = oy.ravel(); ox = ox.ravel()
hv = np.vectorize(lambda r: h1(r, RB, RS, RC, TA, OFF))
RADII = [0.71 * cell, 0.5, 1.0, 1.5, RFULL]
LF = np.full((len(fx), len(RADII)), -1e9)
r0 = np.round((400 - fy - o[1]) / rsx).astype(int); c0 = np.round((fx - o[0]) / cs).astype(int)
for a0 in range(0, len(fx), 20000):
    sl = slice(a0, a0 + 20000)
    rr = r0[sl, None] + oy; cc = c0[sl, None] + ox
    r = np.hypot(o[0] + cc * cs - fx[sl, None], 400 - (o[1] + rr * rsx) - fy[sl, None])
    rr = np.clip(rr, 0, R - 1); cc = np.clip(cc, 0, C - 1)
    if TAPER > 0:
        hh = np.where(r <= RC, RB - np.sqrt(np.maximum(RB * RB - np.minimum(r, RB) ** 2, 0)), np.minimum(r, RS) / TA + OFF)
    else:
        hh = RB - np.sqrt(np.maximum(RB * RB - np.minimum(r, RB) ** 2, 0))
    L = top0[rr, cc] - (fz[sl, None] + hh)
    for j, rd in enumerate(RADII):
        LF[sl, j] = np.where(r <= rd, L, -1e9).max(axis=1)
def count(L, step):
    return np.where(L <= step, 0, np.maximum(np.ceil(L / step) - 1, 0)).astype(int)
ann = json.load(open(tpj))['debug_trace']['annotations']
starts = [a_['move_index'] for a_ in ann if a_['label'].startswith('Ring')]
ring = np.searchsorted(starts, mv[fin] - M0, side='right')
s0 = 2 * np.sqrt(2 * RB * SCH - SCH * SCH)
tree = cKDTree(np.c_[fx, fy])

def check(n, step, keep):
    top = top0.copy(); res = {}
    for lv in range(int(n.max()), -1, -1):
        sel = np.where((n >= lv) & (keep if lv > 0 else True))[0]
        if len(sel) == 0: continue
        w = walk(top, sel.astype(np.int64), np.full(len(sel), lv * step), fx, fy, fz, *args)
        w = w[w > -1e8]
        res[f'L{lv}'] = {'points': int(len(sel)), 'max': float(w.max()), 'p999': float(np.percentile(w, 99.9)),
                         'over_step+0.05': int((w > step + 0.05).sum())}
    return res

out = {'note': 'ordered check: levels top-down, finish order inside a level'}
variants = [('current_full_radius', count(LF[:, -1], d), d, np.ones(len(fx), bool))]
for j, rd in enumerate(RADII[:-1]):
    variants.append((f'C1_radius_{rd:.2f}', count(LF[:, j], d), d, np.ones(len(fx), bool)))
for m_ in (2, 3):
    keep = (ring % m_) == 0
    n = count(LF[:, -1], d)
    variants.append((f'C2_every_{m_}_step_{d:.3f}', n, d, keep))
    nb = tree.query_ball_point(np.c_[fx, fy], m_ * s0)
    lens = np.array([len(b) for b in nb]); flat = np.concatenate(nb)
    nk = np.maximum.reduceat(n[flat], np.r_[0, np.cumsum(lens)[:-1]])
    variants.append((f'C2_every_{m_}_step_{d:.3f}_cover_{m_ * s0:.2f}', nk, d, keep))
for name, n, step, keep in variants:
    r = check(n, step, keep)
    out[name] = {'time_min_plan_model': float(((n * keep) * ft).sum() / 60), 'rule': r}
    print(name, round(out[name]['time_min_plan_model'], 2),
          {L: (round(v['max'], 3), v['over_step+0.05']) for L, v in r.items()}, flush=True)
json.dump(out, open(OUT, 'w'), indent=1)
