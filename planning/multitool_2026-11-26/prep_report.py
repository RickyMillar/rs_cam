"""Finish preparation, step 0: the results page and the check of each claim on it.

  prep_report.py build <root> <out dir>   copy measure.json and the figures of <root>, write <out dir>/index.html
  prep_report.py check <out dir>          assert each claim of the page against <out dir>/measure.json

The page takes every number from measure.json (prep_measure.py). `check` holds the claims: the
sentences of the page that state a verdict. A claim that the data no longer supports fails here.
"""
import html, json, os, shutil, sys

R1, BALL = '45', '44'
NAME = {'base': 'No preparation', 'prep_a': 'Prep A', 'prep_b': 'Prep B', 'prep_c': 'Prep C'}
HOW = {'base': 'the review job',
       'prep_a': 'three levels on the planner tier boundary; the air-cut filter drops the fed moves in air',
       'prep_b': 'level 1 as prep A; level 2 and level 3 on the derived rest regions of the level before',
       'prep_c': 'a probe op, then three levels, each on the derived rest regions of the op before'}
FIGS = ('fig_removal.png', 'fig_thickness.png', 'fig_depth_hist.png', 'fig_depth_map.png', 'fig_paths.png', 'fig_time.png')


def prep_ops(d):
    return [tp for tp in d.get('product', {}) if tp not in (R1, BALL)]


def facts(m):
    """The numbers of the page, one dict per variant."""
    out = {}
    for v, d in m['variants'].items():
        if v not in NAME: continue
        p = d['product']; lay = d['layer_removed_by_r1']; t = d.get('tail', {})
        out[v] = {
            'prep_min': sum(p[tp]['runtime_min'] for tp in prep_ops(d)),
            'prep_lifts': sum(t[tp]['rapid_lifts'] for tp in prep_ops(d) if tp in t),
            'prep_fed_m': sum(t[tp]['fed_m'] for tp in prep_ops(d) if tp in t),
            'prep_rapid_m': sum(t[tp]['rapid_m'] for tp in prep_ops(d) if tp in t),
            'r1_min': p[R1]['runtime_min'], 'front_min': d['front_runtime_min'],
            'r1_depth_row': next(r for r in p[R1]['vendor_depth_rows'] if r['group'] == 'body'),
            'layer_max': lay['max'], 'layer_p99': lay['p99'], 'over_0.6': lay['cells_over_0.6'], 'over_1.0': lay['cells_over_1.0'],
            'r1_lifts': t[R1]['rapid_lifts'], 'r1_moves': t[R1]['move_count'],
            'collisions': d['collision_count'] + d['rapid_collision_count'],
            'quality_p99': d['quality']['p99'], 'quality_over_0.2': d['quality']['over_r1_0.2'], 'gouge': d['quality']['gouge_below_-0.05_pct'],
            'lower_cells': lay['final_stock_cells_lower_than_unprepared'],
        }
        if 'ops' in d and R1 in d['ops']:
            o = d['ops'][R1]
            out[v].update(r1_link_runs=o['link_runs'], r1_fed_runs=o['fed_runs'], r1_retract_runs=o['retract_runs'],
                          r1_over_2mm=o['deeper_than_2mm_samples'], r1_worst=o['worst'])
    return out


