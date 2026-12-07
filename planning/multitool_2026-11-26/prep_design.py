"""Finish preparation: the numbers behind the design (which places need preparation, for each limit).

  prep_design.py build <root> <out dir>   read the stock maps of the step 0 run, write <out dir>/design.json and region_<limit>.png (two decimals)
  prep_design.py check <out dir>          assert each claim of the design page against <out dir>/design.json
  prep_design.py page <out dir>           write <out dir>/index.html (the design for approval) from design.json

Input in <root> (the output of run_prep_proto.sh and prep_measure.py):
  final_removal_base.npy    per cell (0.2 mm): the layer that the unprepared R1 tier removes (stock before minus stock after)
  final_removal_prep_a.npy  the same with prep A
  measure.json              the measured times, lengths and lifts
  jobs/base.toml            the job (the tool of the finish)

"The layer" is a VERTICAL thickness: the stock top before the finish minus the stock top after it.

The estimates of the by-area form use only measured numbers of this job:
  fed length   = (area of the regions, grown by the tool radius) x levels / (territory area / fed length of the finish)
  cut time     = fed length x (finish time / finish fed length)
  hop time     = regions x (link time of prep A level 1 / its lifts): a lift to the safe plane, the slowest link there is
They are estimates. No by-area path exists yet.
"""
import json, os, sys, tomllib
import numpy as np

CELL_MM = 0.2                                   # deviations.json of the run: cell 0.2
LIMITS_MM = (0.5, 0.6, 0.8, 1.0, 1.25, 1.5, 2.0)
R1_TIER, LEVEL_1 = '45', '46'


def tool_radius_mm(root):
    job = tomllib.load(open(os.path.join(root, 'jobs', 'base.toml'), 'rb'))
    tp = next(t for s in job['setups'] for t in s['toolpaths'] if str(t['id']) == R1_TIER)
    return next(t for t in job['tools'] if t['id'] == tp['tool_id'])['diameter'] / 2.0


