#!/usr/bin/env python3
"""Kontrola hotoveho WASM: tabulka exportovana jako `__wbindgen_externrefs` musi byt externref.

Stary wasm-opt (binaryen 108 z Ubuntu 24.04) pri optimalizaci tabulky prehazi a exportuje
funcref, inicializace v prohlizeci pak spadne (cerna plocha). Pouziti: wasm-kontrola.py soubor.wasm
"""
import sys

FUNCREF, EXTERNREF = 0x70, 0x6F


def leb(b, i):
    r = s = 0
    while True:
        x = b[i]
        i += 1
        r |= (x & 0x7F) << s
        s += 7
        if x < 0x80:
            return r, i


def name(b, i):
    n, i = leb(b, i)
    return b[i:i + n].decode(), i + n


def limits(b, i):
    flags = b[i]
    _, i = leb(b, i + 1)
    if flags & 1:
        _, i = leb(b, i)
    return i


def main(path):
    b = open(path, 'rb').read()
    if b[:4] != b'\0asm':
        sys.exit(f'{path}: neni WASM')
    tables, exported = [], {}
    i = 8
    while i < len(b):
        sid = b[i]
        n, i = leb(b, i + 1)
        end, j = i + n, i
        if sid == 2:  # importy: importovane tabulky maji indexy pred vlastnimi
            count, j = leb(b, j)
            for _ in range(count):
                _, j = name(b, j)
                _, j = name(b, j)
                kind = b[j]
                j += 1
                if kind == 0:
                    _, j = leb(b, j)
                elif kind == 1:
                    tables.append(b[j])
                    j = limits(b, j + 1)
                elif kind == 2:
                    j = limits(b, j)
                elif kind == 3:
                    j += 2
                else:
                    sys.exit(f'{path}: neznamy druh importu {kind}')
        elif sid == 4:
            count, j = leb(b, j)
            for _ in range(count):
                tables.append(b[j])
                j = limits(b, j + 1)
        elif sid == 7:
            count, j = leb(b, j)
            for _ in range(count):
                nm, j = name(b, j)
                kind = b[j]
                idx, j = leb(b, j + 1)
                if kind == 1:
                    exported[nm] = idx
        i = end
    idx = exported.get('__wbindgen_externrefs')
    if idx is None:
        print(f'{path}: __wbindgen_externrefs se neexportuje, neni co kontrolovat')
        return
    typ = tables[idx] if idx < len(tables) else None
    if typ != EXTERNREF:
        sys.exit(f'{path}: __wbindgen_externrefs ukazuje na tabulku {idx} typu {typ:#x} misto externref (0x6f), '
                 'inicializace v prohlizeci spadne (stary wasm-opt?)')
    print(f'{path}: __wbindgen_externrefs = tabulka {idx}, externref, v poradku')


if __name__ == '__main__':
    main(sys.argv[1])
