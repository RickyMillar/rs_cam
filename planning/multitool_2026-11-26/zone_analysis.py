"""Per-zone time and quality of several R1 strategies on ONE territory.

Zones: the planner's tier-1 regions, read from the ring variant's semantic trace (`region` items,
move ranges) and rasterised on the deviation grid (0.2 mm). The setup is face-down, so the deviation frame is the G-code
frame flipped in y: G-code (x, y) -> row y / 0.2, col x / 0.2 (checked: every reach-gap cell over 0.1 mm
falls inside the ring territory, and the quality mask and the territory share their row bounds).
The largest region is also cut into square tiles (TILE mm) so that it gives more than one point.
Every motion row of a variant's R1 file goes to the zone of its end point (nearest labelled cell); its
time comes from zone_time.py (the integrator of kinematics.rs, checked against nc-time).
Quality per zone: share of the zone's cells more than 0.1 mm over the R1-reachable surface (over_r1.npy).
Use: zone_analysis.py <out json> <ring run dir> <run dir> [<run dir> ...]"""
import sys, os, json, glob, numpy as np
from scipy import ndimage as ndi
import zone_time as zt
HERE = os.path.dirname(os.path.abspath(__file__))
CELL = 0.2; Y0 = 460.0; TILE = float(os.environ.get('ZONE_TILE', 40.0))
def rc(x, y): return np.rint(y / CELL).astype(int), np.rint(x / CELL).astype(int)
def r1_file(run): return glob.glob(os.path.join(run, '*_by_tool', '*_T5.nc'))[0]
def tp45(run): return glob.glob(os.path.join(run, 'tp_45_*.json'))[0]

def labels_from_rings(run, shape):
    items = [i for i in json.load(open(tp45(run)))['semantic_trace']['items'] if i['kind'] == 'region' and i['move_start'] is not None]
    rows = zt.parse(r1_file(run))   # row k+1 is toolpath move k (row 0 is the opening G0 Z)
    lab = np.zeros(shape, np.int32)
    for it in items:
        k = it['params']['values']['region_index'] + 1
        seg = rows[it['move_start'] + 1: it['move_end'] + 2]; seg = seg[seg[:, 6] == 1]
        for f in np.linspace(0, 1, 6):
            p = seg[:, 0:2] * (1 - f) + seg[:, 3:5] * f
            r, c = rc(p[:, 0], p[:, 1]); ok = (r >= 0) & (r < shape[0]) & (c >= 0) & (c < shape[1])
            lab[r[ok], c[ok]] = k
    # fill each cell within 1 mm of a cut cell with the nearest label: the territory
    dist, (ir, ic) = ndi.distance_transform_edt(lab == 0, return_indices=True)
    terr = np.where(dist * CELL <= 1.0, lab[ir, ic], 0)
    return terr