def build(root, out):
    from scipy import ndimage as ndi
    import matplotlib
    matplotlib.use('Agg')
    import matplotlib.pyplot as plt
    os.makedirs(out, exist_ok=True)
    m = json.load(open(os.path.join(root, 'measure.json')))
    base = np.load(os.path.join(root, 'final_removal_base.npy')); prep = np.load(os.path.join(root, 'final_removal_prep_a.npy'))
    terr = np.isfinite(base) & np.isfinite(prep); n = int(terr.sum()); t = np.where(terr, base, 0.0)
    radius = tool_radius_mm(root); grow_cells = int(round(radius / CELL_MM))
    a = m['variants']['prep_a']; fin = a['product'][R1_TIER]; fin_fed_m = a['tail'][R1_TIER]['fed_m']
    territory_mm2 = n * CELL_MM ** 2
    stepover_mm = territory_mm2 / (fin_fed_m * 1000.0)                 # effective: area per length of the finish
    min_per_m = fin['runtime_min'] / fin_fed_m
    l1 = a['ops'][LEVEL_1]; hop_s = l1['time_link_min'] * 60.0 / a['tail'][LEVEL_1]['rapid_lifts']
    vendor_depth = next(r['bound_mm'] for r in fin['vendor_depth_rows'] if r['group'] == 'body')

    rr, cc = np.nonzero(terr); r0, r1, c0, c1 = rr.min(), rr.max() + 1, cc.min(), cc.max() + 1
    rows = []
    for lim in LIMITS_MM:
        mask = t > lim
        grown = ndi.binary_dilation(mask, iterations=grow_cells) & terr
        lab, k = ndi.label(grown)
        idx = np.arange(1, k + 1)
        peak = ndi.maximum(t, lab, index=idx) if k else np.zeros(0)
        area = ndi.sum(grown, lab, index=idx) * CELL_MM ** 2 if k else np.zeros(0)
        levels = np.maximum(np.ceil(peak / lim) - 1, 1)                # passes above the final finish, step = limit
        fed_m = float((area * levels).sum() / stepover_mm / 1000.0)
        row = {'limit_mm': lim, 'thick_cells': int(mask.sum()), 'thick_mm2': float(mask.sum() * CELL_MM ** 2),
               'thick_share_pct': 100.0 * mask.sum() / n, 'regions': int(k), 'region_mm2': float(area.sum()),
               'region_share_pct': 100.0 * float(area.sum()) / territory_mm2,
               'regions_1_level': int((levels == 1).sum()), 'regions_2_levels': int((levels == 2).sum()), 'regions_3_or_more': int((levels >= 3).sum()),
               'median_region_mm2': float(np.median(area)) if k else 0.0, 'largest_region_mm2': float(area.max()) if k else 0.0,
               'est_fed_m': fed_m, 'est_cut_min': fed_m * min_per_m, 'est_hop_min': k * hop_s / 60.0}
        row['est_total_min'] = row['est_cut_min'] + row['est_hop_min']
        rows.append(row)

        fig, ax = plt.subplots(figsize=(9, 9.6))
        ext = (c0 * CELL_MM, c1 * CELL_MM, r0 * CELL_MM, r1 * CELL_MM)
        ax.imshow(np.where(terr, 0.93, 1.0)[r0:r1, c0:c1], origin='lower', cmap='gray', vmin=0, vmax=1, extent=ext, interpolation='nearest')
        show = np.where(grown, np.where(mask, t, 0.0), np.nan)[r0:r1, c0:c1]
        im = ax.imshow(show, origin='lower', cmap='turbo', vmin=0, vmax=2.5, extent=ext, interpolation='nearest')
        ax.set_title(f"layer over {lim} mm: {row['regions']} regions, {row['region_mm2']:.0f} mm2 ({row['region_share_pct']:.2f} % of the R1 territory)\n"
                     f"dark blue = the region margin (one tool radius); grey = R1 territory with a thinner layer", fontsize=10)
        ax.set_xlabel('x (mm)'); ax.set_ylabel('y (mm)'); ax.set_aspect('equal')
        fig.colorbar(im, ax=ax, shrink=0.6, label='layer that the unprepared R1 tier removes (mm)')
        fig.savefig(os.path.join(out, f'region_{lim:.2f}.png'), dpi=95, bbox_inches='tight'); plt.close(fig)

    b, p = base[terr], prep[terr]
    design = {
        'source': 'step 0 run, CLI b1eaf66a6, review job nz_wanaka_21_front_planner_review.toml, setup "3 Front"',
        'cell_mm': CELL_MM, 'territory_mm2': territory_mm2, 'tool_radius_mm': radius, 'vendor_depth_mm': vendor_depth,
        'finish': {'runtime_min': fin['runtime_min'], 'fed_m': fin_fed_m, 'effective_stepover_mm': stepover_mm,
                   'volume_cm3_unprepared': float(b.sum() * CELL_MM ** 2 / 1000.0), 'volume_cm3_after_prep_a': float(p.sum() * CELL_MM ** 2 / 1000.0),
                   'median_layer_mm_unprepared': float(np.median(b)), 'median_layer_mm_after_prep_a': float(np.median(p)),
                   'max_layer_mm_unprepared': float(b.max()), 'max_layer_mm_after_prep_a': float(p.max()),
                   'depth_row_mm': next(r['value_mm'] for r in fin['vendor_depth_rows'] if r['group'] == 'body')},
        'prep_a': {'levels': [{'op': tp, 'leave_mm': lv, 'runtime_min': a['product'][tp]['runtime_min'], 'fed_m': a['tail'][tp]['fed_m'],
                               'rapid_m': a['tail'][tp]['rapid_m'], 'lifts': a['tail'][tp]['rapid_lifts'], 'patches': a['ops'][tp]['patches']}
                              for tp, lv in (('46', 1.5), ('47', 1.0), ('48', 0.5))],
                   'volume_cm3': float((b - p).sum() * CELL_MM ** 2 / 1000.0), 'cells_changed_share_pct': 100.0 * float(((b - p) > 0.05).mean())},
        'hop_s_measured': hop_s, 'limits': rows,
    }
    json.dump(design, open(os.path.join(out, 'design.json'), 'w'), indent=1)
    print('wrote', os.path.join(out, 'design.json'))
    for r in rows:
        print(f"limit {r['limit_mm']:4}: thick {r['thick_share_pct']:5.2f} %  regions {r['regions']:4d}  area {r['region_mm2']:7.0f} mm2  "
              f"levels 1/2/3+ {r['regions_1_level']}/{r['regions_2_levels']}/{r['regions_3_or_more']}  est {r['est_fed_m']:5.1f} m, "
              f"{r['est_cut_min']:.1f} + {r['est_hop_min']:.1f} = {r['est_total_min']:.1f} min")


