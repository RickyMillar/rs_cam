"""Set 10 (no adaptive 6 mm rough): the 6 mm FLAT end mill of the job (tool 0) as a raster, then the R1 raster."""
import mkvariant as mk
from make_set5 import RASTER
from make_set8 import swap_op
def variant(name, semi, fin=0.45):
    v = mk.Job()
    v.clone_op(23, 44, f'Front raster 6 mm flat {semi}', after_id=23, top={'tool_id': 0})
    swap_op(v, 44, RASTER.format(step=semi).replace('feed_rate = 3657.0', 'feed_rate = 3999.0').replace('spindle_rpm = 24000', 'spindle_rpm = 13669').replace('plunge_rate = 240.0', 'plunge_rate = 1735.0'))
    v.clone_op(23, 45, f'Front raster R1 {fin}', after_id=44); swap_op(v, 45, RASTER.format(step=fin))
    v.remove_op(23); v.remove_op(21); v.write(f'variants/{name}.toml'); print(name)
variant('n_flat150_r1r045', 1.5); variant('n_flat200_r1r045', 2.0)
