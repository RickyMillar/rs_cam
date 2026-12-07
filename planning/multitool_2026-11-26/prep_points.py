"""Finish preparation, phase 0b: the per-point depth step (design sections 3.1 to 3.4) on the step 0 run.

  prep_points.py build <root> <out dir>   measure the layer per path point; build the extra cuts, runs, areas and order of two
                                         variants (`before`: the flag from the stock before the op; `live`: the flag from
                                         the control finish stamp at the time of the cut);
                                         apply them in a virtual cut, time them; write <out dir>/points.json and four PNG
  prep_points.py check <out dir>          assert the claims of the design against <out dir>/points.json

Input in <root> (the step 0 run, run_prep_proto.sh and prep_measure.py):
  samples/base.npz               the simulation samples; op 45 (the R1 finish) in order is the finish path
  variants/base_pre/deviations.* the stock before op 45
  variants/base/deviations.*     the stock after op 45 (the cross-check of the virtual finish)
  final_removal_base.npy         the R1 territory (finite cells) and the layer per cell
  jobs/base.toml                 the cutter, the feeds and the kinematics of op 45
<out dir>/design.json            the effective stepover and the estimate that this script replaces

Heavy scratch (the per-stamp layers) goes to ~/.cache/rs_cam_mt/prep/points/.

Model notes:
  - The cutter is a stamp at each sample: the cell keeps min(top, tip z + h(distance)). The stamp covers the cells
    where the profile is less than 4 mm over the tip. The sweep between two samples is not modelled.
  - The profile h comes from a table over the sub-cell position of the tip (step 0.002 mm). The table error is under
    0.01 mm at the rim of the ball, where the profile is steepest.
  - "The layer" of a stamp = max over its cells of (top before the stamp - cutter surface), floor 0.
"""
import json, math, os, sys, time, tomllib, resource
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from prep_measure import load_dev, to_grid  # noqa: E402

R1_TIER = 45
DEPTHS_MM = (0.5, 0.6, 0.8, 1.0, 1.25, 1.5, 2.0)    # the limits of design.json
REACH_OVER_TIP_MM = 4.0                              # the brief: cells where the profile is under tip z + 4 mm
LINK_LIFT_MM = 0.5                                   # surface_link.rs: the lift over machined ground (design 3.4)
HOP_PLUNGE_MM = 2.0                                  # link model A: the plunge rate applies over the last 2 mm
ALLOW_MM = 0.2                                       # one cell of the stock grid (deviations.json cell_mm)
LUT_STEP_MM = 0.002
LINK_C_FACTOR = 1.5                                   # link model C: run ends within 1.5 x the effective stepover are neighbours (the brief)
EPS_MM = 1.0e-4                                      # float32 rounding of z + k d (seen: 4e-7 mm); an 'over d' test ignores less
RIM_BANDS_MM = (5.0, 10.0)                           # widths of the rim band of the board, from the extent of the finish samples
SCRATCH = os.path.expanduser('~/.cache/rs_cam_mt/prep/points')
NO_STOCK = np.float32(-1.0e6)


# ---------------------------------------------------------------- the rim probe

BIG_BALL = 44                 # the tier before the R1 tier in the step 0 job
PROBE_NEAR_MM = 1.0           # "the big ball passed there": one of its finishing samples within this distance in xy
PROBE_CELL_MM = 0.25


def rim_probe(root, d=1.0, band=RIM_BANDS_MM[0]):
    """Why is the stock thick at the rim of the board? For each `live` flagged point of the R1 tier in the rim band:
    did the big ball pass within PROBE_NEAR_MM, and how far over the R1 tip did its lowest tip there stay?
    A tip that stays high is a groove that the big ball does not enter (geometry), not a place it did not visit."""
    S = np.load(os.path.join(root, 'samples', 'base.npz')); names = list(S['intents']); fc = names.index('finishing_cut')
    m = (S['tp'] == R1_TIER) & (S['intent'] == fc)
    x, y, z = S['x'][m].astype(float), S['y'][m].astype(float), S['z'][m].astype(float)
    lay = np.load(os.path.join(SCRATCH, 'layers_control.npy')); assert len(lay) == len(x), (len(lay), len(x))
    rim = (x < x.min() + band) | (x > x.max() - band) | (y < y.min() + band) | (y > y.max() - band)
    f = (lay > d + EPS_MM) & rim
    b = (S['tp'] == BIG_BALL) & (S['intent'] == fc)
    bx, by, bz = S['x'][b].astype(float), S['y'][b].astype(float), S['z'][b].astype(float)
    x0, y0 = min(x.min(), bx.min()) - 2, min(y.min(), by.min()) - 2
    nx = int((max(x.max(), bx.max()) + 2 - x0) / PROBE_CELL_MM) + 1; ny = int((max(y.max(), by.max()) + 2 - y0) / PROBE_CELL_MM) + 1
    g = np.full((ny, nx), np.inf)
    np.minimum.at(g, (((by - y0) / PROBE_CELL_MM).astype(int), ((bx - x0) / PROBE_CELL_MM).astype(int)), bz)
    k = int(round(PROBE_NEAR_MM / PROBE_CELL_MM)); low = np.full_like(g, np.inf)      # the lowest big-ball tip within the distance
    for dy in range(-k, k + 1):
        for dx in range(-k, k + 1):
            if dx * dx + dy * dy > k * k: continue
            src = g[max(0, -dy):ny - max(0, dy), max(0, -dx):nx - max(0, dx)]
            dst = low[max(0, dy):ny - max(0, -dy), max(0, dx):nx - max(0, -dx)]
            np.minimum(dst, src, out=dst)
    near = low[((y[f] - y0) / PROBE_CELL_MM).astype(int), ((x[f] - x0) / PROBE_CELL_MM).astype(int)]
    passed = np.isfinite(near); stay = near[passed] - z[f][passed]
    return {'d_mm': d, 'band_mm': band, 'near_mm': PROBE_NEAR_MM, 'points': int(f.sum()), 'big_ball_passed': int(passed.sum()),
            'tip_stays_over_r1_tip_mm': {'p10': float(np.percentile(stay, 10)), 'p50': float(np.median(stay)), 'max': float(stay.max())},
            'points_where_it_stays_over_1mm': int((stay > 1.0).sum())}


# ---------------------------------------------------------------- is the `live` flag sound?

