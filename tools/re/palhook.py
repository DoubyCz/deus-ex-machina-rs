import sys, collections
sys.path.insert(0, 'tools')
import par94emu as P
from unicorn import UC_HOOK_MEM_WRITE
seen = collections.Counter()
orig_init = P.Emu.__init__
def init(self, *a, **k):
    orig_init(self, *a, **k)
    def hook(uc, access, addr, size, value, _):
        ds = self.r('DS')
        cs, ip = self.r('CS'), self.r('IP')
        seen[(cs - P.IMG_SEG, ip)] += 1
    base = (self.lay.ds + P.IMG_SEG) * 16 + self.lay.palette
    self.uc.hook_add(UC_HOOK_MEM_WRITE, hook, begin=base + 75, end=base + 122)
P.Emu.__init__ = init
sys.argv = ['par94emu.py'] + sys.argv[1:]
try:
    P.main()
finally:
    for (cs, ip), n in seen.most_common(20): print(f'{cs:04x}:{ip:04x} {n}')
