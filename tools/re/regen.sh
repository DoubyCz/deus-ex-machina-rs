#!/bin/bash
# Znovu vypise stranky originalu c. 1-4 v emulaci do $S/n1..n4 (opraveny EMS, delsi cekani na paletu)
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
# vypisy emulace a porovnani (mimo git, data cisel jsou komercni)
S=${PAR94_OUT:-$ROOT/target/porovnani}
mkdir -p "$S"
P=tools/.venv/bin/python; X=CISLA_PARENISTE/rozbalene
emu() { local n=$1 out=$2; shift 2; mkdir -p $out; timeout 2400 $P tools/par94emu.py $X/PAR0$n/PARENI0$n.EXE $out "$@" 2>&1 | grep "stav:" | sed "s|^|c.$n $(basename $out) |"; }
./target/release/pareniste --dump $X/PAR03/PARENI03.EXE menu $S/menu_m3.ppm >/dev/null
./target/release/pareniste --dump $X/PAR04/PARENI04.EXE menu $S/menu_m4.ppm >/dev/null
[ -n "$JEN34" ] || ( emu 1 $S/n1 --mode rada --pages 3 --chunks 2000 --goto alqadim; emu 1 $S/n1m --mode menu --pages 2 --chunks 1000 ) &
[ -n "$JEN34" ] || ( emu 2 $S/n2 --mode rada --pages 2 --chunks 1000; emu 2 $S/n2m --mode menu --pages 2 --chunks 1000 ) &
( for p in uvodnik news; do PAR94_PAL_WAIT=150 emu 3 $S/n3_$p --mode menu --pages 3 --chunks 4000 --links $S/menu_m3.ppm.links --visit $p; done ) &
( for p in games apogee; do PAR94_PAL_WAIT=150 emu 3 $S/n3_$p --mode menu --pages 3 --chunks 4000 --links $S/menu_m3.ppm.links --visit $p; done ) &
( for p in uvodnik games; do PAR94_PAL_WAIT=150 emu 4 $S/n4_$p --mode menu --pages 3 --chunks 4000 --links $S/menu_m4.ppm.links --visit $p; done ) &
wait