def live_soundness(root, D, lay, d=1.0):
    """Compare three depth measures on the finish points of the R1 tier (the control run, no extra cuts):
      D    the stock over the cutter surface at the point, on the stock before the op (static; no stamp length in it)
      lay  the layer of the stamp at the point (what ONE stamp removes from one cell; the `live` flag)
      ap, ae  the product's readings of the step 0 run: the contact height and the width (fraction of the diameter)
    A point that only `before` flags (D over d, stamp layer not over d) is safe only if the cut there is in fact
    shallow or narrow. The product readings say if it is."""
    S = np.load(os.path.join(root, 'samples', 'base.npz')); names = list(S['intents'])
    m = (S['tp'] == R1_TIER) & (S['intent'] == names.index('finishing_cut'))
    ap = np.nan_to_num(S['ap'][m].astype(float)); ae = np.nan_to_num(S['ae'][m].astype(float))
    assert len(ap) == len(D) == len(lay), (len(ap), len(D), len(lay))
    live = lay > d; only_before = (D > d) & ~live; deep_wide = (ap > d) & (ae > 0.2); thick = D > d
    return {'d_mm': d, 'width_over': 0.2, 'live_flagged': int(live.sum()), 'only_before': int(only_before.sum()),
            'only_before_deep_and_wide': int((only_before & deep_wide).sum()),
            'only_before_contact_mm': {'p50': float(np.median(ap[only_before])), 'p90': float(np.percentile(ap[only_before], 90))},
            'only_before_width': {'p50': float(np.median(ae[only_before])), 'p90': float(np.percentile(ae[only_before], 90))},
            'stamp_layer_over_D_where_thick': {'p10': float(np.percentile(lay[thick] / D[thick], 10)),
                                               'p50': float(np.median(lay[thick] / D[thick])),
                                               'p90': float(np.percentile(lay[thick] / D[thick], 90))},
            'finish_deep_and_wide_over_vendor': int(((ap > 2.0) & (ae > 0.2)).sum()), 'finish_contact_over_vendor': int((ap > 2.0).sum())}


# ---------------------------------------------------------------- inputs

def job_facts(root):
    job = tomllib.load(open(os.path.join(root, 'jobs', 'base.toml'), 'rb'))
    tp = next(t for s in job['setups'] for t in s['toolpaths'] if t['id'] == R1_TIER)
    tool = next(t for t in job['tools'] if t['id'] == tp['tool_id'])
    p = tp['operation']['params']; k = job['job']['machine']['kinematics']
    ang = tool['taper_half_angle']
    ang = ang.get('estimated', ang.get('stated')) if isinstance(ang, dict) else ang
    return {'tool_type': tool['type'], 'radius_mm': tool['diameter'] / 2.0, 'taper_half_angle_deg': float(ang),
            'feed_mm_min': p['feed_rate'], 'plunge_mm_min': p['plunge_rate'],
            'acc_xyz': k['acceleration_xyz_mm_s2'], 'rate_xyz_mm_min': k['max_rate_xyz_mm_min']}


class Profile:
    """The tapered ball: the ball R - sqrt(R^2 - r^2) up to r_t = R cos(a), then the cone h_t + (r - r_t) / tan(a)."""

    def __init__(self, radius, half_angle_deg, cell):
        a = math.radians(half_angle_deg); self.R = radius; self.a = a
        self.rt = radius * math.cos(a); self.ht = radius * (1.0 - math.sin(a))
        self.r_reach = self.rt + (REACH_OVER_TIP_MM - self.ht) * math.tan(a)
        self.K = int(math.ceil(self.r_reach / cell)) + 1
        offs = np.arange(-self.K, self.K + 1) * cell
        self.DY, self.DX = np.meshgrid(offs, offs, indexing='ij')
        # the table over the sub-cell position (fu, fv) in [-cell/2, cell/2]
        self.nb = int(round(cell / LUT_STEP_MM)) + 1
        q = np.linspace(-cell / 2, cell / 2, self.nb)
        self.q0, self.qs = q[0], q[1] - q[0]
        r = np.hypot(self.DX[None, None] - q[None, :, None, None], self.DY[None, None] - q[:, None, None, None])
        self.lut = self.h(r).astype(np.float32)          # [iv, iu, rows, cols]

    def h(self, r):
        r = np.asarray(r, float)
        ball = self.R - np.sqrt(np.maximum(self.R ** 2 - r ** 2, 0.0))
        cone = self.ht + (r - self.rt) / math.tan(self.a)
        out = np.where(r <= self.rt, ball, cone)
        return np.where(r <= self.r_reach, out, np.inf)

    def index(self, U, V, cell):
        ci = np.rint(U / cell).astype(np.int64); ri = np.rint(V / cell).astype(np.int64)
        iu = np.clip(np.rint((U - ci * cell - self.q0) / self.qs), 0, self.nb - 1).astype(np.int64)
        iv = np.clip(np.rint((V - ri * cell - self.q0) / self.qs), 0, self.nb - 1).astype(np.int64)
        return ri, ci, iv, iu


def layers_vector(top_p, prof, ri, ci, iv, iu, Z, K, chunk=20000):
    """The layer per point on a FIXED stock (no stamp): max over the cells of (top - (z + h)). top_p is padded by K."""
    out = np.empty(len(Z), np.float32); d = np.arange(2 * K + 1)
    for s in range(0, len(Z), chunk):
        e = min(s + chunk, len(Z))
        w = top_p[ri[s:e, None, None] + d[None, :, None], ci[s:e, None, None] + d[None, None, :]]
        out[s:e] = (w - (Z[s:e, None, None] + prof.lut[iv[s:e], iu[s:e]])).reshape(e - s, -1).max(1)
    return out


def stamp_seq(top_p, prof, ri, ci, iv, iu, Z):
    """Apply stamps in order. Record the layer of each stamp before it cuts. top_p changes in place."""
    K2 = 2 * prof.K + 1; lut = prof.lut; out = np.empty(len(Z), np.float32)
    for i in range(len(Z)):
        r0 = ri[i]; c0 = ci[i]
        w = top_p[r0:r0 + K2, c0:c0 + K2]
        surf = lut[iv[i], iu[i]] + Z[i]
        out[i] = (w - surf).max()
        np.minimum(w, surf, out=w)
    return out


def required_tip(top_p, prof, U0, V0, U1, V1, cell):
    """The lowest tip height on the straight line (U0,V0)-(U1,V1) at which the cutter touches no stock."""
    n = max(2, int(math.ceil(math.hypot(U1 - U0, V1 - V0) / cell)) + 1)
    t = np.linspace(0.0, 1.0, n); U = U0 + t * (U1 - U0); V = V0 + t * (V1 - V0)
    ri, ci, iv, iu = prof.index(U, V, cell); d = np.arange(2 * prof.K + 1)
    w = top_p[ri[:, None, None] + d[None, :, None], ci[:, None, None] + d[None, None, :]]
    return float((w - prof.lut[iv, iu]).max())


def line_layer(top_p, prof, U0, V0, Z0, U1, V1, Z1, cell):
    """The largest layer that a fed straight move from (U0,V0,Z0) to (U1,V1,Z1) meets (sampled each half cell)."""
    n = max(2, int(math.ceil(math.hypot(U1 - U0, V1 - V0) / (cell / 2))) + 1)
    t = np.linspace(0.0, 1.0, n); U = U0 + t * (U1 - U0); V = V0 + t * (V1 - V0); Z = Z0 + t * (Z1 - Z0)
    ri, ci, iv, iu = prof.index(U, V, cell); d = np.arange(2 * prof.K + 1)
    w = top_p[ri[:, None, None] + d[None, :, None], ci[:, None, None] + d[None, None, :]]
    return float((w - (Z[:, None, None] + prof.lut[iv, iu])).max())


