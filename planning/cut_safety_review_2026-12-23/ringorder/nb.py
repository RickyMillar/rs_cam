import pickle,sys,numpy as np
from scipy.spatial import cKDTree
t,Rad=sys.argv[1],float(sys.argv[2]); R=pickle.load(open(t+'.pkl','rb'))
S=[]
for k,r in enumerate(R):
    P=r['P'][:,:2]; d=np.diff(P,axis=0); L=np.hypot(*d.T); m=L>1e-6; P0=P[:-1][m]; d=d[m]; L=L[m]
    if not len(L): continue
    n=np.maximum(1,np.ceil(L/.2).astype(int)); idx=np.repeat(np.arange(len(L)),n)
    c=np.concatenate([[0],np.cumsum(n)[:-1]]); fr=(np.arange(n.sum())-np.repeat(c,n)+.5)/n[idx]
    q=P0[idx]+d[idx]*fr[:,None]; tt=d[idx]/L[idx][:,None]
    s=np.repeat(np.concatenate([[0],np.cumsum(L)[:-1]]),n)+fr*L[idx]
    S.append(np.c_[q,tt,L[idx]/n[idx],np.full(len(q),k),s])
S=np.vstack(S); print(t,'samples',len(S)); T=cKDTree(S[:,:2]); rng=np.random.default_rng(1)
I=rng.choice(len(S),60000,replace=False,p=S[:,4]/S[:,4].sum()); out=np.full((len(I),2),-1,int); W=np.zeros((len(I),2))
for a,i in enumerate(I):
    J=np.array(T.query_ball_point(S[i,:2],Rad)); same=S[J,5]==S[i,5]
    J=J[~(same&(np.abs(S[J,6]-S[i,6])<3*Rad))]
    if not len(J): continue
    dx=S[J,:2]-S[i,:2]; u=S[i,2:4]; al=dx@u; ac=dx[:,0]*-u[1]+dx[:,1]*u[0]
    k=(np.abs(al)<.3)&(np.abs(ac)>.05)&(np.abs(S[J,2:4]@u)>.8); J=J[k]; ac=ac[k]
    for z,sg in enumerate((1,-1)):
        m=ac*sg>0
        if m.any(): q=np.argmin(np.where(m,np.abs(ac),9e9)); out[a,z]=int(S[J[q],5]); W[a,z]=abs(ac[q])
np.savez(t+'_nb.npz',own=S[I,5].astype(int),nb=out,W=W,xy=S[I,:2])
def score(pos):
    own=S[I,5].astype(int); e=[(out[:,z]>=0)&(pos[out[:,z]]<pos[own]) for z in(0,1)]; h=(out>=0)
    ee=e[0]&e[1]; ll=h[:,0]&h[:,1]&~e[0]&~e[1]; return ee,ll
ee,ll=score(np.arange(len(R))); print('emitted order: closing %.1f%% opening %.1f%% strip p50 %.2f'%(100*ee.mean(),100*ll.mean(),np.median(W.sum(1)[ee])))