def check(out_dir):
    m = json.load(open(os.path.join(out_dir, 'measure.json'))); f = facts(m)
    base, a, b, c = f['base'], f['prep_a'], f['prep_b'], f['prep_c']
    skin = m['skin_mm']
    claims = [
        ('The unprepared R1 tier removes a layer thicker than 2 mm somewhere', base['layer_max'] > 2.0),
        ('After prep A the R1 tier removes no layer thicker than the skin (0.5 mm, plus 1 micron)', a['layer_max'] <= skin + 0.001 and a['over_0.6'] == 0),
        ('Prep B and prep C still leave cells where the R1 tier removes more than 1.0 mm', b['over_1.0'] > 0 and c['over_1.0'] > 0),
        ('Prep B and prep C halve the cells over 0.6 mm; they do not clear them', all(0.4 < x['over_0.6'] / base['over_0.6'] < 0.6 for x in (b, c))),
        ('The depth row of the R1 tier is the same number, and "exceeds", in every variant',
         all(abs(x['r1_depth_row']['value_mm'] - base['r1_depth_row']['value_mm']) < 1e-9 and x['r1_depth_row']['state'] == 'exceeds' for x in f.values())),
        ('The deepest sample of the R1 tier is at the same place before and after prep A',
         abs(a['r1_worst']['x'] - base['r1_worst']['x']) < 0.05 and abs(a['r1_worst']['y'] - base['r1_worst']['y']) < 0.05),
        ('The R1 tier has the same lifts in every variant', all(x['r1_lifts'] == base['r1_lifts'] for x in f.values())),
        ('The R1 tier has the same link runs and fed runs with prep A and prep B', all(x['r1_link_runs'] == base['r1_link_runs'] and x['r1_fed_runs'] == base['r1_fed_runs'] for x in (a, b))),
        ('The R1 tier time does not change by more than 0.1 min', all(abs(x['r1_min'] - base['r1_min']) < 0.1 for x in f.values())),
        ('Prep A takes more than 120 min', a['prep_min'] > 120),
        ('Prep C takes less than 40 min, and less than prep B', c['prep_min'] < 40 and c['prep_min'] < b['prep_min']),
        ('Prep A lifts more than 1000 times', a['prep_lifts'] > 1000),
        ('No variant has a collision', all(x['collisions'] == 0 for x in f.values())),
        ('Prep A gives the same finished stock as the unprepared job', a['lower_cells'] == 0 and abs(a['quality_p99'] - base['quality_p99']) < 1e-6),
        ('No variant is worse than the unprepared job on surface quality', all(x['quality_p99'] <= base['quality_p99'] + 1e-6 and x['gouge'] <= base['gouge'] + 1e-6 for x in f.values())),
    ]
    bad = [text for text, ok in claims if not ok]
    for text, ok in claims: print('PASS' if ok else 'FAIL', text)
    if bad: sys.exit(f'{len(bad)} claim(s) failed')
    print(f'{len(claims)} claims hold')
    return claims


