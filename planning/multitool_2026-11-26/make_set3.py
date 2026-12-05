"""Set 3: the big ball over the whole board, then the R1 only where the big ball cannot shape the ground.
Two families: with the 6 mm rough (prefix through op 21) and without it (prefix through op 19).
New ids must be the next free ids of the base: tool 7, toolpaths 44, 45."""
import mkvariant as mk
def big_tool(v):
    v.add_tool(7, 'R3.175 tapered ball 2F, 6.35 tip (experiment)', 'tapered_ball_nose', 6.35, 7, cutting_length=25.0, taper=1.0, shank=6.35)
BIG = dict(top={'tool_id': 7}, params={'feed_rate': 3999.0, 'spindle_rpm': 12000})
def variant(name, rough, band=None, r1_params=None, big_params=None, r1_whole=False):
    v = mk.Job(); big_tool(v)
    bp = dict(BIG['params']); bp.update(big_params or {})
    v.clone_op(23, 44, 'Front scallop R3 tapered', after_id=23, top=BIG['top'], params=bp, tail=mk.planner_origin(0) if band else None)
    if band or r1_whole:
        v.clone_op(23, 45, 'Front scallop R1 valleys' if band else 'Front scallop R1 whole', after_id=44,
                   top={'stock_source': 'from_remaining_stock', 'boundary_inherit': False} if band else {'stock_source': 'from_remaining_stock'},
                   params=r1_params or {}, boundary=mk.planned_tier_boundary([7, 4], **band) if band else None,
                   tail=mk.planner_origin(1) if band else None)
    v.remove_op(23)
    if not rough: v.remove_op(21)
    v.write(f'variants/{name}.toml'); return name
names = []
for rough, tag in ((True, 'r'), (False, 'n')):
    names += [variant(f'{tag}_big', rough),
              variant(f'{tag}_big_r1band_t075_o04', rough, band=dict(tol=0.075, overlap=0.4)),
              variant(f'{tag}_big_r1band_t075_o08', rough, band=dict(tol=0.075, overlap=0.8)),
              variant(f'{tag}_big_r1band_t150_o04', rough, band=dict(tol=0.15, overlap=0.4)),
              variant(f'{tag}_big_r1band_t075_o04_rings', rough, band=dict(tol=0.075, overlap=0.4), r1_params={'iso_field': False}),
              variant(f'{tag}_big_r1whole', rough, r1_whole=True)]
print('\n'.join(names))
