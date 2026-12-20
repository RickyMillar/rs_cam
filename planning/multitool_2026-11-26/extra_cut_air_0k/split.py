import sys, re, math, json
# usage: split.py file start_line end_line prefix_moves
f, a, b, pref = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
# machine from nz_wanaka_wide_r3_r1_auto.toml lines 65-75
ACC={'x':700.0,'y':700.0,'z':320.0}; VMAX={'x':10000/60,'y':10000/60,'z':1500/60}
def tmove(d, ux,uy,uz, vreq):
    # straight move, start/stop at rest, axis-limited velocity and accel
    v=vreq; acc=1e9
    for u,ax in ((ux,'x'),(uy,'y'),(uz,'z')):
        if abs(u)>1e-12:
            v=min(v,VMAX[ax]/abs(u)); acc=min(acc,ACC[ax]/abs(u))
    da=v*v/acc
    if d>=da: return d/v+v/acc
    return 2*math.sqrt(d/acc)
P={'X':0.0,'Y':0.0,'Z':31.0}; F=None; mode=None
cats={}
def add(k,d,t):
    c=cats.setdefault(k,[0,0.0,0.0]); c[0]+=1; c[1]+=d; c[2]+=t
hops=[0]*8; hopedges=[1,3,6,12,24,48,96]
n=0
with open(f) as fh:
    for i,line in enumerate(fh,1):
        if i<a: continue
        if i>b: break
        if line.startswith('('): continue
        toks=re.findall(r'([GXYZFIJ])(-?[\d.]+)',line)
        if not toks: continue
        new=dict(P); g=None
        for k,v in toks:
            if k=='G': g=int(float(v))
            elif k in 'XYZ': new[k]=float(v)
            elif k=='F': F=float(v)
        if g is not None: mode=g
        if mode not in (0,1,2,3): continue
        dx,dy,dz=new['X']-P['X'],new['Y']-P['Y'],new['Z']-P['Z']
        dxy=math.hypot(dx,dy); d=math.sqrt(dxy*dxy+dz*dz)
        if d<1e-9: P=new; continue
        n+=1
        tag='pref' if n<=pref else 'tail'
        ux,uy,uz=dx/d,dy/d,dz/d
        if mode==0:
            t=tmove(d,ux,uy,uz,1e9)
            if dxy<1e-6: k='rapidZup' if dz>0 else 'rapidZdown'
            else:
                k='rapidXY'
                if tag=='pref':
                    j=0
                    while j<len(hopedges) and dxy>hopedges[j]: j+=1
                    hops[j]+=1
            add(tag+':'+k,d,t)
        else:
            t=d/(F/60)
            if dxy<1e-6: k='fedZdown' if dz<0 else 'fedZup'
            elif abs(dz)>dxy: k='fedSteepDown' if dz<0 else 'fedSteepUp'
            else: k='fedLateral'
            add(tag+':'+k,d,t)
        P=new
out={'moves':n,'cats':{k:[v[0],round(v[1]),round(v[2]/60,2)] for k,v in sorted(cats.items())},
     'hops_le':dict(zip([str(e) for e in hopedges]+['>96'],hops))}
print(json.dumps(out,indent=1))