def tiles(terr):
    """Zone id per cell: region k -> k; the largest region -> 1000 + tile index."""
    big = np.bincount(terr.ravel())[1:].argmax() + 1
    z = terr.copy(); R, C = np.indices(terr.shape); n = int(round(TILE / CELL))
    t = (R // n) * 1000 + (C // n); m = terr == big
    z[m] = 100000 + t[m]
    return z, big

def features(mask, slope, R, C, gap):
    a = mask.sum() * CELL * CELL
    per = (np.count_nonzero(mask[1:, :] != mask[:-1, :]) + np.count_nonzero(mask[:, 1:] != mask[:, :-1])) * CELL * (np.pi / 4)
    dt = ndi.distance_transform_edt(mask) * CELL
    rr, cc = R[mask], C[mask]; cov = np.cov(np.vstack([cc, rr])) if mask.sum() > 2 else np.eye(2)
    ev = np.sort(np.linalg.eigvalsh(cov)); el = float(np.sqrt(ev[1] / max(ev[0], 1e-9)))
    lab, nh = ndi.label(ndi.binary_fill_holes(mask) & ~mask)
    # raster run length along X (rows of the grid), mean over cells (a cell in a run of length L weighs L)
    runs = []
    for row in mask[np.any(mask, axis=1)]:
        d = np.diff(np.concatenate([[0], row.astype(np.int8), [0]])); s = np.nonzero(d == 1)[0]; e = np.nonzero(d == -1)[0]
        runs.extend((e - s) * CELL)
    runs = np.array(runs) if runs else np.array([0.0])
    sl = slope[mask]
    return dict(area_mm2=float(a), perim_mm=float(per), compact=float(4 * np.pi * a / max(per, 1e-9) ** 2),
                width_2A_P=float(2 * a / max(per, 1e-9)), dt_mean_mm=float(dt[mask].mean()), dt_p90_mm=float(np.percentile(dt[mask], 90)),
                elong=el, holes=int(nh), runs=int(len(runs)), run_mean_mm=float(runs.mean()),
                run_wmean_mm=float((runs ** 2).sum() / max(runs.sum(), 1e-9)), runs_per_cm2=float(len(runs) / max(a, 1e-9) * 100),
                need01=float((gap[mask] > 0.1).mean()), gap_mean=float(gap[mask].mean()),
                slope_mean=float(sl.mean()), slope_p90=float(np.percentile(sl, 90)), steep30=float((sl > 30).mean()))

if __name__ == '__main__':
    out, ring_run, runs = sys.argv[1], sys.argv[2], sys.argv[3:]
    ref = np.load(os.path.join(HERE, 'ref_cache.npz')); slope = ref['slope']; shape = slope.shape
    # reach_gap.npy (big-ball stock over the R1 surface) is on this grid already (row r -> G-code y = 0.2 r)
    gap = np.nan_to_num(np.load(os.environ.get('REACH_GAP', '/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-41d4-4e44-be56-d5dd5295a423/scratchpad/mt/reach_gap.npy')))
    terr = labels_from_rings(ring_run, shape); zones, big = tiles(terr)
    dist, (ir, ic) = ndi.distance_transform_edt(zones == 0, return_indices=True); near = zones[ir, ic]
    R, C = np.indices(shape)
    ids = [z for z in np.unique(zones) if z != 0]
    res = {'big_region': int(big), 'tile_mm': TILE, 'zones': {}}
    for z in ids:
        m = zones == z
        if m.sum() * CELL * CELL < 25: continue
        res['zones'][int(z)] = {'features': features(m, slope, R, C, gap), 'region': int(big if z >= 100000 else z), 'runs': {}}
    for run in runs:
        name = os.path.basename(run.rstrip('/')); rows = zt.parse(r1_file(run)); t = zt.times(rows)
        r, c = rc(rows[:, 3], rows[:, 4]); r = np.clip(r, 0, shape[0] - 1); c = np.clip(c, 0, shape[1] - 1)
        zr = near[r, c]; L = np.linalg.norm(rows[:, 3:6] - rows[:, 0:3], axis=1); fed = rows[:, 6] == 1
        lift = (rows[:, 6] == 0) & (rows[:, 5] > rows[:, 2]) & (rows[:, 0] == rows[:, 3]) & (rows[:, 1] == rows[:, 4])
        q = np.load(os.path.join(run, 'over_r1.npy')) if os.path.exists(os.path.join(run, 'over_r1.npy')) else None
        tot = float(t.sum() / 60)
        for z in res['zones']:
            sel = zr == int(z); m = zones == int(z)
            rec = {'min': float(t[sel].sum() / 60), 'fed_m': float(L[sel & fed].sum() / 1000), 'retracts': int((sel & lift).sum())}
            if q is not None:
                qv = q[m]; qv = qv[~np.isnan(qv)]
                rec['over01'] = float((qv > 0.1).mean() * 100) if len(qv) else None
                rec['over005'] = float((qv > 0.05).mean() * 100) if len(qv) else None
            res['zones'][z]['runs'][name] = rec
        res.setdefault('totals', {})[name] = {'min': tot, 'zoned_min': float(sum(res['zones'][z]['runs'][name]['min'] for z in res['zones']))}
        if q is not None:
            qv = q[terr > 0]; qv = qv[~np.isnan(qv)]
            res['totals'][name]['over01_territory'] = float((qv > 0.1).mean() * 100); res['totals'][name]['over005_territory'] = float((qv > 0.05).mean() * 100)
    np.save(os.path.splitext(out)[0] + '_zones.npy', zones)
    json.dump(res, open(out, 'w'), indent=1)
    for n, v in res['totals'].items(): print(n, {k: round(x, 2) for k, x in v.items()})
