import sys; from replay import *
def cands(p,T,TO,live,K=3000):
    while True:
        d,i=map(np.atleast_1d,T.query(p[:2],k=min(K,len(TO)))); o=TO[i]; m=live[o]; 
        if m.any() or K>=len(TO): break
        K*=8
    d,i,o,m=map(np.atleast_1d,(d,i,o,m)); return d[m],i[m],o[m],T.data[i[m]]
def zof(k,xy):
    P=V[k][:-1] if clo[k] else V[k][:1]; return P[np.argmin(((P[:,:2]-xy)**2).sum(1)),2]
vis=None
def frontier(k,vs): return (not adj[k]) or any(n in vs for n in adj[k])
def mk(time_cost,front):
    st={'v':set([0]),'n':0}
    def pick(p,T,TO,live,order):
        st['v'].add(order[-1]); d,i,o,xy=cands(p,T,TO,live); u,f=np.unique(o,return_index=True)
        # f = first (nearest) point per ring because query is sorted
        c=[]
        for k,a in zip(u,f):
            g=d[a]; cost=hop(g,p[2],zof(k,xy[a])) if time_cost else g
            c.append(((0 if (not front or frontier(k,st['v'])) else 1),cost,k))
        b=min(c)
        if front and b[0]==1:
            # widen: any frontier ring anywhere inside the 40 mm hookup
            j=T.query_ball_point(p[:2],40.); oo=np.unique(TO[j]); 
            w=[k for k in oo if live[k] and frontier(k,st['v'])]
            if w:
                best=[]
                for k in w:
                    P=V[k][:-1] if clo[k] else V[k][:1]; dd=np.hypot(*(P[:,:2]-p[:2]).T); q=dd.argmin(); best.append((hop(dd[q],p[2],P[q,2]) if time_cost else dd[q],k))
                return min(best)[1]
        return b[2]
    return pick
slf=(nb[:,0]==own)|(nb[:,1]==own); print('samples with the SAME ring as a neighbour %.2f%%'%(100*slf.mean()))
ra=walk(None); report('(a) all points, distance',*ra)
rb=walk(None,pick=mk(True,False)); report('(b) all points, hop time',*rb)
rc=walk(None,pick=mk(False,True)); report('(a+c) distance, frontier first',*rc)
rd=walk(None,pick=mk(True,True)); ee=report('(b+c) time, frontier first',*rd)
# start-ring sensitivity
if t=='t1':
    rng=np.random.default_rng(0); q=[]
    for s in rng.choice(N,8,replace=False): report(f'(a) start ring {lab[s]}',*walk(None,start=int(s)))
# stride bound: every s mm
def strided(sp):
    global V
    import replay
    pts=0
    old=replay.V
    # keep each k-th vertex by arc length sp, only for the pick
    PT=[];OW=[]
    for k in range(N):
        P=V[k][:-1] if clo[k] else V[k][:1]
        if clo[k]:
            L=np.concatenate([[0],np.cumsum(np.hypot(*np.diff(P[:,:2],axis=0).T))]); a=np.floor(L/sp); P=P[np.concatenate([[True],np.diff(a)>0])]
        PT.append(P[:,:2]); OW.append(np.full(len(P),k))
    PT=np.vstack(PT); OW=np.concatenate(OW); tr={'T':cKDTree(PT)}
    def pick(p,T,TO,live,order):
        K=64
        while True:
            d,i=tr['T'].query(p[:2],k=min(K,len(OW))); a=live[OW[i]]
            if a.any(): return OW[i[np.argmax(a)]]
            K*=8
    return len(PT),pick
for sp in(.5,1.,2.,5.):
    n,pk=strided(sp); report(f'points each {sp} mm ({n})',*walk(None,pick=pk))
print('vertices',sum(map(len,V)))
