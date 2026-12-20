"""Stage 0K: where the air of the G-MAXDEPTH extra cuts comes from.

Use:
  uv run --with numpy --with scipy python analyze.py <op.npz> <first finish move M0> <d mm>
      <pre-op deviations dir> <tp json of the op> <ball R> <taper half deg or 0> <shaft R>
      <scallop h> <out.json>

Inputs: the op samples (extract_trace.py), the stock before the op (the
top_z grid of a variant with the op disabled, run_pre45.sh), the ring
annotations of the op (debug_trace of tp_<id>_*.json).

Time basis: the trace segment time (length / feed). The E1 numbers of the
design multiply by the wall-clock runtime / trace time of the op; this
script prints that ratio.
"""
import sys, json, bisect, numpy as np
from scipy.spatial import cKDTree

(npz, M0, d, gdir, tpj, RB, TAPER, RS, SCH, OUT) = sys.argv[1:11]
M0 = int(M0); d = float(d); RB = float(RB); TAPER = float(TAPER); RS = float(RS); SCH = float(SCH)
res = {}

# ---- tool profile h(r): tool/tapered_ball.rs height_at_radius; a plain ball when TAPER = 0
if TAPER > 0:
    a = np.radians(TAPER); ta = np.tan(a)
    rc = RB * np.cos(a); hc = RB * (1 - np.sin(a)); off = hc - rc / ta
    def h_of(r):
        r = np.asarray(r, float)
        ball = RB - np.sqrt(np.maximum(RB * RB - np.minimum(r, RB) ** 2, 0))
        return np.where(r <= rc, ball, np.minimum(r, RS) / ta + off)
else:
    def h_of(r):
        r = np.asarray(r, float)
        return RB - np.sqrt(np.maximum(RB * RB - np.minimum(r, RB) ** 2, 0))

def count(layer):
    """depth_steps.rs extra_cut_count, eps 0."""
    n = np.ceil(layer / d) - 1
    return np.where(layer <= d, 0, np.maximum(n, 0)).astype(int)

# ---- samples
s = np.load(npz)['s']
mv, x, y, z, t, cut, kin, rw, vol = (s[:, i] for i in range(9))
tr, intent = s[:, 12], s[:, 13]
lateral = (cut == 1) & ((kin == 0) | (kin == 3))
fin = lateral & (mv >= M0) & (tr == 0)
ext = mv < M0
run = ext & (cut == 1) & (tr == 0) & ((intent == 0) | (intent == 1))
link = ext & (cut == 1) & (tr == 1)
air = rw < 0.02
res['trace_min'] = {
    'op_all': t.sum() / 60, 'extra_all': t[ext].sum() / 60,
    'extra_cut_runs': t[run].sum() / 60, 'extra_cut_runs_air': t[run & air].sum() / 60,
    'extra_cut_runs_air_empty': t[run & air & (vol <= 0)].sum() / 60,
    'extra_links_fed': t[link].sum() / 60, 'extra_links_fed_air': t[link & air].sum() / 60,
    'extra_links_plunge': t[link & (kin == 1)].sum() / 60,
    'extra_links_surface': t[link & (kin != 1)].sum() / 60,
    'finish_cut': t[(mv >= M0) & (cut == 1)].sum() / 60,
    'finish_cut_air': t[(mv >= M0) & (cut == 1) & air].sum() / 60,
}

# ---- level of each cut-run sample: z minus the finish tip under it
ftree = cKDTree(np.c_[x[fin], y[fin]])
fz = z[fin]
ri = np.where(run)[0]
dist, nb = ftree.query(np.c_[x[ri], y[ri]], k=4)
cand = (z[ri][:, None] - fz[nb]) / d
kk = np.rint(cand); resid = np.abs(cand - kk)
best = np.argmin(resid + 10 * (kk < 1), axis=1)
k = kk[np.arange(len(ri)), best].astype(int)
kres = resid[np.arange(len(ri)), best] * d
zf = z[ri] - k * d
res['level_fit'] = {'samples': int(len(ri)), 'resid_mm_p50_p99': np.percentile(kres, [50, 99]).tolist(),
                    'nearest_finish_mm_p50_p99': np.percentile(dist[np.arange(len(ri)), best], [50, 99]).tolist(),
                    'share_resid_over_0.1': float((kres > 0.1).mean())}

# ---- the stock before the op (y flipped: calib.py)
meta = json.load(open(gdir + '/deviations.json'))
R, C = meta['rows'], meta['cols']
top = np.fromfile(gdir + '/deviations.bin', dtype='<f4')[R * C:].reshape(R, C).astype(float)
res['grid_nan_share'] = float(np.isnan(top).mean())
top = np.where(np.isnan(top), -1e9, top)
o = meta['origin_xy']; cs = meta['col_step_xy'][0]; rsx = meta['row_step_xy'][1]
def cell_of(px, py):
    return np.round((400 - py - o[1]) / rsx).astype(int), np.round((px - o[0]) / cs).astype(int)
