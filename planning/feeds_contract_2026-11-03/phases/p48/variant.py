"""P48: write a variant of the lead proposal with a new set of front finish ops.

The variant replaces the block of toolpath id 23 ("Front scallop finish") with
one block per spec. Each spec is a dict:
  id, name, tool_id, scallop_height, feed (None: leave unset; the run then
  needs --apply-suggest), tier (None: the boundary of id 23; k >= 1: the
  islands of tier k of the ladder `ladder`), ladder, extra (param overrides).
The proposal file is read only; the variant goes to the output path.
usage: from variant import write_variant
"""
import re

SRC = "/home/ricky/personal_repos/rs_cam/planning/rivmap_block_job/nz_wanaka_21_lead_proposal.toml"


def block_of(text, tp_id):
    starts = [m.start() for m in re.finditer(r"^\[\[setups\.toolpaths\]\]\n", text, re.M)]
    for k, s in enumerate(starts):
        if text[s:s + 60].split("\n")[1] == f"id = {tp_id}":
            e = starts[k + 1] if k + 1 < len(starts) else len(text)
            # the last toolpath block of a setup ends where the next [[setups]] starts
            m = re.search(r"^\[\[setups\]\]\n", text[s:e], re.M)
            if m:
                e = s + m.start()
            return s, e
    raise KeyError(tp_id)


def json_toml(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, str):
        return f'"{v}"'
    return str(v)


def make_block(base, spec):
    b = base
    cut = b.find("[setups.toolpaths.feeds_provenance")
    if cut >= 0:
        b = b[:cut]
    b = b.replace("id = 23\n", f"id = {spec['id']}\n", 1)
    b = b.replace('name = "Front scallop finish"', f'name = "{spec["name"]}"', 1)
    b = b.replace("tool_id = 4\n", f"tool_id = {spec['tool_id']}\n", 1)
    if spec.get("kind"):
        # a different op: replace the kind and the whole params table
        s0 = b.find('kind = "scallop"'); e0 = b.find("[setups.toolpaths.dressups]")
        params = "\n".join(f"{k} = {json_toml(v)}" for k, v in spec["params"].items())
        b = b[:s0] + f'kind = "{spec["kind"]}"\n\n[setups.toolpaths.operation.params]\n{params}\n\n' + b[e0:]
        for k, v in spec.get("extra", {}).items():
            val = json_toml(v)
            b, n = re.subn(rf"^{k} = .*$", f"{k} = {val}", b, 1, re.M)
            assert n == 1, k
        return b
    b = re.sub(r"scallop_height = [0-9.e-]+\n", f"scallop_height = {spec['scallop_height']}\n", b, 1)
    if spec.get("feed") is None:
        b = re.sub(r"feed_rate = [0-9.]+\n", "", b, 1)
        b = re.sub(r"plunge_rate = [0-9.]+\n", "", b, 1)
        b = re.sub(r"spindle_rpm = [0-9]+\n", "", b, 1)
    else:
        f, p, rpm = spec["feed"]
        b = re.sub(r"feed_rate = [0-9.]+\n", f"feed_rate = {f}\n", b, 1)
        b = re.sub(r"plunge_rate = [0-9.]+\n", f"plunge_rate = {p}\n", b, 1)
        b = re.sub(r"spindle_rpm = [0-9]+\n", f"spindle_rpm = {rpm}\n", b, 1)
    for k, v in spec.get("extra", {}).items():
        val = f'"{v}"' if isinstance(v, str) else ("true" if v is True else "false" if v is False else v)
        b, n = re.subn(rf"^{k} = .*$", f"{k} = {val}", b, 1, re.M)
        assert n == 1, k
    if spec.get("tier"):
        s = b.find("[setups.toolpaths.boundary]")
        e = b.find("[setups.toolpaths.debug_options]")
        ladder = ", ".join(str(t) for t in spec["ladder"])
        b = b[:s] + f"""[setups.toolpaths.boundary]
enabled = true
containment = "center"
offset = 0.0

[setups.toolpaths.boundary.source.planned_tier_regions]
tool_ids = [{ladder}]
tier = {spec['tier']}
cell_mm = {spec.get('cell_mm', 0.4)}
tolerance_mm = {spec.get('tier_tol', 0.05)}
margin_mm = 0.5
treatment = "{spec.get('treatment', 'slope_compensated')}"

[setups.toolpaths.boundary.source.planned_tier_regions.islands]

""" + b[e:]
    return b


def write_variant(out, specs, disable=()):
    text = open(SRC).read()
    s, e = block_of(text, 23)
    base = text[s:e]
    new = "".join(make_block(base, sp) for sp in specs)
    text = text[:s] + new + text[e:]
    for tp in disable:
        s2, e2 = block_of(text, tp)
        blk = text[s2:e2].replace("enabled = true\n", "enabled = false\n", 1)
        text = text[:s2] + blk + text[e2:]
    open(out, "w").write(text)
    return out


def edit_params(path, edits):
    """edits: {toolpath id: {param key: value}}; each key must occur once in the block."""
    text = open(path).read()
    for tp, kv in edits.items():
        s, e = block_of(text, int(tp))
        blk = text[s:e]
        for k, v in kv.items():
            blk, n = re.subn(rf"^{k} = .*$", f"{k} = {json_toml(v)}", blk, 1, re.M)
            assert n == 1, (tp, k)
        text = text[:s] + blk + text[e:]
    open(path, "w").write(text)
