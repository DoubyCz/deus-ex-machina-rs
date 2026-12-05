#!/usr/bin/env python3
"""Spusti puvodni prehravac ranych cisel Pareniste v emulaci procesoru (Unicorn)
a vytahne z nej vykreslene stranky, aby se daly porovnat s Rust verzi.

Neni to DOSBox: emuluje se jen procesor x86 v realnem rezimu. DOS, EMS, mys, porty
a casovac jsou tu nasimulovane jen v rozsahu, ktery prehravac potrebuje.

Pouziti:
    tools/.venv/bin/python tools/par94emu.py PARENI01.EXE vystupni_slozka [--seed N] [--pages N]

Vystup: pro kazdou vykreslenou stranku `<jmeno>.ppm` (cela stranka 512 siroka, paleta
prehravace) a `<jmeno>.idx` (surove indexy palety) + `<jmeno>.pal` (768 B, 6bit RGB).
"""

import argparse
import ctypes
import gzip
import os
import struct
import sys

from unicorn import (UC_ARCH_X86, UC_MODE_16, UC_HOOK_INTR, UC_HOOK_INSN, UC_HOOK_CODE,
                     UC_PROT_ALL, Uc, UcError)
from unicorn.x86_const import (UC_X86_INS_IN, UC_X86_INS_OUT, UC_X86_REG_AX, UC_X86_REG_BX,
                               UC_X86_REG_CX, UC_X86_REG_DX, UC_X86_REG_SI, UC_X86_REG_DI,
                               UC_X86_REG_BP, UC_X86_REG_SP, UC_X86_REG_CS, UC_X86_REG_DS,
                               UC_X86_REG_ES, UC_X86_REG_SS, UC_X86_REG_IP, UC_X86_REG_FLAGS)

PSP_SEG = 0x1000
IMG_SEG = PSP_SEG + 0x10
ENV_SEG = 0x0F00
BIOS_SEG = 0xF000
EMM_SEG = 0xF100
FONT_SEG = 0xF200
EMS_FRAME = 0xE000
HEAP_END = 0x9FFF
PROG_PATH = b"C:\\PARENI01.EXE"

R = {n: getattr(sys.modules['unicorn.x86_const'], 'UC_X86_REG_' + n)
     for n in ('AX', 'BX', 'CX', 'DX', 'SI', 'DI', 'BP', 'SP', 'CS', 'DS', 'ES', 'SS', 'IP', 'FLAGS',
               'AH', 'AL', 'BH', 'BL', 'CH', 'CL', 'DH', 'DL')}

CF, ZF, IF = 1, 0x40, 0x200


def vga_font():
    """VGA 8x16 font (CP437) z konzolovych fontu Linuxu."""
    raw = gzip.open('/usr/share/kbd/consolefonts/default8x16.psfu.gz').read()
    if raw[:4] != b'\x72\xb5\x4a\x86':
        raise SystemExit('neznamy format fontu')
    hsize, flags, count, csize = struct.unpack('<IIII', raw[8:24])
    glyphs = [raw[hsize + i * csize: hsize + (i + 1) * csize] for i in range(count)]
    # unicode tabulka: pro kazdy glyf UTF-8 sekvence oddelene 0xFE, konec 0xFF
    uni = {}
    pos = hsize + count * csize
    for i in range(count):
        end = raw.index(b'\xff', pos)
        for seq in raw[pos:end].split(b'\xfe')[0:1]:
            for ch in seq.decode('utf-8', 'ignore'):
                uni.setdefault(ch, i)
        pos = end + 1
    out = b''
    for b in range(256):
        ch = bytes([b]).decode('cp437')
        if b < 32:
            ch = '\0' if b == 0 else ch
        out += glyphs[uni.get(ch, 0)]
    return out


