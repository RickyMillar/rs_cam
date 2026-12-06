"""Per-move time of a .nc file: a Python copy of the cycle-time integrator in
`crates/rs_cam_core/src/machine/kinematics.rs` (digest_moves, junction_velocity,
plan_junction_speeds, trapezoidal_time). The total must agree with `rs_cam_cli nc-time`; the
per-move times then add up per zone with no slicing error.
Profile "now" = ~/.config/rs_cam/machines/shapeoko_pro_xxl_scylla.toml: accel 1200/1200/550 mm/s2,
per-axis rate 15000/15000/2500 mm/min, junction deviation 0.1 mm, cutting ceiling 4000, travel 15000.
Use: zone_time.py <file.nc> [...]   (prints the total minutes)"""
import re, sys, numpy as np
ACC = np.array([1200.0, 1200.0, 550.0]); RATE = np.array([15000.0, 15000.0, 2500.0]) / 60.0
JD = 0.1; MAX_FEED = 4000.0 / 60.0; RAPID = 15000.0 / 60.0

def parse(path):
    """Rows (x0, y0, z0, x1, y1, z1, g, F) of every motion line, in file order."""
    x = y = z = 0.0; F = 0.0; g = 0; rows = []
    for line in open(path):
        line = line.split('(')[0].split(';')[0]
        m = dict((k, float(v)) for k, v in re.findall(r'([GXYZF])(-?[0-9.]+)', line))
        if 'G' in m and m['G'] in (0, 1): g = int(m['G'])
        if 'F' in m: F = m['F']
        if not any(k in m for k in 'XYZ'): continue
        nx, ny, nz = m.get('X', x), m.get('Y', y), m.get('Z', z)
        rows.append((x, y, z, nx, ny, nz, g, F)); x, y, z = nx, ny, nz
    return np.array(rows)

def times(rows):
    """Seconds per row (0 for a zero-length row)."""
    d = rows[:, 3:6] - rows[:, 0:3]; L = np.linalg.norm(d, axis=1); ok = L > 1e-9
    idx = np.nonzero(ok)[0]; u = d[idx] / L[idx, None]; Lm = L[idx]
    rapid = rows[idx, 6] == 0
    vcmd = np.where(rapid, RAPID, np.minimum(np.maximum(rows[idx, 7] / 60.0, 1e-6), MAX_FEED))
    au = np.abs(u)
    with np.errstate(divide='ignore'):
        acc = np.min(np.where(au > 1e-9, ACC / np.maximum(au, 1e-12), np.inf), axis=1)
        rate = np.min(np.where(au > 1e-9, RATE / np.maximum(au, 1e-12), np.inf), axis=1)
    ceil = np.minimum(vcmd, rate)
    n = len(idx); lim = np.zeros(n + 1)
    dot = np.clip(np.sum(u[:-1] * u[1:], axis=1), -1, 1); sh = np.sqrt(np.maximum(0.5 * (1 + dot), 0))
    cap = np.minimum(ceil[:-1], ceil[1:]); a2 = np.minimum(acc[:-1], acc[1:])
    with np.errstate(divide='ignore', invalid='ignore'):
        r = JD * sh / (1 - sh)
        v = np.minimum(np.sqrt(a2 * r), cap)
    v = np.where(sh >= 1 - 1e-9, cap, v); v = np.where(sh <= 1e-9, 0.0, v)
    v = np.where(rapid[:-1] | rapid[1:], 0.0, v)
    lim[1:-1] = v
    two_aL = 2 * acc * Lm
    for i in range(n - 1, -1, -1):
        reach = (lim[i + 1] ** 2 + two_aL[i]) ** 0.5
        if reach < lim[i]: lim[i] = reach
    for i in range(n):
        reach = (lim[i] ** 2 + two_aL[i]) ** 0.5
        if reach < lim[i + 1]: lim[i + 1] = reach
    vin = np.minimum(lim[:-1], ceil); vout = np.minimum(lim[1:], ceil)
    da = (ceil ** 2 - vin ** 2) / (2 * acc); dd = (ceil ** 2 - vout ** 2) / (2 * acc)
    full = da + dd <= Lm
    t_full = (ceil - vin) / acc + (ceil - vout) / acc + (Lm - da - dd) / ceil
    vp = np.minimum(np.sqrt(np.maximum(acc * Lm + 0.5 * (vin ** 2 + vout ** 2), 0)), ceil)
    t_tri = np.maximum(vp - vin, 0) / acc + np.maximum(vp - vout, 0) / acc
    t = np.zeros(len(rows)); t[idx] = np.where(full, t_full, t_tri)
    return t

if __name__ == '__main__':
    for f in sys.argv[1:]:
        r = parse(f); t = times(r); print(f'{f}: {t.sum() / 60:.2f} min, {len(r)} motion rows')
