"""Stage 0K: check the map from IR move index to G-code move index.
For each IR move, compare the trace end point of its last sample with the end
point of G-code move (index + offset), for offset 0 and 1. Print p50/p90/p99/max mm.
Use: python3 align_check.py <op.npz> <nc> <first line> <last line>"""
import sys, re, numpy as np
npz, nc, a, b = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
s = np.load(npz)['s']
ends = []; P = [0.0, 0.0, 0.0]; mode = None
for i, l in enumerate(open(nc), 1):
    if i < a: continue
    if i > b: break
    if l.startswith('('): continue
    mv = False
    for k, v in re.findall(r'([GXYZF])(-?[\d.]+)', l):
        if k == 'G':
            g = int(float(v)); mode = g if g in (0, 1, 2, 3) else mode
        elif k in 'XYZ': P['XYZ'.index(k)] = float(v); mv = True
    if mv and mode in (0, 1, 2, 3): ends.append(tuple(P))
ends = np.array(ends)
mvi = s[:, 0].astype(int); last = np.r_[mvi[1:] != mvi[:-1], True]; L = s[last]
print('gcode moves', len(ends), 'ir moves', int(mvi.max()) + 1)
for off in (0, 1):
    j = L[:, 0].astype(int) + off; ok = j < len(ends)
    print('offset', off, np.round(np.percentile(np.linalg.norm(L[ok, 1:4] - ends[j[ok]], axis=1), [50, 90, 99, 100]), 3))
