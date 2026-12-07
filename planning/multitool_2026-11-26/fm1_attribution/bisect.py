#!/usr/bin/env python3
"""Bisect the 5 FM1 sim values that moved between the last bless and be6dfe3b9."""
import csv, subprocess, os, sys
S='/tmp/claude-1001/s/285534431969/scratchpad/fm1'
REPO='/home/ricky/personal_repos/rs_cam'
BLESSED=f'{REPO}/crates/rs_cam_core/tests/fixtures/feeds_matrix_2026-09-23/matrix_2026-09-23_sim.csv'
def load(p):
    r=list(csv.reader(open(p))); return r[0],{tuple(x[:4]):x for x in r[1:]}
H,B=load(BLESSED)
TARGETS={
 'A profile_mdf_depth_cap':[(('EndMill','6.0000','Profile','mdf'),'depth_cap_mm')],
 'B1 ball_scallop_soft_power':[(('BallNose','6.0000','Scallop','softwood'),'power_peak_kw')],
 'B2 taper_scallop_soft_force':[(('TaperedBallNose','6.0000','Scallop','softwood'),'force_peak_n')],
 'B3 taper_scallop_hard_defl':[(('TaperedBallNose','6.0000','Scallop','hardwood'),'deflection_peak_mm')],
 'B4 taper_scallop_hard_force':[(('TaperedBallNose','6.0000','Scallop','hardwood'),'force_peak_n')],
}
commits=subprocess.check_output(['git','-C',REPO,'rev-list','--reverse','--abbrev-commit','--abbrev=9','17b059da4..be6dfe3b9','--','crates'],text=True).split()
commits=['17b059da4']+commits   # index 0 = the bless (good by definition)
def table(c):
    p=f'{S}/{c}/matrix_2026-09-23_sim.csv'
    if c=='17b059da4': return B
    if not os.path.exists(p):
        subprocess.run([f'{S}/run_fm1.sh',c],stdout=open(f'{S}/bisect_runs.log','a'),stderr=subprocess.STDOUT,check=True)
    return load(p)[1]
def moved(c,t):
    T=table(c)
    return any(T[k][H.index(col)]!=B[k][H.index(col)] for k,col in TARGETS[t])
for t in TARGETS:
    lo,hi=0,len(commits)-1   # lo good, hi bad
    assert moved(commits[hi],t)
    while hi-lo>1:
        mid=(lo+hi)//2
        if moved(commits[mid],t): hi=mid
        else: lo=mid
    k,col=TARGETS[t][0]
    v0=B[k][H.index(col)]; v1=table(commits[hi])[k][H.index(col)]; vend=table(commits[-1])[k][H.index(col)]
    print(f'RESULT {t}: first moved at {commits[hi]} (parent side {commits[lo]}): {v0} -> {v1}; at be6dfe3b9: {vend}',flush=True)
print('BISECT DONE',flush=True)
