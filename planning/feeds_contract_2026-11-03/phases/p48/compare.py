"""P48: the wood left by three finishes in one crop and one edge section. usage: compare.py <png>"""
import sys, numpy as np, matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
sys.path.insert(0, '.'); import front as f
S = "/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-41d4-4e44-be56-d5dd5295a423/scratchpad"
T = f.target(); m = np.isfinite(T)
runs = [("today: inside, h 0.10, finish 5883 s", np.load(f"{S}/p48_base.npz")["s4"]),
        ("center, h 0.075, finish 5809 s", np.load(f"{S}/p48/h075.npz")["s0"]),
        ("center, h 0.10, finish 5239 s", np.load(f"{S}/p48/c1.npz")["s0"]),
        ("center, h 0.13, finish 4924 s", np.load(f"{S}/p48/h13.npz")["s0"])]
fig, ax = plt.subplots(2, 4, figsize=(22, 11))
x0, x1, y0, y1 = 40, 100, 180, 240          # a crop at the left edge of the relief, ridges and gullies
for k, (name, s) in enumerate(runs):
    L = np.where(m, s - T, np.nan)
    im = ax[0, k].imshow(L, origin="lower", cmap="magma", vmin=0, vmax=0.4, extent=[0, f.SX, 0, f.SY])
    ax[0, k].set_xlim(x0, x1); ax[0, k].set_ylim(y0, y1); ax[0, k].set_title(name)
    Lm = (s - T)[m]
    ax[0, k].set_xlabel(f"mean {Lm.mean():.3f} mm, > 0.1 mm {100*np.mean(Lm>0.1):.1f} %, > 0.5 mm {100*np.mean(Lm>0.5):.2f} %")
    j = int(200 / f.CELL); xs = np.arange(int(39 / f.CELL), int(48 / f.CELL))
    ax[1, k].plot(xs * f.CELL, T[j, xs], "k-", label="relief")
    ax[1, k].plot(xs * f.CELL, s[j, xs], "r.-", label="wood after the finish")
    ax[1, k].set_title("section Y 200 across the left edge wall"); ax[1, k].set_xlabel("X mm"); ax[1, k].set_ylabel("Z mm"); ax[1, k].legend()
fig.colorbar(im, ax=ax[0, :].tolist(), label="wood left mm (0-0.4)")
fig.savefig(sys.argv[1], dpi=65)
