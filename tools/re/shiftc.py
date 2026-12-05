import sys
import numpy as np
def ppm(p):
    d=open(p,'rb').read(); parts=d.split(b'\n',3); w,h=map(int,parts[1].split())
    return np.frombuffer(parts[3][:w*h*3],np.uint8).reshape(h,w,3).astype(int)
o=ppm(sys.argv[1]); r=ppm(sys.argv[2]); R=int(sys.argv[3])
for spec in sys.argv[4:]:
    y0,y1,x0,x1=map(int,spec.split(','))
    best=[]
    for dy in range(-R,R+1):
        for dx in range(-R,R+1):
            a=o[y0:y1,x0:x1]; b=r[y0+dy:y1+dy,x0+dx:x1+dx]
            if a.shape!=b.shape: continue
            best.append((int((np.abs(a-b).max(axis=2)>6).sum()),dx,dy))
    best.sort(); base=[b for b in best if b[1]==0 and b[2]==0][0][0]
    print(spec,'bez posunu',base,'nejlepsi',best[:2])
