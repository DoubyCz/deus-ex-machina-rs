#!/bin/bash
# Webova verze (WASM): sestavi `deus-ex-machina-web` do target/web a spusti lokalni server.
#   tools/web.sh           sestavit a spustit server na http://127.0.0.1:8094/target/web/
#   tools/web.sh --jen     jen sestavit
# Server bezi jen na 127.0.0.1: data cisel jsou komercni a nacitaji se z CISLA_PARENISTE.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
OUT=target/web
CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4} cargo build --release -p deus-ex-machina-web --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir $OUT/pkg target/wasm32-unknown-unknown/release/deus_ex_machina_web.wasm
wasm-opt -O3 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
    $OUT/pkg/deus_ex_machina_web_bg.wasm -o $OUT/pkg/deus_ex_machina_web_bg.wasm
# stary wasm-opt (binaryen 108) pokazi export tabulek, v prohlizeci by zustala cerna plocha
python3 tools/wasm-kontrola.py $OUT/pkg/deus_ex_machina_web_bg.wasm
# komponenta (deus-ex-machina.js + pkg/) a ukazkova stranka
# verze z Cargo.toml do adres souboru (cache buster `?v=`)
VERZE=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
for f in index.html deus-ex-machina.js; do
    obsah=$(<crates/deus-ex-machina-web/www/$f)
    printf '%s\n' "${obsah//__VERZE__/$VERZE}" > $OUT/$f
done
# balicek k predani (napr. adminovi webu): komponenta, WASM a navod, bez dat cisel
rm -f $OUT/deus-ex-machina-web.zip
(cd $OUT && cp "$ROOT/docs/web-komponenta.md" NAVOD.md && zip -q -r deus-ex-machina-web.zip deus-ex-machina.js pkg/deus_ex_machina_web.js pkg/deus_ex_machina_web_bg.wasm NAVOD.md && rm NAVOD.md)
ls -la $OUT/pkg/deus_ex_machina_web_bg.wasm $OUT/deus-ex-machina-web.zip
[ "${1:-}" = "--jen" ] && exit 0
echo "http://127.0.0.1:8094/target/web/"
exec python3 -m http.server 8094 --bind 127.0.0.1 --directory "$ROOT"
