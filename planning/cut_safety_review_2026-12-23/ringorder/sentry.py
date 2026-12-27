import numpy as np
def ring(r,n,ph): a=ph+2*np.pi*np.arange(n)/n; P=np.c_[r*np.cos(a),r*np.sin(a)]; return np.vstack([P,P[:1]])
def walk(R,seeds):
    n=len(R); live=set(range(1,n)); q=[0]; p=R[0][-1]
    C=[]
    for P in R:
        if seeds==0: s=P[:-1]
        elif seeds==1: s=P[:1]
        else: st=-(-len(P)//seeds); s=np.vstack([P[:1],P[::st]])
        C.append(s)
    while live:
        k=min(live,key=lambda j:(np.hypot(*(C[j]-p).T).min(),j)); live.remove(k); q.append(k); B=R[k][:-1]; p=B[np.hypot(*(B-p).T).argmin()]
    return q
def closing(q,adj): 
    pos={k:i for i,k in enumerate(q)}; return [k for k in q if len(adj[k])==2 and all(pos[a]<pos[k] for a in adj[k])]
for M,pitch,n in((24,.5,240),(24,.5,480),(40,.4,360)):
    R0=20.; stv=-(-(n+1)//16)
    for step in(stv//2,stv//3,7):
        R=[ring(R0-pitch*k,n,2*np.pi*k*step/n) for k in range(M)]; adj={k:[a for a in(k-1,k+1) if 0<=a<M] for k in range(M)}
        for s in(16,1,0): q=walk(R,s); print('disc',M,pitch,n,'step',step,'seeds',s or 'all','in order',q==list(range(M)),'closing',len(closing(q,adj)),q[:12])
    # annulus: outer family goes in, hole family goes out, emitted alternately
    H=M//2; rr=[];ph=[]
    for i in range(H): rr+=[R0-pitch*i,R0-pitch*(2*H-1)+pitch*i]
    R=[ring(r,n,2*np.pi*k*(stv//2)/n) for k,r in enumerate(rr)]; s_=np.argsort(rr)[::-1]; adj={int(k):[int(s_[j]) for j in(i-1,i+1) if 0<=j<M] for i,k in enumerate(s_)}
    for s in(16,1,0): q=walk(R,s); print(' annulus',M,'seeds',s or 'all','monotone',q==[int(x) for x in s_],'closing',len(closing(q,adj)))
