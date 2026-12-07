#!/usr/bin/env python3
"""Attribute FM1 sim-subset changes: committed fixture -> each commit, per cell and column."""
import csv, sys, collections
S='/tmp/claude-1001/s/285534431969/scratchpad/fm1'
REPO='/home/ricky/personal_repos/rs_cam'
FX='crates/rs_cam_core/tests/fixtures/feeds_matrix_2026-09-23'
def load(p):
    rows=list(csv.reader(open(p)))
    return rows[0], rows[1:]
commits=sys.argv[1:]
files=[('blessed',f'{REPO}/{FX}/matrix_2026-09-23_sim.csv')]+[(c,f'{S}/{c}/matrix_2026-09-23_sim.csv') for c in commits]
tabs=[(n,)+load(p) for n,p in files]
hdr=tabs[0][1]
for n,h,r in tabs:
    assert h==hdr,(n,'header differs')
    print(n,'rows',len(r))
keycols=hdr[:4]
print('key',keycols)
def keyed(rows): return {tuple(r[:4]):r for r in rows}
prev_n,_,prev_rows=tabs[0]; prev=keyed(prev_rows)
tot=collections.OrderedDict()
for n,_,rows in tabs[1:]:
    cur=keyed(rows)
    assert cur.keys()==prev.keys(),(n,'row keys differ',set(cur)^set(prev))
    diffs=[]
    for k in prev:
        for i,(a,b) in enumerate(zip(prev[k],cur[k])):
            if a!=b: diffs.append((k,hdr[i],a,b))
    print(f'\n##### {prev_n} -> {n}: {len(diffs)} values differ')
    bycol=collections.Counter(d[1] for d in diffs)
    print('  by column:',dict(bycol))
    for k,c,a,b in diffs:
        print('  ',' | '.join(k),'::',c,'::',a[:110],'->',b[:110])
    prev_n,prev=n,cur
