# independent chip check: sample the front rim of a flat tool on a raster of the wood before each move
import re,sys,math,numpy as np
from numba import njit
H=0.1
@njit(cache=True)
def run(M,W,h,R,stated,tolc,un):
    # M rows: x0 y0 x1 y1 kind(0 line,2 cw,3 ccw) cx cy feed z ; W[z-level] raster 1=wood
    n=M.shape[0]; out=np.zeros((n,3)); ny,nx=W.shape
    A=np.linspace(-math.pi/2,math.pi/2,721); r=R-0.5*h
    for k in range(n):
        x0,y0,x1,y1,kind,cx,cy,f=M[k]
        if kind==0:
            L=math.hypot(x1-x0,y1-y0); a0=0.;sw=0.;rr=0.
        else:
            rr=math.hypot(x0-cx,y0-cy); a0=math.atan2(y0-cy,x0-cx); a1=math.atan2(y1-cy,x1-cx)
            sw=a1-a0
            if kind==2 and sw>=-1e-9: sw-=2*math.pi
            if kind==3 and sw<=1e-9: sw+=2*math.pi
            L=abs(sw)*rr
        m=max(1,int(math.ceil(L/(2*h)))); best=0.
        for pas in range(2):
            for i in range(m+1):
                t=i/m
                if kind==0: x=x0+(x1-x0)*t;y=y0+(y1-y0)*t;d=math.atan2(y1-y0,x1-x0)
                else:
                    a=a0+sw*t;x=cx+rr*math.cos(a);y=cy+rr*math.sin(a);d=a+(math.pi/2 if sw>0 else -math.pi/2)
                if pas==0:
                    for j in range(721):
                        c=math.cos(A[j])
                        if c<=best: continue
                        u=int((x+r*math.cos(d+A[j]))/h); v=int((y+r*math.sin(d+A[j]))/h)
                        if 0<=u<nx and 0<=v<ny and W[v,u]: best=c
                else:
                    i0=max(0,int((y-R)/h));i1=min(ny-1,int((y+R)/h)+1);j0=max(0,int((x-R)/h));j1=min(nx-1,int((x+R)/h)+1)
                    for p in range(i0,i1+1):
                        for q in range(j0,j1+1):
                            if ((q+.5)*h-x)**2+((p+.5)*h-y)**2<=R*R: W[p,q]=0
        # tolerance: the foremost wood can be tolc cells farther from the path
        yy=R*math.sqrt(max(0.,1-best*best)); yt=min(R,yy+tolc*h); F=math.sqrt(max(0.,1-(yt/R)**2))
        out[k,0]=f/max(stated,un/max(F,1e-9)); out[k,1]=L; out[k,2]=best
    return out
def load(p):
    x=y=z=0.;F=0.;g=0;lv={}
    for l in open(p):
        l=re.sub(r'\(.*?\)','',l); m=re.match(r'G([0123])\b',l)
        if m:g=int(m[1])
        w=dict((a,float(b)) for a,b in re.findall(r'([XYZIJF])(-?[\d.]+)',l)); F=w.get('F',F)
        if not set(w)&set('XYZ'):continue
        n=(w.get('X',x),w.get('Y',y),w.get('Z',z))
        if g and abs(n[2]-z)<1e-6 and n[2]<-1e-6: lv.setdefault(round(z,3),[]).append((x,y,n[0],n[1],0 if g==1 else g,x+w.get('I',0),y+w.get('J',0),F))
        x,y,z=n
    return lv
def check(p,R,stated,tol=2.):
    hdr=0;lv=load(p);A=np.array([m for v in lv.values() for m in v]);ox,oy=A[:,[0,2,5]].min()-60,A[:,[1,3,6]].min()-60
    ox=min(A[:,0].min(),A[:,2].min())-R-60;oy=min(A[:,1].min(),A[:,3].min())-R-60
    nx=int((max(A[:,0].max(),A[:,2].max())-ox+R+60)/H);ny=int((max(A[:,1].max(),A[:,3].max())-oy+R+60)/H);o=[]
    for z,v in lv.items():
        M=np.array(v);M[:,[0,2,5]]-=ox;M[:,[1,3,6]]-=oy
        o.append(run(M,np.ones((ny,nx),np.uint8),H,R,stated,tol,UN))
    return np.vstack(o)
if __name__=='__main__':
    R,st=float(sys.argv[1]),float(sys.argv[2]);UN=st/float(sys.argv.pop(3))
    for p in sys.argv[3:]:
        o=check(p,R,st);b=o[:,0]>1.002;L=o[:,1].sum()
        ov=o[b]; q=lambda t:(o[:,1][o[:,0]>t].sum())/L*100
        print(f"{'/'.join(p.split('/')[-2:]):44} moves {len(o):6} over {b.sum():6}  worst x{o[:,0].max():.2f}  path% over 1.00/1.05/1.20/1.50: {q(1.002):5.1f} {q(1.05):5.1f} {q(1.2):5.1f} {q(1.5):5.1f}")
