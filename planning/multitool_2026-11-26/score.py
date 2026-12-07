"""Score the cut files of one run: per tool file the fed length, the time at the stated feeds,
and the predicted time under two machine profiles (today's, and acceleration 500/500/270).
Use: score.py <run dir with *_by_tool/> [first tool file index to count from]"""
import sys, re, glob, math, os, subprocess, json
CLI = os.environ.get('RS_CAM_CLI', '/home/ricky/personal_repos/rs_cam/target/release/rs_cam_cli')
ACCEL_CFG = os.environ.get('RS_CAM_A500_CFG', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'a500_cfg'))   # make_a500_profile.py
def nc_stats(path):
    x = y = z = 0.0; F = 0.0; g = 0; fed = rapid = t = full = 0.0; retracts = 0; fmax = 0.0; segs = []
    for line in open(path):
        line = line.split('(')[0].split(';')[0]
        m = dict((k, float(v)) for k, v in re.findall(r'([GXYZF])(-?[0-9.]+)', line))
        if 'G' in m and m['G'] in (0, 1): g = int(m['G'])
        if 'F' in m: F = m['F']
        nx, ny, nz = m.get('X', x), m.get('Y', y), m.get('Z', z)
        d = math.dist((x, y, z), (nx, ny, nz))
        if d > 0:
            if g == 0:
                rapid += d; retracts += (nz > z and nx == x and ny == y)
            else:
                fed += d; t += d / F; segs.append((d, F)); fmax = max(fmax, F)
        x, y, z = nx, ny, nz
    full = sum(d for d, f in segs if f >= 0.98 * fmax)
    return dict(fed_m=fed / 1000, rapid_m=rapid / 1000, retracts=retracts, min_at_feed=t, stated=fmax, share_full=full / max(fed, 1e-9))
def nc_time(path, cfg=None):
    env = dict(os.environ)
    if cfg: env['XDG_CONFIG_HOME'] = cfg
    name = 'scylla_a500_j01' if cfg else 'shapeoko_pro_xxl_scylla'
    out = subprocess.run([CLI, 'nc-time', '--machine', name, path], capture_output=True, text=True, env=env).stdout
    m = re.search(r'^\s*(?:(\d+)h)?(\d+)m(\d+)s\s+\d+', out, re.M)
    return (int(m.group(1) or 0) * 60 + int(m.group(2)) + int(m.group(3)) / 60) if m else float('nan')
def score(run):
    files = sorted(glob.glob(os.path.join(run, '*_by_tool', '*.nc')))
    rows = []
    for f in files:
        s = nc_stats(f); s['file'] = os.path.basename(f); s['min_now'] = nc_time(f); s['min_a500'] = nc_time(f, ACCEL_CFG); rows.append(s)
    return rows
if __name__ == '__main__':
    rows = score(sys.argv[1]); skip = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    print(f'{"file":28} {"fed m":>7} {"rapid m":>7} {"retr":>5} {"stated":>6} {"full%":>5} {"min@F":>6} {"now":>6} {"a500":>6}')
    for r in rows:
        print(f'{r["file"][-28:]:28} {r["fed_m"]:7.1f} {r["rapid_m"]:7.1f} {r["retracts"]:5d} {r["stated"]:6.0f} {100*r["share_full"]:5.0f} {r["min_at_feed"]:6.1f} {r["min_now"]:6.1f} {r["min_a500"]:6.1f}')
    t = rows[skip:]
    print(f'tool files from #{skip}: {len(t)} files, now {sum(r["min_now"] for r in t):.1f} min, a500 {sum(r["min_a500"] for r in t):.1f} min')
    json.dump(rows, open(os.path.join(sys.argv[1], 'score.json'), 'w'), indent=1)
