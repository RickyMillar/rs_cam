"""Per-move table of one op from its G-code: start, end, F, mode (G0=0, G1=1, G2/3=2).
Use: moves.py <nc> <first line> <last line> <out.npz>"""
import sys, re, numpy as np
f, a, b, out = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
F = 0.0; mode = None; x = y = z = float('nan'); rows = []
for i, line in enumerate(open(f), 1):
    if i > b: break
    if line.startswith('('): continue
    toks = re.findall(r'([GXYZFIJ])(-?[\d.]+)', line)
    if not toks: continue
    nx, ny, nz = x, y, z; moved = False
    for k, v in toks:
        if k == 'G':
            g = int(float(v))
            if g in (0, 1, 2, 3): mode = g
        elif k == 'F': F = float(v)
        elif k == 'X': nx = float(v); moved = True
        elif k == 'Y': ny = float(v); moved = True
        elif k == 'Z': nz = float(v); moved = True
    if moved and mode in (0, 1, 2, 3) and i >= a:
        rows.append((x, y, z, nx, ny, nz, 0.0 if mode == 0 else F, min(mode, 2), i))
    if moved: x, y, z = nx, ny, nz
np.savez_compressed(out, m=np.array(rows))
print('moves', len(rows))