class Emu:
    def __init__(self, exe_path, seed, log, mode=None):
        self.log = log
        exe = bytearray(open(exe_path, 'rb').read())
        # nastaveni prehravace je v hlavicce MZ (e_ovno, offset 0x1A): bit 0 = rezim menu,
        # bit 1 = neptat se znovu (stranka `setup` ho zapisuje zpet do souboru)
        if mode is not None:
            exe[0x1A] = mode
        self.exe = bytes(exe)
        self.lay = Layout(self.exe)
        import re as _re
        self.page_names = {m.group(1).decode().lower()
                      for m in _re.finditer(rb'[\x01-\x0c]([a-z0-9_\-]{1,12})\x00', self.exe)}
        dat = os.path.splitext(exe_path)[0] + '.DAT'
        self.dat = open(dat, 'rb').read() if os.path.exists(dat) else None
        self.ds_seg = IMG_SEG + self.lay.ds
        self.prog_name = os.path.basename(exe_path).upper().encode()
        log(f'adresy: {self.lay}')
        self.uc = Uc(UC_ARCH_X86, UC_MODE_16)
        self.uc.mem_map(0, 0x110000)
        self.files = {}
        self.next_handle = 5
        self.seed_time = seed
        self.ems = {}            # (handle, logical) -> bytearray(16384)
        self.ems_handles = {}    # handle -> pocet stranek
        self.ems_mapped = [None] * 4
        self.ems_dummy = [bytearray(16384) for _ in range(4)]   # nenamapovana okna
        self.ems_ptrs = [None] * 4
        self.next_ems = 1
        self.mouse = [256, 220, 0]
        self.retrace = 0
        self.heap_next = None
        self.stopped = None
        self.pages = []
        self.load()

    # ---- pamet ------------------------------------------------------------------------------
    def r(self, name):
        return self.uc.reg_read(R[name])

    def w(self, name, val):
        self.uc.reg_write(R[name], val & 0xFFFF if name not in ('AH', 'AL', 'BH', 'BL', 'CH', 'CL', 'DH', 'DL') else val & 0xFF)

    def lin(self, seg, off):
        return (seg << 4) + off

    def rd(self, seg, off, n):
        return bytes(self.uc.mem_read(self.lin(seg, off), n))

    def wr(self, seg, off, data):
        self.uc.mem_write(self.lin(seg, off), bytes(data))

    def cstr(self, seg, off):
        out = b''
        while True:
            c = self.rd(seg, off + len(out), 1)
            if c == b'\0':
                return out
            out += c

    def set_cf(self, on):
        f = self.r('FLAGS')
        self.w('FLAGS', (f | CF) if on else (f & ~CF))

    def set_zf(self, on):
        f = self.r('FLAGS')
        self.w('FLAGS', (f | ZF) if on else (f & ~ZF))

    # ---- nacteni MZ ------------------------------------------------------------------------
    def load(self):
        e = self.exe
        (_, cblp, cp, crlc, cparhdr, minalloc, maxalloc, ss, sp, _, ip, cs, lfarlc, _) = struct.unpack('<14H', e[:28])
        img_len = cp * 512 - (512 - cblp if cblp else 0) - cparhdr * 16
        img = e[cparhdr * 16: cparhdr * 16 + img_len]
        self.wr(IMG_SEG, 0, img)
        for i in range(crlc):
            off, seg = struct.unpack('<HH', e[lfarlc + i * 4: lfarlc + i * 4 + 4])
            a = self.lin(IMG_SEG + seg, off)
            v = struct.unpack('<H', self.uc.mem_read(a, 2))[0]
            self.uc.mem_write(a, struct.pack('<H', (v + IMG_SEG) & 0xFFFF))
        prog_end = IMG_SEG + (img_len + 15) // 16 + minalloc
        self.heap_next = prog_end
        # PSP
        psp = bytearray(256)
        psp[0:2] = b'\xCD\x20'
        struct.pack_into('<H', psp, 2, HEAP_END + 1)
        struct.pack_into('<H', psp, 0x2C, ENV_SEG)
        cmd = b' -s5'
        psp[0x80] = len(cmd)
        psp[0x81:0x81 + len(cmd) + 1] = cmd + b'\r'
        self.wr(PSP_SEG, 0, psp)
        # environment + cesta programu
        env = b'PATH=C:\\\0COMSPEC=C:\\COMMAND.COM\0\0' + b'\x01\x00' + b'C:\\' + self.prog_name + b'\0'
        self.wr(ENV_SEG, 0, env)
        # BIOS: kazdy vektor ukazuje na iret v BIOS_SEG
        for n in range(256):
            self.wr(0, n * 4, struct.pack('<HH', n, BIOS_SEG))
        self.wr(BIOS_SEG, 0, b'\xCF' * 256)
        # EMS ovladac: vektor 67h s "EMMXXXX0" na offsetu 10
        self.wr(0, 0x67 * 4, struct.pack('<HH', 0, EMM_SEG))
        self.wr(EMM_SEG, 0, b'\xCF' + b'\0' * 9 + b'EMMXXXX0')
        self.wr(FONT_SEG, 0, vga_font())
        # BIOS data area: obrazovka
        self.wr(0x40, 0x49, b'\x03')
        self.uc.reg_write(UC_X86_REG_CS, IMG_SEG + cs)
        self.uc.reg_write(UC_X86_REG_IP, ip)
        self.uc.reg_write(UC_X86_REG_SS, IMG_SEG + ss)
        self.uc.reg_write(UC_X86_REG_SP, sp)
        self.uc.reg_write(UC_X86_REG_DS, PSP_SEG)
        self.uc.reg_write(UC_X86_REG_ES, PSP_SEG)
        self.uc.hook_add(UC_HOOK_INTR, self.on_intr)
        self.uc.hook_add(UC_HOOK_INSN, self.on_in, None, 1, 0, UC_X86_INS_IN)
        self.uc.hook_add(UC_HOOK_INSN, self.on_out, None, 1, 0, UC_X86_INS_OUT)

    # ---- preruseni -------------------------------------------------------------------------
    def vector(self, n):
        off, seg = struct.unpack('<HH', self.rd(0, n * 4, 4))
        return seg, off

    def real_int(self, n, ret_cs, ret_ip):
        """Skok do obsluhy, kterou si nainstaloval program (push flags, cs, ip)."""
        seg, off = self.vector(n)
        sp = (self.r('SP') - 6) & 0xFFFF
        ss = self.r('SS')
        self.wr(ss, sp, struct.pack('<HHH', ret_ip, ret_cs, self.r('FLAGS')))
        self.w('SP', sp)
        self.w('FLAGS', self.r('FLAGS') & ~(IF | 0x100))
        self.uc.reg_write(UC_X86_REG_CS, seg)
        self.uc.reg_write(UC_X86_REG_IP, off)

    def on_intr(self, uc, intno, _):
        seg, off = self.vector(intno)
        if seg != BIOS_SEG and seg != EMM_SEG:
            self.real_int(intno, self.r('CS'), self.r('IP'))
            return
        h = getattr(self, f'int_{intno:02x}', None)
        if h is None:
            self.log(f'int {intno:02x} AX={self.r("AX"):04x} nepodporovano')
            return
        h()

    def int_10(self):
        ax = self.r('AX')
        if ax == 0x1130:
            # ukazatel na font: BH=6 -> 8x16 ROM font
            self.uc.reg_write(UC_X86_REG_ES, FONT_SEG)
            self.w('BP', 0)
            self.w('CX', 16)
            self.w('DL', 24)
        elif self.r('AH') == 0x0F:
            self.w('AX', 0x5003)
            self.w('BH', 0)
        elif self.r('AH') == 0x1A:
            self.w('AL', 0x1A)
            self.w('BX', 0x0008)

    def int_11(self):
        self.w('AX', 0x0021)

    def int_12(self):
        self.w('AX', 640)

    def int_15(self):
        self.set_cf(True)
        self.w('AH', 0x86)

    def int_16(self):
        if self.r('AH') in (1, 0x11):
            self.set_zf(True)
        elif self.r('AH') in (2, 0x12):
            self.w('AL', 0)
        else:
            self.w('AX', 0)

    def int_1a(self):
        if self.r('AH') == 0:
            t = self.seed_time
            self.w('CX', t >> 16)
            self.w('DX', t)
            self.w('AL', 0)

    def int_2f(self):
        if self.r('AX') == 0x4300:
            self.w('AL', 0)

    def int_33(self):
        ax = self.r('AX')
        if ax == 0:
            self.w('AX', 0xFFFF)
            self.w('BX', 3)
        elif ax == 3:
            self.w('BX', self.mouse[2])
            self.w('CX', self.mouse[0])
            self.w('DX', self.mouse[1])
        elif ax == 0x0B:
            self.w('CX', 0)
            self.w('DX', 0)
        elif ax in (5, 6):
            self.w('AX', self.mouse[2])
            self.w('BX', 0)
        elif ax == 0x0C:
            self.mouse_handler = (self.r('ES'), self.r('DX'), self.r('CX'))
            self.log(f'obsluha mysi {self.mouse_handler[0]:04x}:{self.mouse_handler[1]:04x}')

    def click(self, x, y, event):
        """Zavola obsluhu mysi z int 33h/0Ch pres trampolinu v BIOS segmentu.
        `event` = 2 leve stisknuto, 8 prave stisknuto."""
        if not getattr(self, 'mouse_handler', None):
            return False
        seg, off, _ = self.mouse_handler
        ret_cs, ret_ip = self.r('CS'), self.r('IP')
        # Kod trampoliny je porad stejny (Unicorn si prelozeny kod pamatuje a prepsany by
        # nemusel znovu nacist); hodnoty bere z dat na F000:01E0: ax, bx, cx, dx, navrat ip, cs.
        # Stisk (2 / 8), za chvili uvolneni (4 / 16); c. 3 chce oboje s odstupem (maska 0x3E).
        buttons = {2: 1, 8: 2}.get(event, 0)
        self.wr(BIOS_SEG, 0x1E0, struct.pack('<6H', event, buttons, x * 2, y, ret_ip, ret_cs))
        if not getattr(self, 'tramp_ready', False):
            code = (b'\x9C\x60\x1E\x06'                          # pushf pusha push ds push es
                    + b'\x2E\xA1\xE0\x01'                          # mov ax, cs:[1E0]
                    + b'\x2E\x8B\x1E\xE2\x01'                      # mov bx, cs:[1E2]
                    + b'\x2E\x8B\x0E\xE4\x01'                      # mov cx, cs:[1E4]
                    + b'\x2E\x8B\x16\xE6\x01'                      # mov dx, cs:[1E6]
                    + b'\x9A' + struct.pack('<HH', off, seg)       # call far obsluha
                    + b'\x07\x1F\x61\x9D'                         # pop es pop ds popa popf
                    + b'\x2E\xFF\x2E\xE8\x01')                     # jmp far cs:[1E8]
            self.wr(BIOS_SEG, 0x100, code)
            self.tramp_ready = True
        if event in (2, 8):
            self.pending_release = (x, y, event * 2)
        self.uc.reg_write(UC_X86_REG_CS, BIOS_SEG)
        self.uc.reg_write(UC_X86_REG_IP, 0x100)
        return True

    def int_67(self):
        ah = self.r('AH')
        if ah == 0x40:
            self.w('AH', 0)
        elif ah == 0x41:
            self.w('AH', 0)
            self.w('BX', EMS_FRAME)
        elif ah == 0x42:
            self.w('AH', 0)
            self.w('BX', 2048)
            self.w('DX', 2048)
        elif ah == 0x43:
            h = self.next_ems
            self.next_ems += 1
            self.ems_handles[h] = self.r('BX')
            self.w('AH', 0)
            self.w('DX', h)
        elif ah == 0x44:
            # okno EMS ukazuje primo do pameti logicke stranky (jako skutecna karta): kdyz program
            # namapuje stejnou stranku do dvou oken, zapisy v jednom jsou videt i ve druhem.
            # Drivejsi kopirovani pri premapovani tu prepisovalo novejsi obsah starsi kopii
            # (falesne "mazani" pulky nadpisu v obsahu c. 4).
            phys, logical, h = self.r('AL'), self.r('BX'), self.r('DX')
            key = None if logical == 0xFFFF else (h, logical)
            buf = self.ems.setdefault(key, bytearray(16384)) if key else self.ems_dummy[phys]
            addr = EMS_FRAME * 16 + phys * 16384
            self.uc.mem_unmap(addr, 16384)
            ptr = (ctypes.c_char * 16384).from_buffer(buf)
            self.ems_ptrs[phys] = ptr
            self.uc.mem_map_ptr(addr, 16384, UC_PROT_ALL, ctypes.addressof(ptr))
            self.ems_mapped[phys] = key
            self.w('AH', 0)
        elif ah == 0x45:
            self.w('AH', 0)
        elif ah == 0x46:
            self.w('AX', 0x0040)
        elif ah == 0x4B:
            self.w('AH', 0)
            self.w('BX', len(self.ems_handles))
        elif ah == 0x4C:
            self.w('AH', 0)
            self.w('BX', self.ems_handles.get(self.r('DX'), 0))
        else:
            self.log(f'EMS AH={ah:02x} nepodporovano')
            self.w('AH', 0x84)

    def ems_save(self, phys):
        # okna sdileji pamet se strankami (mem_map_ptr), neni co ukladat
        pass

    def ems_all(self):
        for p in range(4):
            self.ems_save(p)

    def int_21(self):
        ah = self.r('AH')
        ds, dx = self.r('DS'), self.r('DX')
        if ah == 0x30:
            self.w('AX', 0x0005)
            self.w('BX', 0)
        elif ah in (0x25,):
            self.wr(0, self.r('AL') * 4, struct.pack('<HH', dx, ds))
        elif ah == 0x35:
            seg, off = self.vector(self.r('AL'))
            self.uc.reg_write(UC_X86_REG_ES, seg)
            self.w('BX', off)
        elif ah == 0x62 or ah == 0x51:
            self.w('BX', PSP_SEG)
        elif ah == 0x2C:
            t = self.seed_time
            self.w('CH', (t >> 24) % 24)
            self.w('CL', (t >> 16) % 60)
            self.w('DH', (t >> 8) % 60)
            self.w('DL', t % 100)
        elif ah == 0x2A:
            self.w('CX', 1994)
            self.w('DX', 0x0A01)
            self.w('AL', 0)
        elif ah == 0x3D:
            name = self.cstr(ds, dx)
            self.log(f'open {name!r}')
            upper = name.upper()
            if self.dat is not None and upper.endswith(os.path.splitext(self.prog_name)[0] + b'.DAT'):
                h = self.next_handle
                self.next_handle += 1
                self.files[h] = [self.dat, 0]
                self.w('AX', h)
                self.set_cf(False)
            elif upper.endswith(self.prog_name):
                h = self.next_handle
                self.next_handle += 1
                self.files[h] = [self.exe, 0]
                self.w('AX', h)
                self.set_cf(False)
            elif upper == b'EMMXXXX0':
                self.files[99] = [b'', 0]
                self.w('AX', 99)
                self.set_cf(False)
            else:
                self.w('AX', 2)
                self.set_cf(True)
        elif ah == 0x3E:
            self.files.pop(self.r('BX'), None)
            self.set_cf(False)
        elif ah == 0x3F:
            f = self.files.get(self.r('BX'))
            if f is None:
                self.w('AX', 6)
                self.set_cf(True)
                return
            n = self.r('CX')
            data = f[0][f[1]:f[1] + n]
            self.wr(ds, dx, data)
            f[1] += len(data)
            self.w('AX', len(data))
            self.set_cf(False)
        elif ah == 0x40:
            n = self.r('CX')
            if self.r('BX') in (1, 2):
                self.log('stdout: ' + self.rd(ds, dx, n).decode('cp437', 'replace'))
            self.w('AX', n)
            self.set_cf(False)
        elif ah == 0x42:
            f = self.files.get(self.r('BX'))
            off = (self.r('CX') << 16) | dx
            if off & 0x80000000:
                off -= 1 << 32
            base = {0: 0, 1: f[1], 2: len(f[0])}[self.r('AL')]
            f[1] = base + off
            self.w('AX', f[1] & 0xFFFF)
            self.w('DX', f[1] >> 16)
            self.set_cf(False)
        elif ah == 0x44:
            al = self.r('AL')
            if al == 0:
                self.w('DX', 0x80 if self.r('BX') == 99 else 0)
            elif al == 7:
                self.w('AL', 0xFF)
            self.set_cf(False)
        elif ah == 0x48:
            need = self.r('BX')
            if self.heap_next + need > HEAP_END:
                self.w('AX', 8)
                self.w('BX', HEAP_END - self.heap_next)
                self.set_cf(True)
            else:
                self.w('AX', self.heap_next)
                self.heap_next += need
                self.set_cf(False)
        elif ah in (0x49, 0x4A):
            self.set_cf(False)
        elif ah == 0x4E or ah == 0x4F:
            self.w('AX', 0x12)
            self.set_cf(True)
        elif ah == 0x1A or ah == 0x0E or ah == 0x19:
            self.w('AL', 2)
        elif ah == 0x2F:
            self.uc.reg_write(UC_X86_REG_ES, PSP_SEG)
            self.w('BX', 0x80)
        elif ah == 0x4C or ah == 0x00:
            self.log(f'konec programu, kod {self.r("AL")}')
            self.stopped = 'exit'
            self.uc.emu_stop()
        elif ah in (0x09,):
            s = b''
            o = dx
            while True:
                c = self.rd(ds, o, 1)
                if c == b'$':
                    break
                s += c
                o += 1
            self.log('stdout: ' + s.decode('cp437', 'replace'))
        elif ah in (0x0B,):
            self.w('AL', 0)
        else:
            self.log(f'int 21 AH={ah:02x} nepodporovano')
            self.set_cf(True)

    # ---- porty -----------------------------------------------------------------------------
    def on_in(self, uc, port, size, _):
        if port == 0x3DA:
            self.retrace ^= 0x09
            return self.retrace
        if port == 0x60:
            return 0
        return 0

    def on_out(self, uc, port, size, value, _):
        # VGA DAC: 0x3C8 = index zapisu, 0x3C9 = R, G, B (6 bit) s automatickym posunem.
        # `out dx, ax` na 0x3C8 zapise AL do 0x3C8 a AH do 0x3C9.
        if not hasattr(self, 'dac'):
            self.dac = bytearray(768)
            self.dac_pos = 0
            self.dac_writes = 0
        for k in range(size):
            p, v = port + k, (value >> (8 * k)) & 0xFF
            if p == 0x3C8:
                self.dac_pos = v * 3
            elif p == 0x3C9:
                self.dac[self.dac_pos % 768] = v & 63
                self.dac_pos = (self.dac_pos + 1) % 768
                self.dac_writes += 1

    # ---- beh -------------------------------------------------------------------------------
    def run(self, max_chunks, chunk=200_000, on_chunk=None):
        for i in range(max_chunks):
            cs, ip = self.r('CS'), self.r('IP')
            try:
                self.uc.emu_start(self.lin(cs, ip), 0xFFFFF, count=chunk)
            except UcError as e:
                self.log(f'chyba emulace {e} na {self.r("CS"):04x}:{self.r("IP"):04x}')
                self.stopped = 'error'
            if self.stopped:
                return
            # casovac: tik BIOSu (0040:006C) a IRQ0, kdyz ho program obsluhuje
            ticks = struct.unpack('<I', self.rd(0x40, 0x6C, 4))[0]
            self.wr(0x40, 0x6C, struct.pack('<I', (ticks + 1) & 0xFFFFFFFF))
            if self.r('FLAGS') & IF:
                seg, _ = self.vector(8)
                if seg != BIOS_SEG:
                    self.real_int(8, self.r('CS'), self.r('IP'))
            rel = getattr(self, 'pending_release', None)
            if rel is not None:
                self.release_in = getattr(self, 'release_in', 0) + 1
                if self.release_in >= 6:
                    self.pending_release = None
                    self.release_in = 0
                    self.click(*rel)
            if on_chunk and on_chunk(i):
                return


