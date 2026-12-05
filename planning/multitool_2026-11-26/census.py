"""Reach census: which share of the relief each tool can shape as well as the R1 ball.
S_T = grey closing of the height map by the tool tip shape (all tool positions, zero stepover)."""
import sys, numpy as np
from scipy import ndimage as ndi
from scipy.interpolate import LinearNDInterpolator
CELL=0.25
p='/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_21/relief_sheet_s1.stl'
b=open(p,'rb').read(); n=int.from_bytes(b[80:84],'little')
a=np.frombuffer(b,dtype=np.dtype([('n','<f4',3),('v','<f4',(3,3)),('a','<u2')]),count=n,offset=84)
V=np.unique(a['v'].reshape(-1,3).astype(np.float64),axis=0)
x0,y0=V[:,0].min(),V[:,1].min(); x1,y1=V[:,0].max(),V[:,1].max()
xs=np.arange(x0,x1+1e-9,CELL); ys=np.arange(y0,y1+1e-9,CELL)
X,Y=np.meshgrid(xs,ys)
h=LinearNDInterpolator(V[:,:2],-V[:,2])(X,Y)   # machined face is the down face: height = -z
h=np.where(np.isnan(h),np.nanmin(h),h)
def ball(R):
    k=int(np.ceil(R/CELL)); g=np.arange(-k,k+1)*CELL; gx,gy=np.meshgrid(g,g); d2=gx*gx+gy*gy
    return np.where(d2<=R*R,np.sqrt(np.clip(R*R-d2,0,None))-R,-1e6)
def disk(R):
    k=int(np.ceil(R/CELL)); g=np.arange(-k,k+1)*CELL; gx,gy=np.meshgrid(g,g)
    return (gx*gx+gy*gy<=R*R)
tools={'ballR1':('b',1.0),'ballR1.5':('b',1.5),'ballR2':('b',2.0),'ballR3':('b',3.0),'flatD3':('f',1.5),'flatD6':('f',3.0),'ballR0.5':('b',0.5)}
S={}
for k,(t,R) in tools.items():
    S[k]=ndi.grey_closing(h,structure=ball(R)) if t=='b' else ndi.grey_closing(h,footprint=disk(R))
    print(k,'done',flush=True)
gy_,gx_=np.gradient(ndi.gaussian_filter(h,2.0/CELL),CELL)   # slope at a 2 mm scale
slope=np.degrees(np.arctan(np.hypot(gx_,gy_)))
m=np.zeros_like(h,bool); e=int(4/CELL); m[e:-e,e:-e]=True
np.savez_compressed(sys.argv[1],h=h.astype(np.float32),slope=slope.astype(np.float32),cell=CELL,x0=x0,y0=y0,**{'S_'+k:v.astype(np.float32) for k,v in S.items()})
ref=S['ballR1']
print('\nslope at 2 mm scale, share of area:', {f'<{t}':round(100*float((slope[m]<t).mean()),1) for t in (2,5,10,15,20,30,45)})
print('\nR1 itself against the model: share of cells over 0.05 / 0.1 / 0.3 mm:',[round(100*float(((ref-h)[m]>t).mean()),1) for t in (0.05,0.1,0.3)])
print('R0.5 gain over R1 (cells where R0.5 gets >0.05 / 0.1 deeper):',[round(100*float(((ref-S['ballR0.5'])[m]>t).mean()),1) for t in (0.05,0.1)])
print('\nshare of area a tool shapes as well as R1 (extra residual <= bar), zero-stepover reach:')
print(f'{"tool":9} {"<=0.05":>7} {"<=0.075":>8} {"<=0.15":>7}   by slope band at 0.075: <5  5-15  15-30  >30')
bands=[(0,5),(5,15),(15,30),(30,91)]
for k in ('ballR1.5','ballR2','ballR3','flatD3','flatD6'):
    r=(S[k]-ref)
    row=[100*float((r[m]<=t).mean()) for t in (0.05,0.075,0.15)]
    bs=[100*float((r[m&(slope>=lo)&(slope<hi)]<=0.075).mean()) for lo,hi in bands]
    print(f'{k:9} {row[0]:7.1f} {row[1]:8.1f} {row[2]:7.1f}   '+'  '.join(f'{v:5.1f}' for v in bs))
print('band area share:',[round(100*float(((slope>=lo)&(slope<hi))[m].mean()),1) for lo,hi in bands])
