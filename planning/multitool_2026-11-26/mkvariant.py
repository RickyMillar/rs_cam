"""Make a variant of the wanaka job file by text edits (no TOML writer is installed).

A variant keeps every block of the base file and changes only the tail of setup "3 Front".
Use: import mkvariant as mk; v = mk.Job(); v.add_tool(...); v.clone_op(...); v.write(path)
"""
import re, pathlib
BASE = pathlib.Path(__file__).resolve().parent.parent / 'rivmap_block_job' / 'nz_wanaka_21_lead_proposal.toml'

def _fmt(v):
    if isinstance(v, bool): return 'true' if v else 'false'
    if isinstance(v, str): return '"%s"' % v
    return repr(v)

class Job:
    def __init__(self, base=BASE):
        self.lines = pathlib.Path(base).read_text().split('\n')

    # ---- block finders -------------------------------------------------
    def _tool_blocks(self):
        starts = [i for i, l in enumerate(self.lines) if l == '[[tools]]']
        out = []
        for s in starts:
            e = s + 1
            while e < len(self.lines) and not (self.lines[e].startswith('[') and not self.lines[e].startswith(('[tools.', '[[tools.'))):
                e += 1
            out.append((s, e))
        return out

    def _op_block(self, op_id):
        starts = [i for i, l in enumerate(self.lines) if l == '[[setups.toolpaths]]']
        for s in starts:
            if self.lines[s + 1] == f'id = {op_id}':
                e = s + 1
                while e < len(self.lines) and not (self.lines[e].startswith('[') and not self.lines[e].startswith(('[setups.toolpaths.', '[[setups.toolpaths.'))):
                    e += 1
                return s, e
        raise KeyError(op_id)

    # ---- edits ---------------------------------------------------------
    def add_tool(self, tool_id, name, kind, diameter, tool_number, like=4, flutes=2, cutting_length=20.0, taper=0.0, shank=6.0, stickout=30.0, corner_radius=0.0):
        blocks = self._tool_blocks()
        src = next(b for b in blocks if self.lines[b[0] + 1] == f'id = {like}')
        txt = '\n'.join(self.lines[src[0]:src[1]])
        def sub(key, val, t):
            return re.sub(rf'(?m)^{re.escape(key)} = .*$', f'{key} = {_fmt(val)}', t, count=1)
        for k, v in (('id', tool_id), ('name', name), ('type', kind), ('diameter', float(diameter)), ('shaft_diameter', float(shank)),
                     ('tool_number', tool_number), ('corner_radius_mm', float(corner_radius)), ('corner_radius', float(corner_radius))):
            txt = sub(k, v, txt)
        def sub_fact(table, val, t):
            return re.sub(rf'(?m)(^\[tools\.{table}\]\n)(estimated|stated) = .*$', rf'\g<1>estimated = {_fmt(val)}', t, count=1)
        for tb, v in (('cutting_length', float(cutting_length)), ('taper_half_angle', float(taper)), ('shank_diameter', float(shank)),
                      ('stickout', float(stickout)), ('flute_count', int(flutes))):
            txt = sub_fact(tb, v, txt)
        last = blocks[-1][1]
        self.lines[last:last] = txt.split('\n')

    def op_text(self, op_id):
        s, e = self._op_block(op_id)
        return '\n'.join(self.lines[s:e])

    def remove_op(self, op_id):
        s, e = self._op_block(op_id)
        del self.lines[s:e]

    def insert_op_text(self, txt, after_id):
        _, e = self._op_block(after_id)
        self.lines[e:e] = txt.split('\n')

    def clone_op(self, src_id, new_id, name, after_id, top=None, params=None, dressups=None, kind=None, drop_provenance=True, boundary=None, tail=None):
        """Copy op `src_id` as `new_id`, placed after `after_id`. `top` edits keys of the op header
        (tool_id, stock_source ...), `params` edits or adds keys of [operation.params]."""
        txt = self.op_text(src_id)
        if drop_provenance:
            keep, skip = [], False
            for line in txt.split('\n'):
                if line.startswith('['):
                    skip = line.lstrip('[').startswith('setups.toolpaths.feeds_provenance')
                if not skip: keep.append(line)
            txt = '\n'.join(keep)
        head, rest = txt.split('[setups.toolpaths.operation]', 1)
        head = re.sub(r'(?m)^id = .*$', f'id = {new_id}', head, count=1)
        head = re.sub(r'(?m)^name = .*$', f'name = {_fmt(name)}', head, count=1)
        for k, v in (top or {}).items():
            head, n = re.subn(rf'(?m)^{re.escape(k)} = .*$', f'{k} = {_fmt(v)}', head, count=1)
            if n == 0: head = head.rstrip('\n') + f'\n{k} = {_fmt(v)}\n\n'
        txt = head + '[setups.toolpaths.operation]' + rest
        if kind: txt = re.sub(r'(?m)^kind = .*$', f'kind = {_fmt(kind)}', txt, count=1)
        for section, edits in (('[setups.toolpaths.operation.params]', params), ('[setups.toolpaths.dressups]', dressups)):
            if not edits: continue
            a = txt.index(section); b = txt.find('\n[', a + 1); b = len(txt) if b < 0 else b
            body = txt[a:b]
            for k, v in edits.items():
                if v is None:
                    body = re.sub(rf'(?m)^{re.escape(k)} = .*\n', '', body, count=1); continue
                body, n = re.subn(rf'(?m)^{re.escape(k)} = .*$', f'{k} = {_fmt(v)}', body, count=1)
                if n == 0: body = body.rstrip('\n') + f'\n{k} = {_fmt(v)}\n'
            txt = txt[:a] + body + txt[b:]
        if boundary is not None:   # replace every boundary section of the op by the given text
            keep, skip, put = [], False, False
            for line in txt.split('\n'):
                if line.startswith('['):
                    skip = line.lstrip('[').startswith('setups.toolpaths.boundary')
                    if skip and not put:
                        keep.extend(boundary.rstrip('\n').split('\n') + ['']); put = True
                if not skip: keep.append(line)
            txt = '\n'.join(keep)
        if tail: txt = txt.rstrip('\n') + '\n\n' + tail.rstrip('\n') + '\n'
        self.insert_op_text(txt, after_id)

    def write(self, path):
        pathlib.Path(path).write_text('\n'.join(self.lines))
        import tomllib; tomllib.loads('\n'.join(self.lines))   # the text must still parse
        return path


def planned_tier_boundary(tool_ids, tier=1, cell=0.25, tol=0.075, overlap=0.4, max_regions=24, coarseness=1.0, treatment='slope_compensated', extra=''):
    ids = ', '.join(str(i) for i in tool_ids)
    return f"""[setups.toolpaths.boundary]
enabled = true
containment = "center"
offset = 0.0

[setups.toolpaths.boundary.source.planned_tier_regions]
tool_ids = [{ids}]
tier = {tier}
cell_mm = {cell}
tolerance_mm = {tol}
margin_mm = 0.5
treatment = "{treatment}"

[setups.toolpaths.boundary.source.planned_tier_regions.islands]
coarseness = {coarseness}
overlap_mm = {overlap}
max_regions_per_tier = {max_regions}
rim_erosion_mm = 0.0
{extra}"""

def planner_origin(tier, count=2, plan_id=1):
    return f"[setups.toolpaths.planner_origin]\nplan_id = {plan_id}\ntier = {tier}\ntier_count = {count}\n"
