"""Finish preparation, step 0: the pictures of the five acceptance tests.

Input: the output of prep_measure.py in <root> (measure.json, thickness_*.npy) and <root>/samples/*.npz.
Output: <root>/fig_depth_map.png, fig_depth_hist.png, fig_thickness.png, fig_paths.png, fig_time.png.

Use: prep_draw.py <root>
"""
import json, os, sys
import numpy as np
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from matplotlib.collections import LineCollection

R1_TIER, BIG_BALL = 45, 44
LEVELS = {46: 1.5, 47: 1.0, 48: 0.5}
VENDOR_DEPTH_MM = None      # read from measure.json when the summary gives the row; else no line is drawn
TITLE = {'base': 'no preparation', 'prep_a': 'prep A (tier boundary, air-cut filter)', 'prep_b': 'prep B (levels 2, 3 on rest regions)',
         'prep_c': 'prep C (probe; all levels on rest regions)', 'prep_d': 'prep D (as C, region margin 2 mm)'}


def load(root):
    res = json.load(open(os.path.join(root, 'measure.json')))
    S = {v: np.load(os.path.join(root, 'samples', v + '.npz')) for v in res['variants'] if os.path.exists(os.path.join(root, 'samples', v + '.npz'))}
    return res, S


def cut(s, tp):
    m = (s['tp'] == tp) & s['cutting'] & np.isfinite(s['ap']) & (s['ap'] > 0)      # the samples that remove material
    return s['x'][m], s['y'][m], s['ap'][m], s['ae'][m]


def depth_map(root, res, S):
    """The depth that each cutting sample of the R1 tier meets, as a map."""
    fig, axs = plt.subplots(1, len(S), figsize=(7 * len(S), 8), sharex=True, sharey=True)
    for ax, (v, s) in zip(np.atleast_1d(axs), S.items()):
        x, y, ap, _ = cut(s, R1_TIER)
        o = np.argsort(ap)
        sc = ax.scatter(x[o], y[o], c=ap[o], s=0.3, cmap='turbo', vmin=0, vmax=3.0, linewidths=0, rasterized=True)
        d = res['variants'][v]['ops'][str(R1_TIER)]
        ax.set_title(f"{TITLE.get(v, v)}\nR1 tier: depth reading max {d['ap_max_mm']:.2f} mm, {d['deeper_than_1mm_samples']} samples over 1 mm", fontsize=10)
        ax.set_aspect('equal'); ax.set_xlabel('x (mm)')
    np.atleast_1d(axs)[0].set_ylabel('y (mm)')
    fig.colorbar(sc, ax=axs, shrink=0.6, label='depth reading of the R1 tier samples (mm)')
    fig.savefig(os.path.join(root, 'fig_depth_map.png'), dpi=110, bbox_inches='tight'); plt.close(fig)


def depth_hist(root, res, S):
    fig, (a, b) = plt.subplots(1, 2, figsize=(15, 5))
    bins = np.linspace(0, 3.2, 129)
    for v, s in S.items():
        _, _, ap, ae = cut(s, R1_TIER)
        a.hist(ap, bins=bins, histtype='step', lw=1.6, label=TITLE.get(v, v))
        b.hist(ae, bins=np.linspace(0, 1, 101), histtype='step', lw=1.6, label=TITLE.get(v, v))
    a.set_yscale('log'); a.set_xlabel('depth reading of the R1 tier samples (mm): the height of the contact, not the layer removed'); a.set_ylabel('cutting samples (log)')
    a.axvline(res['skin_mm'], color='k', ls=':', lw=1); a.text(res['skin_mm'], a.get_ylim()[1], ' skin 0.5', va='top', fontsize=9)
    a.axvline(2.0, color='r', ls='--', lw=1); a.text(2.0, a.get_ylim()[1], ' vendor depth 2.0', va='top', fontsize=9, color='r')
    b.set_yscale('log'); b.set_xlabel('width reading of the R1 tier samples (fraction of the diameter)'); b.set_ylabel('cutting samples (log)')
    a.legend(loc='lower left'); b.legend(loc='lower left'); a.set_title('Acceptance test 1: the depth READING of the final finish'); b.set_title('Acceptance test 1: the width READING of the final finish')
    fig.savefig(os.path.join(root, 'fig_depth_hist.png'), dpi=110, bbox_inches='tight'); plt.close(fig)


def _maps(root, res, stem, key, title, label, out, vmax):
    """One map per variant of a per-cell array on the R1 territory, cropped to the territory.
    Row r of the array is y = r * cell in the frame of the samples, so `origin='lower'` draws x right, y up."""
    have = [v for v in res['variants'] if os.path.exists(os.path.join(root, f'{stem}_{v}.npy'))]
    if not have: return
    arrs = {v: np.load(os.path.join(root, f'{stem}_{v}.npy')) for v in have}
    rr, cc = np.nonzero(np.isfinite(arrs[have[0]])); r0, r1, c0, c1 = rr.min(), rr.max() + 1, cc.min(), cc.max() + 1
    cell = 0.2
    fig, axs = plt.subplots(1, len(have), figsize=(6.4 * len(have), 7.4), sharex=True, sharey=True)
    for ax, v in zip(np.atleast_1d(axs), have):
        im = ax.imshow(arrs[v][r0:r1, c0:c1], origin='lower', cmap='turbo', vmin=0, vmax=vmax, interpolation='nearest',
                       extent=(c0 * cell, c1 * cell, r0 * cell, r1 * cell))
        ax.set_title(TITLE.get(v, v) + '\n' + title(res['variants'][v][key]), fontsize=10)
        ax.set_xlabel('x (mm)')
    np.atleast_1d(axs)[0].set_ylabel('y (mm)')
    fig.colorbar(im, ax=axs, shrink=0.7, label=label)
    fig.savefig(os.path.join(root, out), dpi=120, bbox_inches='tight'); plt.close(fig)