def trap(L, v, a):
    """Rest-to-rest time (s) of a straight move of length L (mm) at the rate v (mm/s) and the acceleration a (mm/s2)."""
    L = np.asarray(L, float)
    return np.where(L < v * v / a, 2.0 * np.sqrt(np.maximum(L, 0.0) / a), L / v + v / a)


# ---------------------------------------------------------------- runs, areas, order

def make_runs(n, fin, pid, s, k, lead):
    """Runs of cut k: consecutive finish samples of one pass with n >= k, grown by the lead along the path
    (inside the pass), merged when they touch. Returns a list of (first index, last index)."""
    m = fin & (n >= k)
    if not m.any():
        return []
    i = np.flatnonzero(m)
    brk = np.flatnonzero((np.diff(i) > 1) | (pid[i[1:]] != pid[i[:-1]]))
    starts = np.r_[i[0], i[brk + 1]]; ends = np.r_[i[brk], i[-1]]
    runs = []
    for a, b in zip(starts, ends):
        p = pid[a]
        lo = np.searchsorted(s, s[a] - lead, 'left'); hi = np.searchsorted(s, s[b] + lead, 'right') - 1
        while pid[lo] != p or not fin[lo]: lo += 1
        while pid[hi] != p or not fin[hi]: hi -= 1
        if runs and pid[runs[-1][0]] == p and lo <= runs[-1][1] + 1:
            runs[-1] = (runs[-1][0], max(runs[-1][1], hi))
        else:
            runs.append((int(lo), int(hi)))
    return runs


def label_areas(runs_by_k, ri, ci, shape, join_mm, cell):
    """Runs whose points come within join_mm of each other (in XY, at any cut) are one area: each run point marks its
    cell, a disk of radius join_mm / 2 grows each mark, and the connected marks are one area."""
    from scipy import ndimage as ndi
    g = np.zeros(shape, bool)
    for runs in runs_by_k.values():
        for a, b in runs:
            g[ri[a:b + 1], ci[a:b + 1]] = True
    rr = int(math.ceil(join_mm / 2 / cell)); y, x = np.mgrid[-rr:rr + 1, -rr:rr + 1]
    disk = (x * x + y * y) * cell * cell <= (join_mm / 2) ** 2
    lab, k = ndi.label(ndi.binary_dilation(g, structure=disk))
    return lab, k


def order_runs(runs_by_k, area_of, n_areas, U, V, start):
    """Greedy: the nearest area first (its entry = the nearer end of its first run of the highest cut). In an area:
    cut k from the highest to 1; in a cut, the runs in path order, each one in the direction with the shorter link."""
    areas = {}
    for k, runs in runs_by_k.items():
        for r in runs:
            areas.setdefault(area_of[r], {}).setdefault(k, []).append(r)
    for a in areas.values():
        for k in a: a[k].sort()
    left = set(areas); pos = np.array(start, float); seq = []   # (area, k, first, last, reversed)
    while left:
        best = None
        for a in left:
            kmax = max(areas[a]); r = areas[a][kmax][0]
            dd = min(math.hypot(U[r[0]] - pos[0], V[r[0]] - pos[1]), math.hypot(U[r[1]] - pos[0], V[r[1]] - pos[1]))
            if best is None or dd < best[0]: best = (dd, a)
        a = best[1]; left.remove(a)
        for k in sorted(areas[a], reverse=True):
            for r in areas[a][k]:
                d0 = math.hypot(U[r[0]] - pos[0], V[r[0]] - pos[1]); d1 = math.hypot(U[r[1]] - pos[0], V[r[1]] - pos[1])
                rev = d1 < d0
                seq.append((a, k, r[0], r[1], rev))
                e = r[0] if rev else r[1]; pos = np.array([U[e], V[e]])
    return seq, areas


# ---------------------------------------------------------------- build

