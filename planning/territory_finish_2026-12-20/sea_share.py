"""Share of the R1-only finish (op 45, c_r1only) over the sea, and the front relief there."""
import sys, json, tomllib, re
from pathlib import Path
import numpy as np, trimesh
from shapely import contains_xy, affinity
from shapely.ops import unary_union
sys.path.insert(0, str(Path('planning/rivmap_block_job').resolve()))
import check_wanaka_wide as C
proj = tomllib.loads(Path('planning/rivmap_block_job/nz_wanaka_wide.toml').read_text())
SX, SY = proj['job']['stock']['x'], proj['job']['stock']['y']
mx, my = -proj['job']['stock']['origin_x'], -proj['job']['stock']['origin_y']
sea = affinity.translate(unary_union(list(C.dxf_polys(C.CNC / 'sea_pocket.dxf'))), mx, my)
nc = Path.home() / '.cache/rs_cam_wide/sweep/c/c_r1only/c_r1only_by_tool/c_r1only_b_T5.nc'
x = y = z = 0.0; f = 1000.0; g = 0
t_in = t_out = 0.0; zin = []
num = re.compile(r'([GXYZF])(-?[\d.]+)')
for i, line in enumerate(nc.open()):
    if i < 5: continue
    if i >= 785037: break
    if line.startswith('('): continue
    w = dict((k, float(v)) for k, v in num.findall(line))
    if 'G' in w: g = int(w['G'])
    nx, ny, nz = w.get('X', x), w.get('Y', y), w.get('Z', z)
    if 'F' in w: f = w['F']
    L = float(np.hypot(np.hypot(nx - x, ny - y), nz - z))
    if g in (1, 2, 3) and L > 0:
        mxp, myp = (x + nx) / 2, SY - (y + ny) / 2
        dt = L / f
        if contains_xy(sea, mxp, myp): t_in += dt; zin.append((x + nx) / 2 * 0 + (z + nz) / 2)
        else: t_out += dt
    x, y, z = nx, ny, nz
zin = np.array(zin)
print(f'R1 fed time over the sea: {t_in:.1f} min of {t_in + t_out:.1f} ({100 * t_in / (t_in + t_out):.1f} %) [feed time only, no accel]')
print(f'sea area {sea.area:.0f} mm2; tip Z over the sea p5/p50/p95: {np.percentile(zin, [5, 50, 95]).round(2)}')
