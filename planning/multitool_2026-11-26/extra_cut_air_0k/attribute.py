"""Stage 0K: what cleared the tip column of an air sample of cause `tip`?

Stamps the current plan (full-footprint levels) level by level from the top on
the stock before the op (the model of analyze.py). For each cut-run sample of
level k it reads the tip column BEFORE level k is stamped:
  - top <= tip of level k: the higher levels of the NEIGHBOUR points cleared
    it (on a slope a higher level of a lower neighbour passes under this tip);
  - else: only a cut at the same level k can have cleared it (a neighbour ring
    or an earlier part of the same ring at level k: the ring spacing cause).
Use: uv run --with numpy --with scipy python attribute.py <op.npz> <M0> <d> <pre dir> <samples.npz of analyze.py>
     <ball R> <taper deg> <shaft R> <out.json>
"""
import sys, json, numpy as np
npz, M0, d, gdir, snpz, RB, TAPER, RS, OUT = sys.argv[1:10]
M0 = int(M0); d = float(d); RB = float(RB); TAPER = float(TAPER); RS = float(RS)
if TAPER > 0:
    a = np.radians(TAPER); ta = np.tan(a); rc = RB * np.cos(a); hc = RB * (1 - np.sin(a)); off = hc - rc / ta
    h_of = lambda r: np.where(r <= rc, RB - np.sqrt(np.maximum(RB * RB - np.minimum(r, RB) ** 2, 0)), np.minimum(r, RS) / ta + off)
else:
    h_of = lambda r: RB - np.sqrt(np.maximum(RB * RB - np.minimum(r, RB) ** 2, 0))
s = np.load(npz)['s']
mv, x, y, z, t, cut, kin, tr = s[:, 0], s[:, 1], s[:, 2], s[:, 3], s[:, 4], s[:, 5], s[:, 6], s[:, 12]
fin = (cut == 1) & ((kin == 0) | (kin == 3)) & (mv >= M0) & (tr == 0)
fx, fy, fz = x[fin], y[fin], z[fin]
meta = json.load(open(gdir + '/deviations.json')); R, C = meta['rows'], meta['cols']
top = np.fromfile(gdir + '/deviations.bin', dtype='<f4')[R * C:].reshape(R, C).astype(float)
top = np.where(np.isnan(top), -1e9, top)
o = meta['origin_xy']; cs = meta['col_step_xy'][0]; rsx = meta['row_step_xy'][1]; cell = abs(cs)
cell_of = lambda px, py: (np.round((400 - py - o[1]) / rsx).astype(int), np.round((px - o[0]) / cs).astype(int))
cell_xy = lambda row, col: (o[0] + col * cs, 400 - (o[1] + row * rsx))
RFULL = RS - 1.24 * cell
rc_ = int(np.ceil(RS / cell)) + 1
oy, ox = np.mgrid[-rc_:rc_ + 1, -rc_:rc_ + 1]; oy = oy.ravel(); ox = ox.ravel()
def reading(st, px, py, pz):
    out = np.full(len(px), -1e9); r0, c0 = cell_of(px, py)
    for a0 in range(0, len(px), 20000):
        q = slice(a0, a0 + 20000)
        rr = r0[q, None] + oy; cc = c0[q, None] + ox
        cx, cy = cell_xy(rr, cc); r = np.hypot(cx - px[q, None], cy - py[q, None])
        ok = r <= RFULL; rr = np.clip(rr, 0, R - 1); cc = np.clip(cc, 0, C - 1)
        out[q] = np.where(ok, st[rr, cc] - (pz[q, None] + h_of(r)), -1e9).max(axis=1)
    return out
def count(L):
    return np.where(L <= d, 0, np.maximum(np.ceil(L / d) - 1, 0)).astype(int)
nF = count(reading(top, fx, fy, fz))
S = np.load(snpz)
k, cls, cause, ts, sx, sy, szf = S['k'], S['cls'], S['cause'], S['ts'], S['x'], S['y'], S['zf']
st = top.copy(); r0, c0 = cell_of(fx, fy)
tipcol = np.full(len(k), np.nan)
sr, sc = cell_of(sx, sy)
for lv in range(int(nF.max()), 0, -1):
    m = k == lv
    tipcol[m] = st[np.clip(sr[m], 0, R - 1), np.clip(sc[m], 0, C - 1)] - (szf[m] + lv * d)
    sel = np.where(nF >= lv)[0]
    for a0 in range(0, len(sel), 20000):
        q = sel[a0:a0 + 20000]
        rr = r0[q, None] + oy; cc = c0[q, None] + ox
        cx, cy = cell_xy(rr, cc); r = np.hypot(cx - fx[q, None], cy - fy[q, None])
        ok = (r <= RS) & (rr >= 0) & (rr < R) & (cc >= 0) & (cc < C)
        np.minimum.at(st, (rr[ok], cc[ok]), (fz[q, None] + lv * d + h_of(r))[ok])
res = {}
for ca in ('tip', 'rim', 'spread'):
    for c in ('air_empty', 'air_skin', 'thin', 'real'):
        m = (cause == ca) & (cls == c)
        hi = m & (tipcol <= 0.0); same = m & (tipcol > 0.0)
        res[f'{ca}:{c}'] = {'min': ts[m].sum() / 60, 'cleared_by_higher_levels_min': ts[hi].sum() / 60,
                            'only_same_level_min': ts[same].sum() / 60,
                            'tip_layer_before_level_p50': float(np.nanpercentile(tipcol[same], 50)) if same.any() else None}
json.dump(res, open(OUT, 'w'), indent=1)
print(json.dumps(res, indent=1))
