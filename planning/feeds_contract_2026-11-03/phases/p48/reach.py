"""P48: the surface a ball of radius R leaves on the relief (drop cutter on the
target height map = grey dilation by the ball, then grey erosion = opening).
Residual = what the ball leaves above the target. usage: reach.py"""
import numpy as np, sys
from scipy import ndimage
sys.path.insert(0, '.'); import front as f
T = f.target(); m = np.isfinite(T)
T0 = np.where(m, T, f.FRONT_TOP)[::2, ::2]; mm = m[::2, ::2]; C = 0.4
def leave(R):
    r = int(R / C); yy, xx = np.mgrid[-r:r+1, -r:r+1] * C
    d2 = xx**2 + yy**2; inside = d2 <= R*R
    prof = np.where(inside, R - np.sqrt(np.maximum(R*R - d2, 0)), 0)   # ball surface over tip
    # tool tip z at each centre = max(T - prof) (drop cutter); left surface = min over centres (tip + prof)
    tip = ndimage.grey_dilation(T0, footprint=inside, structure=-prof)
    surf = ndimage.grey_erosion(tip, footprint=inside, structure=-prof)
    return surf - T0
for R in (1.0, 1.5, 2.0, 3.0):
    L = leave(R)[mm]
    print(f"R{R}: residual p50 {np.percentile(L,50):.3f} p90 {np.percentile(L,90):.3f} p99 {np.percentile(L,99):.3f}; area > 0.05: {100*np.mean(L>0.05):.1f} %, > 0.1: {100*np.mean(L>0.1):.1f} %, > 0.3: {100*np.mean(L>0.3):.1f} %")
