#!/usr/bin/env python3
"""Presnejsi porovnani stranky originalu (par94emu.py) s Rust verzi (pareniste --dump), po pixelech.

Pouziti:
    tools/.venv/bin/python tools/par94cmp2.py original.ppm original.pal rust.ppm [--nahodna] [rozdil.ppm]

Pixel sedi, kdyz se barvy lisi nejvys o 6 (prevod 6bit palety). S `--nahodna` (stranka s nahodnou
texturou `a`, kterou nelze zopakovat) sedi i dva ruzne pixely, kdyz oba maji barvu prechodu pozadi
(indexy 25-40): pozadi a nadpisy vyrazene do textury se pak porovnavaji jen tvarem. Bez prepinace
musi sedet i pozadi (textura `b`, `z` a stranky c. 1 a 2 se stejnym seedem nejsou, tam ho pouzijte).
Vypise skore a pruhy po 16 radcich s nejvic rozdily; volitelne obrazek rozdilu (cervene).
"""

import sys

import numpy as np


def ppm(path):
    d = open(path, 'rb').read()
    parts = d.split(b'\n', 3)
    w, h = map(int, parts[1].split())
    return np.frombuffer(parts[3][:w * h * 3], np.uint8).reshape(h, w, 3).astype(int)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    random_bg = '--nahodna' in sys.argv
    orig, pal_path, rust = ppm(args[0]), args[1], ppm(args[2])
    pal = open(pal_path, 'rb').read()
    dac = lambda v: (v << 2) | (v >> 4)
    grad = np.array([[dac(pal[3 * k + c]) for c in range(3)] for k in range(25, 41)])
    h = min(orig.shape[0], rust.shape[0])
    o, r = orig[:h], rust[:h]
    ok = np.abs(o - r).max(axis=2) <= 6
    # --bez=y0-y1: vynechat pruh (napr. druhy obrazek na strance, ktery original ukazuje s paletou
    # prvniho; obrazovka ma jen jednu paletu)
    for a in sys.argv:
        if a.startswith('--bez='):
            y0, y1 = map(int, a[6:].split('-'))
            ok[y0:y1] = True
    if random_bg:
        def is_bg(img):
            d = np.abs(img[:, :, None, :] - grad[None, None, :, :]).max(axis=3)
            return (d <= 6).any(axis=2)
        ok |= is_bg(o) & is_bg(r)
    score = ok.mean() * 100
    print(f'shoda {score:.2f} % (vyska orig {orig.shape[0]}, rust {rust.shape[0]})')
    bad = (~ok).sum(axis=1)
    bands = [(i, int(bad[i * 16:(i + 1) * 16].sum())) for i in range((h + 15) // 16)]
    for i, n in sorted(bands, key=lambda b: -b[1])[:8]:
        if n:
            print(f'  radek {i:3d} (y {i * 16:5d}): {n} rozdilnych px')
    if len(args) > 3:
        out = np.where(ok[..., None], o // 3, np.array([255, 0, 0]))
        hdr = f'P6\n{out.shape[1]} {out.shape[0]}\n255\n'.encode()
        open(args[3], 'wb').write(hdr + out.astype(np.uint8).tobytes())


if __name__ == '__main__':
    main()
