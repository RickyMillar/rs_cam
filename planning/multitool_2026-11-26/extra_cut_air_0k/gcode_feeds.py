"""Stage 0K: the emitted feed of each move of one op, from the G-code.
Counts every G0/G1/G2/G3 line with a word X, Y or Z (zero-length moves too),
as the toolpath IR counts moves. Use: gcode_feeds.py <nc> <first line> <last line> <out.npy>
Out: F per move (mm/min; 0 for a rapid)."""
import sys, re, numpy as np
f, a, b, out = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
F = 0.0; mode = None; feeds = []
for i, line in enumerate(open(f), 1):
    if i < a: continue
    if i > b: break
    if line.startswith('('): continue
    toks = re.findall(r'([GXYZF])(-?[\d.]+)', line)
    if not toks: continue
    moved = False
    for k, v in toks:
        if k == 'G':
            g = int(float(v))
            if g in (0, 1, 2, 3): mode = g
        elif k == 'F': F = float(v)
        else: moved = True
    if moved and mode in (0, 1, 2, 3):
        feeds.append(0.0 if mode == 0 else F)
np.save(out, np.array(feeds))
print('moves', len(feeds))
