import sys, struct
sys.path.insert(0, 'tools')
import par94emu as P
ref = {}
orig = P.Emu.__init__
def init(self, *a, **k):
    orig(self, *a, **k); ref['e'] = self
P.Emu.__init__ = init
out = sys.argv[-1]; sys.argv = ['par94emu.py'] + sys.argv[1:-1]
P.main()
e = ref['e']
open(out, 'wb').write(e.rd(e.ds_seg, 0, 0x10000))
