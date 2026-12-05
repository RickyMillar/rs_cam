"""Set 13: the territory split with the raster row link ON (`hookup_mm`), big-ball raster at 1.33."""
import mkvariant as mk
from make_set3 import big_tool
from make_set5 import RASTER
from make_set8 import swap_op
def variant(name, hook, close=4.0, big_step=1.33, fin=0.45):
    v = mk.Job(); big_tool(v)
    v.clone_op(23, 44, f'Front raster R3 tapered {big_step}', after_id=23, top={'tool_id': 7}, tail=mk.planner_origin(0))
    swap_op(v, 44, RASTER.format(step=big_step).replace('feed_rate = 3657.0', 'feed_rate = 3999.0').replace('spindle_rpm = 24000', 'spindle_rpm = 12000'))
    b = mk.planned_tier_boundary([7, 4], tol=0.075, overlap=1.0, max_regions=8, extra=f'close_radius_mm = {close}\nmin_region_area_mm2 = 400.0\n')
    v.clone_op(23, 45, f'Front R1 land raster {fin}', after_id=44, top={'boundary_inherit': False}, boundary=b, tail=mk.planner_origin(1))
    swap_op(v, 45, RASTER.format(step=fin) + f'hookup_mm = {hook}\n')
    v.remove_op(23); v.remove_op(21); v.write(f'variants/{name}.toml'); print(name)
variant('n_terr4_raster_hook3', 3.0); variant('n_terr4_raster_hook10', 10.0); variant('n_terr6_raster_hook10', 10.0, close=6.0)