def build(root, out):
    t0 = time.time()
    os.makedirs(out, exist_ok=True); os.makedirs(SCRATCH, exist_ok=True)
    jf = job_facts(root)
    assert jf['tool_type'] == 'tapered_ball_nose', jf['tool_type']
    design = json.load(open(os.path.join(out, 'design.json')))
    stepover = design['finish']['effective_stepover_mm']; vendor = design['vendor_depth_mm']

    S = np.load(os.path.join(root, 'samples', 'base.npz'))
    names = list(S['intents']); m = S['tp'] == R1_TIER
    x = S['x'][m].astype(float); y = S['y'][m].astype(float); z = S['z'][m].astype(float)
    intent = S['intent'][m]; cutting = S['cutting'][m]
    fin = intent == names.index('finishing_cut'); retract = intent == names.index('retract')
    del S
    j, top_before = load_dev(os.path.join(root, 'variants', 'base_pre'))
    _, top_after = load_dev(os.path.join(root, 'variants', 'base'))
    cell = j['cell_mm']
    terr = np.isfinite(np.load(os.path.join(root, 'final_removal_base.npy')))
    rem_max = float(np.nanmax(np.load(os.path.join(root, 'final_removal_base.npy'))))

    # the mirror between the sample frame and the grid (prep_measure.to_grid finds it); then continuous grid coordinates
    c = cutting & fin
    *_, fx, fy, err = to_grid(j, top_after, x[c], y[c], z[c])
    ox, oy = j['origin_xy']; cx, ry = j['col_step_xy'][0], j['row_step_xy'][1]; rows, cols = top_before.shape
    x_lo, x_hi = sorted((ox, ox + (cols - 1) * cx)); y_lo, y_hi = sorted((oy, oy + (rows - 1) * ry))
    xx = x_lo + x_hi - x if fx else x; yy = y_lo + y_hi - y if fy else y
    U = (xx - ox) / cx * cell; V = (yy - oy) / ry * cell          # mm along the column and row axes of the grid
    print(f'mirror x {fx} y {fy}; median tip-to-stock of the cut samples {err:.4f} mm')

    prof = Profile(jf['radius_mm'], jf['taper_half_angle_deg'], cell); K = prof.K
    print(f'profile: r_t {prof.rt:.4f} h_t {prof.ht:.4f} reach radius {prof.r_reach:.3f} mm, window {2 * K + 1} cells')
    ri, ci, iv, iu = prof.index(U, V, cell)

    def padded(top):
        return np.pad(np.where(np.isfinite(top), top, NO_STOCK).astype(np.float32), K, constant_values=NO_STOCK)

    # ---- 1. the layer per path point, on the stock before the op
    top0 = padded(top_before)
    D = np.maximum(layers_vector(top0, prof, ri, ci, iv, iu, z.astype(np.float32), K), 0.0)
    D[~fin] = 0.0
    Df = D[fin]
    # The stock map final_removal_base.npy covers only the R1 territory of prep_measure.py (a mask of the model);
    # the finish also reaches cells outside it (the board edge at x ~ 351 mm). So compare like with like:
    #   D on the points whose tip cell is in the territory  <->  the stock-map maximum (2.40 mm)
    #   D on all points  <->  before minus after over every cell within the reach radius of a finish sample
    from scipy import ndimage as ndi
    in_terr = fin & terr[np.clip(ri, 0, rows - 1), np.clip(ci, 0, cols - 1)]
    reach = np.zeros(top_before.shape, bool); reach[ri[fin], ci[fin]] = True
    reach = ndi.binary_dilation(reach, iterations=int(math.ceil(prof.r_reach / cell)))
    diff = np.where(reach, top_before - top_after, np.nan); reach_max = float(np.nanmax(diff))
    Dstat = {'median': float(np.median(Df)), 'p90': float(np.percentile(Df, 90)), 'p99': float(np.percentile(Df, 99)),
             'max': float(Df.max()), 'max_on_territory_points': float(D[in_terr].max()), 'stock_map_max': rem_max,
             'before_minus_after_max_in_reach': reach_max,
             'share_over': {f'{d:.2f}': float((Df > d).mean()) for d in DEPTHS_MM}}
    print('D(p):', {k: (round(v, 3) if isinstance(v, float) else v) for k, v in Dstat.items() if k != 'share_over'})
    assert abs(Dstat['max_on_territory_points'] - rem_max) < 0.3, (Dstat['max_on_territory_points'], rem_max)
    assert abs(Dstat['max'] - reach_max) < 0.3, (Dstat['max'], reach_max)
    assert Dstat['median'] < 0.3, Dstat['median']
    imax = int(np.argmax(D))

    # passes: a non-finish sample or a gap of 1 mm or more starts a new pass
    seg = np.r_[0.0, np.sqrt(np.diff(x) ** 2 + np.diff(y) ** 2 + np.diff(z) ** 2)]
    s = np.cumsum(seg)
    pid = np.cumsum(~fin | (seg >= 1.0) | np.r_[True, ~fin[:-1]])
    z_safe = float(z[retract].max())                       # the height the retract samples of op 45 reach
    start = (U[np.flatnonzero(fin)[0]], V[np.flatnonzero(fin)[0]])
    p_start = np.flatnonzero(fin)[0]

    vf = jf['feed_mm_min'] / 60.0; vp = jf['plunge_mm_min'] / 60.0
    axy, _, az = jf['acc_xyz']; vrx, _, vrz = (r / 60.0 for r in jf['rate_xyz_mm_min'])
    tz = lambda L: float(trap(abs(L), vrz, az))

    # ---- the control: the whole finish on the stock before (no extra cuts)
    top = padded(top_before)
    tc = time.time()
    lay_ctrl = stamp_seq(top, prof, ri, ci, iv, iu, z.astype(np.float32))
    print(f'control finish: {len(z)} stamps in {time.time() - tc:.1f} s')
    ctrl_stock = top[K:-K, K:-K]
    dd = np.abs(ctrl_stock - top_after)[terr & np.isfinite(top_after)]
    control = {'finish_max_layer_mm': float(lay_ctrl[fin].max()), 'link_samples_max_layer_mm': float(np.maximum(lay_ctrl[~fin], 0).max()),
               'finish_stamps_over_2mm': int((lay_ctrl[fin] > 2.0).sum()),
               'vs_base_run_abs_diff_mm': {'median': float(np.median(dd)), 'p99': float(np.percentile(dd, 99)), 'max': float(dd.max())},
               'median_tip_to_stock_mm': err}
    print('control:', control)
    np.save(os.path.join(SCRATCH, 'layers_control.npy'), lay_ctrl[fin]); np.save(os.path.join(SCRATCH, 'D_finish.npy'), Df)
    sound = live_soundness(root, Df, np.maximum(lay_ctrl[fin], 0))
    del top, ctrl_stock
    lay_ctrl = np.where(fin, lay_ctrl, 0.0)

    ctx = dict(fin=fin, x=x, y=y, pid=pid, s=s, U=U, V=V, z=z, ri=ri, ci=ci, iv=iv, iu=iu, D=D, prof=prof, cell=cell,
               shape=top_before.shape, stepover=stepover, start=start, p_start=p_start, z_safe=z_safe,
               vf=vf, vp=vp, axy=axy, vrx=vrx, tz=tz, fresh=lambda: padded(top_before))
    # The rim band of the board: the finish points within w mm of the extent of the finish samples (w = 5 and 10).
    xf, yf = x[fin], y[fin]
    rim = {w: fin & ((x < xf.min() + w) | (x > xf.max() - w) | (y < yf.min() + w) | (y > yf.max() - w)) for w in RIM_BANDS_MM}

    def rim_share(n):
        f = n > 0
        return {f'{w:.0f}mm': (float((f & rim[w]).sum() / f.sum()) if f.any() else 0.0) for w in RIM_BANDS_MM}

    res = {}; keep = {}; ctrl_over = {}
    for d in DEPTHS_MM:
        key = f'{d:.2f}'
        # variant `before`: the flag and the count from the stock before the op
        n_b = np.where(fin & (D > d), np.ceil(D / d) - 1, 0).astype(np.int32)
        row_b, keep_b = run_variant(ctx, d, n_b)
        row_b['flagged_points'] = int((n_b > 0).sum()); row_b['rim_share_of_flagged'] = rim_share(n_b)
        # variant `live`: the flag from the control finish stamp (the finish alone, in its order); the count from D
        flag_l = fin & (lay_ctrl > d); ctrl_over[key] = int(flag_l.sum())
        n_l = np.where(flag_l, np.maximum(np.ceil(D / d) - 1, 1), 0).astype(np.int32)
        rounds = []
        for _ in range(30):
            row_l, keep_l = run_variant(ctx, d, n_l)
            v = row_l['virtual_cut']
            rounds.append({'flagged_points': int((n_l > 0).sum()), 'fed_m': row_l['fed_m'], 'total_C_min': row_l['time_min']['total_C'],
                           'extra_max_layer_mm': v['extra_max_layer_mm'], 'finish_max_layer_mm': v['finish_max_layer_mm'],
                           'extra_stamps_over_d': v['extra_stamps_over_d'], 'finish_stamps_over_d': v['finish_stamps_over_d'],
                           'extra_stamps_over_d_plus_cell': v['extra_stamps_over_d_plus_cell'],
                           'finish_stamps_over_d_plus_cell': v['finish_stamps_over_d_plus_cell'], 'worst_extra_xyz': v['worst_extra_xyz']})
            bad = keep_l['bad_points']
            if bad.size == 0:
                break
            # The repair: a point whose own stamp (extra cut or finish) is over d gets the full count of `before` there.
            # Proof that it ends: cut k at p meets at most D(p) - k d, so with n(p) = ceil(D/d) - 1 no cut at p is over d.
            n_l[bad] = np.maximum(n_l[bad], np.maximum(np.ceil(D[bad] / d) - 1, 1)).astype(np.int32)
        else:
            raise RuntimeError(f'the repair did not converge at d {d}')
        row_l['flagged_points'] = int((n_l > 0).sum()); row_l['flagged_points_before_repair'] = rounds[0]['flagged_points']
        row_l['rim_share_of_flagged'] = rim_share(n_l)
        row_l['repair'] = {'rounds': len(rounds) - 1, 'points_added': rounds[-1]['flagged_points'] - rounds[0]['flagged_points'],
                           'fed_m_added': rounds[-1]['fed_m'] - rounds[0]['fed_m'],
                           'total_C_min_added': rounds[-1]['total_C_min'] - rounds[0]['total_C_min'],
                           'unrepaired': rounds[0], 'history': rounds}
        res[key] = {'before': row_b, 'live': row_l}
        if d == 1.0:
            keep = {'before': keep_b, 'live': keep_l}
            np.save(os.path.join(SCRATCH, 'layers_finish_d1.npy'), keep_b['lay_fin'])
            np.save(os.path.join(SCRATCH, 'layers_finish_live_d1.npy'), keep_l['lay_fin'])
        for name, r in (('before', row_b), ('live', row_l)):
            v = r['virtual_cut']
            print(f"d {d:4} {name:6}: flagged {r['flagged_points']:6d} runs {sum(r['runs_per_cut'].values()):5d} areas {r['areas']:4d} "
                  f"fed {r['fed_m']:6.2f} m | A {r['time_min']['total_A']:6.2f} B {r['time_min']['total_B']:6.2f} C {r['time_min']['total_C']:6.2f} min | "
                  f"extra max {v['extra_max_layer_mm']:.3f} finish max {v['finish_max_layer_mm']:.3f}"
                  + (f" | repair rounds {row_l['repair']['rounds']}, unrepaired over d {rounds[0]['extra_stamps_over_d']}/{rounds[0]['finish_stamps_over_d']}"
                     f" max {rounds[0]['extra_max_layer_mm']:.3f}" if name == 'live' else '') + f" | {time.time() - t0:.0f} s")
    control['finish_stamps_over'] = ctrl_over

    peak_mb = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024.0
    est = {f"{r['limit_mm']:.2f}": {'est_total_min': r['est_total_min'], 'est_fed_m': r['est_fed_m'], 'regions': r['regions'],
                                   'regions_1_level': r['regions_1_level']} for r in design['limits']}
    outj = {'source': 'step 0 run: samples/base.npz op 45, variants/base_pre (stock before), variants/base (stock after)',
            'variants': {'before': 'flag and count from the stock before the op: n = ceil(D/d) - 1',
                         'live': 'flag where the control finish stamp (finish alone, own order) is over d; count from the stock '
                                 'before the op: n = max(ceil(D/d) - 1, 1); then the repair (see by_depth[d].live.repair)'},
            'model': {'cell_mm': cell, 'reach_over_tip_mm': REACH_OVER_TIP_MM, 'reach_radius_mm': prof.r_reach,
                      'lead_mm': prof.R, 'area_join_mm': 2 * prof.R + stepover, 'allowance_mm': ALLOW_MM,
                      'link_lift_mm': LINK_LIFT_MM, 'safe_z_mm': z_safe, 'vendor_depth_mm': vendor,
                      'link_C_neighbour_mm': LINK_C_FACTOR * stepover, 'rim_bands_mm': list(RIM_BANDS_MM), **jf,
                      'mirror': {'x': bool(fx), 'y': bool(fy)},
                      'time_models': {
                          'cut_one_move': 'each run one rest-to-rest move along its length (lower bound for curved runs)',
                          'cut_const_feed': 'run length / feed (no acceleration)',
                          'cut_stop_each_sample': 'each sample step rest-to-rest (upper bound)',
                          'A': 'in-area link: lift 0.5 mm, rapid traverse, down 0.5 mm; hop: safe plane, rapid, plunge rate over the last 2 mm',
                          'B': 'in-area link as A; hop: lift to 0.5 mm over the highest live stock on the line, traverse at the feed, down',
                          'C': 'as B, but an in-area link whose ends are within 1.5 x the effective stepover is one fed straight move with '
                               'no lift, when that line meets no live stock over d (else model A for that link); the move is not stamped'}},
            'D': Dstat, 'control': control, 'by_depth': res, 'estimate': est, 'rim_probe': rim_probe(root), 'live_soundness': sound,
            'run': {'seconds': time.time() - t0, 'peak_rss_mb': peak_mb}}
    json.dump(outj, open(os.path.join(out, 'points.json'), 'w'), indent=1)
    print('wrote', os.path.join(out, 'points.json'))
    figures(out, outj, keep, D, fin, x, y, z, imax, root, j, d=1.0)
    table(outj)
    print(f'run {time.time() - t0:.0f} s, peak RSS {peak_mb:.0f} MB')


