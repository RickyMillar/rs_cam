"""Set 8 (no 6 mm rough, prefix through op 19): a big-ball raster takes the place of the 6 mm rough,
then the R1 raster finishes."""
import mkvariant as mk
from make_set3 import big_tool
from make_set5 import RASTER
def swap_op(v, op_id, body):
    s, e = v._op_block(op_id); txt = '\n'.join(v.lines[s:e])
    a = txt.index('[setups.toolpaths.operation]'); b = txt.index('[setups.toolpaths.dressups]')
    v.lines[s:e] = (txt[:a] + body + '\n' + txt[b:]).split('\n')
def variant(name, semi=None, fin=0.45):
    v = mk.Job(); big_tool(v); after = 23; nid = 44
    if semi:
        v.clone_op(23, nid, f'Front raster R3 tapered {semi}', after_id=after, top={'tool_id': 7})
        swap_op(v, nid, RASTER.format(step=semi).replace('feed_rate = 3657.0', 'feed_rate = 3999.0').replace('spindle_rpm = 24000', 'spindle_rpm = 12000'))
        after = nid; nid += 1
    v.clone_op(23, nid, f'Front raster R1 {fin}', after_id=after); swap_op(v, nid, RASTER.format(step=fin))
    v.remove_op(23); v.remove_op(21); v.write(f'variants/{name}.toml'); print(name)
variant('n_semi200_r1r045', 2.0); variant('n_semi133_r1r045', 1.33); variant('n_r1r045_alone', None)
