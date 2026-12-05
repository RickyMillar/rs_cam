import mkvariant as mk
# The big tool as a tapered ball with a 6.35 mm tip (R3.175): the printed Amana ZrN tapered chart
# gives it 0.178-0.229 mm/tooth in hardwood; the 6 mm ball-nose finish row of the app is an
# unsourced x0.2 reduction (0.04 mm/tooth) and capped set 1 to about 1400 mm/min.
def tools(v):
    v.add_tool(7, 'R3.175 tapered ball 2F, 6.35 tip (experiment)', 'tapered_ball_nose', 6.35, 7, cutting_length=25.0, taper=1.0, shank=6.35)
BIG = dict(top={'tool_id': 7}, params={'feed_rate': 3999.0, 'spindle_rpm': 12000})
v = mk.Job(); tools(v); v.clone_op(23, 30, 'Front scallop R3 tapered', after_id=23, **BIG); v.remove_op(23); v.write('variants/r3t_only.toml')
v = mk.Job(); tools(v); v.clone_op(23, 30, 'Front scallop R3 tapered', after_id=21, **BIG); v.write('variants/r3t_then_r1.toml')
v = mk.Job(); tools(v); v.clone_op(23, 30, 'Front scallop R3 tapered, no 6 mm rough', after_id=21, **BIG); v.remove_op(21); v.remove_op(23); v.write('variants/no3d_r3t_only.toml')
print('ok')