def cell_xy(row, col):
    return o[0] + col * cs, 400 - (o[1] + row * rsx)

cell = abs(cs)
RFULL = RS - 1.24 * cell   # layer_query.rs: unread rim about 1.24 cells
rad_cells = int(np.ceil(RFULL / cell)) + 1
oy, ox = np.mgrid[-rad_cells:rad_cells + 1, -rad_cells:rad_cells + 1]
oy = oy.ravel(); ox = ox.ravel()

def layers(px, py, ptz, radii, chunk=20000):
    """max over cells within each radius of top - (tip z + h(r)); r from the point to the cell centre."""
    out = np.full((len(px), len(radii)), -1e9)
    r0, c0 = cell_of(px, py)
    for a0 in range(0, len(px), chunk):
        sl = slice(a0, a0 + chunk)
        rr = r0[sl, None] + oy[None, :]; cc = c0[sl, None] + ox[None, :]
        cx, cy = cell_xy(rr, cc)
        r = np.hypot(cx - px[sl, None], cy - py[sl, None])
        rr = np.clip(rr, 0, R - 1); cc = np.clip(cc, 0, C - 1)
        L = top[rr, cc] - (ptz[sl, None] + h_of(r))
        for j, rad in enumerate(radii):
            m = r <= rad
            out[sl, j] = np.where(m, L, -1e9).max(axis=1)
    return out

# tip = the cell under the tip only: radius of half a cell diagonal
RADII = [0.71 * cell, 0.5, 1.0, 1.5, RFULL]
Ls = layers(x[ri], y[ri], zf, RADII)
n_r = count(Ls)
n_tip, n_full = n_r[:, 0], n_r[:, -1]
cause = np.where(k > n_full, 'spread', np.where(k > n_tip, 'rim', 'tip'))
rws, vols, ts = rw[ri], vol[ri], t[ri]
cls = np.where(rws < 0.02, np.where(vols > 0, 'air_skin', 'air_empty'), np.where(rws < 0.1, 'thin', 'real'))
res['n_full_vs_k'] = {'k_le_nfull_share': float((k <= n_full).mean()), 'k_eq_nfull_share': float((k == n_full).mean())}
tab = {}
for lv in range(1, k.max() + 1):
    for ca in ('tip', 'rim', 'spread'):
        m = (k == lv) & (cause == ca)
        if not m.any(): continue
        tab[f'L{lv}:{ca}'] = {c: round(ts[m & (cls == c)].sum() / 60, 3) for c in ('air_empty', 'air_skin', 'thin', 'real')}
res['by_level_cause_min'] = tab
for ca in ('tip', 'rim', 'spread'):
    m = cause == ca
    res.setdefault('by_cause_min', {})[ca] = {c: round(ts[m & (cls == c)].sum() / 60, 3) for c in ('air_empty', 'air_skin', 'thin', 'real')}

# ---- candidate C1: level from a smaller radius; the samples with k > n_r go
c1 = {}
for j, rad in enumerate(RADII):
    m = k > n_r[:, j]
    c1[f'r={rad:.2f}'] = {'drop_min': ts[m].sum() / 60, 'drop_air_min': ts[m & (rws < 0.02)].sum() / 60,
                          'drop_air_empty_min': ts[m & (rws < 0.02) & (vols <= 0)].sum() / 60}
res['C1_drop_by_radius'] = c1

# ---- candidate C3: drop what removes nothing (sample / move / run granularity)
emp = vols <= 0
res['C3'] = {'samples_empty_min': ts[emp].sum() / 60}
mvs = mv[ri]
um, inv = np.unique(mvs, return_inverse=True)
move_full = np.bincount(inv, weights=(~emp).astype(float)) == 0
res['C3']['moves_all_empty_min'] = ts[move_full[inv]].sum() / 60
# runs: break where a non-run sample sits between two run samples
brk = np.r_[True, np.diff(ri) > 1]
rid = np.cumsum(brk) - 1
run_full = np.bincount(rid, weights=(~emp).astype(float)) == 0
res['C3']['runs_all_empty_min'] = ts[run_full[rid]].sum() / 60
res['C3']['run_count'] = int(rid.max() + 1); res['C3']['runs_all_empty'] = int(run_full.sum())
run_air = np.bincount(rid, weights=(rws >= 0.02).astype(float)) == 0
res['C3']['runs_all_air_min'] = ts[run_air[rid]].sum() / 60

