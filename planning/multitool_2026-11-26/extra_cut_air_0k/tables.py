"""Stage 0K: the report tables from analyze.py (trace basis) and rebase.py
(summary basis) output. Use: python3 tables.py <air json> <rebase json or ->"""
import sys, json
a = json.load(open(sys.argv[1]))
src = [('trace', a['by_level_cause_min'])]
if sys.argv[2] != '-':
    r = json.load(open(sys.argv[2])); src.append(('summary', r['by_level_cause_summary_basis_min']))
CL = ('air_empty', 'air_skin', 'thin', 'real')
for name, tab in src:
    print(f'== {name} basis: minutes by cause (air_empty, air_skin, thin, real, air total)')
    for ca in ('tip', 'rim', 'spread'):
        v = [sum(x[c] for k, x in tab.items() if k.endswith(':' + ca)) for c in CL]
        print(ca, [round(x, 2) for x in v], round(v[0] + v[1], 2))
    print(f'== {name} basis: minutes by level (air_empty+air_skin, all)')
    lv = sorted({int(k.split(':')[0][1:]) for k in tab})
    for L in lv:
        v = [sum(x[c] for k, x in tab.items() if k.startswith(f'L{L}:')) for c in CL]
        print(f'L{L}', round(v[0] + v[1], 2), round(sum(v), 2))
