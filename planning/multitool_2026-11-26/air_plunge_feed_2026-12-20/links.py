"""Fed vertical moves of one op by part (extra cut / finish), intent and direction:
count, emitted F (G-code), commanded F (sim trace), removed volume, and the time at the
emitted F against the time at the commanded F (rest-to-rest trapezoid, per-axis accel).
Use: links.py <op.npz> <g.npz> <M0> <plunge_rate> ; machine: a=[700,700,320] mm/s2, rate=[10000,10000,1500]"""
import sys, numpy as np
s = np.load(sys.argv[1])['s']; g = np.load(sys.argv[2])['m'][1:]
M0, PR = int(sys.argv[3]), float(sys.argv[4])
A = np.array([700., 700., 320.]); R = np.array([10000., 10000., 1500.])
INTENT = ['finishing_cut', 'clearing_cut', 'linking', 'retract', 'entry_plunge', 'entry_ramp', 'entry_helix', 'entry_approach']
n = len(g); mv = s[:, 0].astype(int)
order = np.argsort(mv, kind='stable'); u, st = np.unique(mv[order], return_index=True)
def agg(col, fn):
    out = np.full(n, np.nan)
    for k, v in zip(u, np.split(col[order], st[1:])):
        if k < n: out[k] = fn(v)
    return out
cmd = agg(s[:, 11], np.max); intent = agg(s[:, 13], lambda v: v[0]); vol = agg(s[:, 8], np.sum)
d = g[:, 3:6] - g[:, 0:3]; L = np.linalg.norm(d, axis=1); F = g[:, 6]; xy = np.hypot(d[:, 0], d[:, 1])
ok = (F > 0) & (L > 1e-9)
cone = np.abs(d[:, 2]) >= L * np.cos(np.radians(15))
u_ = np.abs(d) / np.where(L > 1e-12, L, 1)[:, None]
with np.errstate(divide='ignore', invalid='ignore'):
    a_dir = np.min(np.where(u_ > 1e-9, A / u_, np.inf), axis=1); r_dir = np.min(np.where(u_ > 1e-9, R / u_, np.inf), axis=1)
def t(Lm, v_mm_min, a):
    v = v_mm_min / 60; va = np.sqrt(a * Lm)
    return np.where(v >= va, 2 * np.sqrt(Lm / a), Lm / v + v / a)
idx = np.arange(n)
for part, pm in (('extra', idx < M0), ('finish', idx >= M0)):
    for dirn, dm in (('down', d[:, 2] < 0), ('up', d[:, 2] > 0)):
        for it in range(8):
            m = pm & dm & ok & cone & (intent == it)
            if not m.any(): continue
            c = np.minimum(np.nan_to_num(cmd[m], nan=F[m]), r_dir[m])
            te = t(L[m], F[m], a_dir[m]).sum() / 60; tc = t(L[m], c, a_dir[m]).sum() / 60
            print(f'{part:6s} {dirn:4s} {INTENT[it]:14s} n {m.sum():6d} len p50 {np.median(L[m]):.3f} '
                  f'cmd p50 {np.median(c):5.0f} F p10/50/90 {np.percentile(F[m],[10,50,90]).round(0)} F==plunge {np.isclose(F[m],PR).sum():6d} '
                  f'vol>0 {(vol[m]>0).sum():5d} vol {np.nansum(vol[m]):8.2f} mm3  min@F {te:6.2f} min@cmd {tc:6.2f}')
