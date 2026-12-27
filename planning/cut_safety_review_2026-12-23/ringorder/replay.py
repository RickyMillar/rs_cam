import pickle,sys,time,numpy as np
from scipy.spatial import cKDTree
t=sys.argv[1]; R=pickle.load(open(t+'.pkl','rb')); Z=np.load(t+'_nb.npz'); own,nb,W=Z['own'],Z['nb'],Z['W']; N=len(R)
V=[r['P'] for r in R]; lab=np.array([r['label'] for r in R]); reg=np.array([r['region'] for r in R]); clo=np.array([r['closed'] for r in R])
VF,VP,VR=700.,3657/60,240/60   # job: accel, feed, plunge
def leg(d,v,a): 
    d=abs(d); return 0 if d<=0 else (2*np.sqrt(d/a) if d<v*v/a else d/v+v/a)
AZ,VZ,SAFE=320.,1500/60,31.
def hop(g,z0,z1,lift=.63):
    if g>40: return leg(SAFE-z0,VZ,AZ)+leg(g,10000/60,VF)+leg(SAFE-z1-2,VZ,AZ)+leg(2,VR,AZ)
    top=max(z0,z1)+lift; return leg(top-z0,VZ,AZ)+leg(g,VP,VF)+leg(top-z1,VR,AZ)
score_cache=None
def score(pos):
    e=[(nb[:,z]>=0)&(pos[nb[:,z]]<pos[own]) for z in(0,1)]; h=nb>=0; ee=e[0]&e[1]
    return 100*ee.mean(),100*(h[:,0]&h[:,1]&~e[0]&~e[1]).mean(),ee
# ring adjacency weight from samples: frac[k] = dict neighbour->share
adj=[{} for _ in range(N)]; cnt=np.bincount(own,minlength=N)
for z in(0,1):
    for o,n in zip(own,nb[:,z]):
        if n>=0 and n!=o: adj[o][n]=adj[o].get(n,0)+1
def report(name,order,ex,en,dt=0):
    pos=np.empty(N,int); pos[order]=np.arange(N); c,o,ee=score(pos)
    g=[np.hypot(*(en[i][:2]-ex[i-1][:2])) for i in range(1,N)]; g=np.array(g)
    T=sum(hop(g[i-1],ex[i-1][2],en[i][2]) for i in range(1,N))
    j=np.abs(np.diff(lab[order])); rc=(np.diff(reg[order])!=0).sum()
    print(f'{name:34s} closing {c:5.1f}% opening {o:5.1f}% hop sum {g.sum()/1000:5.2f} m retracts {(g>40).sum():3d} link time {T:6.1f} s region changes {rc:3d} py {dt:.0f}s',flush=True)
    return ee
def walk(seeds,phase=0,pick=None,start=0,seedrng=None):
    pts=[];ow=[]
    for k in range(N):
        P=V[k][:-1] if clo[k] else V[k][:1]
        if seeds and clo[k]:
            r=seedrng.integers(len(P)); P=np.roll(P,-r,axis=0); st=max(1,-(-(len(P)+1)//seeds)); P=P[::st]
        pts.append(P[:,:2]); ow.append(np.full(len(P),k))
    pts=np.vstack(pts); ow=np.concatenate(ow); live=np.ones(N,bool); live[start]=False
    m=live[ow]; T=cKDTree(pts[m]); TO=ow[m]; nl=N-1; reb=nl
    cur=start; ex=[V[start][-1]]; en=[V[start][0]]; order=[start]; p=ex[0]
    while nl:
        if nl*2<reb: m=live[ow]; T=cKDTree(pts[m]); TO=ow[m]; reb=nl
        if pick: k=pick(p,T,TO,live,order)
        else:
            K=64
            while True:
                d,i=T.query(p[:2],k=min(K,len(TO))); i=np.atleast_1d(i); d=np.atleast_1d(d); a=live[TO[i]]
                if a.any(): f=np.argmax(a); k=TO[i[f]]; break
                K*=8
        k=int(k); live[k]=False; nl-=1; order.append(k)
        if clo[k]: q=np.argmin(((V[k][:-1,:2]-p[:2])**2).sum(1)); e=V[k][q]; en.append(e); p=e; ex.append(p)
        else: en.append(V[k][0]); p=V[k][-1]; ex.append(p)
    return np.array(order),ex,en
if __name__=='__main__':
    report('emitted',np.arange(N),[v[-1] for v in V],[v[0] for v in V])
    for s in range(3):
        a=time.time(); report(f'16 seeds, phase {s}',*walk(16,seedrng=np.random.default_rng(s)),time.time()-a)
    for n in(64,256): report(f'{n} seeds',*walk(n,seedrng=np.random.default_rng(0)))
    a=time.time(); r=walk(None); ee=report('(a) all points',*r,time.time()-a)
    print(' order labels',lab[r[0]][:60].tolist())
    o=np.bincount(own[ee],minlength=N)*sum(len(v) and np.hypot(*np.diff(v[:,:2],axis=0).T).sum() for v in V)/len(own)
    top=np.argsort(-o)[:15]; print(' closing length by ring (label,region,m)',[(int(lab[k]),int(reg[k]),round(o[k]/1000,2)) for k in top])
    pickle.dump(r,open(t+'_a.pkl','wb'))
