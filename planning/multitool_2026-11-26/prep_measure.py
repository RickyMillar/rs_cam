"""Finish preparation, step 0: measure the five acceptance tests of ROADMAP section 5.

Input, per variant name N (base, prep_a, prep_b):
  <root>/samples/N.npz           the cut samples (sim_samples.py) of the big ball, the prep levels and the R1 tier
  <root>/variants/N/             the `variants` run of N.toml (summary.json, deviations, cut files)
  <root>/variants/N_pre/         the `variants` run of N_pre.toml (the stock that the R1 tier meets)

Output: <root>/measure.json and the pictures <root>/fig_*.png.

Use: prep_measure.py <root>
"""
import json, os, sys, glob
import numpy as np

R1_TIER, BIG_BALL = 45, 44
LEVELS = {46: 1.5, 47: 1.0, 48: 0.5}            # make_prep_proto.py
ALL_OPS = (BIG_BALL, 46, 47, 48, 49, R1_TIER)    # op 49 exists in prep_c and prep_d (op 46 is their probe)
SKIN_MM = 0.5                                    # the leave of the last level
LEVEL_STEP_MM = 0.5
VARIANTS = ('base', 'prep_a', 'prep_b', 'prep_c', 'prep_d')
GRID_MM = 0.4                                    # the planner's cell; the patch count uses it


def runs(mask):
    """Number of runs of consecutive True values."""
    m = np.asarray(mask, bool)
    return int(m[0]) + int(np.count_nonzero(m[1:] & ~m[:-1])) if m.size else 0


def op_metrics(s, tp):
    m = s['tp'] == tp
    if not m.any():
        return None
    names = list(s['intents'])
    intent = s['intent'][m]; cut = s['cutting'][m]; ap = s['ap'][m]; ae = s['ae'][m]; dt = s['dt'][m]
    x, y, z = s['x'][m], s['y'][m], s['z'][m]
    seg = np.r_[0.0, np.hypot(np.hypot(np.diff(x), np.diff(y)), np.diff(z))]
    is_ = lambda n: intent == names.index(n) if n in names else np.zeros(intent.shape, bool)
    fin, link, retract = is_('finishing_cut'), is_('linking'), is_('retract')
    # `cutting` marks a fed move. A sample removes material when its axial depth is above zero.
    c = cut & np.isfinite(ap) & (ap > 0)
    deep = c & (ap > 1.0)
    out = {
        'samples': int(m.sum()), 'cutting_samples': int(c.sum()),
        'time_min': float(np.nansum(dt)) / 60,                 # at the feeds of the samples, no acceleration
        'time_cut_min': float(np.nansum(dt[fin])) / 60,
        'time_link_min': float(np.nansum(dt[link | retract | is_('entry_plunge') | is_('entry_approach') | is_('lead_in') | is_('lead_out') | is_('entry_ramp')])) / 60,
        'time_fed_in_air_min': float(np.nansum(dt[fin & ~c])) / 60,
        'retract_runs': runs(retract), 'link_runs': runs(link), 'fed_runs': runs(fin),
        'fed_m': float(seg[fin].sum()) / 1000,
        'ap_max_mm': float(np.nanmax(ap[c])) if c.any() else 0.0,
        'ap_p50_mm': float(np.nanpercentile(ap[c], 50)) if c.any() else 0.0,
        'ap_p99_mm': float(np.nanpercentile(ap[c], 99)) if c.any() else 0.0,
        'deeper_than_1mm_samples': int(deep.sum()), 'deeper_than_1mm_m': float(seg[deep].sum()) / 1000,
        'deeper_than_2mm_samples': int((c & (ap > 2.0)).sum()),
        'deeper_than_skin_plus_step_samples': int((c & (ap > SKIN_MM + LEVEL_STEP_MM)).sum()),
        'ae_max': float(np.nanmax(ae[c])) if c.any() else 0.0,
        'ae_p99': float(np.nanpercentile(ae[c], 99)) if c.any() else 0.0,
        'ae_over_0p9_samples': int((c & (ae > 0.9)).sum()),
    }
    if c.any():
        i = int(np.nanargmax(np.where(c, ap, -1)))
        out['worst'] = {'ap_mm': float(ap[i]), 'ae_fraction': float(ae[i]), 'x': float(x[i]), 'y': float(y[i]), 'z': float(z[i])}
        # patches: connected groups of cut cells on the planner grid
        from scipy import ndimage as ndi
        gx = np.floor((x[c] - x.min()) / GRID_MM).astype(int); gy = np.floor((y[c] - y.min()) / GRID_MM).astype(int)
        g = np.zeros((gy.max() + 1, gx.max() + 1), bool); g[gy, gx] = True
        g = ndi.binary_dilation(g, iterations=2)                       # one tool radius (1 mm) joins the rings of one patch
        out['patches'] = int(ndi.label(g)[1]); out['cut_area_cm2'] = float(g.sum()) * GRID_MM ** 2 / 100
    return out


