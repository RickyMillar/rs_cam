"""Stage 0K: pull the samples of one toolpath out of a pretty `simulation.json`
(streamed line by line; the file is many GB) into a compact .npz.

Use: python3 extract_trace.py <simulation.json> <toolpath id> <out.npz>

Columns: move_index, x, y, z, segment_time_s, is_cutting, kin (0 linear,
1 plunge, 2 arc, 3 helix, 4 rapid, 5 other), radial_woc_fraction,
removed_volume_est_mm3, axial_engagement_mm, axial_layer_mm, feed_rate_mm_min,
in_transit_span, source_intent (index into INTENT, -1 = none).
"""
import sys, re, numpy as np
path, tid, out = sys.argv[1], int(sys.argv[2]), sys.argv[3]
INTENT = ['finishing_cut', 'clearing_cut', 'linking', 'retract', 'entry_plunge',
          'entry_ramp', 'entry_helix', 'entry_approach']
KIN = {'linear': 0, 'plunge': 1, 'arc': 2, 'helix': 3, 'rapid': 4}
num = re.compile(r'^\s*"(\w+)": (.*?),?\s*$')
rows = []
cur = None
in_pos = False
pos = []
inside = False  # inside the "samples" array
depth_obj = 0
with open(path, 'r', buffering=1 << 24) as fh:
    for line in fh:
        if not inside:
            if line.strip().startswith('"samples": ['):
                inside = True
            continue
        s = line.strip()
        if s in (']', '],') and cur is None and not in_pos:
            break  # end of samples
        if in_pos:
            if s.startswith(']'):
                in_pos = False
                cur['pos'] = pos
            else:
                pos.append(float(s.rstrip(',')))
            continue
        if s == '{' and cur is None:
            cur = {}
            depth_obj = 1
            continue
        if cur is None:
            continue
        if s.endswith('{'):
            depth_obj += 1
        if s in ('}', '},'):
            depth_obj -= 1
            if depth_obj == 0:
                if cur.get('toolpath_id') == tid:
                    p = cur['pos']
                    rows.append((cur['move_index'], p[0], p[1], p[2], cur['segment_time_s'],
                                 cur['is_cutting'], cur['kin'], cur.get('radial_woc_fraction', 0.0),
                                 cur['removed_volume_est_mm3'], cur['axial_engagement_mm'],
                                 cur.get('axial_layer_mm', 0.0), cur['feed_rate_mm_min'],
                                 cur.get('in_transit_span', 0), cur.get('intent', -1)))
                elif rows:
                    break  # the toolpath's samples are contiguous
                cur = None
            continue
        if s.startswith('"position": ['):
            in_pos = True
            pos = []
            continue
        m = num.match(line)
        if not m:
            continue
        k, v = m.group(1), m.group(2)
        if k == 'toolpath_id':
            cur[k] = int(v)
        elif k == 'move_index':
            cur[k] = int(v)
        elif k in ('segment_time_s', 'radial_woc_fraction', 'removed_volume_est_mm3',
                   'axial_engagement_mm', 'axial_layer_mm', 'feed_rate_mm_min'):
            if k == 'radial_woc_fraction' or k not in cur:
                cur[k] = float(v)
        elif k == 'is_cutting':
            cur[k] = 1 if v == 'true' else 0
        elif k == 'in_transit_span':
            cur[k] = 1 if v == 'true' else 0
        elif k == 'source_intent':
            v = v.strip('"')
            cur['intent'] = INTENT.index(v) if v in INTENT else 99
        elif k == 'cut_kinematics':
            cur['kin'] = KIN.get(v.strip('"'), 5)
a = np.array(rows, dtype=np.float64)
np.savez_compressed(out, s=a)
print('samples', len(a), '->', out)
