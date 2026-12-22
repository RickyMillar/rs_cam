#!/usr/bin/env python3
"""Write r3_data.js: the real numbers of rivmap100 for the charts of r3.html.
Sources: data/*.json (engine replies) and reference/sim_current_*.png (bars and cells that no reply holds).
Run it with --check to compare r3_data.js with the sources."""
import json, os, sys
from PIL import Image
HERE = os.path.dirname(os.path.abspath(__file__)); D = os.path.join(HERE, 'data'); R = os.path.join(HERE, 'reference')
load = lambda n: json.load(open(os.path.join(D, n + '.json')))
rd = lambda v, n=4: v if v is None or isinstance(v, (str, bool, list, dict)) else round(v, n)
IDS = [7, 1, 2, 3]; GROUPS = ['body', 'entry', 'cleanup', 'link', 'drill']
LIMIT = {'chip_max': 'chip', 'spindle_power': 'power', 'tool_deflection': 'defl', 'force_budget': 'depth', 'rubbing_floor': 'rub', 'vendor_axial': 'vend'}

# ---------- what a picture holds and no reply holds ----------
def lum(p): return (p[0] + p[1] + p[2]) / 3
def bars(im, y0, y1):
    """26 columns of 11 px from x = 1625; the height of a bar is its share of the highest bar."""
    out = []
    for k in range(26):
        x = 1628 if k == 0 else 1897 + 5 if k == 25 else 1633 + 11 * (k - 1) + 5
        x = min(x, 1902); top = y1
        for y in range(y0, y1):
            p = im.getpixel((x, y))
            if lum(p) > 78: top = y; break
        out.append(y1 - top)
    m = max(out) or 1
    return [round(v / m, 3) for v in out]
def cells(im, x0, ybase, cw, ch, rows, cols, holes):
    """Brightness of each cell; a cell under a label or a mark takes the mean of its row neighbours."""
    g = []
    for j in range(rows):
        row = []
        for i in range(cols):
            cx, cy = x0 + (i + .5) * cw, ybase - (j + .5) * ch
            if any(a <= cx <= c and b <= cy <= d for a, b, c, d in holes): row.append(None); continue
            v = sorted(lum(im.getpixel((int(cx + dx), int(cy + dy)))) for dx in (-1, 0, 1) for dy in (-1, 0, 1))[4]
            row.append(max(0, min(1, (v - 42) / (184 - 42))))
        for i, v in enumerate(row):
            if v is None:
                a = next((row[k] for k in range(i, -1, -1) if row[k] is not None), None); b = next((row[k] for k in range(i, cols) if row[k] is not None), None)
                q = [w for w in (a, b) if w is not None]; g.append(round(sum(q) / len(q), 2) if q else 0)
            else: g.append(round(v, 2) if v > .06 else 0)
    return g
PICS = {
  2: dict(f='sim_current_3d_rough.png', y=[(355, 392), (461, 498), (568, 605), (674, 711)], h=dict(x0=1664.2, ybase=1020.2, cw=4.96, ch=4.4, rows=8, cols=47, holes=[(1672, 978, 1705, 994), (1685, 1002, 1788, 1018), (1704, 979, 1718, 993), (1732, 980, 1744, 992), (1890, 980, 1905, 1010)]), dy=0.2594, dx=2.132, ymax=7, depth='Depth 0.050 to 2.00 mm, peak 2.00 mm', width='Width 2 to 97 % of D, peak 97 %', note='degraded at 0.20 mm cells'),
  3: dict(f='sim_current_scallop.png', y=[(355, 392), (461, 498), (568, 605), (674, 711)], h=dict(x0=1655.6, ybase=1022, cw=4.96, ch=4.3, rows=22, cols=48, holes=[(1802, 971, 1896, 988), (1683, 1012, 1696, 1023), (1892, 994, 1903, 1006)]), dy=0.2, dx=2.055, ymax=5.6, depth='Depth 0.057 to 4.27 mm, peak 4.27 mm', width='Width 1 to 125 % of D, peak 125 %', note='not calculated'),
  4: dict(f='sim_current_project_curve.png', y=[(355, 392), (478, 515), (585, 622), (691, 728)], h=dict(x0=1664.2, ybase=952.2, cw=4.96, ch=4.65, rows=8, cols=12, holes=[]), dy=0.4412, dx=2.132, ymax=11.4, depth='Depth 0.18 to 3.57 mm, peak 3.57 mm', width='Width 0 to 23 % of D, peak 23 %', note=None)}
