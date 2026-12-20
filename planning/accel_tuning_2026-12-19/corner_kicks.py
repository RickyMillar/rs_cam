"""Segment lengths, turn angles and the per-corner velocity step of a .nc file under grblHAL's
junction rule (v_j = sqrt(a*R), R = jd*s/(1-s), s = sin((180-turn)/2), capped at the F word;
step = 2*v_j*sin(turn/2)). Usage: python3 corner_kicks.py file.nc accel/jd [accel/jd ...]"""
import re, math, sys
pts, feeds, cur, f = [], [], [0.0, 0.0, 0.0], 0.0
for l in open(sys.argv[1]):
    if not l.startswith('G1'):
        pts.append(None); feeds.append(None); continue
    for k, v in re.findall(r'([XYZF])(-?[\d.]+)', l):
        if k == 'F': f = float(v)
        else: cur['XYZ'.index(k)] = float(v)
    pts.append(tuple(cur)); feeds.append(f)
segs, turns, prev, pd = [], [], None, None
for p, fd in zip(pts, feeds):
    if p is None: prev = pd = None; continue
    if prev:
        d = [p[i] - prev[i] for i in range(3)]; L = math.sqrt(sum(x * x for x in d))
        if L > 1e-6:
            u = [x / L for x in d]; segs.append(L)
            if pd: turns.append((math.degrees(math.acos(max(-1, min(1, sum(a * b for a, b in zip(pd, u)))))), fd))
            pd = u
    prev = p
segs.sort(); n = len(segs); ang = sorted(t for t, _ in turns); m = len(ang)
print(f"segments {n}: median {segs[n//2]:.2f} mm, p10 {segs[n//10]:.2f}, p90 {segs[9*n//10]:.2f}")
print(f"turns {m}: median {ang[m//2]:.1f} deg, p90 {ang[9*m//10]:.1f}, p99 {ang[99*m//100]:.1f}")
def kick(a, jd, th, F):
    if th < 0.01: return 0.0
    s = math.sin(math.radians(180 - th) / 2); R = jd * s / (1 - s) if s < 1 else 1e9
    return 2 * min(math.sqrt(a * R), F / 60) * math.sin(math.radians(th) / 2)
for arg in sys.argv[2:]:
    a, jd = map(float, arg.split('/')); ks = sorted(kick(a, jd, t, fd) for t, fd in turns)
    print(f"{arg}: corner step median {ks[m//2]:.1f} mm/s, p90 {ks[9*m//10]:.1f}, max {ks[-1]:.1f}")
