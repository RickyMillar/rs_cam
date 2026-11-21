"""P48: the best surface the R1 tapered ball can leave on the relief (drop cutter
over the target, then the envelope of the tool at every centre = morphological
opening by the tool shape), at the cell of the replay (0.2 mm). Saved as
ideal_r1.npy; then compare to a replay snapshot.
usage: ideal.py [<npz> <key>]"""
import os, sys, math, numpy as np
from scipy import ndimage
sys.path.insert(0, '.'); import front as f
T = f.target(); m = np.isfinite(T); T0 = np.where(m, T, f.FRONT_TOP); C = f.CELL
out = 'ideal_r1.npy'
if not os.path.exists(out):
    R, half, shank = 1.0, 5.7106, 3.0
    rt = R * math.cos(math.radians(half)); zt = R - R * math.sin(math.radians(half))
    r = int(shank / C); yy, xx = np.mgrid[-r:r+1, -r:r+1] * C; d = np.hypot(xx, yy)
    inside = d <= shank
    prof = np.where(d <= rt, R - np.sqrt(np.maximum(R*R - d*d, 0)), zt + (d - rt) / math.tan(math.radians(half)))
    prof = np.where(inside, prof, 0)
    tip = ndimage.grey_dilation(T0, footprint=inside, structure=-prof)
    surf = ndimage.grey_erosion(tip, footprint=inside, structure=-prof)
    np.save(out, surf)
I = np.load(out); L = (I - T0)[m]
print(f"ideal R1: p50 {np.percentile(L,50):.3f} p90 {np.percentile(L,90):.3f} p99 {np.percentile(L,99):.3f}; area > 0.05 {100*np.mean(L>0.05):.1f} %, > 0.1 {100*np.mean(L>0.1):.1f} %, > 0.2 {100*np.mean(L>0.2):.1f} %, > 0.5 {100*np.mean(L>0.5):.2f} %")
if len(sys.argv) > 2:
    s = np.load(sys.argv[1])[sys.argv[2]].astype(float)
    G = (s - I)[m]   # what the toolpath left above what the tool could reach
    print(f"left above the tool limit: p50 {np.percentile(G,50):.3f} p90 {np.percentile(G,90):.3f} p99 {np.percentile(G,99):.3f}; area > 0.1 {100*np.mean(G>0.1):.1f} %, > 0.2 {100*np.mean(G>0.2):.1f} %, > 0.5 {100*np.mean(G>0.5):.2f} %")
