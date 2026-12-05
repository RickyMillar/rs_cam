"""Draw the fed moves and the rapids of cut files in one window, over the stock the big ball cannot reach."""
import re, sys, numpy as np, matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
from matplotlib.collections import LineCollection
def load(f):
    x = y = z = 0.0; g = 0; seg = []
    for line in open(f):
        line = line.split('(')[0]
        m = dict((k, float(v)) for k, v in re.findall(r'([GXYZ])(-?[0-9.]+)', line))
        if 'G' in m and m['G'] in (0, 1): g = int(m['G'])
        nx, ny, nz = m.get('X', x), m.get('Y', y), m.get('Z', z)
        if (nx, ny) != (x, y): seg.append((x, y, nx, ny, g, max(z, nz)))
        x, y, z = nx, ny, nz
    return np.array(seg)
gap = np.load(sys.argv[1]); out = sys.argv[2]; win = [float(v) for v in sys.argv[3].split(',')]; items = [a.split('=', 1) for a in sys.argv[4:]]
x0, x1, y0, y1 = win
fig, ax = plt.subplots(1, len(items), figsize=(13 * len(items), 13))
for a, (name, f) in zip(np.atleast_1d(ax), items):
    s = load(f); a.imshow(np.clip(gap, 0, 0.3), cmap='gray_r', extent=(0, gap.shape[1] * 0.2, gap.shape[0] * 0.2, 0), vmin=0, vmax=0.6)
    inw = (np.minimum(s[:, 0], s[:, 2]) < x1) & (np.maximum(s[:, 0], s[:, 2]) > x0) & (np.minimum(s[:, 1], s[:, 3]) < y1) & (np.maximum(s[:, 1], s[:, 3]) > y0)
    fed = s[inw & (s[:, 4] == 1)]; rap = s[inw & (s[:, 4] == 0)]
    a.add_collection(LineCollection(fed[:, :4].reshape(-1, 2, 2), colors='tab:blue', linewidths=0.5))
    a.add_collection(LineCollection(rap[:, :4].reshape(-1, 2, 2), colors='red', linewidths=0.6, alpha=0.7))
    fl = np.hypot(fed[:, 2] - fed[:, 0], fed[:, 3] - fed[:, 1]).sum()
    a.set_xlim(x0, x1); a.set_ylim(y1, y0); a.set_aspect('equal')
    a.set_title(f'{name}\nin this window: fed {fl/1000:.1f} m (blue), {len(rap)} rapid moves (red); grey = stock the big ball cannot reach', fontsize=14)
plt.tight_layout(); plt.savefig(out, dpi=60)