def build(root, out_dir):
    os.makedirs(out_dir, exist_ok=True)
    shutil.copyfile(os.path.join(root, 'measure.json'), os.path.join(out_dir, 'measure.json'))
    for fig in FIGS: shutil.copyfile(os.path.join(root, fig), os.path.join(out_dir, fig))
    m = json.load(open(os.path.join(out_dir, 'measure.json'))); f = facts(m)
    claims = check(out_dir)
    e = html.escape
    def row(cells, tag='td'): return '<tr>' + ''.join(f'<{tag}>{c}</{tag}>' for c in cells) + '</tr>'
    head = row(['Variant', 'How', 'Prep time (min)', 'Prep lifts', 'Front setup (min)', 'Thickest layer the R1 tier removes (mm)',
                'Cells over 0.6 mm', 'Cells over 1.0 mm', 'R1 depth row (mm)', 'Collisions'], 'th')
    body = ''.join(row([NAME[v], e(HOW[v]), f"{x['prep_min']:.1f}", x['prep_lifts'], f"{x['front_min']:.1f}",
                        f"<b>{x['layer_max']:.2f}</b>", x['over_0.6'], x['over_1.0'],
                        f"{x['r1_depth_row']['value_mm']:.2f} ({x['r1_depth_row']['state']})", x['collisions']]) for v, x in f.items())
    ops = ''
    for v, d in m['variants'].items():
        if v not in NAME or v == 'base': continue
        for tp in prep_ops(d):
            t = d['tail'][tp]; p = d['product'][tp]; o = d.get('ops', {}).get(tp, {})
            deep = next((r for r in p['vendor_depth_rows'] if r['group'] == 'body'), None)
            ops += row([NAME[v], tp, f"{p['runtime_min']:.1f}", f"{t['fed_m']:.1f}", f"{t['rapid_m']:.1f}", t['rapid_lifts'],
                        o.get('patches', 'n/a'), f"{deep['value_mm']:.2f} ({deep['state']})" if deep else 'n/a'])
    page = f'''<!doctype html><html lang="en"><meta charset="utf-8"><title>Finish preparation, step 0: prototype results</title>
<style>body{{font:15px/1.5 system-ui,sans-serif;max-width:1500px;margin:2em auto;padding:0 1em;color:#222}}
table{{border-collapse:collapse;margin:1em 0}}td,th{{border:1px solid #bbb;padding:4px 9px;text-align:right}}td:nth-child(-n+2),th:nth-child(-n+2){{text-align:left}}
img{{max-width:100%;border:1px solid #ccc;margin:.4em 0 1.2em}}.warn{{background:#fff4d6;border-left:5px solid #e0a100;padding:.6em 1em}}
li.pass::marker{{content:"PASS  ";color:#197a19;font-weight:bold}}h2{{margin-top:2em}}</style>
<h1>Finish preparation, step 0: prototype results</h1>
<p class="warn">CAUTION: no variant on this page ran on the machine. Do not cut from these files. The jobs are prototypes made by job edits
(<code>make_prep_proto.py</code>); the numbers 1.5 / 1.0 / 0.5 mm are the operator's prototype values, not product values.</p>
<p>Job: the review job (<code>nz_wanaka_21_front_planner_review.toml</code>), setup "3 Front". CLI built from b1eaf66a6. Times use the
500/500/270 kinematics of the job file. The R1 territory is {m['r1_territory_cm2']:.0f} cm2. One cell is 0.2 mm.</p>
<h2>Result</h2>
<table>{head}{body}</table>
<p>"Layer the R1 tier removes" = the stock before the R1 tier minus the stock after it, for each cell. The two stock maps give it
directly; it does not use the engagement model.</p>
<h2>The claims (checked by <code>prep_report.py check</code>)</h2>
<ol>{''.join(f'<li class="pass">{e(text)}</li>' for text, _ in claims)}</ol>
<h2>1. The layer that the final R1 pass removes</h2>
<img src="fig_removal.png" alt="layer removed by the R1 tier">
<h2>2. The stock that stands over the R1 surface before the R1 tier</h2>
<p>This map compares with the surface an ideal R1 ball can reach. Some cells stay thick in every variant: the R1 tier does not cut them
either (the rim of its territory).</p>
<img src="fig_thickness.png" alt="thickness before the R1 tier">
<h2>3. The depth reading of the product does not see the preparation</h2>
<p>The depth row of the R1 tier reads {f['base']['r1_depth_row']['value_mm']:.2f} mm in every variant, at the same sample
(x {f['base']['r1_worst']['x']:.1f}, y {f['base']['r1_worst']['y']:.1f}). The reading is the height of the contact along the cutter.
In a narrow valley the finished wall stands beside the cutter, so the reading stays high when the layer is thin.</p>
<img src="fig_depth_hist.png" alt="depth and width readings">
<img src="fig_depth_map.png" alt="depth reading map">
<h2>4. The preparation passes and their links</h2>
<table>{row(['Variant', 'Op', 'Time (min)', 'Fed (m)', 'Rapid (m)', 'Lifts', 'Patches', 'Depth row (mm)'], 'th')}{ops}</table>
<p>Window on the worst cut of the unprepared R1 tier. Prep A feeds each level along the full rings and lifts to the safe plane
between runs. Prep B has no level 2 or level 3 pass in this valley: the rest regions do not hold it.</p>
<img src="fig_paths.png" alt="prep paths in a window">
<h2>5. Time</h2>
<img src="fig_time.png" alt="time per op">
</html>'''
    open(os.path.join(out_dir, 'index.html'), 'w').write(page)
    print('wrote', os.path.join(out_dir, 'index.html'))


if __name__ == '__main__':
    if sys.argv[1] == 'build': build(sys.argv[2], sys.argv[3])
    else: check(sys.argv[2])