MIN = {2: [.006, 0, .22, .26], 3: [.005, 0, .26, .28], 4: [.005, 0, 1.41, .54]}  # the left end of each axis, read in the picture
# the force budget lines, read by eye in the pictures: [width % of D, depth mm]
CONT = {2: {100: [[27.1, 7], [27.1, 5.83], [32.5, 5.28], [37.7, 5], [44.5, 4.73], [54, 4.49], [63.5, 4.39], [100, 4.34]], 75: [[17.2, 7], [17.2, 4.52], [23.9, 3.96], [32.5, 3.58], [41, 3.4], [55, 3.23], [100, 3.18]], 50: [[8.9, 7], [8.9, 3.25], [12.7, 2.9], [21.3, 2.52], [32.5, 2.28], [46, 2.11], [100, 2.05]], 25: [[2.7, 7], [2.7, 1.72], [6.7, 1.43], [12.7, 1.25], [25.6, 1.12], [54, 1.01], [100, .99]]},
  3: {50: [[62.5, 5.6], [65.6, 4.74], [68.9, 3.86], [69.9, 3.71], [74.7, 3.63], [84.7, 3.54], [100, 3.47]], 25: [[17.6, 5.6], [18.8, 4.7], [20.5, 3.3], [22.5, 1.9], [23.2, 1.75], [31.6, 1.67], [51.5, 1.6], [100, 1.55]]},
  4: {100: [[53.4, 11.4], [58.3, 10.55], [61.7, 9.85], [63.9, 9.75], [100, 9.73]], 75: [[30.5, 11.4], [34.7, 10.2], [40.2, 8.65], [46.3, 7.38], [49.7, 7.3], [100, 7.3]], 50: [[13.4, 11.4], [14.9, 10.45], [17.5, 8.9], [22.2, 6.75], [27.3, 5.5], [30.8, 4.9], [100, 4.85]], 25: [[2.8, 11.4], [5, 7.3], [6.7, 5.4], [9.3, 3.9], [12.7, 2.96], [14.9, 2.58], [17, 2.4], [100, 2.4]]}}

