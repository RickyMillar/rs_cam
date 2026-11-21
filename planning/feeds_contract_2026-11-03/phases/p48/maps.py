"""P48: maps of the wood left over the relief. usage: maps.py <npz> <key> <png> [title]"""
import sys, numpy as np, matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
sys.path.insert(0, '.'); import front as f
z = np.load(sys.argv[1]); s = z[sys.argv[2]].astype(float); T = f.target(); m = np.isfinite(T)
L = np.where(m, s - T, np.nan)
fig, ax = plt.subplots(1, 2, figsize=(16, 8))
im = ax[0].imshow(L, origin='lower', cmap='magma', vmin=0, vmax=3, extent=[0, f.SX, 0, f.SY]); plt.colorbar(im, ax=ax[0], label='left mm (0-3)')
im = ax[1].imshow(L, origin='lower', cmap='RdBu_r', vmin=-0.3, vmax=0.3, extent=[0, f.SX, 0, f.SY]); plt.colorbar(im, ax=ax[1], label='left mm (-0.3..0.3)')
for a in ax: a.set_xlim(15, 345); a.set_ylim(15, 345)
fig.suptitle(sys.argv[4] if len(sys.argv) > 4 else sys.argv[1]); fig.tight_layout(); fig.savefig(sys.argv[3], dpi=80)
