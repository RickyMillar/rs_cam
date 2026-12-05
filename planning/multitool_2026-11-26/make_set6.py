"""Set 6: the time-against-quality frontier of the R1 finish: iso-scallop rings against straight raster lines."""
import mkvariant as mk
from make_set5 import raster
for st in (0.45, 0.5): raster(f'r_raster_r1_{int(st*1000):03d}', st)
for h in (0.1, 0.15):
    v = mk.Job(); v.clone_op(23, 44, f'Front scallop R1 h{h}', after_id=23, params={'scallop_height': h}); v.remove_op(23)
    v.write(f'variants/r_scallop_r1_h{int(h*1000):03d}.toml'); print('scallop', h)