def build():
    out = {}; rep = load('get_tool_load_report'); cut = load('get_cut_trace'); lst = {t['id']: t for t in load('list_toolpaths')}; dia = {p['toolpath_id']: p for p in load('get_diagnostics')['per_toolpath']}
    emit = {f['toolpath_id']: f for f in rep['emitted_feeds']}; lr = {o['toolpath_id']: o['rows'] for o in rep['limit_rows']}; pt = {p['toolpath_id']: p for p in rep['load_report']['per_toolpath']}; sm = {t['toolpath_id']: t for t in cut['toolpath_summaries']}
    starts, n0 = {}, 0
    for i in IDS: starts[i] = n0; n0 += pt[i]['cut_force']['population']['offered']
    for i, tid in enumerate(IDS):
        b = i + 1; e = load(f'get_safe_envelope_{i}')['envelope']; r = load(f'get_suggest_rationale_{i}'); ba = r['basis']; rp = ba['rpm']; P = pt[tid]; F = emit[tid]['feeds']
        load_rows = {}
        for q in lr[tid]:
            c = q['check']; g = q['subject'].get('group'); k = LIMIT.get(c['limit'])
            if k is None and c['limit'].startswith('gantry'): k = 'push'
            assert k, c['limit']
            pct = c['value'] / c['bound'] * 100 if c['value'] is not None and c['bound'] else None
            load_rows.setdefault(k, {})[g] = [rd(pct, 2), q['tone'], rd(c['value'], 5), rd(c['bound'], 5), c['unit'], q['face'].split(' \u00b7 ', 1)[1]]
        cf = P['cut_force']; pk = {'chip': load_rows['chip']['body'][2:5], 'power': load_rows['power']['body'][2:5], 'defl': [round(load_rows['defl']['body'][2] * 1000, 2), 200.0, '\u00b5m'], 'force': [round(cf['peak_n'], 2), rd(cf['budget_n'], 2), 'N']}
        frac = lambda s: round((s - starts[tid]) / cf['population']['offered'], 4)
        deep = P['depth']['evidence']['deepest']['sample_index']
        S = sm[tid]; w = e['axes']
        lims = []
        for q in e['boundary']:
            d = q['edge']; lims.append([q['kind'], d['kind'], rd(d.get('mm'), 3), [[rd(x, 4), rd(y, 3)] for x, y in d['points']] if 'points' in d else None, q['law'], d.get('reason')])
        marks = [[m['cut'], rd(m['at']['ae_mm'], 3), rd(m['at']['ap_mm'], 3), m['occurs']] for m in e['plane_marks']['stated']['marks']]
        rows = [[q['subject']['kind'], q['subject'].get('cut') or '', q['face'], q['tone'], rd(q['check']['value'], 4), rd(q['check']['bound'], 4), q['check']['unit'], q['subject'].get('occurs') or ''] for q in e['limit_rows']]
        sp = ba['shipped_power']; vb = ba['vendor_band']
        o = dict(id=tid, name=lst[tid]['name'], verdict=lst[tid]['verdict_line'], dep=lst[tid]['depends_on'], time=round(S['total_runtime_s'], 1), rapidTime=round(S['rapid_runtime_s'], 1), air=round(S['air_cut_pct_of_total_runtime'], 1), moves=dia[tid]['move_count'], cut=round(dia[tid]['cutting_distance_mm']), rapid=round(dia[tid]['rapid_distance_mm']),
          feeds=[F['cutting']['min_mm_min'], F['cutting']['max_mm_min'], F['cutting']['above_stated'], F['cutting']['moves'], F['stated_mm_min']], load=load_rows, peak=pk, at=dict(force=frac(cf['peak_sample_index']), deep=frac(deep)), deep=round(P['depth']['evidence']['deepest']['depth_mm'], 3),
          axes=w, stated=[rd(e['stated']['ae_mm'], 4), e['stated']['ap_mm']], prop=[rd(e['proposal']['value']['ae_mm'], 4), e['proposal']['value']['ap_mm'], e['proposal']['basis']['law']], lims=lims, marks=marks, rows=rows,
          rec=dict(rpm=rp['rpm'], feed=rp['feed_mm_min'], plunge=rp['plunge_mm_min'], ramp=rp['ramp_feed_mm_min'], chip=rp['chip_load_mm'], lift=round(rp['radial_lift'], 3), head=ba['headline'], entry=[q['headline'] for q in ba['entry']], power=None if 'unmodeled' in sp else [round(sp['required_kw'], 4), sp['available_kw'], sp['case'], sp['feed_mm_min']], rig=ba['machine']['rigidity_basis'], more=[q['headline'] for q in r['rationale']['entries']]),
          vendor=[[m['vendor'], m['row'], rd(m['chip_min_mm']), rd(m['chip_mid_mm']), rd(m['chip_max_mm']), m['size_basis'], m['row'] == vb['score_winner']] for m in vb['members']] or [[None, vb['score_winner'], None, vb['score_winner_chip_mm'], None, 'winner', True]],
          notes=[[q['severity'], q['face'], q['message']] for q in load(f'get_toolpath_diagnostics_{i}')])
        if b in PICS:
            p = PICS[b]; im = Image.open(os.path.join(R, p['f'])).convert('RGB'); o['bars'] = dict(zip(('chip', 'power', 'defl', 'force'), (bars(im, *y) for y in p['y']))); o['min'] = dict(zip(('chip', 'power', 'defl', 'force'), MIN[b])); h = p['h']
            o['heat'] = dict(nx=h['cols'], ny=h['rows'], dx=p['dx'], dy=p['dy'], ym=p['ymax'], a=cells(im, **h), cont=CONT[b]); o['range'] = [p['depth'], p['width'], p['note']]
        out[b] = o
    back = {t: k + 1 for k, t in enumerate(IDS)}
    hot = [[back[h['toolpath_id']], h['move_start'], round(h['wasted_runtime_s'], 1), *[round(v, 1) for v in h['representative_position']], h['move_end'], round(h['total_runtime_s'], 1), round(h['peak_chipload_mm_per_tooth'], 4)] for h in cut['hotspots']]
    ds = [s for s in load('inspect_spans_1')['top_level'] if s['kind'] == 'DepthPass']; pz = rep['per_depth_pass']['1']
    spans = [[s['start_move'], s['end_move'], z['z_level'], round(z['cutting_runtime_s']), round(z['average_engagement'] * 100, 1), z['peak_axial_doc_mm'], round(z['average_mrr_mm3_s'] * 60 / 1000, 2), round(z['per_sample_peak_chipload_mm_per_tooth'], 4)] for s, z in zip(ds, pz)]
    mac = load('inspect_machine'); proj = [[q['severity'], q['face'], q['message']] for q in load('get_project_diagnostics')]
    return dict(ops=out, hot=hot, hotTotal=cut['hotspot_count'], spans=spans, project=proj, total=round(cut['toolpath_summaries'] and sum(t['total_runtime_s'] for t in cut['toolpath_summaries']), 1), machine=dict(name=mac['name'], feed=mac['max_feed_mm_min'], rpm=[mac['spindle']['min_rpm'], mac['spindle']['max_rpm']], force=round(mac['rigidity']['force_budget_n'], 2)), cell=0.2)

txt = '/* Written by make_data.py from data/ and reference/. Do not edit. */\nwindow.RD = ' + json.dumps(build(), separators=(',', ':'), ensure_ascii=False) + ';\n'
p = os.path.join(HERE, 'r3_data.js')
if '--check' in sys.argv:
    same = open(p).read() == txt; print('r3_data.js matches data/ and reference/' if same else 'r3_data.js is different from its sources'); sys.exit(not same)
open(p, 'w').write(txt); print(len(txt), 'bytes')
