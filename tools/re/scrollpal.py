import sys, struct
sys.path.insert(0, 'tools')
import par94emu as P
ref = {}
orig = P.Emu.__init__
def init(self, *a, **k):
    orig(self, *a, **k); ref['e'] = self
P.Emu.__init__ = init
sy = int(sys.argv[-1]); sys.argv = ['par94emu.py'] + sys.argv[1:-1]
P.main()
e = ref['e']
pal0 = e.rd(e.ds_seg, e.lay.palette, 768)
e.stopped = None
e.wr(e.ds_seg, e.lay.state + 10, struct.pack('<H', sy))
e.run(40)
pal1 = e.rd(e.ds_seg, e.lay.palette, 768)
exe = open(sys.argv[1], 'rb').read()
end = struct.unpack_from('<H', exe, 4)[0] * 512 - (512 - struct.unpack_from('<H', exe, 2)[0])
for nm in (b'loly2.x', b'ukm04.x'):
    i = exe.find(bytes([len(nm)]) + nm)
    print(nm, 'barev', exe[i + 26])
print('paleta 100-110 pred', list(pal0[300:330]))
print('paleta 100-110 po  ', list(pal1[300:330]))
print('scroll y po', struct.unpack('<H', e.rd(e.ds_seg, e.lay.state + 10, 2))[0])