# ---- ring of each sample (finish ring annotations, finish-relative move index)
ann = json.load(open(tpj))['debug_trace']['annotations']
starts = [a_['move_index'] for a_ in ann if a_['label'].startswith('Ring')]
fi = np.where(fin)[0]
ring_f = np.searchsorted(starts, mv[fi] - M0, side='right')
ring_r = ring_f[nb[np.arange(len(ri)), best]]
# the same-level neighbour: is the run sample on a ring next to a ring that holds the same level nearby?
np.savez_compressed(OUT.replace('.json', '_samples.npz'), k=k, n_r=n_r, cls=cls, cause=cause, ts=ts,
                    ring=ring_r, x=x[ri], y=y[ri], zf=zf, L=Ls, mv=mvs)

# ---- rule check by stamping (no same-level credit; a level sees the stock after the higher levels)
fx, fy, fzz, ft = x[fin], y[fin], z[fin], t[fin]
LF = layers(fx, fy, fzz, RADII)
res['plan_model'] = {}
def plan_time(n):
    return float((n * ft).sum() / 60)
def rule_check(nf, step, keep=None):
    """Stamp the plan level by level from the top on a copy of the grid.
    nf: levels per finish point; step: level step; keep: mask of points that cut the
    extra levels (None = all). Returns the worst layer over the cutter surface at each
    level (no same-level credit: an upper bound) and the share over step + 0.05."""
    st = top.copy()
    r0, c0 = cell_of(fx, fy)
    out = {}
    for lv in range(int(nf.max()), -1, -1):
        sel = np.where((nf >= lv) & (True if keep is None or lv == 0 else keep))[0]
        if len(sel) == 0: continue
        worst = np.full(len(sel), -1e9)
        for a0 in range(0, len(sel), 20000):
            q = sel[a0:a0 + 20000]
            rr = r0[q, None] + oy[None, :]; cc = c0[q, None] + ox[None, :]
            cx, cy = cell_xy(rr, cc)
            r = np.hypot(cx - fx[q, None], cy - fy[q, None])
            ok = r <= RFULL
            rr = np.clip(rr, 0, R - 1); cc = np.clip(cc, 0, C - 1)
            surf = fzz[q, None] + lv * step + h_of(r)
            worst[a0:a0 + 20000] = np.where(ok, st[rr, cc] - surf, -1e9).max(axis=1)
        # stamp this level after the reading (all points of the level read the stock before it)
        for a0 in (range(0, len(sel), 20000) if lv > 0 else []):
            q = sel[a0:a0 + 20000]
            rr = r0[q, None] + oy[None, :]; cc = c0[q, None] + ox[None, :]
            cx, cy = cell_xy(rr, cc)
            r = np.hypot(cx - fx[q, None], cy - fy[q, None])
            ok = (r <= RS) & (rr >= 0) & (rr < R) & (cc >= 0) & (cc < C)
            surf = fzz[q, None] + lv * step + h_of(r)
            np.minimum.at(st, (rr[ok], cc[ok]), surf[ok])
        w = worst[worst > -1e8]
        out[f'L{lv}'] = {'points': int(len(sel)), 'p50': float(np.percentile(w, 50)) if len(w) else None,
                         'p99': float(np.percentile(w, 99)) if len(w) else None,
                         'max': float(w.max()) if len(w) else None,
                         'share_over_step+0.05': float((w > step + 0.05).mean()) if len(w) else None}
    return out

nF = count(LF[:, -1]); nT = count(LF[:, 0])
res['plan_model']['current_full_radius'] = {'time_min': plan_time(nF), 'rule': rule_check(nF, d)}
for j, rad in enumerate(RADII[:-1]):
    nj = count(LF[:, j])
    res['plan_model'][f'C1_radius_{rad:.2f}'] = {'time_min': plan_time(nj), 'rule': rule_check(nj, d)}
# C2: coarser rings with a smaller level step so that the cusp stays in d
s0 = 2 * np.sqrt(2 * RB * SCH - SCH * SCH) if RB > SCH else None
res['ring_stepover_flat_mm'] = s0
ring_all = ring_f
for m_ in (2, 3, 4):
    cusp = float(h_of(m_ * s0 / 2))
    for d2 in (d, d - cusp):
        if d2 <= 0: continue
        old_d = d; d = d2
        n2 = count(LF[:, -1]) if True else None
        d = old_d
        keep = (ring_all % m_) == 0
        tm = float(((n2 * keep) * ft).sum() / 60)
        res['plan_model'][f'C2_every_{m_}_ring_step_{d2:.3f}'] = {'cusp_mm': cusp, 'time_min': tm,
                                                                 'rule': rule_check(n2, d2, keep)}
json.dump(res, open(OUT, 'w'), indent=1, default=float)
print(json.dumps(res, indent=1, default=float))
