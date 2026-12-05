"""Set 15, no code: the entry dials. Lead arcs off and the ramp feed at the cut feed, on three rest passes."""
import re, pathlib
def derive(src, dst, ramp=True):
    t = pathlib.Path(f'variants/{src}.toml').read_text(); a = t.index('\nid = 45\n'); b = t.find('\n[[setups.toolpaths]]', a)
    blk = t[a:b]
    blk = blk.replace('lead_in_out = true', 'lead_in_out = false', 1)
    if ramp: blk = blk.replace('[setups.toolpaths.dressups]', 'ramp_feed_rate = 3657.0\n\n[setups.toolpaths.dressups]', 1).replace('\n\nramp_feed_rate', '\nramp_feed_rate', 1)
    pathlib.Path(f'variants/{dst}.toml').write_text(t[:a] + blk + t[b:]); print(dst)
derive('n_big_pencil_p3', 'n_big_pencil_p3_nolead'); derive('n_terr4_rest_rings_hook3', 'n_terr4_rest_rings_nolead'); derive('n_big_r1band_t075_o04_rings', 'n_valley_rings_nolead')