class Layout:
    """Adresy ve stubu, ktere se mezi cisly lisi (kazde cislo je jine sestaveni).
    Hledaji se podle vzoru v kodu; u c. 1 vyjde: DS 0x1082, prechod 0x1FE7 (navraty 0x43CE,
    0x44D7), stav stranky 0x9728, jmeno 0x9B2C, paleta 0x920C, seznam 0x1A27 / index 0x1B3A."""

    def __init__(self, exe):
        import re
        hdr = struct.unpack('<H', exe[8:10])[0] * 16
        last, pages = struct.unpack('<HH', exe[2:6])
        s = exe[hdr:pages * 512 - (512 - last if last else 0)]
        # datovy segment: inicializace jednotky System `mov dx,DSEG; mov ds,dx; mov [..],es`
        self.ds = struct.unpack('<H', re.search(rb'\xba(..)\x8e\xda\x8c\x06', s, re.S).group(1))[0]
        # funkce prechodu palety (c. 1, 2): enter 2,0; mov al,[bp+4]; cmp al,0; jne
        grad = [m.start() for m in re.finditer(rb'\xc8\x02\x00\x00\x8a\x46\x04\x3c\x00\x75', s)]
        calls = [m.start() for m in re.finditer(rb'\xe8', s)
                 if grad and (m.start() + 3 + struct.unpack('<h', s[m.start() + 1:m.start() + 3])[0]) & 0xFFFF == grad[0]]
        self.page_done = [c + 3 for c in calls]
        # kopirovani radku stranky z EMS do videopameti (c. 1: 0x297F, c. 3: 0x5F48); u c. 3, ktere
        # funkci prechodu nema, se stranka vypisuje, kdyz se kopirovani na chvili zastavi
        cp = re.search(rb'\xba\xc4\x03\xef\xbf..\xb9\x00\x04\xf3\xa5', s, re.S).start()
        self.row_copy = s.rfind(b'\xc8\x04\x00\x00', 0, cp)
        # stav stranky zacina poctem radku, za nim handle EMS; najde se podle spodni meze scrollu
        # `mov ax,[radky]; shl ax,4; sub ax,0x1D0` (c. 1: 0x9728, c. 2: 0xA156, c. 3: 0x8ADC)
        self.state = struct.unpack('<H', re.search(rb'\xa1(..)\xc1\xe0\x04\x2d\xd0\x01', s, re.S).group(1))[0]
        # jmeno stranky: kopie stringu `mov di,x; push ds; push di; push 13; call`; kandidati se
        # overi pri vypisu (vezme se ten, kde je jmeno existujici stranky)
        import collections
        refs = collections.Counter(struct.unpack('<H', m.group(1))[0]
                                   for m in re.finditer(rb'\xbf(..)\x1e\x57(?:\x6a\x0d\x9a|\xbf)', s, re.S))
        # nejcasteji pouzivana promenna = jmeno aktualni stranky (c. 1 0x9B2C, c. 2 0xA53B, c. 3 0x8D35)
        self.names = [a for a, _ in refs.most_common()]
        self.palette = struct.unpack('<H', re.search(
            rb'\xbe(..)\xba\xc8\x03\xb0\x00\xee\x42\xb9\x00\x03', s, re.S).group(1))[0]
        m = re.search(rb'\xa0(..)\x30\xe4\x6b\xf8\x09\x81\xc7(..)', s, re.S)
        self.list_index = struct.unpack('<H', m.group(1))[0] if m else None
        self.version3 = not grad
        self.list = struct.unpack('<H', m.group(2))[0] + 9 if m else None

    def __str__(self):
        return (f'DS {self.ds:04x}, konec stranky {[hex(a) for a in self.page_done]}, kopie radku {self.row_copy:04x}, '
                f'stav {self.state:04x}, jmena {[hex(n) for n in self.names]}, paleta {self.palette:04x}, '
                f'seznam {self.list}, index {self.list_index}')