def run_variant(c, d, n):
    """Runs, areas, order, virtual cut and time for one array of extra-cut counts n. Returns (row, keep)."""
    fin, U, V, z, D, prof, cell = c['fin'], c['U'], c['V'], c['z'], c['D'], c['prof'], c['cell']
    ri, ci, iv, iu = c['ri'], c['ci'], c['iv'], c['iu']
    vf, vp, axy, vrx, tz, z_safe = c['vf'], c['vp'], c['axy'], c['vrx'], c['tz'], c['z_safe']
    kmax = int(n.max())
    runs_by_k = {k: make_runs(n, fin, c['pid'], c['s'], k, prof.R) for k in range(1, kmax + 1)}
    runs_by_k = {k: r for k, r in runs_by_k.items() if r}
    lab, n_lab = label_areas(runs_by_k, ri, ci, c['shape'], 2 * prof.R + c['stepover'], cell) if runs_by_k else (None, 0)
    area_of = {r: int(lab[ri[r[0]], ci[r[0]]]) for rs in runs_by_k.values() for r in rs}
    seq, areas = order_runs(runs_by_k, area_of, n_lab, U, V, c['start']) if runs_by_k else ([], {})
    by_high = [max(a) for a in areas.values()]
    near = LINK_C_FACTOR * c['stepover']

    top = c['fresh']()
    ex_max = 0.0; ex_over = ex_over_d = 0; ex_worst = None; bad = []
    cut_one = cut_const = cut_stop = 0.0; fed = 0.0
    links_A = links_C = hops_A = hops_B = 0.0; n_links = n_hops = 0; c_fed = c_meet = 0
    gouge_links = 0; gouge_max = 0.0; hop_lines = []; link_lines = []; link_len = []
    prev = None                                           # (area, U, V, z) of the end of the last run

    def hop(pu, pv, pz, qu, qv, qz):
        L = math.hypot(qu - pu, qv - pv); req = required_tip(top, prof, pu, pv, qu, qv, cell)
        ta = tz(z_safe - pz) + float(trap(L, vrx, axy)) + tz(z_safe - (qz + HOP_PLUNGE_MM)) + HOP_PLUNGE_MM / vp
        hb = max(req + LINK_LIFT_MM, pz, qz)
        return ta, tz(hb - pz) + float(trap(L, vf, axy)) + tz(hb - qz)

    for (a, k, i0, i1, rev) in seq:
        idx = np.arange(i1, i0 - 1, -1) if rev else np.arange(i0, i1 + 1)
        zl = (z[idx] + k * d).astype(np.float32)
        if prev is not None:
            pa, pu, pv, pz = prev; qu, qv, qz = U[idx[0]], V[idx[0]], float(zl[0])
            if pa == a:
                L = math.hypot(qu - pu, qv - pv); req = required_tip(top, prof, pu, pv, qu, qv, cell)
                hl = max(pz, qz) + LINK_LIFT_MM
                t = tz(hl - pz) + float(trap(L, vrx, axy)) + tz(hl - qz)
                links_A += t; n_links += 1; link_len.append(L)
                if req > hl + 0.05: gouge_links += 1; gouge_max = max(gouge_max, req - hl)
                if L <= near:
                    if line_layer(top, prof, pu, pv, pz, qu, qv, qz, cell) <= d:
                        links_C += float(trap(math.sqrt(L * L + (qz - pz) ** 2), vf, axy)); c_fed += 1
                    else:
                        links_C += t; c_meet += 1
                else:
                    links_C += t
                link_lines.append((pu, pv, qu, qv))
            else:
                ta, tb = hop(pu, pv, pz, qu, qv, qz); hops_A += ta; hops_B += tb; n_hops += 1
                hop_lines.append((pu, pv, qu, qv))
        lay = stamp_seq(top, prof, ri[idx], ci[idx], iv[idx], iu[idx], zl)
        if lay.max() > ex_max:
            ex_max = float(lay.max()); w = idx[int(np.argmax(lay))]; ex_worst = [float(U[w]), float(V[w]), float(zl[int(np.argmax(lay))]), int(k)]
        ex_over += int((lay > d + ALLOW_MM).sum()); ex_over_d += int((lay > d + EPS_MM).sum()); bad.append(idx[lay > d + EPS_MM])
        sg = np.sqrt(np.diff(U[idx]) ** 2 + np.diff(V[idx]) ** 2 + np.diff(zl) ** 2); Lr = float(sg.sum())
        fed += Lr; cut_one += float(trap(Lr, vf, axy)); cut_const += Lr / vf; cut_stop += float(trap(sg, vf, axy).sum())
        prev = (a, U[idx[-1]], V[idx[-1]], float(zl[-1]))
    if prev is not None:                                  # the hop back to the start of the finish path
        pa, pu, pv, pz = prev
        ta, tb = hop(pu, pv, pz, c['start'][0], c['start'][1], float(z[c['p_start']])); hops_A += ta; hops_B += tb; n_hops += 1
        hop_lines.append((pu, pv, c['start'][0], c['start'][1]))
    lay_f = stamp_seq(top, prof, ri, ci, iv, iu, z.astype(np.float32))
    del top
    fin_max = float(lay_f[fin].max()); worst = int(np.flatnonzero(fin)[np.argmax(lay_f[fin])])
    bad.append(np.flatnonzero(fin & (lay_f > d + EPS_MM)))
    bad = np.unique(np.concatenate(bad)) if bad else np.zeros(0, int)
    row = {'d_mm': d, 'points_n_ge_1': int((n >= 1).sum()), 'max_extra_cuts_at_a_point': kmax,
           'runs_per_cut': {str(k): len(r) for k, r in runs_by_k.items()},
           'areas': len(areas), 'areas_by_highest_cut': {'1': by_high.count(1), '2': by_high.count(2), '3+': sum(b >= 3 for b in by_high)},
           'fed_m': fed / 1000.0, 'links': n_links, 'hops': n_hops,
           'in_area_link_xy_mm': ({f'p{q}': float(np.percentile(link_len, q)) for q in (10, 50, 90)} if link_len else {}),
           'links_C_fed': c_fed, 'links_C_meet_stock_over_d': c_meet, 'links_C_not_neighbours': n_links - c_fed - c_meet,
           'time_min': {'cut_one_move': cut_one / 60, 'cut_const_feed': cut_const / 60, 'cut_stop_each_sample': cut_stop / 60,
                        'in_area_links_A': links_A / 60, 'in_area_links_C': links_C / 60, 'hops_A': hops_A / 60, 'hops_B': hops_B / 60,
                        'links_A': (links_A + hops_A) / 60, 'links_B': (links_A + hops_B) / 60, 'links_C': (links_C + hops_B) / 60,
                        'total_A': (cut_one + links_A + hops_A) / 60, 'total_B': (cut_one + links_A + hops_B) / 60,
                        'total_C': (cut_one + links_C + hops_B) / 60},
           'virtual_cut': {'extra_max_layer_mm': ex_max, 'finish_max_layer_mm': fin_max,
                           'extra_stamps_over_d': ex_over_d, 'finish_stamps_over_d': int((lay_f[fin] > d + EPS_MM).sum()),
                           'extra_stamps_over_d_plus_cell': ex_over, 'finish_stamps_over_d_plus_cell': int((lay_f[fin] > d + ALLOW_MM).sum()),
                           'link_samples_max_layer_mm': float(np.maximum(lay_f[~fin], 0).max()),
                           'worst_extra_grid_uvz_k': ex_worst, 'worst_extra_xyz': None,
                           'worst_finish_index': worst, 'worst_finish_D_mm': float(D[worst])},
           'in_area_links_that_meet_stock': gouge_links, 'in_area_link_extra_lift_max_mm': gouge_max}
    if ex_worst is not None:                              # the sample of the worst extra stamp, in the sample frame
        w = int(np.argmin((U - ex_worst[0]) ** 2 + (V - ex_worst[1]) ** 2))
        row['virtual_cut']['worst_extra_xyz'] = [float(c['x'][w]), float(c['y'][w]), ex_worst[2]]
    return row, {'seq': seq, 'hop_lines': hop_lines, 'link_lines': link_lines, 'lay_fin': lay_f[fin], 'bad_points': bad}


