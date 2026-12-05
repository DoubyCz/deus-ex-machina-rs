import sys
import numpy as np
def ppm(p):
    d=open(p,'rb').read(); parts=d.split(b'\n',3); w,h=map(int,parts[1].split())
    return np.frombuffer(parts[3][:w*h*3],np.uint8).reshape(h,w,3).astype(int)
o=ppm(sys.argv[1]); r=ppm(sys.argv[3]); pal=open(sys.argv[2],'rb').read()
dac=lambda v:(v<<2)|(v>>4)
grad=np.array([[dac(pal[3*k+c]) for c in range(3)] for k in range(25,41)])
def fg(img):
    d=np.abs(img[:,:,None,:]-grad[None,None]).max(axis=3); return ~(d<=6).any(axis=2)
fo,fr=fg(o),fg(r)
def words(f,y):
    col=f[y:y+16].any(axis=0)
    xs=np.nonzero(col)[0]
    if len(xs)==0: return []
    runs=[]; start=xs[0]; prev=xs[0]
    for x in xs[1:]:
        if x-prev>4: runs.append((start,prev)); start=x
        prev=x
    runs.append((start,prev)); return runs
for y in map(int,sys.argv[4:]):
    wo,wr=words(fo,y),words(fr,y)
    go=[b[0]-a[1] for a,b in zip(wo,wo[1:])]; gr=[b[0]-a[1] for a,b in zip(wr,wr[1:])]
    print(y,'orig start',wo[0][0] if wo else None,'mezery',go); print(y,'rust start',wr[0][0] if wr else None,'mezery',gr)
