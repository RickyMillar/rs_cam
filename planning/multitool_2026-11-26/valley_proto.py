"""Prototype of a valley pass for the small ball, planned on the SIMULATED stock the big ball leaves.

need   = cells where the stock stands more than `tol` over the surface an R1 ball can reach
region = need, closed by `close_mm`, small pieces dropped, grown by `grow_mm` (the blend)
path   = level lines of the distance-to-edge field of the region at s/2, 3s/2, ... plus the ridge of
         the field where two level lines would be more than s apart: every line runs along the valley
z      = the R1 tip height map (grey dilation of the relief by the ball)
order  = nearest neighbour; a short hop between two lines is fed along the surface, a long one retracts
Outputs a G-code file (timed with nc-time) and, with --sim, the stock after the pass (ball stamps)."""
import sys, os, json, argparse, numpy as np
from scipy import ndimage as ndi
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
import quality
ap = argparse.ArgumentParser()
ap.add_argument('run'); ap.add_argument('out'); ap.add_argument('--tol', type=float, default=0.1)
ap.add_argument('--step', type=float, default=0.7); ap.add_argument('--close', type=float, default=0.6)
ap.add_argument('--grow', type=float, default=0.3); ap.add_argument('--min-area', type=float, default=1.5)
ap.add_argument('--hop', type=float, default=4.0); ap.add_argument('--feed', type=float, default=3657.0)
ap.add_argument('--sim', action='store_true'); ap.add_argument('--sigma', type=float, default=1.5); ap.add_argument('--min-ridge', type=float, default=2.0)
a = ap.parse_args(); os.makedirs(a.out, exist_ok=True)
j, top = quality.load(a.run); t, r1, mask, slope = quality.reference(j, top); c = j['cell_mm']
R = 1.0
def ball_se(R):
    k = int(np.ceil(R / c)); g = np.arange(-k, k + 1) * c; gx, gy = np.meshgrid(g, g); d2 = gx * gx + gy * gy
    return np.where(d2 <= R * R, np.sqrt(np.clip(R * R - d2, 0, None)) - R, -1e6)
tip = ndi.grey_dilation(t, structure=ball_se(R))            # R1 tip height at each tool position
over = np.where(mask & ~np.isnan(top), top - r1, 0.0)
need = over > a.tol
n = lambda mm: max(1, int(round(mm / c)))
disk = lambda mm: (lambda k: (np.hypot(*np.mgrid[-k:k + 1, -k:k + 1]) <= k))(n(mm))
reg = ndi.binary_closing(need, structure=disk(a.close)) if a.close > 0 else need
lab, nl = ndi.label(reg); area = np.bincount(lab.ravel()) * c * c
deep = ndi.maximum(over, lab, np.arange(nl + 1))
keep = (area >= a.min_area) | (deep > 4 * a.tol); keep[0] = False
reg = keep[lab]
reg = ndi.binary_dilation(reg, structure=disk(a.grow)) & mask
lab, nl = ndi.label(reg)
dist = ndi.distance_transform_edt(reg) * c
dist_s = np.where(reg, ndi.gaussian_filter(dist, a.sigma), 0.0)   # smooth the pixel stairs of the region edge
# level lines at s/2 + k s
s = a.step; levels = np.arange(s / 2, dist.max(), s)
cs = plt.contour(dist_s, levels=levels)
lines = []
for seg_level in cs.allsegs:
    for seg in seg_level:
        if len(seg) >= 2: lines.append(np.asarray(seg))          # (col, row) in cells
# ridge of the distance field where the nearest level line is more than s/4 away (thin or odd width)
frac = np.abs(((dist - s / 2) / s + 0.5) % 1.0 - 0.5) * s       # distance to the nearest level value
mx = ndi.maximum_filter(dist, size=3)
ridge = reg & (dist >= mx - 1e-9) & (dist > 0) & ((frac > 0.3 * s) | (dist < s / 2))
ridge = ndi.binary_dilation(ridge, iterations=1) & reg
try:
    from skimage.morphology import skeletonize
    sk = skeletonize(ridge)
except Exception:
    sk = ridge
# trace skeleton pixels into polylines (greedy walk)
pts = set(map(tuple, np.argwhere(sk)))
def walk(start):
    path = [start]; pts.discard(start); cur = start
    while True:
        nb = [(cur[0] + dr, cur[1] + dc) for dr in (-1, 0, 1) for dc in (-1, 0, 1) if (dr or dc) and (cur[0] + dr, cur[1] + dc) in pts]
        if not nb: return path
        cur = min(nb, key=lambda p: abs(p[0] - cur[0]) + abs(p[1] - cur[1])); pts.discard(cur); path.append(cur)
ridge_lines = []
while pts:
    p = walk(next(iter(pts)))
    if len(p) * c >= a.min_ridge: ridge_lines.append(np.array([(q[1], q[0]) for q in p], float))
lines += ridge_lines
# to 3D in the grid frame (mm), smooth the pixel stairs a little
def to3d(L):
    # resample at 0.25 mm, then low-pass (the lines come from a pixel field)
    d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(L, axis=0), axis=1))]
    if d[-1] * c < 0.5: return np.zeros((0, 3))
    u = np.linspace(0, d[-1], max(3, int(d[-1] * c / 0.25)))
    L = np.column_stack([np.interp(u, d, L[:, 0]), np.interp(u, d, L[:, 1])])
    closed = np.linalg.norm(L[0] - L[-1]) < 1.5
    for _ in range(6):
        if closed and len(L) > 8:
            L = 0.25 * np.roll(L, 1, 0) + 0.5 * L + 0.25 * np.roll(L, -1, 0)
        elif len(L) > 4:
            L2 = L.copy(); L2[1:-1] = 0.25 * L[:-2] + 0.5 * L[1:-1] + 0.25 * L[2:]; L = L2
    if closed: L = np.vstack([L, L[:1]])
    z = ndi.map_coordinates(tip, [L[:, 1], L[:, 0]], order=1, mode='nearest')
    return np.column_stack([L[:, 0] * c, L[:, 1] * c, z])
