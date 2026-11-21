"""P48: the 3D rough of a variant on the cached stock after the bulk rough (s2 of
p48_base.npz), against the 6 mm flat limit (+0.5 axial). usage: rough_eval.py <nc> <out.npz>"""
import sys, subprocess, numpy as np
sys.path.insert(0, '.'); import front as f
S = "/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-41d4-4e44-be56-d5dd5295a423/scratchpad"
f.replay_from(f"{S}/p48_base.npz", "s2", sys.argv[1], "Front 3D rough", sys.argv[2])
T = f.target(); m = np.isfinite(T); s = np.load(sys.argv[2])["s0"].astype(float); I = np.load("ideal_flat6_leave05.npy")
L = (s - T)[m]; G = (s - I)[m]
print(f"left over the relief: mean {L.mean():.3f} p50 {np.percentile(L,50):.3f} p90 {np.percentile(L,90):.3f} p99 {np.percentile(L,99):.3f} max {L.max():.2f}; > 2 mm {np.sum(L>2)*0.04:.0f} mm2, > 3 mm {np.sum(L>3)*0.04:.0f} mm2; gouge min {L.min():.3f}")
print(f"above the 6 mm flat limit: p90 {np.percentile(G,90):.3f} p99 {np.percentile(G,99):.3f}; > 1 mm {np.sum(G>1)*0.04:.0f} mm2, > 2 mm {np.sum(G>2)*0.04:.0f} mm2")
