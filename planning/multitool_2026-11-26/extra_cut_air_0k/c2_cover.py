"""Stage 0K, candidate C2 with a cover rule: the extra levels run only on every
m-th finish ring; a kept point takes the largest level of all finish points within
XY radius `cover` (so a dropped ring point is covered by a kept neighbour); the
level step is d or d - cusp. Rule check as analyze.py (no same-level credit).
Use: uv run --with numpy --with scipy python c2_cover.py <op.npz> <M0> <d> <pre dir> <tp json>
     <ball R> <taper deg> <shaft R> <scallop h> <out.json>
"""
import sys, json, numpy as np
from scipy.spatial import cKDTree
npz, M0, d, gdir, tpj, RB, TAPER, RS, SCH, OUT = sys.argv[1:11]
M0 = int(M0); d0 = float(d); RB = float(RB); TAPER = float(TAPER); RS = float(RS); SCH = float(SCH)
if TAPER > 0:
    a = np.radians(TAPER); ta = np.tan(a); rc = RB * np.cos(a); hc = RB * (1 - np.sin(a)); off = hc - rc / ta
    h_of = lambda r: np.where(r <= rc, RB - np.sqrt(np.maximum(RB * RB - np.minimum(r, RB) ** 2, 0)), np.minimum(r, RS) / ta + off)
else:
    h_of = lambda r: RB - np.sqrt(np.maximum(RB * RB - np.minimum(r, RB) ** 2, 0))
s = np.load(npz)['s']
mv, x, y, z, t, cut, kin, tr = s[:, 0], s[:, 1], s[:, 2], s[:, 3], s[:, 4], s[:, 5], s[:, 6], s[:, 12]
fin = (cut == 1) & ((kin == 0) | (kin == 3)) & (mv >= M0) & (tr == 0)
fx, fy, fz, ft = x[fin], y[fin], z[fin], t[fin]
meta = json.load(open(gdir + '/deviations.json')); R, C = meta['rows'], meta['cols']
top = np.fromfile(gdir + '/deviations.bin', dtype='<f4')[R * C:].reshape(R, C).astype(float)
top = np.where(np.isnan(top), -1e9, top)
o = meta['origin_xy']; cs = meta['col_step_xy'][0]; rsx = meta['row_step_xy'][1]; cell = abs(cs)
cell_of = lambda px, py: (np.round((400 - py - o[1]) / rsx).astype(int), np.round((px - o[0]) / cs).astype(int))
cell_xy = lambda row, col: (o[0] + col * cs, 400 - (o[1] + row * rsx))
RFULL = RS - 1.24 * cell
rc_ = int(np.ceil(RS / cell)) + 1
oy, ox = np.mgrid[-rc_:rc_ + 1, -rc_:rc_ + 1]; oy = oy.ravel(); ox = ox.ravel()
r0, c0 = cell_of(fx, fy)
def read(st, q, lv, step):
    rr = r0[q, None] + oy; cc = c0[q, None] + ox
    cx, cy = cell_xy(rr, cc); r = np.hypot(cx - fx[q, None], cy - fy[q, None])
    return rr, cc, r
def count(L, step):
    return np.where(L <= step, 0, np.maximum(np.ceil(L / step) - 1, 0)).astype(int)
LF = np.empty(len(fx))
for a0 in range(0, len(fx), 20000):
    q = np.arange(a0, min(a0 + 20000, len(fx)))
    rr, cc, r = read(top, q, 0, 0)
    ok = r <= RFULL; rr = np.clip(rr, 0, R - 1); cc = np.clip(cc, 0, C - 1)
    LF[q] = np.where(ok, top[rr, cc] - (fz[q, None] + h_of(r)), -1e9).max(axis=1)
def rule_check(nf, step, keep):
    st = top.copy(); out = {}
    for lv in range(int(nf.max()), -1, -1):
        sel = np.where((nf >= lv) & (keep if lv > 0 else True))[0]
        worst = np.full(len(sel), -1e9)
        for a0 in range(0, len(sel), 20000):
            q = sel[a0:a0 + 20000]; rr, cc, r = read(st, q, lv, step)
            ok = r <= RFULL; rr = np.clip(rr, 0, R - 1); cc = np.clip(cc, 0, C - 1)
            worst[a0:a0 + 20000] = np.where(ok, st[rr, cc] - (fz[q, None] + lv * step + h_of(r)), -1e9).max(axis=1)
        if lv > 0:
            for a0 in range(0, len(sel), 20000):
                q = sel[a0:a0 + 20000]; rr, cc, r = read(st, q, lv, step)
                ok = (r <= RS) & (rr >= 0) & (rr < R) & (cc >= 0) & (cc < C)
                np.minimum.at(st, (rr[ok], cc[ok]), (fz[q, None] + lv * step + h_of(r))[ok])
        w = worst[worst > -1e8]
        out[f'L{lv}'] = {'points': int(len(sel)), 'max': float(w.max()) if len(w) else None,
                         'p99': float(np.percentile(w, 99)) if len(w) else None,
                         'share_over_step+0.05': float((w > step + 0.05).mean()) if len(w) else None}
    return out
ann = json.load(open(tpj))['debug_trace']['annotations']
starts = [a_['move_index'] for a_ in ann if a_['label'].startswith('Ring')]
ring = np.searchsorted(starts, mv[fin] - M0, side='right')
s0 = 2 * np.sqrt(2 * RB * SCH - SCH * SCH)
tree = cKDTree(np.c_[fx, fy])
res = {'ring_stepover_flat_mm': s0}
for m_ in (2, 3):
    cusp = float(h_of(m_ * s0 / 2))
    keep = (ring % m_) == 0
    cover = m_ * s0
    for step in (d0, d0 - cusp):
        n = count(LF, step)
        # kept point: the largest level within `cover`
        nk = n.copy()
        kq = np.where(keep & (n >= 0))[0]
        for a0 in range(0, len(kq), 50000):
            q = kq[a0:a0 + 50000]
            nbrs = tree.query_ball_point(np.c_[fx[q], fy[q]], cover)
            nk[q] = [n[b].max() for b in nbrs]
        res[f'every_{m_}_step_{step:.3f}_cover_{cover:.2f}'] = {
            'cusp_mm': cusp, 'time_min': float(((nk * keep) * ft).sum() / 60),
            'rule': rule_check(nk, step, keep)}
        print(m_, step, res[f'every_{m_}_step_{step:.3f}_cover_{cover:.2f}'], flush=True)
res['current_time_min'] = float((count(LF, d0) * ft).sum() / 60)
json.dump(res, open(OUT, 'w'), indent=1)
