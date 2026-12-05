"""Set 14: how far do the existing dials go? The land territory with the R1 reading the remaining stock,
rings with a wide intra-pass link, raster with the row link."""
import mkvariant as mk
from make_set3 import big_tool
from make_set5 import RASTER
from make_set8 import swap_op
def variant(name, kind, hook):
    v = mk.Job(); big_tool(v)
    v.clone_op(23, 44, 'Front raster R3 tapered 1.33', after_id=23, top={'tool_id': 7}, tail=mk.planner_origin(0))
    swap_op(v, 44, RASTER.format(step=1.33).replace('feed_rate = 3657.0', 'feed_rate = 3999.0').replace('spindle_rpm = 24000', 'spindle_rpm = 12000'))
    b = mk.planned_tier_boundary([7, 4], tol=0.075, overlap=1.0, max_regions=8, extra='close_radius_mm = 4.0\nmin_region_area_mm2 = 400.0\n')
    v.clone_op(23, 45, f'Front R1 land {kind}', after_id=44, top={'boundary_inherit': False, 'stock_source': 'from_remaining_stock'},
               params={'intra_pass_hookup_mm': hook} if kind == 'rings' else None, boundary=b, tail=mk.planner_origin(1))
    if kind == 'raster': swap_op(v, 45, RASTER.format(step=0.45) + f'hookup_mm = {hook}\n')
    v.remove_op(23); v.remove_op(21); v.write(f'variants/{name}.toml'); print(name)
variant('n_terr4_rest_raster_hook10', 'raster', 10.0); variant('n_terr4_rest_rings_hook3', 'rings', 3.0); variant('n_terr4_rest_rings_hook15', 'rings', 15.0)
