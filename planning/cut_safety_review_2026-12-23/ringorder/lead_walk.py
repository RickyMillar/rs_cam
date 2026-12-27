import pickle,sys,numpy as np
from scipy.spatial import cKDTree
t=sys.argv[1]; mode=sys.argv[2]; R=pickle.load(open(sys.argv[3],'rb')); N=len(R)
rng=np.random.default_rng(7)
V=[r['P'] for r in R]; C=[r['closed'] for r in R]
if 'rand' in mode:
    V=[ (lambda c,k: np.vstack([c[k:],c[:k],c[k:k+1]]))(v[:-1],rng.integers(len(v)-1)) if c else v for v,c in zip(V,C)]
def seeds(k):
    v=V[k]
    if not C[k]: return v[:1,:2]
    n=len(v)
    return v[:-1,:2] if 'all' in mode else np.vstack([v[:1,:2],v[::max(1,-(-n//16)),:2]])
if 'emit' in mode: seq=[(k,V[k]) for k in range(N)]
else:
    S=[seeds(k) for k in range(N)]; trees=[cKDTree(s) for s in S]
    lo=np.array([s.min(0) for s in S]); hi=np.array([s.max(0) for s in S])
    left=np.ones(N,bool); left[0]=False; seq=[(0,V[0])]; p=V[0][-1,:2]
    while left.any():
        idx=np.where(left)[0]                       # box distance bounds the ring distance
        b=np.hypot(*np.maximum(0,np.maximum(lo[idx]-p,p-hi[idx])).T); best=(1e99,-1)
        for j in np.argsort(b,kind='stable'):
            if b[j]>best[0]: break
            d=trees[idx[j]].query(p)[0]
            if (d,idx[j])<best: best=(d,idx[j])
        k=best[1]; left[k]=False; v=V[k]
        if C[k]:
            q=np.argmin(((v[:-1,:2]-p)**2).sum(1)); c=v[:-1]; v=np.vstack([c[q:],c[:q],c[q:q+1]])
        seq.append((k,v)); p=v[-1,:2]
hop=[np.hypot(*(b[1][0,:2]-a[1][-1,:2])) for a,b in zip(seq,seq[1:])]
out=[]
for k,v in seq:
    d=np.diff(v[:,:2],axis=0); l=np.hypot(*d.T)
    for a,dd,ll in zip(v,d,l):
        if ll<1e-9: continue
        n=int(np.ceil(ll/.25)); f=(np.arange(n)+.5)/n
        out.append(np.column_stack([a[0]+dd[0]*f,a[1]+dd[1]*f,np.zeros(n),np.full(n,dd[0]/ll),np.full(n,dd[1]/ll),np.full(n,ll/n)]))
np.save(f'{t}_{mode}.npy',np.vstack(out)); print(t,mode,'rings',N,'hop m %.2f'%(sum(hop)/1000),'hops>40mm',sum(h>40 for h in hop))
