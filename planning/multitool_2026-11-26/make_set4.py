"""Set 4: after the big ball, the R1 cuts only the valleys: the app's pencil op (rest detector against
the big ball), and offset rings in the planned regions. No 6 mm rough (prefix through op 19)."""
import mkvariant as mk, re
from make_set3 import big_tool, BIG
PENCIL = """[setups.toolpaths.operation]
kind = "pencil"

[setups.toolpaths.operation.params]
bitangency_angle = 160.0
min_cut_length = {mcl}
hookup_distance = {hook}
num_offset_passes = {npass}
offset_stepover = {step}
sampling = 0.3
feed_rate = 3657.0
plunge_rate = 240.0
stock_to_leave = 0.0
min_valley_depth = {mvd}
bisector_strength = 1.0
reference_tool_diameter = 6.35
detector = "rest_depth"
valley_saliency = 0.15
curvature_smoothing = 4
rest_cell_mm = 0.2
route_width_factor = 2.0
reference_tool_id = 7
spindle_rpm = 24000
"""
def pencil_variant(name, **kw):
    v = mk.Job(); big_tool(v)
    v.clone_op(23, 44, 'Front scallop R3 tapered', after_id=23, top=BIG['top'], params=BIG['params'])
    v.clone_op(23, 45, 'Front pencil R1 valleys', after_id=44, top={'stock_source': 'from_remaining_stock'})
    s, e = v._op_block(45); txt = '\n'.join(v.lines[s:e])
    a = txt.index('[setups.toolpaths.operation]'); b = txt.index('[setups.toolpaths.dressups]')
    v.lines[s:e] = (txt[:a] + PENCIL.format(**kw) + '\n' + txt[b:]).split('\n')
    v.remove_op(23); v.remove_op(21); v.write(f'variants/{name}.toml'); print(name)
pencil_variant('n_big_pencil_p3', mcl=2.0, hook=5.0, npass=3, step=0.6, mvd=0.075)
pencil_variant('n_big_pencil_p6', mcl=2.0, hook=5.0, npass=6, step=0.6, mvd=0.075)
pencil_variant('n_big_pencil_p3_h15', mcl=4.0, hook=15.0, npass=3, step=0.6, mvd=0.075)
