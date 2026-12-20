"""Stage 0K: put the trace minutes on the summary basis (the basis of E1).

The summary rebases each cutting sample: segment_time x commanded / emitted
feed of its move, then x one factor per toolpath (integrated kinematic cutting
time / that sum): stock/simulation_cut/reporting.rs rebase_cutting_times.
This script does the same with the emitted feed from the G-code
(gcode_feeds.py; IR move m = G-code move m + 1, checked) and the per-toolpath
cutting_runtime_s of simulation.json.

Use: python3 rebase.py <op.npz> <feeds.npy> <move offset> <cutting_runtime_s> <M0> <analyze samples.npz> <attr json or -> <out.json>
"""
import sys, json, numpy as np
npz, feeds, off, cut_rt, M0, snpz, attr, OUT = sys.argv[1:9]
off = int(off); cut_rt = float(cut_rt); M0 = int(M0)
s = np.load(npz)['s']; F = np.load(feeds)
mv = s[:, 0].astype(int); t = s[:, 4]; cut = s[:, 5]; kin = s[:, 6]; rw = s[:, 7]; vol = s[:, 8]
cmd = s[:, 11]; tr = s[:, 12]; intent = s[:, 13]
fe = F[np.clip(mv + off, 0, len(F) - 1)]
scaled = np.where((cut == 1) & (cmd > 0), np.where(fe > 1e-9, t * cmd / np.where(fe > 1e-9, fe, 1), t), 0.0)
acc = cut_rt / scaled.sum()
w = scaled * acc / 60  # minutes, summary basis
air = (cut == 1) & (rw < 0.02)
ext = mv < M0
run = ext & (cut == 1) & (tr == 0) & ((intent == 0) | (intent == 1))
link = ext & (cut == 1) & (tr == 1)
res = {'accel_factor': acc, 'summary_basis_min': {
    'op_cutting': w.sum(), 'op_air': w[air].sum(),
    'extra_cutting': w[ext].sum(), 'extra_air': w[ext & air].sum(),
    'extra_runs': w[run].sum(), 'extra_runs_air': w[run & air].sum(),
    'extra_runs_air_empty': w[run & air & (vol <= 0)].sum(), 'extra_runs_air_skin': w[run & air & (vol > 0)].sum(),
    'extra_links': w[link].sum(), 'extra_links_air': w[link & air].sum(),
    'extra_links_plunge': w[link & (kin == 1)].sum(), 'extra_links_surface': w[link & (kin != 1)].sum(),
    'finish_cutting': w[(~ext)].sum(), 'finish_air': w[(~ext) & air].sum()}}
S = np.load(snpz)
wr = w[np.where(run)[0]]  # the samples of analyze.py (ri = np.where(run))
assert len(wr) == len(S['k']), (len(wr), len(S['k']))
k, cls, cause = S['k'], S['cls'], S['cause']
tab = {}
for lv in range(1, int(k.max()) + 1):
    for ca in ('tip', 'rim', 'spread'):
        m = (k == lv) & (cause == ca)
        if m.any():
            tab[f'L{lv}:{ca}'] = {c: round(float(wr[m & (cls == c)].sum()), 3) for c in ('air_empty', 'air_skin', 'thin', 'real')}
res['by_level_cause_summary_basis_min'] = tab
ri = np.where(run)[0]
air_r = rw[ri] < 0.02; emp = vol[ri] <= 0
c1 = {}
for j in range(S['n_r'].shape[1]):
    m = k > S['n_r'][:, j]
    c1[f'radius_col_{j}'] = {'drop_min': wr[m].sum(), 'drop_air_min': wr[m & air_r].sum()}
res['C1_drop_summary_basis_min'] = c1
_, inv = np.unique(mv[ri], return_inverse=True)
move_empty = np.bincount(inv, weights=(~emp).astype(float)) == 0
rid = np.cumsum(np.r_[True, np.diff(ri) > 1]) - 1
run_empty = np.bincount(rid, weights=(~emp).astype(float)) == 0
run_air = np.bincount(rid, weights=(~air_r).astype(float)) == 0
res['C3_summary_basis_min'] = {'samples_empty': wr[emp].sum(), 'moves_all_empty': wr[move_empty[inv]].sum(),
                               'runs_all_empty': wr[run_empty[rid]].sum(), 'runs_all_air': wr[run_air[rid]].sum()}
INTENT = ['finishing_cut', 'clearing_cut', 'linking', 'retract', 'entry_plunge', 'entry_ramp', 'entry_helix', 'entry_approach']
KIN = ['linear', 'plunge', 'arc', 'helix', 'rapid', 'other']
lk = {}
for it in np.unique(intent[link]).astype(int):
    for kn in np.unique(kin[link]).astype(int):
        m = link & (intent == it) & (kin == kn)
        if m.any():
            moves = np.unique(mv[m])
            fe_m = fe[m]
            lk[f'{INTENT[it]}:{KIN[kn]}'] = {'min': w[m].sum(), 'trace_min': t[m].sum() / 60, 'moves': int(len(moves)),
                                             'emitted_F_p50': float(np.median(fe_m)), 'commanded_F_p50': float(np.median(cmd[m]))}
res['extra_links_by_intent_kin'] = lk
res['run_lateral_trace_to_summary_ratio'] = float(wr.sum() / (S['ts'].sum() / 60))
json.dump(res, open(OUT, 'w'), indent=1, default=float)
print(json.dumps(res, indent=1, default=float))
