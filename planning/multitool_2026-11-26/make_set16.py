"""Set 16: the pencil as a second layer of finishing. The R1 finish as cut on 2026-11-25, then an R0.5
tapered ball pencil that reads what the R1 left (rest detector, reference tool = the R1). Lead arcs off,
ramp feed at the cut feed. Prefix through op 21 (the 6 mm rough); the tail is op 23, the pencil, op 24."""
import mkvariant as mk
PENCIL = """[setups.toolpaths.operation]
kind = "pencil"

[setups.toolpaths.operation.params]
bitangency_angle = 160.0
min_cut_length = {mcl}
hookup_distance = {hook}
num_offset_passes = {npass}
offset_stepover = 0.4
sampling = 0.2
feed_rate = 2438.0
plunge_rate = 240.0
ramp_feed_rate = 2438.0
stock_to_leave = 0.0
min_valley_depth = {mvd}
bisector_strength = 1.0
reference_tool_diameter = 2.0
detector = "rest_depth"
valley_saliency = 0.15
curvature_smoothing = 4
rest_cell_mm = 0.1
route_width_factor = 2.0
reference_tool_id = 4
spindle_rpm = 24000
"""
def variant(name, **kw):
    v = mk.Job()
    v.add_tool(7, 'R0.5 tapered ball 2F (experiment)', 'tapered_ball_nose', 1.0, 7, cutting_length=15.0, taper=5.7106, shank=6.0)
    v.clone_op(23, 44, 'Front pencil R0.5 rest finish', after_id=23, top={'tool_id': 7, 'stock_source': 'from_remaining_stock'}, dressups={'lead_in_out': False})
    s, e = v._op_block(44); txt = '\n'.join(v.lines[s:e])
    a = txt.index('[setups.toolpaths.operation]'); b = txt.index('[setups.toolpaths.dressups]')
    v.lines[s:e] = (txt[:a] + PENCIL.format(**kw) + '\n' + txt[b:]).split('\n')
    v.write(f'variants/{name}.toml'); print(name)
variant('r_pencil05_p1_d05', mcl=2.0, hook=5.0, npass=1, mvd=0.05)
variant('r_pencil05_p1_d10', mcl=2.0, hook=5.0, npass=1, mvd=0.1)
variant('r_pencil05_p3_d10', mcl=2.0, hook=5.0, npass=3, mvd=0.1)
variant('r_pencil05_p1_d10_long', mcl=6.0, hook=10.0, npass=1, mvd=0.1)