def summary_row(summary, tp):
    """The product's own answer for one op: its time (the 500/500/270 kinematics of the job file)
    and the vendor depth rows (`vendor_axial`) of the cut groups that hold samples."""
    for row in summary.get('per_toolpath', []):
        if row.get('id') == tp:
            rows = [{'group': r['subject'].get('group'), 'value_mm': r['check'].get('value'), 'bound_mm': r['check'].get('bound'),
                     'state': r['check']['state']['state'], 'face': r.get('face')}
                    for r in row.get('limit_rows', []) if r['check']['limit'] == 'vendor_axial' and r['check'].get('value') is not None]
            return {'runtime_min': row.get('runtime_s', float('nan')) / 60, 'move_count': row.get('move_count'),
                    'collision_count': row.get('collision_count'), 'vendor_depth_rows': rows,
                    'emitted_feeds_warning': row.get('emitted_feeds_warning')}
    return None


def to_grid(j, top, x, y, z):
    """Map sample positions (the setup frame) to cells of the deviation grid (the stock frame).

    The two frames can differ by a mirror in x or in y (a flipped setup). The mirror is found, not
    typed: the right one puts the tip of a cutting sample on the stock top (the smallest median
    distance of the four candidates). Returns (row, col, inside, mirror_x, mirror_y, median distance)."""
    ox, oy = j['origin_xy']; cx, ry = j['col_step_xy'][0], j['row_step_xy'][1]
    rows, cols = top.shape
    x_lo, x_hi = sorted((ox, ox + (cols - 1) * cx)); y_lo, y_hi = sorted((oy, oy + (rows - 1) * ry))
    best = None
    for fx in (False, True):
        for fy in (False, True):
            xx = x_lo + x_hi - x if fx else x; yy = y_lo + y_hi - y if fy else y
            ci = np.round((xx - ox) / cx).astype(int); ri = np.round((yy - oy) / ry).astype(int)
            ok = (ci >= 0) & (ci < cols) & (ri >= 0) & (ri < rows)
            pick = np.flatnonzero(ok)[::37]
            err = float(np.nanmedian(np.abs(top[ri[pick], ci[pick]] - z[pick]))) if pick.size else float('inf')
            if best is None or err < best[5]:
                best = (ri, ci, ok, fx, fy, err)
    return best


def load_dev(run):
    j = json.load(open(os.path.join(run, 'deviations.json'))); r, c = j['rows'], j['cols']
    a = np.fromfile(os.path.join(run, 'deviations.bin'), '<f4')
    return j, a[r * c:].reshape(r, c)


