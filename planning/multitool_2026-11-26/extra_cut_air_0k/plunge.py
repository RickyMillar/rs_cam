import sys,re,collections
f,a,b,pref=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),int(sys.argv[4])
P=[0,0,31.0];F=None;mode=None;n=0;prev=None
acc=collections.defaultdict(lambda:[0,0.0,0.0])
for i,l in enumerate(open(f),1):
    if i<a: continue
    if i>b or n>=pref: break
    if l.startswith('('): continue
    t=dict((k,float(v)) for k,v in re.findall(r'([GXYZF])(-?[\d.]+)',l))
    if 'G' in t: mode=int(t['G'])
    if 'F' in t: F=t['F']
    N=[t.get('X',P[0]),t.get('Y',P[1]),t.get('Z',P[2])]
    if N==P: continue
    n+=1
    dxy=((N[0]-P[0])**2+(N[1]-P[1])**2)**.5; dz=N[2]-P[2]
    kind=('R' if mode==0 else 'F')+('z' if dxy<1e-6 else ('s' if abs(dz)>dxy else 'l'))+('d' if dz<0 else 'u')
    if kind=='Fzd':
        k='after_rapid_down' if prev=='Rzd' else ('after_rapid_xy' if prev and prev.startswith('Rl') or prev in('Rld','Rlu') else 'after_fed:'+str(prev))
        c=acc[k]; c[0]+=1; c[1]+=-dz; c[2]+=-dz/(F/60)/60
    prev=kind; P=N
for k,v in sorted(acc.items(),key=lambda x:-x[1][2]): print(k,v[0],round(v[1]),round(v[2],2))
