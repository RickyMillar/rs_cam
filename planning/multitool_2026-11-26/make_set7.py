"""Set 7: the big ball as straight raster lines (finish, and a coarse semi-finish)."""
import mkvariant as mk
from make_set3 import big_tool
from make_set5 import RASTER
def big_raster(name, step, rough=True):
    v = mk.Job(); big_tool(v); v.clone_op(23, 44, f'Front raster R3 tapered {step}', after_id=23, top={'tool_id': 7})
    s, e = v._op_block(44); txt = '\n'.join(v.lines[s:e])
    a = txt.index('[setups.toolpaths.operation]'); b = txt.index('[setups.toolpaths.dressups]')
    body = RASTER.format(step=step).replace('feed_rate = 3657.0', 'feed_rate = 3999.0').replace('spindle_rpm = 24000', 'spindle_rpm = 12000')
    v.lines[s:e] = (txt[:a] + body + '\n' + txt[b:]).split('\n')
    v.remove_op(23)
    if not rough: v.remove_op(21)
    v.write(f'variants/{name}.toml'); print(name)
big_raster('r_bigraster_133', 1.33); big_raster('r_bigraster_100', 1.0)