def check(out):
    d = json.load(open(os.path.join(out, 'design.json'))); f = d['finish']; pa = d['prep_a']
    by = {r['limit_mm']: r for r in d['limits']}; lv = {x['leave_mm']: x for x in pa['levels']}
    prep_a_min = sum(x['runtime_min'] for x in pa['levels'])
    claims = [
        ('The three levels of prep A remove less than 15 % of the volume that the unprepared finish removes', pa['volume_cm3'] < 0.15 * f['volume_cm3_unprepared']),
        ('The levels of prep A change less than 10 % of the cells of the R1 territory', pa['cells_changed_share_pct'] < 10.0),
        ('The leave-0.5 level feeds more than 85 % of the length of the finish', lv[0.5]['fed_m'] > 0.85 * f['fed_m']),
        ('The median layer of the final finish is the same with and without prep A (to 1 micron)', abs(f['median_layer_mm_unprepared'] - f['median_layer_mm_after_prep_a']) < 0.001),
        ('Prep A lowers the thickest layer from more than 2 mm to 0.5 mm', f['max_layer_mm_unprepared'] > 2.0 and f['max_layer_mm_after_prep_a'] <= 0.501),
        ('The depth row of the finish (contact height) is above the thickest layer that the unprepared finish removes', f['depth_row_mm'] > f['max_layer_mm_unprepared']),
        ('The layer is over 0.5 mm on less than 10 % of the territory, and over 1.0 mm on less than 1 %', by[0.5]['thick_share_pct'] < 10.0 and by[1.0]['thick_share_pct'] < 1.0),
        ('The layer is over the vendor depth (2.0 mm) on less than 10 mm2', d['vendor_depth_mm'] == 2.0 and by[2.0]['thick_mm2'] < 10.0),
        ('At the limit 1.0 mm more than 95 % of the regions need one level', by[1.0]['regions_1_level'] > 0.95 * by[1.0]['regions']),
        ('At the limit of prep A (0.5 mm) the estimate of the by-area form is under 40 % of the time of prep A', by[0.5]['est_total_min'] < 0.40 * prep_a_min),
        ('From the limit 0.8 mm up the estimate is under 10 % of the time of prep A', all(r['est_total_min'] < 0.10 * prep_a_min for r in d['limits'] if r['limit_mm'] >= 0.8)),
        ('The estimate falls as the limit rises', all(x['est_total_min'] >= y['est_total_min'] for x, y in zip(d['limits'], d['limits'][1:]))),
    ]
    for text, ok in claims: print('PASS' if ok else 'FAIL', text)
    bad = [text for text, ok in claims if not ok]
    if bad: sys.exit(f'{len(bad)} claim(s) failed')
    print(f'{len(claims)} claims hold')
    return claims


