import sys, collections, struct
sys.path.insert(0, 'tools')
import par94emu as P
from unicorn import UC_HOOK_MEM_READ
seen = collections.Counter()
state = {'n': 0}
orig = P.Emu.int_21
def int_21(self):
    ah = self.r('AX') >> 8
    if ah == 0x3F:
        f = self.files.get(self.r('BX'))
        if f is not None:
            sp = self.r('SP'); ss = self.r('SS')
            stk = struct.unpack('<12H', self.rd(ss, sp, 24))
            ret = (self.r('IP'), self.r('CS') + P.IMG_SEG)
            print(f"READ {'DAT' if f[0] is self.dat else 'EXE' if f[0] is self.exe else '?'} pos {f[1]} n {self.r('CX')} cs:ip {self.r('CS')-P.IMG_SEG:04x}:{self.r('IP'):04x} zasobnik {' '.join(f'{v:04x}' for v in stk)}", flush=True)
    if ah == 0x3F and state['n'] < 3:
        if f is not None and f[0] is self.dat and self.r('CX') > 4000 and False:
            ds, dx, n = self.r('DS'), self.r('DX'), self.r('CX')
            base = ds * 16 + dx
            print(f'READ DAT pos {f[1]} n {n} -> {ds:04x}:{dx:04x}', flush=True)
            state['n'] += 1
            def hook(uc, access, addr, size, value, _):
                seen[(self.r('CS') - P.IMG_SEG, self.r('IP'))] += 1
            self.uc.hook_add(UC_HOOK_MEM_READ, hook, begin=base, end=base + min(n, 2000))
    return orig(self)
P.Emu.int_21 = int_21
sys.argv = ['par94emu.py'] + sys.argv[1:]
try:
    P.main()
finally:
    for (cs, ip), n in seen.most_common(12): print(f'{cs:04x}:{ip:04x} {n}')