def main(root):
    import quality
    res = {'skin_mm': SKIN_MM, 'level_step_mm': LEVEL_STEP_MM, 'variants': {}}
    S = {}
    for v in VARIANTS:
        p = os.path.join(root, 'samples', v + '.npz')
        run = os.path.join(root, 'variants', v)
        if not os.path.exists(p) and not os.path.isdir(run):
            continue
        res['variants'][v] = {}
        if os.path.exists(p):
            S[v] = np.load(p)
            ops = {str(tp): op_metrics(S[v], tp) for tp in ALL_OPS}
            res['variants'][v]['ops'] = {k: o for k, o in ops.items() if o}
        sp = glob.glob(os.path.join(run, '**', 'summary.json'), recursive=True)
        if sp:
            sm = json.load(open(sp[0]))
            res['variants'][v]['summary_path'] = sp[0]
            for key in ('collisions', 'collision_count', 'rapid_collision_count', 'holder_collision_count'):
                if key in sm: res['variants'][v][key] = sm[key]
            res['variants'][v]['product'] = {str(tp): r for tp in ALL_OPS if (r := summary_row(sm, tp))}
            res['variants'][v]['front_runtime_min'] = sum(r.get('runtime_s', 0) for r in sm['per_toolpath']) / 60
            res['variants'][v]['ops_not_generated'] = [w['toolpath_id'] for w in sm.get('awaiting_prior_stock', [])]
            # the tail rows of `variants` (variants.json beside the real folder of the run): lifts and lengths per op
            vj = os.path.join(os.path.dirname(os.path.realpath(run)), 'variants.json')
            if os.path.exists(vj):
                for row in json.load(open(vj))['variants']:
                    if row['name'] == v:
                        res['variants'][v]['tail'] = {str(t['id']): {'fed_m': t['cutting_distance_mm'] / 1000, 'rapid_m': t['rapid_distance_mm'] / 1000,
                                                                    'retract_moves': t['retract_moves'], 'rapid_lifts': t['rapid_lifts'], 'move_count': t['move_count']}
                                                      for t in row['tail']}
        if os.path.exists(os.path.join(run, 'deviations.bin')):
            q, _, _ = quality.score(run); res['variants'][v]['quality'] = q
    # thickness the R1 tier meets: the stock of the _pre run over the R1-reachable surface, on the R1 territory.
    # The R1 territory: the cells within one tool radius (1 mm) of a cutting sample of the base R1 tier.
    terr = None
    for v in VARIANTS:
        run = os.path.join(root, 'variants', v + '_pre')
        if not os.path.exists(os.path.join(run, 'deviations.bin')) or 'base' not in S:
            continue
        j, top = load_dev(run); target, r1, mask, slope = quality.reference(j, top)
        if terr is None:
            from scipy import ndimage as ndi
            s = S['base']; m = (s['tp'] == R1_TIER) & s['cutting'] & (s['ap'] > 0)
            _, final_top = load_dev(os.path.join(root, 'variants', 'base'))     # the finished stock: the tip of a cut sample is on it
            ri, ci, ok, fx, fy, err = to_grid(j, final_top, s['x'][m], s['y'][m], s['z'][m])
            terr = np.zeros(top.shape, bool); terr[ri[ok], ci[ok]] = True
            terr = ndi.binary_dilation(terr, iterations=int(round(1.0 / j['cell_mm']))) & mask
            res['r1_territory_cm2'] = float(terr.sum()) * j['cell_mm'] ** 2 / 100
            res['sample_to_grid'] = {'mirror_x': fx, 'mirror_y': fy, 'median_tip_to_stock_mm': err, 'inside_share': float(ok.mean())}
        th = np.where(terr & ~np.isnan(top), top - r1, np.nan)
        np.save(os.path.join(root, f'thickness_{v}.npy'), th.astype(np.float32))
        t = th[np.isfinite(th)]
        res['variants'].setdefault(v, {})['thickness_before_r1'] = {
            'cells': int(t.size), 'p50': float(np.percentile(t, 50)), 'p99': float(np.percentile(t, 99)), 'max': float(t.max()),
            **{f'share_over_{b}': float((t > b).mean()) for b in (0.5, 0.75, 1.0, 1.5, 2.0)},
            **{f'cells_over_{b}': int((t > b).sum()) for b in (1.0, 2.0)}}
    # The layer that the R1 tier removes: the stock before it (the _pre run) minus the stock after it,
    # per cell of the R1 territory. This is a direct read of the two stock maps; no engagement model.
    if terr is not None:
        _, base_fin = load_dev(os.path.join(root, 'variants', 'base'))
        for v in VARIANTS:
            a, b = os.path.join(root, 'variants', v + '_pre'), os.path.join(root, 'variants', v)
            if not (os.path.exists(os.path.join(a, 'deviations.bin')) and os.path.exists(os.path.join(b, 'deviations.bin'))):
                continue
            _, pre = load_dev(a); _, fin = load_dev(b)
            d = np.where(terr, pre - fin, np.nan)
            np.save(os.path.join(root, f'final_removal_{v}.npy'), d.astype(np.float32))
            t = d[np.isfinite(d)]
            e = (fin - base_fin)[np.isfinite(fin - base_fin)]
            res['variants'].setdefault(v, {})['layer_removed_by_r1'] = {
                'p50': float(np.percentile(t, 50)), 'p99': float(np.percentile(t, 99)), 'max': float(t.max()),
                **{f'cells_over_{b_}': int((t > b_).sum()) for b_ in (0.6, 1.0, 1.5, 2.0)},
                'share_over_0.6': float((t > 0.6).mean()),
                'final_stock_cells_lower_than_unprepared': int((e < -0.05).sum()),
                'final_stock_cells_higher_than_unprepared': int((e > 0.05).sum())}
    json.dump(res, open(os.path.join(root, 'measure.json'), 'w'), indent=1)
    return res, S


if __name__ == '__main__':
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    res, _ = main(sys.argv[1])
    for v, d in res['variants'].items():
        print(f'== {v}')
        for tp, o in d.get('ops', {}).items():
            print(f"  op {tp}: {o['time_min']:6.1f} min (cut {o['time_cut_min']:.1f}, link {o['time_link_min']:.1f}, fed in air {o['time_fed_in_air_min']:.1f}) "
                  f"retracts {o['retract_runs']} links {o['link_runs']} fed runs {o['fed_runs']} patches {o.get('patches')} | "
                  f"ap max {o['ap_max_mm']:.2f} p99 {o['ap_p99_mm']:.2f} >1mm {o['deeper_than_1mm_samples']} ({o['deeper_than_1mm_m']:.2f} m) >2mm {o['deeper_than_2mm_samples']} | "
                  f"ae max {o['ae_max']:.2f} p99 {o['ae_p99']:.2f}")
        for tp, r in d.get('product', {}).items():
            print(f"  product op {tp}: {r['runtime_min']:.1f} min, vendor depth rows {[(x['group'], round(x['value_mm'], 2), x['state']) for x in r['vendor_depth_rows']]}")
        if 'front_runtime_min' in d: print(f"  front setup {d['front_runtime_min']:.1f} min, collisions {d.get('collision_count')}, rapid collisions {d.get('rapid_collision_count')}")
        if 'layer_removed_by_r1' in d: print('  layer the R1 tier removes:', d['layer_removed_by_r1'])
        if 'thickness_before_r1' in d: print('  thickness before R1:', d['thickness_before_r1'])
        if 'quality' in d: print('  quality:', {k: round(x, 3) for k, x in d['quality'].items() if k.startswith(('over_r1', 'p', 'max', 'gouge'))})