P = [to3d(L) for L in lines]
length = lambda Q: float(np.linalg.norm(np.diff(Q, axis=0), axis=1).sum())
P = [Q for Q in P if len(Q) >= 2 and length(Q) >= 0.8]
# order: nearest end, lines may reverse
left = list(range(len(P))); order = []; cur = np.array([0.0, 0.0])
ends = np.array([[Q[0, :2], Q[-1, :2]] for Q in P])
alive = np.ones(len(P), bool)
while alive.any():
    d0 = np.linalg.norm(ends[:, 0] - cur, axis=1); d1 = np.linalg.norm(ends[:, 1] - cur, axis=1)
    d0[~alive] = np.inf; d1[~alive] = np.inf
    i0, i1 = int(np.argmin(d0)), int(np.argmin(d1))
    if d0[i0] <= d1[i1]: i, rev = i0, False
    else: i, rev = i1, True
    Q = P[i][::-1] if rev else P[i]; order.append(Q); alive[i] = False; cur = Q[-1, :2]
# G-code in the grid frame (timing only)
safe = float(np.nanmax(tip)) + 5.0; g = ['G21 G90', 'M3 S24000']; fed = 0.0; hops = 0; retracts = 0; prev = None
for Q in order:
    if prev is not None and np.linalg.norm(Q[0, :2] - prev[:2]) <= a.hop:
        m = max(2, int(np.linalg.norm(Q[0, :2] - prev[:2]) / c))
        xs = np.linspace(prev[0], Q[0, 0], m); ys = np.linspace(prev[1], Q[0, 1], m)
        zs = ndi.map_coordinates(tip, [ys / c, xs / c], order=1, mode='nearest')
        for x, y, z in zip(xs[1:], ys[1:], zs[1:]): g.append(f'G1 X{x:.3f} Y{y:.3f} Z{z:.3f} F{a.feed:.0f}')
        hops += 1
    else:
        if prev is not None: g.append(f'G0 Z{safe:.3f}')
        g.append(f'G0 X{Q[0,0]:.3f} Y{Q[0,1]:.3f} Z{safe:.3f}'); g.append(f'G0 Z{Q[0,2]+1.0:.3f}'); g.append(f'G1 Z{Q[0,2]:.3f} F240'); retracts += 1
    for x, y, z in Q[1:]: g.append(f'G1 X{x:.3f} Y{y:.3f} Z{z:.3f} F{a.feed:.0f}')
    fed += length(Q); prev = Q[-1]
g.append(f'G0 Z{safe:.3f}'); open(os.path.join(a.out, 'valley.nc'), 'w').write('\n'.join(g) + '\n')
info = dict(tol=a.tol, step=s, need_pct=100 * float(need[mask].mean()), region_pct=100 * float(reg[mask].mean()), components=int(nl),
            lines=len(order), fed_m=fed / 1000, hops=hops, retracts=retracts, ridge_lines=len(ridge_lines))
print(json.dumps(info))
if a.sim:
    # stamp the R1 ball (taper ignored: the stock near the path is already low) along the path
    se = -ball_se(R); k = se.shape[0] // 2; stock = top.copy(); offs = [(dr, dc, se[dr + k, dc + k]) for dr in range(-k, k + 1) for dc in range(-k, k + 1) if se[dr + k, dc + k] < 1e5]
    S = []
    for Q in order:
        d = np.linalg.norm(np.diff(Q, axis=0), axis=1); m = np.maximum(1, np.ceil(d / (c / 2)).astype(int))
        for i in range(len(Q) - 1):
            S.append(Q[i] + (Q[i + 1] - Q[i]) * np.linspace(0, 1, m[i], endpoint=False)[:, None])
    S = np.vstack(S); rr = np.rint(S[:, 1] / c).astype(int); cc = np.rint(S[:, 0] / c).astype(int)
    for dr, dc, h in offs:
        r2 = np.clip(rr + dr, 0, stock.shape[0] - 1); c2 = np.clip(cc + dc, 0, stock.shape[1] - 1)
        np.minimum.at(stock, (r2, c2), np.maximum(S[:, 2], tip[np.clip(rr, 0, stock.shape[0] - 1), np.clip(cc, 0, stock.shape[1] - 1)]) + h)
    d = (stock - r1)[mask & ~np.isnan(stock)]
    q = {f'over_r1_{b}': 100 * float((d > b).mean()) for b in (0.05, 0.1, 0.2, 0.3, 0.5, 1.0)}
    q.update(p50=float(np.percentile(d, 50)), p90=float(np.percentile(d, 90)), p99=float(np.percentile(d, 99)), max=float(d.max()), gouge=100 * float(((stock - t)[mask & ~np.isnan(stock)] < -0.05).mean()))
    print(json.dumps(q)); info['quality'] = q
    np.save(os.path.join(a.out, 'over_r1.npy'), np.where(mask, stock - r1, np.nan).astype(np.float32))
json.dump(info, open(os.path.join(a.out, 'info.json'), 'w'), indent=1)