# ---------------------------------------------------------------- figures

def figures(out, P, keep, D, fin, x, y, z, imax, root, j, d):
    import matplotlib
    matplotlib.use('Agg')
    import matplotlib.pyplot as plt
    fx, fy = P['model']['mirror']['x'], P['model']['mirror']['y']
    ox, oy = j['origin_xy']; cx, ry = j['col_step_xy'][0], j['row_step_xy'][1]; rows, cols = j['rows'], j['cols']; cell = j['cell_mm']
    x_lo, x_hi = sorted((ox, ox + (cols - 1) * cx)); y_lo, y_hi = sorted((oy, oy + (rows - 1) * ry))

    def to_xy(u, v):                                      # grid (U, V) back to the sample frame: the inverse map of build()
        gx = ox + np.asarray(u) / cell * cx; gy = oy + np.asarray(v) / cell * ry
        return (x_lo + x_hi - gx if fx else gx), (y_lo + y_hi - gy if fy else gy)
    terr = np.isfinite(np.load(os.path.join(root, 'final_removal_base.npy')))
    ex = (*to_xy(0, 0), *to_xy((cols - 1) * cell, (rows - 1) * cell))
    extent = (ex[0], ex[2], ex[1], ex[3])
    colors = {1: '#f28e1c', 2: '#d62728', 3: '#7b2cbf', 4: '#1f3fbf', 5: '#000000'}
    names = {'before': 'stock before the op', 'live': 'at the time of the cut'}

    # board: two panels
    fig, axs = plt.subplots(1, 2, figsize=(16, 8.6))
    for ax, var in zip(axs, ('before', 'live')):
        seq = keep[var]['seq']; row = P['by_depth'][f'{d:.2f}'][var]
        ax.imshow(np.where(terr, 0.88, 1.0), origin='lower', cmap='gray', vmin=0, vmax=1, extent=extent, interpolation='nearest')
        for k in sorted({k for _, k, *_ in seq}):
            first = True
            for (_, kk, i0, i1, _) in seq:
                if kk == k:
                    ax.plot(x[i0:i1 + 1], y[i0:i1 + 1], '-', color=colors.get(k, 'k'), lw=1.6, label=f'extra cut {k}' if first else None); first = False
        for i, (pu, pv, qu, qv) in enumerate(keep[var]['hop_lines']):
            (a, b), (c_, e) = to_xy(pu, pv), to_xy(qu, qv)
            ax.plot([a, c_], [b, e], '-', color='0.45', lw=0.4, label='hop between areas (visit order)' if i == 0 else None)
        ax.set_aspect('equal'); ax.set_xlabel('x (mm)'); ax.set_ylabel('y (mm)'); ax.legend(loc='upper right', fontsize=8)
        ax.set_title(f"{var} ({names[var]}), max depth {d} mm: {row['flagged_points']} flagged points, {row['areas']} areas,\n"
                     f"{sum(row['runs_per_cut'].values())} runs, {row['fed_m']:.1f} m of extra cuts. Light grey = R1 territory", fontsize=10)
    fig.savefig(os.path.join(out, f'points_board_{d:.2f}.png'), dpi=70, bbox_inches='tight'); plt.close(fig)

    # windows on the largest D, one per variant
    cxw, cyw = x[imax], y[imax]; hw = 12.0
    sel = (np.abs(x - cxw) < hw) & (np.abs(y - cyw) < hw)
    for var, fname in (('before', f'points_window_{d:.2f}.png'), ('live', f'points_window_live_{d:.2f}.png')):
        seq = keep[var]['seq']
        fig, axs = plt.subplots(1, 2, figsize=(14, 7))
        ax = axs[0]
        ax.plot(x[sel & fin], y[sel & fin], '.', color='0.8', ms=1.5, label='finish path points')
        shown = set(); prev = None
        for (a, k, i0, i1, rev) in seq:
            idx = np.arange(i1, i0 - 1, -1) if rev else np.arange(i0, i1 + 1)
            inside = (np.abs(x[idx] - cxw) < hw) & (np.abs(y[idx] - cyw) < hw)
            if inside.any():
                ax.plot(x[idx], y[idx], '-', color=colors.get(k, 'k'), lw=2.0 if k > 1 else 1.4, alpha=0.9,
                        label=f'extra cut {k}' if k not in shown else None); shown.add(k)
                ax.plot(x[idx[0]], y[idx[0]], 'o', color=colors.get(k, 'k'), ms=3)
                if prev is not None and prev[0] == a:
                    ax.plot([prev[1], x[idx[0]]], [prev[2], y[idx[0]]], ':', color='k', lw=0.8,
                            label='link (dotted)' if 'link' not in shown else None); shown.add('link')
            prev = (a, x[idx[-1]], y[idx[-1]])
        ax.set_xlim(cxw - hw, cxw + hw); ax.set_ylim(cyw - hw, cyw + hw); ax.set_aspect('equal'); ax.legend(fontsize=8, loc='upper left')
        ax.set_title(f'{var} ({names[var]}): 24 mm window on the largest layer D = {D[imax]:.2f} mm\nmax depth {d} mm, run start = dot', fontsize=10)
        ax.set_xlabel('x (mm)'); ax.set_ylabel('y (mm)')
        ax = axs[1]
        if var == 'before':
            val = D; lab = 'D(p): the layer on the stock before op 45 (mm)'
        else:
            val = np.zeros(len(x)); val[fin] = np.maximum(np.load(os.path.join(SCRATCH, 'layers_control.npy')), 0)
            lab = 'the layer of the control finish stamp at p (mm)'
        o = np.argsort(val[sel & fin])
        sc = ax.scatter(x[sel & fin][o], y[sel & fin][o], c=val[sel & fin][o], s=2, cmap='turbo', vmin=0, vmax=2.5, rasterized=True)
        ax.set_xlim(cxw - hw, cxw + hw); ax.set_ylim(cyw - hw, cyw + hw); ax.set_aspect('equal'); fig.colorbar(sc, ax=ax, shrink=0.8, label=lab)
        ax.set_title(lab, fontsize=10); ax.set_xlabel('x (mm)')
        fig.savefig(os.path.join(out, fname), dpi=80, bbox_inches='tight'); plt.close(fig)

    # layer histogram
    lc = np.maximum(np.load(os.path.join(SCRATCH, 'layers_control.npy')), 0)
    lb = np.maximum(np.load(os.path.join(SCRATCH, 'layers_finish_d1.npy')), 0)
    ll = np.maximum(np.load(os.path.join(SCRATCH, 'layers_finish_live_d1.npy')), 0)
    fig, ax = plt.subplots(figsize=(9, 5))
    bins = np.linspace(0, 2.6, 131)
    ax.hist(lc, bins=bins, histtype='step', color='#d62728', lw=1.3, label=f'finish alone (control): max {lc.max():.2f} mm')
    ax.hist(lb, bins=bins, histtype='step', color='#1f77b4', lw=1.3, label=f'finish after the `before` extra cuts: max {lb.max():.2f} mm')
    ax.hist(ll, bins=bins, histtype='step', color='#2ca02c', lw=1.3, ls='--', label=f'finish after the `live` extra cuts: max {ll.max():.2f} mm')
    ax.axvline(d, color='k', ls='--', lw=1, label=f'max depth d = {d} mm'); ax.axvline(d + ALLOW_MM, color='0.5', ls=':', lw=1, label='d + one cell')
    ax.set_yscale('log'); ax.set_xlabel('layer of one finish stamp (mm)'); ax.set_ylabel('finish stamps'); ax.legend(fontsize=8)
    ax.set_title('the layer that each finish stamp of op 45 removes (virtual cut)', fontsize=10)
    fig.savefig(os.path.join(out, 'points_layers.png'), dpi=90, bbox_inches='tight'); plt.close(fig)


