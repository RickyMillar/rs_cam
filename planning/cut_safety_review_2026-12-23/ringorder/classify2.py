import sys,numpy as np
from scipy.spatial import cKDTree
P=np.load(sys.argv[1]); R=float(sys.argv[2]); tag=sys.argv[1].split('/')[-1]
s=np.cumsum(P[:,5]); T=cKDTree(P[:,:2]); rng=np.random.default_rng(1)
I=np.sort(rng.choice(len(P),40000,replace=False)); c={}
wid=[];lag=[]
for i in I:
  J=np.array(T.query_ball_point(P[i,:2],R)); J=J[np.abs(s[J]-s[i])>3*R]
  dx=P[J,:2]-P[i,:2]; t=P[i,3:5]; al=dx@t; ac=dx[:,0]*-t[1]+dx[:,1]*t[0]
  k=(np.abs(al)<0.3)&(np.abs(ac)>0.05)&(np.abs(P[J,3:5]@t)>.8); J=J[k];ac=ac[k]; st=''; w=0;ts=[]
  for sg in(1,-1):
    m=ac*sg>0
    if not m.any(): st+='n';continue
    j=J[m][np.argmin(np.abs(ac[m]))]; w+=np.abs(ac[m]).min(); st+='e' if s[j]<s[i] else 'l'; ts.append(s[i]-s[j])
  st=''.join(sorted(st)); c[st]=c.get(st,0)+1
  if st=='ee': wid.append(w); lag.append(max(ts))
L=P[:,5].sum()/1000
print(tag,'L %.0f m'%L,{k:'%.1f%%'%(100*v/len(I)) for k,v in sorted(c.items())},'(e=cut earlier,l=later,n=none; ee=closing, ll=opening)','| ee: strip mm p50/p90',np.percentile(wid,[50,90]).round(2),'path mm since older side was cut p50/p90',np.percentile(lag,[50,90]).round(0))
