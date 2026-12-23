"""The lead repeats E-1, E-2 and E-7 on one part (a block with a pocket, not on whole millimetres).
Run: uv run --offline --with numpy --with trimesh python lead_check_E.py WORK_FOLDER CLI
It prints the deepest cut of the tool into the part in mm. Result 2026-12-23, CLI of 05:16: steep_shallow 0.738,
radial_finish 0.375, ramp_finish 0.156, spiral_finish 0.105, drop_cutter 0.065, scallop 0.049, waterline 0.032."""
import sys,subprocess,math,re,json
import numpy as np,trimesh
from concurrent.futures import ThreadPoolExecutor
W,CLI=sys.argv[1:3]
# my part: a block 64.3 x 51.7 x 18 with one pocket, not on whole millimetres
X,Y,H,D=64.3,51.7,18.0,9.0; a,b,c,d=16.37,12.71,49.12,38.43
o=[(0,0),(X,0),(X,Y),(0,Y)];i=[(a,b),(c,b),(c,d),(a,d)]
V=[];F=[]
def q(*p):
    n=len(V);V.extend(p);F.extend([[n,n+1,n+2],[n,n+2,n+3]])
for k in range(4):
    m=(k+1)%4
    q((*o[k],H),(*o[m],H),(*i[m],H),(*i[k],H)); q((*o[k],0),(*o[m],0),(*o[m],H),(*o[k],H)); q((*i[m],H-D),(*i[k],H-D),(*i[k],H),(*i[m],H))
q(*[(*p,H-D) for p in i]); q(*[(*p,0) for p in o[::-1]])
M=trimesh.Trimesh(V,F);M.merge_vertices();trimesh.repair.fix_normals(M);M.export(W+'/part.stl');print('watertight',M.is_watertight,'volume ok',abs(M.volume-(X*Y*H-(c-a)*(d-b)*D))<1)
J=[('steep_shallow','end_mill:6',[]),('ramp_finish','ball_nose:6',[]),('radial_finish','ball_nose:6',[]),('spiral_finish','ball_nose:6',[]),('drop_cutter','ball_nose:6',[]),('scallop','ball_nose:6',[]),('waterline','ball_nose:6',[])]
def go(j):
    op,t,x=j;f=f'{W}/{op}.nc'
    r=subprocess.run([CLI,'run',op,'--input',W+'/part.stl','--tool',t,'--tool-set','flute_count=2','--tool-set','centre_cutting=yes','--tool-set','cutting_length=30','--tool-set','stickout=45','--set','feed_rate=2000','--set','plunge_rate=500','--memory-limit','3GiB',*x,'-o',f],capture_output=True,text=True,timeout=50)
    if r.returncode: return op,'exit',r.returncode,(r.stderr or r.stdout)[-260:]
    P=[None]*3;S=[]
    for n,l in enumerate(open(f),1):
        m=re.match(r'G([0-3])\b',l)
        if not m or not any(k in l for k in 'XYZ'): continue
        Q=list(P);w=dict(re.findall(r'([XYZIJ])(-?[\d.]+)',l))
        for k in 'XYZ':
            if k in w: Q['XYZ'.index(k)]=float(w[k])
        if None not in P and None not in Q: S.append((n,int(m[1]),P,Q,float(w.get('I',0)),float(w.get('J',0))))
        P=Q
    # frame of CLI run: 5 mm of stock on each side, Z0 = top. exact distance: tool against the rim edges and the walls of the pocket and the flat top
    R=3.;worst=(0,);cnt=0
    ia,ib,ic,id_=a+5,b+5,c+5,d+5
    for n,g,p,s,I,J in S:
        Ls=math.dist(p,s);k=max(1,int(Ls/.05));T=np.linspace(0,1,k+1)
        if g>1:
            cx,cy=p[0]+I,p[1]+J;r0=math.hypot(I,J);A=math.atan2(p[1]-cy,p[0]-cx);B=math.atan2(s[1]-cy,s[0]-cx);dd=B-A
            if g==3 and dd<=1e-9:dd+=2*math.pi
            if g==2 and dd>=-1e-9:dd-=2*math.pi
            k=max(2,int(abs(dd)*r0/.05));T=np.linspace(0,1,k+1);x=cx+r0*np.cos(A+dd*T);y=cy+r0*np.sin(A+dd*T)
        else: x=p[0]+(s[0]-p[0])*T;y=p[1]+(s[1]-p[1])*T
        z=p[2]+(s[2]-p[2])*T+5.0  # part top = 0: the stock stands 5 mm over the part
        # deepest cut into the part, measured at the solid ring round the pocket (top at Z0, outline 5..X+5)
        def cut(px,py):  # nearest point of the solid top to the axis, in plan
            inp=(px>ia)&(px<ic)&(py>ib)&(py<id_)
            dw=np.where(inp,np.minimum.reduce([px-ia,ic-px,py-ib,id_-py]),0.)
            out=np.hypot(np.maximum.reduce([5-px,px-(X+5),0*px]),np.maximum.reduce([5-py,py-(Y+5),0*py]))
            return np.maximum(dw,out)
        dist=cut(x,y)
        if 'end' in t: g_=np.where((z<-1e-6)&(dist<R),np.minimum(R-dist,-z),0.)
        else:
            zc=z+R;rad=np.where(zc<0,dist,np.hypot(dist,zc));g_=np.where((z<0)&(rad<R),R-rad,0.)
        m=g_.max()
        if m>.05: cnt+=1
        if m>worst[0]: q_=int(g_.argmax());worst=(float(m),n,round(float(x[q_]),2),round(float(y[q_]),2),round(float(z[q_]),2),'G%d'%g,'ends %.3f %.3f'%(g_[0],g_[-1]))
    return op,t,'moves',len(S),'over 0.05 mm:',cnt,'worst',worst
with ThreadPoolExecutor(3) as ex:
    for r in ex.map(go,J): print(*r)