def thickness(root, res):
    _maps(root, res, 'thickness', 'thickness_before_r1',
          lambda d: f"p99 {d['p99']:.2f} mm, max {d['max']:.2f} mm\n{d['cells_over_1.0']} cells over 1.0 mm",
          'stock over the R1 surface before the R1 tier (mm)', 'fig_thickness.png', 2.5)


def removal(root, res):
    _maps(root, res, 'final_removal', 'layer_removed_by_r1',
          lambda d: f"p99 {d['p99']:.2f} mm, max {d['max']:.2f} mm\n{d['cells_over_0.6']} cells over 0.6 mm, {d['cells_over_1.0']} over 1.0 mm",
          'layer that the R1 tier removes (mm)', 'fig_removal.png', 2.5)


def paths(root, res, S, half=12.0):
    """A window on the worst cut of the unprepared R1 tier: the prep paths and their links."""
    w = res['variants']['base']['ops'][str(R1_TIER)]['worst']; cx, cy = w['x'], w['y']
    vs = [v for v in S if v != 'base']
    fig, axs = plt.subplots(1, len(vs) + 1, figsize=(8 * (len(vs) + 1), 8), sharex=True, sharey=True)
    axs = np.atleast_1d(axs)
    x, y, ap, _ = cut(S['base'], R1_TIER)
    m = (abs(x - cx) < half) & (abs(y - cy) < half)
    sc = axs[0].scatter(x[m], y[m], c=ap[m], s=3, cmap='turbo', vmin=0, vmax=3.0, linewidths=0)
    axs[0].set_title('no preparation: depth of the R1 tier cut (mm)\nwindow on its worst cut'); fig.colorbar(sc, ax=axs[0], shrink=0.6)
    colours = {46: '#d62728', 47: '#ff7f0e', 48: '#2ca02c'}
    for ax, v in zip(axs[1:], vs):
        s = S[v]; names = list(s['intents'])
        for tp, colour in colours.items():
            m = s['tp'] == tp
            if not m.any(): continue
            xs, ys, it, mv = s['x'][m], s['y'][m], s['intent'][m], s['move'][m]
            near = (abs(xs - cx) < half * 1.5) & (abs(ys - cy) < half * 1.5)
            seg = np.stack([np.c_[xs[:-1], ys[:-1]], np.c_[xs[1:], ys[1:]]], axis=1)
            fin = (it[1:] == names.index('finishing_cut')) & near[1:] & near[:-1] if 'finishing_cut' in names else np.zeros(len(seg), bool)
            ax.add_collection(LineCollection(seg[fin], colors=colour, linewidths={46: 2.6, 47: 1.6, 48: 0.7}[tp], label=f'level leave {LEVELS[tp]} mm'))
            ax.add_collection(LineCollection(seg[~fin & near[1:] & near[:-1]], colors='k', linewidths=0.4, alpha=0.5, linestyles=':'))
        ax.set_title(f'{TITLE.get(v, v)}\nfed passes by level; dotted black = link, lead and retract moves'); ax.legend(loc='upper right')
    for ax in axs:
        ax.set_xlim(cx - half, cx + half); ax.set_ylim(cy - half, cy + half); ax.set_aspect('equal')
    fig.savefig(os.path.join(root, 'fig_paths.png'), dpi=110, bbox_inches='tight'); plt.close(fig)


def times(root, res):
    """Time per op: the product's own runtime (summary.json; the job file holds the 500/500/270 kinematics).
    The dark part is the share of the sample time that is not a fed pass (links, leads, entries, retracts)."""
    vs = [v for v in res['variants'] if 'product' in res['variants'][v]]
    fig, ax = plt.subplots(figsize=(12, 1.2 + 0.9 * len(vs)))
    for i, v in enumerate(vs):
        d = res['variants'][v]; left = 0.0
        for tp, r in d['product'].items():
            name = 'big ball' if tp == str(BIG_BALL) else 'R1 tier' if tp == str(R1_TIER) else 'prep'
            t = r['runtime_min']
            o = d.get('ops', {}).get(tp)
            link = t * (1 - o['time_cut_min'] / o['time_min']) if o and o['time_min'] > 0 else 0.0
            ax.barh(i, t - link, left=left, color={'big ball': '#7f7f7f', 'R1 tier': '#1f77b4'}.get(name, '#ff7f0e'), edgecolor='w')
            ax.barh(i, link, left=left + t - link, color='k', alpha=0.55, edgecolor='w')
            if t > 3: ax.text(left + t / 2, i, f'{name}\n{t:.1f}', ha='center', va='center', fontsize=8, color='w')
            left += t
        ax.text(left + 1, i, f'{left:.1f} min', va='center')
    ax.set_yticks(range(len(vs))); ax.set_yticklabels([TITLE.get(v, v) for v in vs]); ax.invert_yaxis()
    ax.set_xlabel('time of the finishing ops (min, the 500/500/270 profile). Dark part: links, leads, entries and retracts')
    ax.set_xlim(0, ax.get_xlim()[1] * 1.08)
    fig.savefig(os.path.join(root, 'fig_time.png'), dpi=110, bbox_inches='tight'); plt.close(fig)


if __name__ == '__main__':
    root = sys.argv[1]
    res, S = load(root)
    thickness(root, res); removal(root, res)
    if S:
        depth_map(root, res, S); depth_hist(root, res, S); paths(root, res, S)
    times(root, res)
    print('wrote', [f for f in sorted(os.listdir(root)) if f.startswith('fig_')])
