"""Read the cut samples of a simulation artifact (`simulation.json`, about 2.7 GB) as a stream.

The artifact comes from `rs_cam_cli project <file> --setup "3 Front" --summary --sim-artifact`.
The file is too large for `json.load`. This script reads the `samples` array with a regex, in blocks.

Use: sim_samples.py <simulation.json> <out.npz> [toolpath id ...]
Output arrays (one row per sample of the stated toolpaths, or of all toolpaths):
  tp, move, x, y, z, cutting (0/1), feed, ap (axial_doc_mm), ae (radial_woc_fraction), dt (segment_time_s),
  intent (index into `intents`), kin (index into `kinematics`).
"""
import re, sys, numpy as np

NUM = rb'(-?[0-9.eE+-]+|null)'
PAT = re.compile(
    rb'"toolpath_id":\s*(\d+),\s*"move_index":\s*(\d+),\s*"sample_index":\s*\d+,\s*'
    rb'"position":\s*\[\s*' + NUM + rb',\s*' + NUM + rb',\s*' + NUM + rb'\s*\],\s*'
    rb'"cumulative_time_s":\s*' + NUM + rb',\s*"segment_time_s":\s*' + NUM + rb',\s*'
    rb'"is_cutting":\s*(true|false),\s*"cut_kinematics":\s*"([a-z_]+)",\s*"feed_rate_mm_min":\s*' + NUM + rb',.*?'
    rb'"axial_doc_mm":\s*' + NUM + rb',.*?"radial_woc_fraction":\s*' + NUM + rb',.*?'
    rb'"source_intent":\s*(?:"([a-z_]+)"|null)',
    re.S)


def f(b):
    return float('nan') if b == b'null' else float(b)


def read(path, keep=None, block=64 << 20):
    cols = {k: [] for k in ('tp', 'move', 'x', 'y', 'z', 'cutting', 'feed', 'ap', 'ae', 'dt', 'intent', 'kin')}
    intents, kins = {}, {}
    with open(path, 'rb') as fh:
        buf = b''
        started = False
        while True:
            chunk = fh.read(block)
            if not chunk:
                break
            buf += chunk
            if not started:
                i = buf.find(b'"samples": [')
                if i < 0:
                    buf = buf[-32:]
                    continue
                buf = buf[i:]
                started = True
            last = 0
            for m in PAT.finditer(buf):
                last = m.end()
                tp = int(m.group(1))
                if keep and tp not in keep:
                    continue
                cols['tp'].append(tp); cols['move'].append(int(m.group(2)))
                cols['x'].append(f(m.group(3))); cols['y'].append(f(m.group(4))); cols['z'].append(f(m.group(5)))
                cols['dt'].append(f(m.group(7))); cols['cutting'].append(m.group(8) == b'true')
                cols['kin'].append(kins.setdefault(m.group(9).decode(), len(kins)))
                cols['feed'].append(f(m.group(10))); cols['ap'].append(f(m.group(11))); cols['ae'].append(f(m.group(12)))
                cols['intent'].append(intents.setdefault((m.group(13) or b'none').decode(), len(intents)))
            buf = buf[last:]
    out = {k: np.asarray(v, dtype=(np.int32 if k in ('tp', 'move', 'intent', 'kin') else bool if k == 'cutting' else np.float32))
           for k, v in cols.items()}
    out['intents'] = np.array(sorted(intents, key=intents.get))
    out['kinematics'] = np.array(sorted(kins, key=kins.get))
    return out


if __name__ == '__main__':
    keep = set(int(a) for a in sys.argv[3:]) or None
    o = read(sys.argv[1], keep)
    np.savez_compressed(sys.argv[2], **o)
    for tp in np.unique(o['tp']):
        m = o['tp'] == tp
        c = m & o['cutting']
        print(f'toolpath {tp}: {m.sum()} samples, {c.sum()} cutting, max ap {np.nanmax(o["ap"][m]):.3f} mm, max ae {np.nanmax(o["ae"][m]):.3f}')
