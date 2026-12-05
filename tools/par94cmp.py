#!/usr/bin/env python3
"""Porovna stranku z originalu (vystup par94emu.py) s Rust verzi (pareniste --dump).

Pouziti:
    python3 tools/par94cmp.py original.idx rust.ppm.mask vystup.ppm

Porovnava se popredi: v originale vse, co neni textura pozadi (indexy 25-40),
v Rustu maska `.mask`. Vystup: seda = shoda, cervena = jen original, zelena = jen Rust.
Vypise pocty a ohranicujici obdelniky rozdilu po pruzich 16 radku.
"""

import struct
import sys


def load_idx(path):
    d = open(path, 'rb').read()
    w, h = struct.unpack('<HH', d[:4])
    return w, h, [0 if 25 <= v <= 40 else 1 for v in d[4:]]


def main():
    ow, oh, orig = load_idx(sys.argv[1])
    d = open(sys.argv[2], 'rb').read()
    rw, rh = struct.unpack('<HH', d[:4])
    rust = list(d[4:])
    w, h = max(ow, rw), max(oh, rh)
    out = bytearray()
    both = only_o = only_r = 0
    bands = {}
    for y in range(h):
        for x in range(w):
            o = orig[y * ow + x] if x < ow and y < oh else 0
            r = rust[y * rw + x] if x < rw and y < rh else 0
            if o and r:
                both += 1
                out += b'\x90\x90\x90'
            elif o:
                only_o += 1
                out += b'\xff\x30\x30'
                bands.setdefault(y // 16, [0, 0])[0] += 1
            elif r:
                only_r += 1
                out += b'\x30\xff\x30'
                bands.setdefault(y // 16, [0, 0])[1] += 1
            else:
                out += b'\x10\x10\x18'
    with open(sys.argv[3], 'wb') as f:
        f.write(f'P6\n{w} {h}\n255\n'.encode() + bytes(out))
    total = both + only_o + only_r
    print(f'shoda {both} px, jen original {only_o}, jen Rust {only_r}, '
          f'skore {100 * both / max(total, 1):.1f} %')
    for b in sorted(bands)[:40]:
        print(f'  radek {b:3} (y {b * 16:5}): jen original {bands[b][0]:5}, jen Rust {bands[b][1]:5}')


if __name__ == '__main__':
    main()
