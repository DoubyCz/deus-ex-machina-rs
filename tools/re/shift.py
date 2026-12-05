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
R=int(sys.argv[4]) if len(sys.argv)>4 else 12
for spec in sys.argv[5:]:
    y0,y1,x0,x1=map(int,spec.split(','))
    best=[]
    for dy in range(-R,R+1):
        for dx in range(-R,R+1):
            if y0+dy<0 or x0+dx<0: continue
            a=fo[y0:y1,x0:x1]; b=fr[y0+dy:y1+dy,x0+dx:x1+dx]
            if a.shape!=b.shape: continue
            best.append((int((a!=b).sum()),dx,dy))
    best.sort(); base=[b for b in best if b[1]==0 and b[2]==0][0][0]
    print(spec,'bez posunu',base,'nejlepsi',best[:3])
