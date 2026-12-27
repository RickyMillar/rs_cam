import json,os,re,sys,numpy as np,pickle
B=os.path.expanduser('~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/30/full/AC/')
name,l0,l1,js,out=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),sys.argv[4],sys.argv[5]
d=json.load(open(B+js)); it=[i for i in d['semantic_trace']['items'] if i['kind']=='ring']
regs={i['id']:i['params']['values']['region_index'] for i in d['semantic_trace']['items'] if i['kind']=='region'}
pat=re.compile(r'([GXYZIJF])(-?\d*\.?\d+)')
M=[];x=y=z=0.;g=0;f=0.
for i,l in enumerate(open(B+'all.nc'),1):
    if i<l0: continue
    if i>=l1: break
    if not l.startswith('G'): continue
    X,Y,Z=x,y,z;I=J=0.
    for c,v in pat.findall(l):
        v=float(v)
        if c=='G': 
            if v in(0,1,2,3): g=int(v)
        elif c=='X':X=v
        elif c=='Y':Y=v
        elif c=='Z':Z=v
        elif c=='I':I=v
        elif c=='J':J=v
        elif c=='F':f=v
    M.append((g,x,y,z,X,Y,Z,I,J,f)); x,y,z=X,Y,Z
M=np.array(M); off=len(M)-d['move_count']; print(name,'gcode moves',len(M),'final moves',d['move_count'],'offset',off)
def best_off():
    # align with ring bboxes
    r=[]
    for o in range(off-6,off+7):
        e=0
        for k in range(5,len(it),max(1,len(it)//60)):
            b=it[k]['xy_bbox']; s=M[it[k]['move_start']+o:it[k]['move_end']+1+o]
            if len(s)==0: e+=99;continue
            e+=abs(s[:,4].min()-b['min_x'])+abs(s[:,5].max()-b['max_y'])
        r.append((e,o))
    return min(r)
o=off
R=[]
for k,i in enumerate(it):
    s=M[i['move_start']+o:i['move_end']+1+o]
    if s[-1,0]==0: 
        n=len(s)
        while n and s[n-1,0]==0:n-=1
        s=s[:n]
    P=[(s[0,1],s[0,2],s[0,3])]; F=[0]; mv=[0]; G=[0]
    for q,m in enumerate(s):
        if m[0] in(2,3):
            cx,cy=m[1]+m[7],m[2]+m[8]; r=np.hypot(m[7],m[8]); a0=np.arctan2(m[2]-cy,m[1]-cx); a1=np.arctan2(m[5]-cy,m[4]-cx)
            da=(a1-a0)%(2*np.pi) if m[0]==3 else -((a0-a1)%(2*np.pi))
            nn=max(1,int(np.ceil(abs(da)*r/.4)))
            for t in np.arange(1,nn+1)/nn: P.append((cx+r*np.cos(a0+da*t),cy+r*np.sin(a0+da*t),m[3]+(m[6]-m[3])*t));F.append(m[9]);mv.append(q);G.append(1)
        else: P.append((m[4],m[5],m[6]));F.append(m[9]);mv.append(q);G.append(m[0])
    P=np.array(P); close=P[-1]
    dd=np.abs(P[:-1]-close).max(1); w=np.where(dd<0.02)[0]
    w=w[w<len(P)-3]
    closed=len(w)>0
    if closed: st=w[0]
    else:
        dz=np.diff(P[:,2]); dxy=np.hypot(*np.diff(P[:,:2],axis=0).T); v=[a for a in range(min(12,len(dz))) if (dxy[a]<.01 and dz[a]<0) ]; st=(v[-1]+1) if v else 0
    R.append(dict(label=int(i['params']['values']['ring_index']),region=regs[i['parent_id']],closed=closed,P=P[st:],link=P[:st+1],linkF=F[:st+1],rapid=any(s[:mv[st]+1,0]==0)))
L=[np.hypot(*np.diff(r['P'][:,:2],axis=0).T).sum() for r in R]
print('rings',len(R),'closed',sum(r['closed'] for r in R),'len m',sum(L)/1000,'rapid-entered',sum(r['rapid'] for r in R))
print('open:',[(k,r['label'],round(l,1),len(r['P'])) for k,(r,l) in enumerate(zip(R,L)) if not r['closed']][:30])
pickle.dump(R,open(out,'wb'))
