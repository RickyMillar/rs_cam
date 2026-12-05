"""Set 5 (with the 6 mm rough, prefix through op 21): the baseline through the same instruments,
the R1 as straight raster lines, and the big ball on the roughed stock."""
import mkvariant as mk
from make_set3 import big_tool, BIG
RASTER = """[setups.toolpaths.operation]
kind = "drop_cutter"

[setups.toolpaths.operation.params]
stepover = {step}
feed_rate = 3657.0
plunge_rate = 240.0
min_z = 0.0
slope_from = 0.0
slope_to = 90.0
spindle_rpm = 24000
"""
def raster(name, step):
    v = mk.Job(); v.clone_op(23, 44, f'Front raster R1 {step}', after_id=23)
    s, e = v._op_block(44); txt = '\n'.join(v.lines[s:e])
    a = txt.index('[setups.toolpaths.operation]'); b = txt.index('[setups.toolpaths.dressups]')
    v.lines[s:e] = (txt[:a] + RASTER.format(step=step) + '\n' + txt[b:]).split('\n')
    v.remove_op(23); v.write(f'variants/{name}.toml'); print(name)
raster('r_raster_r1_076', 0.76); raster('r_raster_r1_060', 0.6)