def find_page_list(exe):
    """Soubor: tabulka 29B zaznamu, za ni par nul a seznam stranek (string[8])."""
    import re

    def ok(p):
        n = exe[p]
        return 1 <= n <= 13 and re.fullmatch(rb'[\x21-\x7e]+', exe[p + 1:p + 1 + n]) is not None \
            and all(b == 0 for b in exe[p + 1 + n:p + 14])
    p = next(p for p in range(len(exe) - 29 * 5) if all(ok(p + 29 * k) for k in range(5)))
    while ok(p):
        p += 29
    while exe[p] == 0:
        p += 1
    return p


def page_list(emu):
    """Seznam stranek za tabulkou souboru (9 B na polozku); index 1 = prvni."""
    out = [None]
    off = emu.lay.list
    while True:
        n = emu.rd(emu.ds_seg, off, 1)[0]
        if n == 0 or n > 8:
            return out
        out.append(emu.rd(emu.ds_seg, off + 1, n).decode('ascii').lower())
        off += 9


def dump_page(emu, out_dir):
    """Vytahne vykreslenou stranku z EMS (format z kopirovaci rutiny 0x297F)."""
    emu.ems_all()
    ds, lay = emu.ds_seg, emu.lay
    rows = struct.unpack('<H', emu.rd(ds, lay.state, 2))[0]
    handle = struct.unpack('<H', emu.rd(ds, lay.state + 2, 2))[0]
    name = 'stranka'
    for a in lay.names:
        n = emu.rd(ds, a, 1)[0]
        cand = emu.rd(ds, a + 1, min(n, 12)).decode('ascii', 'replace').lower()
        if cand in emu.page_names:
            name = cand
            break
    else:
        emu.log('jmeno stranky nenalezeno, kandidati: ' + ', '.join(
            f'{a:04x}={emu.rd(ds, a, 13)!r}' for a in lay.names))
    pal6 = emu.rd(ds, lay.palette, 768)
    pal = bytes(min(63, v) * 255 // 63 for v in pal6)
    height = rows * 16
    idx = bytearray(512 * height)
    for y in range(height):
        r, k = divmod(y, 16)
        block = emu.ems.get((handle, r >> 1))
        if block is None:
            continue
        base = (r & 1) * 0x2000
        for x in range(512):
            plane = x & 3
            idx[y * 512 + x] = block[base + (3 - plane) * 0x800 + k * 128 + (x >> 2)]
    with open(os.path.join(out_dir, name + '.idx'), 'wb') as f:
        f.write(struct.pack('<HH', 512, height) + bytes(idx))
    write_colors(emu, out_dir, name, idx, height)
    emu.last_dump = (name, idx, height)
    return name, rows


def write_colors(emu, out_dir, name, idx, height):
    """Paleta a barevny obrazek stranky. Vola se hned po vypisu a znovu o chvili pozdeji: paletu
    obrazku (horni indexy) nastavuje original az po dokresleni stranky, prvni vypis ji ma cernou."""
    pal6 = emu.rd(emu.ds_seg, emu.lay.palette, 768)
    pal = bytes(min(63, v) * 255 // 63 for v in pal6)
    with open(os.path.join(out_dir, name + '.pal'), 'wb') as f:
        f.write(pal6)
    with open(os.path.join(out_dir, name + '.ppm'), 'wb') as f:
        f.write(f'P6\n512 {height}\n255\n'.encode())
        f.write(bytes(c for i in idx for c in pal[i * 3:i * 3 + 3]))


# paletu obrazku nastavuje original az chvili po dokresleni stranky: zapsat ji po PAL_WAIT dilcich
# a na dalsi stranku klikat az potom
PAL_WAIT = int(os.environ.get('PAR94_PAL_WAIT', '25'))
CLICK_AT = max(30, PAL_WAIT + 5)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('exe')
    ap.add_argument('out')
    ap.add_argument('--seed', type=int, default=1)
    ap.add_argument('--chunks', type=int, default=400)
    ap.add_argument('--pages', type=int, default=1)
    ap.add_argument('--goto', nargs='*', default=[], help='stranky ze seznamu, ktere postupne otevrit')
    ap.add_argument('--links', help='soubor odkazu rozcestniku z `pareniste --dump ... .links`')
    ap.add_argument('--visit', nargs='*', default=[], help='cile odkazu z --links, ktere postupne navstivit')
    ap.add_argument('--mode', choices=['rada', 'menu', 'ptat'], default='rada',
                    help='system prohlizeni ze stranky setup (rada stranek / menu / ptat = zacit strankou setup)')
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)
    seen = set()

    def log(msg):
        if msg not in seen:
            seen.add(msg)
            print(msg, flush=True)

    mode = {'rada': 2, 'menu': 3, 'ptat': 0, None: None}[args.mode]
    emu = Emu(args.exe, args.seed, log, mode)
    dumped = []
    goto = list(args.goto)
    visit, links = None, {}
    if args.links:
        args.links_hub = os.path.basename(args.links).split('_')[0].split('.')[0]
        for line in open(args.links):
            x, y, w, h, t = line.split()
            links.setdefault(t, (int(x), int(y), int(w), int(h)))
        visit = [v for v in args.visit if v in links] or list(links)

    state = {'since': None}

    def page_done(uc, addr, size, _):
        # hned po vypoctu palety prechodu (fce 0x1FE7), stranka uz je v EMS cela
        name, rows = dump_page(emu, args.out)
        dumped.append(name)
        print(f'stranka {name!r}: {rows} radku -> {args.out}/{name}.ppm', flush=True)
        state['since'] = 0
        state['after'] = 0
        if len(dumped) >= args.pages:
            # jeste chvili bezet, at original nastavi paletu obrazku (prepise se v `status`)
            state['final'] = True

    for ret in emu.lay.page_done:
        a = (IMG_SEG << 4) + ret
        emu.uc.hook_add(UC_HOOK_CODE, page_done, None, a, a)
    # bez funkce prechodu (c. 3): vypsat, kdyz se kopirovani radku na 20 dilku zastavi
    state['copied'] = None
    state['chunk'] = 0

    def row_copied(uc, addr, size, _):
        state['copied'] = state['chunk']

    if not emu.lay.page_done:
        a = (IMG_SEG << 4) + emu.lay.row_copy
        emu.uc.hook_add(UC_HOOK_CODE, row_copied, None, a, a)

    def status(i):
        state['chunk'] = i
        if state.get('after') is not None:
            state['after'] += 1
            if state['after'] == PAL_WAIT:
                # cely vypis znovu: stranka je uz jiste dokreslena (u c. 3 se okamzik vypisu odhaduje
                # podle pauzy v kopirovani radku a muze prijit driv) a paleta obrazku nastavena
                name, rows = dump_page(emu, args.out)
                print(f'stranka {name!r} znovu po {PAL_WAIT} dilcich: {rows} radku', flush=True)
                state['after'] = None
                if state.get('final'):
                    emu.stopped = 'done'
                    emu.uc.emu_stop()
                    return True
            if state.get('final'):
                return False
        if state['copied'] is not None and i - state['copied'] >= 20 and state['since'] is None:
            state['copied'] = None
            page_done(emu.uc, 0, 0, None)
        if i % 50 == 0:
            print(f'.. chunk {i} {emu.r("CS") - IMG_SEG:04x}:{emu.r("IP"):04x}', flush=True)
        # chvili po zobrazeni stranky klikne levym = dalsi stranka ze seznamu;
        # s --goto nejdriv nastavi index v seznamu [0x1B3A] tak, aby dalsi byla ta chtena
        if state['since'] is not None and visit is not None:
            state['since'] += 1
            if state['since'] == CLICK_AT:
                hub = dumped[-1] == args.links_hub
                if not hub:
                    # pred rozcestnikem dal levym, po nem zpet pravym tlacitkem
                    emu.click(180, 232, 8 if args.links_hub in dumped else 2)
                    state['since'] = None
                elif visit:
                    target = visit.pop(0)
                    x, y, w, h = links[target]
                    # c. 3: odkazy stranky jsou v pameti: pocet [stav+0x0C], zaznamy 22 B od
                    # stav+0x1D (index od 1): x1, y1, x2, y2, jmeno cile (`0x9984`)
                    if emu.lay.version3:
                        n = emu.rd(emu.ds_seg, emu.lay.state + 0x0C, 1)[0]
                        for k in range(1, n + 1):
                            r = emu.lay.state + 0x1D + 22 * k
                            x1, y1, x2, y2 = struct.unpack('<4H', emu.rd(emu.ds_seg, r, 8))
                            ln = emu.rd(emu.ds_seg, r + 8, 1)[0]
                            if emu.rd(emu.ds_seg, r + 9, ln).decode('ascii', 'replace').lower() == target:
                                # souradnice stranky; h*2 -> klik (y + h/4) mira do stredu
                                x, y, w, h = x1, y1, x2 - x1, (y2 - y1) * 2
                                break
                    if os.environ.get('PAR94_DEBUG'):
                        n = emu.rd(emu.ds_seg, emu.lay.state + 0x0C, 1)[0] if emu.lay.version3 else -1
                        print(f'visit {target}: x={x} y={y} w={w} h={h}, odkazu v pameti {n}', flush=True)
                    # odkaz se hleda podle textoveho radku (y/16) -> kliknout do horni ctvrtiny
                    ty = y + h // 4
                    sy = max(0, ty - 232)
                    emu.wr(emu.ds_seg, emu.lay.state + 10, struct.pack('<H', sy))
                    emu.click(x + w // 2 - 76, ty - sy, 2)
                    state['since'] = None
                else:
                    emu.stopped = 'done'
            return False
        if state['since'] is not None:
            state['since'] += 1
            if state['since'] == CLICK_AT:
                if goto:
                    name = goto.pop(0)
                    order = page_list(emu)
                    if name in order:
                        # klik udela [0x1B3A]++ a otevre polozku s timto indexem
                        emu.wr(emu.ds_seg, emu.lay.list_index, bytes([order.index(name) - 1]))
                    else:
                        print(f'{name} neni v seznamu stranek', flush=True)
                # x musi byt mimo pruh odkazu (stranka x 169..359, `0x4AD8`), jinak se jen hledaji odkazy
                if emu.click(40, 150, 2):
                    state['since'] = None
        return False

    emu.run(args.chunks, on_chunk=status)
    print('stav:', emu.stopped, 'EMS stranek', len(emu.ems), 'vypsano', dumped)


if __name__ == '__main__':
    main()