def table(P):
    print(f"{'d':>5} {'var':>6} {'flag':>6} {'runs':>5} {'areas':>5} {'fed m':>6} {'totA':>6} {'totB':>6} {'totC':>6} {'Cfed':>5} {'Cmeet':>5} "
          f"{'exMax':>5} {'fnMax':>5} {'rim5':>5} {'rim10':>5} {'est':>5}")
    for k, both in P['by_depth'].items():
        for var, r in both.items():
            t = r['time_min']; v = r['virtual_cut']
            print(f"{r['d_mm']:5.2f} {var:>6} {r['flagged_points']:6d} {sum(r['runs_per_cut'].values()):5d} {r['areas']:5d} {r['fed_m']:6.2f} "
                  f"{t['total_A']:6.2f} {t['total_B']:6.2f} {t['total_C']:6.2f} {r['links_C_fed']:5d} {r['links_C_meet_stock_over_d']:5d} "
                  f"{v['extra_max_layer_mm']:5.2f} {v['finish_max_layer_mm']:5.2f} {r['rim_share_of_flagged']['5mm']:5.2f} "
                  f"{r['rim_share_of_flagged']['10mm']:5.2f} {P['estimate'][k]['est_total_min']:5.1f}")


# ---------------------------------------------------------------- check

def check(out):
    P = json.load(open(os.path.join(out, 'points.json'))); B = P['by_depth']; ds = sorted(B, key=float)
    a_bad = [(k, var, B[k][var]['virtual_cut']) for k in ds for var in ('before', 'live')
             if B[k][var]['virtual_cut']['extra_max_layer_mm'] > float(k) + ALLOW_MM or B[k][var]['virtual_cut']['finish_max_layer_mm'] > float(k) + ALLOW_MM]
    claims = [
        ('(a) For every max depth d and both variants, no extra-cut stamp and no finish stamp removes more than d + 0.2 mm', not a_bad),
        ('(b) The control finish (no extra cuts) removes more than 2.0 mm somewhere', P['control']['finish_max_layer_mm'] > 2.0),
        ('(c) At d = 1.0 more than 90 % of the areas of `before` need one extra cut',
         B['1.00']['before']['areas_by_highest_cut']['1'] > 0.9 * B['1.00']['before']['areas']),
        ('(d) The fed length of the `before` extra cuts falls as d rises', all(B[p]['before']['fed_m'] > B[q]['before']['fed_m'] for p, q in zip(ds, ds[1:]))),
        ('(e) At d = 2.0 the `before` extra cuts are under 1 m', B['2.00']['before']['fed_m'] < 1.0),
        ('(f) At every d, `live` has fewer flagged points than `before`', all(B[k]['live']['flagged_points'] < B[k]['before']['flagged_points'] for k in ds)),
        ('(g) The control finish has at most 5 stamps over the vendor depth (2.0 mm)',
         P['control']['finish_stamps_over']['2.00'] <= 5 and P['model']['vendor_depth_mm'] == 2.0),
        ('(h) For every max depth d and both variants, no extra-cut stamp and no finish stamp removes more than d',
         all(B[k][var]['virtual_cut'][f] == 0 for k in ds for var in ('before', 'live') for f in ('extra_stamps_over_d', 'finish_stamps_over_d'))),
        ('(i) Before its repair, `live` has extra-cut stamps over d only at d = 0.5 and d = 0.6, and no finish stamp over d at any d',
         [k for k in ds if B[k]['live']['repair']['unrepaired']['extra_stamps_over_d'] > 0] == ['0.50', '0.60']
         and all(B[k]['live']['repair']['unrepaired']['finish_stamps_over_d'] == 0 for k in ds)),
        ('(j) The repair of `live` ends in one round or less and adds under 20 mm of cut at every d',
         all(B[k]['live']['repair']['rounds'] <= 1 and B[k]['live']['repair']['fed_m_added'] < 0.020 for k in ds)),
        ('(k) At every d, the total time of `live` is under a third of the total time of `before` (link model C)',
         all(B[k]['live']['time_min']['total_C'] < B[k]['before']['time_min']['total_C'] / 3 for k in ds)),
        ('(l) At d = 1.0 more than 80 % of the `live` flagged points lie in the 5 mm rim band of the board',
         B['1.00']['live']['rim_share_of_flagged']['5mm'] > 0.8),
        ('(n) At d = 1.0 the big ball passed within 1 mm of more than 90 % of the `live` rim points, and at more than 90 % of '
         'those its tip stayed more than 1 mm over the R1 tip: a groove that the big ball does not enter',
         P['rim_probe']['big_ball_passed'] > 0.9 * P['rim_probe']['points']
         and P['rim_probe']['points_where_it_stays_over_1mm'] > 0.9 * P['rim_probe']['big_ball_passed']),
        ('(o) The `live` flag reads low: where the stock over the cutter surface D is over 1.0 mm, the median stamp layer is '
         'under half of D',
         P['live_soundness']['stamp_layer_over_D_where_thick']['p50'] < 0.5),
        ('(p) The `live` flag is not safe: of the points that only `before` flags at d = 1.0, more than a third have a product '
         'depth reading over 1.0 mm together with a width reading over 20 % of the diameter',
         P['live_soundness']['only_before_deep_and_wide'] > P['live_soundness']['only_before'] / 3),
        ('(m) At the vendor depth (2.0 mm) `live` flags one point and its total time is under 0.2 min',
         B['2.00']['live']['flagged_points'] == 1 and B['2.00']['live']['time_min']['total_C'] < 0.2),
    ]
    for text, ok in claims: print('PASS' if ok else 'FAIL', text)
    for k, var, v in a_bad: print('   rule broken at d', k, var, v)
    bad = [t for t, ok in claims if not ok]
    if bad: sys.exit(f'{len(bad)} claim(s) failed')
    print(f'{len(claims)} claims hold')
    return claims


if __name__ == '__main__':
    if sys.argv[1] == 'build': build(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == 'sound':                     # add the soundness record to an existing points.json (no full build)
        f = os.path.join(sys.argv[3], 'points.json'); P = json.load(open(f))
        P['live_soundness'] = live_soundness(sys.argv[2], np.load(os.path.join(SCRATCH, 'D_finish.npy')),
                                             np.maximum(np.load(os.path.join(SCRATCH, 'layers_control.npy')), 0))
        json.dump(P, open(f, 'w'), indent=1); print(json.dumps(P['live_soundness'], indent=1))
    elif sys.argv[1] == 'rim':                       # add the rim probe to an existing points.json (no full build)
        f = os.path.join(sys.argv[3], 'points.json'); P = json.load(open(f)); P['rim_probe'] = rim_probe(sys.argv[2])
        json.dump(P, open(f, 'w'), indent=1); print(json.dumps(P['rim_probe'], indent=1))
    else: check(sys.argv[2])
