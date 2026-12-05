#!/bin/bash
# porovnani vsech vypsanych stranek c. 1-4 (par94cmp2) - vypisy z tools/re/regen.sh
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
# vypisy emulace a porovnani (mimo git, data cisel jsou komercni)
S=${PAR94_OUT:-$ROOT/target/porovnani}
mkdir -p "$S"
declare -A seen
for D in $S/n1 $S/n1m $S/n2 $S/n2m $S/n3_* $S/n4_*; do
  b=$(basename $D); n=${b:1:1}; E=CISLA_PARENISTE/rozbalene/PAR0$n/PARENI0$n.EXE
  for f in $D/*.idx; do
    p=$(basename $f .idx); [ -n "${seen[$n$p]}" ] && continue; seen[$n$p]=1
    # vypisy emulace maji celou stranku v palete prvniho obrazku (stav po otevreni stranky)
    PARENISTE_PALETA_PRI_OTEVRENI=1 ./target/release/pareniste --dump $E $p $D/${p}_rust.ppm >/dev/null 2>&1
    L=$(tools/.venv/bin/python - $E $p <<'PY'
import struct,sys
e=open(sys.argv[1],'rb').read(); p=sys.argv[2].encode()
end=struct.unpack_from('<H',e,4)[0]*512-(512-struct.unpack_from('<H',e,2)[0])
i=e.find(bytes([len(p)])+p)
while i>=0 and e[i+13] not in (0,1): i=e.find(bytes([len(p)])+p,i+1)
off=struct.unpack_from('<I',e,i+14)[0]; h=e[end+off:end+off+18]
print(chr(h[4]) if len(h.split(b'\r')[0])>=18 else 'a')
PY
)
    fl=""; [ "$L" = "a" ] && fl="--nahodna"
    printf "c.%s %-9s %s " $n $p "$L"; tools/.venv/bin/python tools/par94cmp2.py $D/$p.ppm $D/$p.pal $D/${p}_rust.ppm $fl | head -1
  done
done
