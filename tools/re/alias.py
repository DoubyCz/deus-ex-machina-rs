"""Zjisti, jestli program mapuje stejnou logickou EMS stranku do dvou oken naraz (aliasing)."""
import sys, collections
sys.path.insert(0, 'tools')
import par94emu as P
hits = collections.Counter()
orig = P.Emu.int_67
def int_67(self):
    ah = self.r('AX') >> 8
    if ah == 0x44:
        phys, logical, h = self.r('AX') & 0xFF, self.r('BX'), self.r('DX')
        key = (h, logical)
        for q, k in enumerate(self.ems_mapped):
            if q != phys and k == key:
                hits[(h, logical, q, phys, self.r('CS') - P.IMG_SEG)] += 1
    return orig(self)
P.Emu.int_67 = int_67
sys.argv = ['par94emu.py'] + sys.argv[1:]
try:
    P.main()
finally:
    print('aliasu', sum(hits.values()))
    for k, n in hits.most_common(10): print(k, n)
