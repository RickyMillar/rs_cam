import sys,re,numpy as np
from scipy.spatial import cKDTree
F,a,b,tag=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),sys.argv[4]
pat=re.compile(r'([GXYZIJ])(-?\d*\.?\d+)')
x=y=z=0.;g=0;P=[];fr=0;frag=[]
with open(F) as f:
  for i,l in enumerate(f,1):
    if i<a: continue
    if i>=b: break
    if l[0] in '(;': continue
    w=pat.findall(l); X,Y,Z=x,y,z
    for c,v in w:
      v=float(v)
      if c=='G' and v in(0,1,2,3): g=int(v)
      elif c=='X':X=v
      elif c=='Y':Y=v
      elif c=='Z':Z=v
    if (X,Y,Z)==(x,y,z): continue
    d=np.hypot(X-x,Y-y)
    if g==0: fr+=1
    elif d>1e-4:
      n=max(1,int(np.ceil(d/0.25)))
      t=(np.arange(n)+.5)/n
      for k in t: P.append((x+(X-x)*k,y+(Y-y)*k,z+(Z-z)*k,(X-x)/d,(Y-y)/d,d/n,fr))
    x,y,z=X,Y,Z
P=np.array(P); np.save(f'{sys.argv[5]}/{tag}.npy',P)
print(tag,'samples',len(P),'cut length m',P[:,5].sum()/1000,'rapid groups',len(np.unique(P[:,6])))
