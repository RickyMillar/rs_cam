"""Zone set 1: one territory, several strategies. The base is the raw hole-fill variant
(`variants/n_valley_rings_fill6400_raw.toml`): big-ball rings (op 44), then the R1 in the planner's
tier-1 regions (op 45). Each variant keeps op 44 and the op 45 boundary, dressups and heights
byte-identical and changes only the op 45 operation block. Output: $S/agent_zone/<name>.toml."""
import os, json, pathlib, mkvariant as mk
OUT = pathlib.Path(os.environ.get('ZONE_OUT', '/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-41d4-4e44-be56-d5dd5295a423/scratchpad/mt/agent_zone'))
BASE = pathlib.Path(__file__).resolve().parent / 'variants' / 'n_valley_rings_fill6400_raw.toml'
F = 3657.0
SCALLOP = """[setups.toolpaths.operation]
kind = "scallop"

[setups.toolpaths.operation.params]
scallop_height = {h}
tolerance = 0.05
direction = "outside_in"
continuous = false
slope_from = 0.0
slope_to = 90.0
feed_rate = {F}
plunge_rate = 240.0
stock_to_leave = 0.0
spindle_rpm = 24000
intra_pass_hookup_mm = 40.0
iso_field = {iso}
ramp_feed_rate = {F}
"""
RASTER = """[setups.toolpaths.operation]
kind = "drop_cutter"

[setups.toolpaths.operation.params]
stepover = {s}
feed_rate = {F}
plunge_rate = 240.0
ramp_feed_rate = {F}
min_z = 0.0
slope_from = 0.0
slope_to = 90.0
spindle_rpm = 24000
hookup_mm = {hook}
"""
# Keys copied from planning/fixtures/rivmap100/rivmap100_tiered_finish.toml (a planner tier op), with
# the planner's own dials (multitool.rs plan_tier_operation): equal-cusp scallop_height, raster_stepover
# = z_step = the equal-cusp stepover, stock_to_leave 0, intra_region_hookup_mm 25, monotone cells on.
UNIFIED = """[setups.toolpaths.operation]
kind = "unified_finish"

[setups.toolpaths.operation.params]
steep_threshold_deg = 45.0
waterline_threshold_deg = 75.0
overlap_mm = 2.0
scallop_height = {h}
tolerance = 0.05
raster_stepover = {s}
z_step = {s}
sampling = 0.5
stock_to_leave = 0.0
feed_rate = {F}
plunge_rate = 240.0
ramp_feed_rate = {F}
spindle_rpm = 24000
pencil_claims = false
min_rest_depth_mm = 0.02
claims_reference = "auto"
territory_clip = false
monotone_cell_decomposition = true
intra_region_hookup_mm = 25.0
crease_hookup_mm = 5.0
"""
def cusp_step(R, h): return 2 * (2 * R * h - h * h) ** 0.5
def cusp_of(R, s): return R - (R * R - (s / 2) ** 2) ** 0.5
def variant(name, block):
    v = mk.Job(BASE)
    s, e = v._op_block(45); txt = '\n'.join(v.lines[s:e])
    a = txt.index('[setups.toolpaths.operation]'); b = txt.index('[setups.toolpaths.dressups]')
    v.lines[s:e] = (txt[:a] + block + '\n' + txt[b:]).split('\n')
    OUT.mkdir(parents=True, exist_ok=True); p = OUT / f'{name}.toml'; v.write(p); print(name, p)
    return {'name': name, 'project': str(p)}
if __name__ == '__main__' and os.environ.get('ZONE_SET', '1') == '1':
    vs = [
        variant('z_rings075', SCALLOP.format(h=0.075, F=F, iso='false')),
        variant('z_iso075', SCALLOP.format(h=0.075, F=F, iso='true')),
        variant('z_raster045', RASTER.format(s=0.45, F=F, hook=10.0)),
        variant('z_raster060', RASTER.format(s=0.60, F=F, hook=10.0)),
        variant('z_unified045', UNIFIED.format(h=round(cusp_of(1.0, 0.45), 4), s=0.45, F=F)),
        variant('z_unified076', UNIFIED.format(h=0.075, s=round(cusp_step(1.0, 0.075), 4), F=F)),
    ]
    json.dump(vs, open(OUT / 'zone1.json', 'w'), indent=1)
# Set 1b (2026-12-06, after set 1): tighter rings, to test whether the rings also beat the unified
# finish (the planner default) at its better surface.
def set1b():
    vs = [variant('z_rings050', SCALLOP.format(h=0.05, F=F, iso='false')),
          variant('z_rings035', SCALLOP.format(h=0.035, F=F, iso='false'))]
    json.dump(vs, open(OUT / 'zone1b.json', 'w'), indent=1)
if __name__ == '__main__' and os.environ.get('ZONE_SET') == '1b':
    set1b()
# Set 2 (2026-12-06): tier 0. Op 44 (the big ball over the whole board) changes; op 45 stays the
# R1 rings 0.075 of z_rings075. The base op 44 is the iso-scallop (iso_field = true), so z_rings075 is
# the iso arm. Plain scallop as plan_tier_operation sets tier 0 (continuous = true, iso_field = false);
# raster block copied from variants/n_terr4_rest_raster_hook10.toml op 44 (stepover 1.33), and 1.00.
# Plus R1 rings at 0.02 (op 45 only), near the planner's default cusp of 0.03.
T0_SCALLOP = SCALLOP.replace('continuous = false', 'continuous = true').replace('intra_pass_hookup_mm = 40.0', 'intra_pass_hookup_mm = 3.0').replace('plunge_rate = 240.0\nstock_to_leave', 'plunge_rate = 240.0\nstock_to_leave')
T0_RASTER = """[setups.toolpaths.operation]
kind = "drop_cutter"

[setups.toolpaths.operation.params]
stepover = {s}
feed_rate = 3999.0
plunge_rate = 240.0
min_z = 0.0
slope_from = 0.0
slope_to = 90.0
spindle_rpm = 12000
"""
def variant44(name, block):
    v = mk.Job(BASE)
    s, e = v._op_block(44); txt = '\n'.join(v.lines[s:e])
    a = txt.index('[setups.toolpaths.operation]'); b = txt.index('[setups.toolpaths.dressups]')
    v.lines[s:e] = (txt[:a] + block + '\n' + txt[b:]).split('\n')
    OUT.mkdir(parents=True, exist_ok=True); p = OUT / f'{name}.toml'; v.write(p); print(name, p)
    return {'name': name, 'project': str(p)}
def set2():
    t0s = T0_SCALLOP.format(h=0.075, F=3999.0, iso='false').replace('spindle_rpm = 24000', 'spindle_rpm = 12000')
    vs = [variant44('t0_scallop075', t0s),
          variant44('t0_raster133', T0_RASTER.format(s=1.33)),
          variant44('t0_raster100', T0_RASTER.format(s=1.00)),
          variant('z_rings020', SCALLOP.format(h=0.02, F=F, iso='false'))]
    json.dump(vs, open(OUT / 'zone2.json', 'w'), indent=1)
if __name__ == '__main__' and os.environ.get('ZONE_SET') == '2':
    set2()
