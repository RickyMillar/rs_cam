"""Stage 0K: check the level step d and the frame of the deviations grid.
Use: uv run --with numpy --with scipy python calib.py <op.npz> <first finish move> <deviations dir of a run WITH the op>
"""
import sys, json, numpy as np
from scipy.spatial import cKDTree
s = np.load(sys.argv[1])['s']; M0 = int(sys.argv[2]); ddir = sys.argv[3]
mv, x, y, z, t, cut, kin = s[:, 0], s[:, 1], s[:, 2], s[:, 3], s[:, 4], s[:, 5], s[:, 6]
lat = (cut == 1) & ((kin == 0) | (kin == 3))
F = lat & (mv >= M0); E = lat & (mv < M0)
tree = cKDTree(np.c_[x[F], y[F]])
dist, idx = tree.query(np.c_[x[E], y[E]])
dz = z[E] - z[F][idx]
print('extra lateral samples', E.sum(), 'nearest finish dist p50/p99/max', np.percentile(dist, [50, 99, 100]))
h, edges = np.histogram(dz, bins=np.arange(-0.5, 12.0, 0.1))
for c, e in zip(h, edges):
    if c > 200: print('dz %.1f..%.1f: %d' % (e, e + 0.1, c))
meta = json.load(open(ddir + '/deviations.json'))
R, C = meta['rows'], meta['cols']
g = np.fromfile(ddir + '/deviations.bin', dtype='<f4')
top = g[R * C:].reshape(R, C)
o = meta['origin_xy']; cs = meta['col_step_xy'][0]; rs = meta['row_step_xy'][1]
xf, yf, zf = x[F], y[F], z[F]
for fx in (False, True):
    for fy in (False, True):
        X = 610 - xf if fx else xf; Y = 400 - yf if fy else yf
        col = np.round((X - o[0]) / cs).astype(int); row = np.round((Y - o[1]) / rs).astype(int)
        ok = (col >= 0) & (col < C) & (row >= 0) & (row < R)
        v = top[row[ok], col[ok]] - zf[ok]
        v = v[np.isfinite(v)]
        print('flip x', fx, 'flip y', fy, 'top - z_tip after op: p5/p50/p95', np.percentile(v, [5, 50, 95]).round(3), 'n', len(v))
