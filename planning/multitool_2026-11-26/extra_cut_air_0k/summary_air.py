"""Stage 0K: per-toolpath total, cutting and air minutes from the
toolpath_summaries of two simulation.json files (the summary basis of E1).
Use: python3 summary_air.py <on simulation.json> <off simulation.json> <id,id,..>"""
import sys, re
def summ(path):
    buf = ''; on = False
    with open(path) as f:
        for line in f:
            if '"toolpath_summaries"' in line: on = True; continue
            if on:
                if '"samples": [' in line: break
                buf += line
    pat = (r'"toolpath_id": (\d+),\s*"sample_count": \d+,\s*"total_runtime_s": ([\d.e+-]+),'
           r'\s*"cutting_runtime_s": ([\d.e+-]+),\s*"rapid_runtime_s": [\d.e+-]+,\s*"air_cut_time_s": ([\d.e+-]+)')
    return {int(m[1]): tuple(float(m[i]) / 60 for i in (2, 3, 4)) for m in re.finditer(pat, buf)}
a, b = summ(sys.argv[1]), summ(sys.argv[2]); ids = [int(x) for x in sys.argv[3].split(',')]
print('id  on(total,cutting,air)  off(total,cutting,air)  air delta')
for t in ids:
    print(t, [round(x, 2) for x in a[t]], [round(x, 2) for x in b[t]], round(a[t][2] - b[t][2], 2))
for n, s in (('on', a), ('off', b)):
    print(n, 'sum total', round(sum(s[t][0] for t in ids), 2), 'sum air', round(sum(s[t][2] for t in ids), 2))
