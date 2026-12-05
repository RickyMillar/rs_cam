"""Set 12: the territory split. The planner regions are closed at a coarse scale (4 mm), so the R1 owns
the land as a few large pieces and the big ball owns the sea and the wide valley floors."""
import mkvariant as mk
from make_set3 import big_tool
from make_set5 import RASTER
from make_set8 import swap_op
def variant(name, r1, close=4.0, big_step=1.0, overlap=1.0, tol=0.075, min_area=400.0):
    v = mk.Job(); big_tool(v)
    v.clone_op(23, 44, f'Front raster R3 tapered {big_step}', after_id=23, top={'tool_id': 7}, tail=mk.planner_origin(0))
    swap_op(v, 44, RASTER.format(step=big_step).replace('feed_rate = 3657.0', 'feed_rate = 3999.0').replace('spindle_rpm = 24000', 'spindle_rpm = 12000'))
    b = mk.planned_tier_boundary([7, 4], tol=tol, overlap=overlap, max_regions=8, extra=f'close_radius_mm = {close}\nmin_region_area_mm2 = {min_area}\n')
    v.clone_op(23, 45, f'Front R1 land {r1}', after_id=44, top={'boundary_inherit': False}, boundary=b, tail=mk.planner_origin(1))
    if r1 == 'raster': swap_op(v, 45, RASTER.format(step=0.45))
    v.remove_op(23); v.remove_op(21); v.write(f'variants/{name}.toml'); print(name)
variant('n_terr4_raster', 'raster'); variant('n_terr4_rings', 'rings'); variant('n_terr2_raster', 'raster', close=2.0)