def points_fill(out):
    """The phase 0b numbers (prep_points.py) for the page: the table and the claims that prep_points.check asserts."""
    import html, prep_points
    P = json.load(open(os.path.join(out, 'points.json'))); B = P['by_depth']; claims = prep_points.check(out)
    rows = []
    for k in sorted(B, key=float):
        b, l, e = B[k]['before'], B[k]['live'], P['estimate'][k]
        vc = l['virtual_cut']
        rows.append(f"<tr><td class=n>{float(k):.2f}</td><td class=n>{b['flagged_points']}</td><td class=n>{l['flagged_points']}</td>"
                    f"<td class=n>{b['areas']}</td><td class=n>{l['areas']}</td><td class=n>{b['fed_m']:.2f}</td><td class=n>{l['fed_m']:.2f}</td>"
                    f"<td class='n est'>{e['est_total_min']:.1f}</td><td class=n>{b['time_min']['total_C']:.1f}</td><td class=n><b>{l['time_min']['total_C']:.2f}</b></td>"
                    f"<td class=n>{vc['extra_max_layer_mm']:.2f}</td><td class=n>{vc['finish_max_layer_mm']:.2f}</td></tr>")
    c, l1 = P['control'], B['1.00']['live']; snd = P['live_soundness']
    return {
        '@@P0B_TABLE@@': ''.join(rows),
        '@@P0B_CLAIMS@@': ''.join(f'<li>{html.escape(t)}</li>' for t, _ in claims),
        '@@P0B_CONTROL_MAX@@': f"{c['finish_max_layer_mm']:.2f}",
        '@@P0B_OVER_1@@': str(c['finish_stamps_over']['1.00']), '@@P0B_OVER_2@@': str(c['finish_stamps_over']['2.00']),
        '@@P0B_D_MAX@@': f"{P['D']['max']:.2f}",
        '@@P0B_RIM_LIVE@@': f"{100 * l1['rim_share_of_flagged']['5mm']:.0f}",
        '@@P0B_RIM_BEFORE@@': f"{100 * B['1.00']['before']['rim_share_of_flagged']['5mm']:.0f}",
        '@@P0B_RIM_N@@': str(P['rim_probe']['points']), '@@P0B_RIM_STAY@@': f"{P['rim_probe']['tip_stays_over_r1_tip_mm']['p50']:.1f}",
        '@@SND_RATIO@@': f"{snd['stamp_layer_over_D_where_thick']['p50']:.2f}", '@@SND_ONLY@@': str(snd['only_before']),
        '@@SND_DEEP@@': str(snd['only_before_deep_and_wide']), '@@SND_AP50@@': f"{snd['only_before_contact_mm']['p50']:.2f}",
        '@@SND_AE50@@': f"{snd['only_before_width']['p50']:.2f}", '@@SND_VENDOR@@': str(snd['finish_deep_and_wide_over_vendor']),
        '@@P0B_LIFT_BEFORE@@': f"{B['1.00']['before']['in_area_link_extra_lift_max_mm']:.2f}",
        '@@P0B_LIFT_05@@': f"{B['0.50']['before']['in_area_link_extra_lift_max_mm']:.2f}",
    }


def page(out):
    import html
    d = json.load(open(os.path.join(out, 'design.json'))); claims = check(out)
    here = os.path.dirname(os.path.abspath(__file__))
    text = open(os.path.join(here, 'prep_design_page.html')).read()
    lv = {x['leave_mm']: x for x in d['prep_a']['levels']}; f = d['finish']
    fill = {
        '@@DATA@@': json.dumps(d),
        '@@CLAIMS@@': ''.join(f'<li>{html.escape(t)}</li>' for t, _ in claims),
        '@@PREP_A_MIN@@': f"{sum(x['runtime_min'] for x in d['prep_a']['levels']):.1f}",
        '@@PREP_A_LIFTS@@': str(sum(x['lifts'] for x in d['prep_a']['levels'])),
        '@@PREP_A_VOL@@': f"{d['prep_a']['volume_cm3']:.2f}", '@@PREP_A_CELLS@@': f"{d['prep_a']['cells_changed_share_pct']:.0f}",
        '@@FIN_VOL@@': f"{f['volume_cm3_unprepared']:.2f}", '@@FIN_MIN@@': f"{f['runtime_min']:.1f}", '@@FIN_FED@@': f"{f['fed_m']:.0f}",
        '@@L3_FED@@': f"{lv[0.5]['fed_m']:.0f}", '@@MAX_LAYER@@': f"{f['max_layer_mm_unprepared']:.2f}", '@@DEPTH_ROW@@': f"{f['depth_row_mm']:.2f}",
        '@@MEDIAN_LAYER@@': f"{f['median_layer_mm_unprepared']:.3f}", '@@VENDOR@@': f"{d['vendor_depth_mm']:.1f}",
        '@@TERR@@': f"{d['territory_mm2'] / 100:.0f}",
    }
    fill.update(points_fill(out))
    for k, v in fill.items():
        assert k in text, k
        text = text.replace(k, v)
    assert '@@' not in text, text[text.index('@@'):][:40]
    open(os.path.join(out, 'index.html'), 'w').write(text)
    print('wrote', os.path.join(out, 'index.html'))


if __name__ == '__main__':
    if sys.argv[1] == 'build': build(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == 'page': page(sys.argv[2])
    else: check(sys.argv[2])
