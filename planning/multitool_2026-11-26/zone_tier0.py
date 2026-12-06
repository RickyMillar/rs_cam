"""Tier-0 and tier-1 scores of a set of runs: big-ball time (T7), R1 time (T5), and the share of cells
over the R1-reachable surface OUTSIDE the tier-1 territory (the ground only the big ball finishes) and
inside it. The territory is the zone grid that zone_analysis.py writes (<out>_zones.npy).
Run quality.py on each run first (it writes over_r1.npy).
Use: zone_tier0.py <zones.npy> <name>=<run dir> [...]"""
import sys, glob, numpy as np
import zone_time as zt
CELL2 = 0.2 * 0.2
terr = np.load(sys.argv[1]) > 0
for arg in sys.argv[2:]:
    name, d = arg.split('=', 1)
    q = np.load(d + '/over_r1.npy'); out = q[~terr]; out = out[~np.isnan(out)]; ins = q[terr]; ins = ins[~np.isnan(ins)]
    t7 = zt.times(zt.parse(glob.glob(d + '/*_by_tool/*_T7.nc')[0])).sum() / 60
    t5 = zt.times(zt.parse(glob.glob(d + '/*_by_tool/*_T5.nc')[0])).sum() / 60
    print(f'{name:18} T7 {t7:5.1f}  T5 {t5:5.1f}  sum {t7 + t5:5.1f} | outside tier 1 ({len(out) * CELL2:.0f} mm2): '
          f'>0.05 {100 * (out > 0.05).mean():5.1f}% >0.1 {100 * (out > 0.1).mean():5.1f}% p90 {np.percentile(out, 90):.3f} '
          f'| inside >0.1 {100 * (ins > 0.1).mean():4.1f}%')
