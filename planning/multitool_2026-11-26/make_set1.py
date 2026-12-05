import mkvariant as mk
def tools(v):
    v.add_tool(7, '6 mm ball nose 2F (experiment)', 'ball_nose', 6.0, 7, cutting_length=20.0)
    v.add_tool(8, '4 mm ball nose 2F (experiment)', 'ball_nose', 4.0, 8, cutting_length=16.0)
# whole board with one bigger ball instead of the R1
for name, tid, rpm in (('r3_only', 7, 18000), ('r2_only', 8, 24000)):
    v = mk.Job(); tools(v)
    v.clone_op(23, 30, f'Front scallop {name}', after_id=23, top={'tool_id': tid}, params={'feed_rate': 3999.0, 'spindle_rpm': rpm})
    v.remove_op(23); v.write(f'variants/{name}.toml')
# R3 over the whole board, then the unchanged R1 finish: does the R1 run faster on a clean surface?
v = mk.Job(); tools(v)
v.clone_op(23, 30, 'Front scallop R3 first', after_id=21, top={'tool_id': 7}, params={'feed_rate': 3999.0, 'spindle_rpm': 18000})
v.write('variants/r3_then_r1.toml')
print('ok')
