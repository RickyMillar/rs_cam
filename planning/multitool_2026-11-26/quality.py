"""Surface quality of a variant from deviations.bin: the simulated stock top against the relief.
Reference: the relief sheet rasterised on the simulation grid, and the surface an ideal R1 ball
can reach (grey closing). Prints the share of cells that stand more than a bar above each."""
import sys, json, os, numpy as np
from scipy import ndimage as ndi
from scipy.interpolate import LinearNDInterpolator
STL = '/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_21/relief_sheet_s1.stl'
CACHE = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'ref_cache.npz')
def load(run):
    j = json.load(open(os.path.join(run, 'deviations.json'))); r, c = j['rows'], j['cols']
    a = np.fromfile(os.path.join(run, 'deviations.bin'), '<f4'); return j, a[r * c:].reshape(r, c)
def reference(j, top):
    if os.path.exists(CACHE):
        z = np.load(CACHE); return z['target'], z['r1'], z['mask'], z['slope']
    b = open(STL, 'rb').read(); n = int.from_bytes(b[80:84], 'little')
    a = np.frombuffer(b, dtype=np.dtype([('n', '<f4', 3), ('v', '<f4', (3, 3)), ('a', '<u2')]), count=n, offset=84)
    V = np.unique(a['v'].reshape(-1, 3).astype(np.float64), axis=0)
    itp = LinearNDInterpolator(V[:, :2], V[:, 2])
    r, c = top.shape; R, C = np.mgrid[0:r, 0:c]
    X = j['origin_xy'][0] + C * j['col_step_xy'][0] + R * j['row_step_xy'][0]
    Y = j['origin_xy'][1] + C * j['col_step_xy'][1] + R * j['row_step_xy'][1]
    best = None
    for fx in (0, 1):
        for fy in (0, 1):
            xm = (395.0 - X if fx else X) - 18.5; ym = (460.0 - Y if fy else Y) - 8.5
            zm = itp(xm[::8, ::8], ym[::8, ::8])
            for name, tgt in (('25.5-z', 25.5 - zm), ('z', zm)):
                e = np.nanmedian(np.abs(top[::8, ::8] - tgt))
                if best is None or e < best[0]: best = (e, fx, fy, name)
    print('registration: median |top - target| %.3f mm, flip x %d, flip y %d, target %s' % best, file=sys.stderr)
    _, fx, fy, name = best
    xm = (395.0 - X if fx else X) - 18.5; ym = (460.0 - Y if fy else Y) - 8.5
    zm = itp(xm, ym); target = (25.5 - zm) if name == '25.5-z' else zm
    mask = ~np.isnan(target); mask = ndi.binary_erosion(mask, iterations=int(5 / 0.2))   # 5 mm in from the relief edge
    t = np.where(np.isnan(target), np.nanmin(target), target)
    cell = j['cell_mm']; k = int(np.ceil(1.0 / cell)); g = np.arange(-k, k + 1) * cell; gx, gy = np.meshgrid(g, g); d2 = gx * gx + gy * gy
    ball = np.where(d2 <= 1.0, np.sqrt(np.clip(1.0 - d2, 0, None)) - 1.0, -1e6)
    r1 = ndi.grey_closing(t, structure=ball)
    gy_, gx_ = np.gradient(ndi.gaussian_filter(t, 2.0 / cell), cell); slope = np.degrees(np.arctan(np.hypot(gx_, gy_)))
    np.savez_compressed(CACHE, target=t.astype(np.float32), r1=r1.astype(np.float32), mask=mask, slope=slope.astype(np.float32))
    return t, r1, mask, slope
def score(run):
    j, top = load(run); target, r1, mask, slope = reference(j, top)
    m = mask & ~np.isnan(top)
    d_model = (top - target)[m]; d_r1 = (top - r1)[m]
    out = {'cells': int(m.sum()), 'gouge_below_-0.05_pct': 100 * float((d_model < -0.05).mean())}
    for bar in (0.05, 0.1, 0.2, 0.3, 0.5, 1.0):
        out[f'over_model_{bar}'] = 100 * float((d_model > bar).mean()); out[f'over_r1_{bar}'] = 100 * float((d_r1 > bar).mean())
    out['p50'], out['p90'], out['p99'], out['max'] = [float(v) for v in np.percentile(d_r1, [50, 90, 99, 100])]
    out['mean_over_r1_um'] = 1000 * float(np.clip(d_r1, 0, None).mean())
    return out, (top - r1), m
if __name__ == '__main__':
    print(f'{"variant":34} {"over the R1-reachable surface by more than":>44}   {"p50":>6} {"p90":>6} {"p99":>6} {"max":>6} {"gouge%":>6}')
    print(f'{"":34} ' + ' '.join(f'{b:>6}' for b in ('0.05', '0.1', '0.2', '0.3', '0.5', '1.0')))
    for run in sys.argv[1:]:
        if not os.path.exists(os.path.join(run, 'deviations.bin')): continue
        o, d, m = score(run)
        print(f'{os.path.basename(run.rstrip("/")):34} ' + ' '.join(f'{o[f"over_r1_{b}"]:6.1f}' for b in (0.05, 0.1, 0.2, 0.3, 0.5, 1.0)) + f'   {o["p50"]:6.3f} {o["p90"]:6.3f} {o["p99"]:6.3f} {o["max"]:6.2f} {o["gouge_below_-0.05_pct"]:6.2f}')
        json.dump(o, open(os.path.join(run, 'quality.json'), 'w'), indent=1)
        np.save(os.path.join(run, 'over_r1.npy'), np.where(m, d, np.nan).astype(np.float32))
