#!/bin/bash
# Webova verze (WASM): sestavi `pareniste-web` do target/web a spusti lokalni server.
#   tools/web.sh           sestavit a spustit server na http://127.0.0.1:8094/target/web/
#   tools/web.sh --jen     jen sestavit
# Server bezi jen na 127.0.0.1: data cisel jsou komercni a nacitaji se z CISLA_PARENISTE.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
OUT=target/web
CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4} cargo build --release -p pareniste-web --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir $OUT/pkg target/wasm32-unknown-unknown/release/pareniste_web.wasm
wasm-opt -O3 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
    $OUT/pkg/pareniste_web_bg.wasm -o $OUT/pkg/pareniste_web_bg.wasm
# komponenta (pareniste.js + pkg/) a ukazkova stranka
cp crates/pareniste-web/www/index.html crates/pareniste-web/www/pareniste.js $OUT/
# balicek k predani (napr. adminovi webu): komponenta, WASM a navod, bez dat cisel
rm -f $OUT/pareniste-web.zip
(cd $OUT && cp "$ROOT/docs/web-komponenta.md" NAVOD.md && zip -q -r pareniste-web.zip pareniste.js pkg/pareniste_web.js pkg/pareniste_web_bg.wasm NAVOD.md && rm NAVOD.md)
ls -la $OUT/pkg/pareniste_web_bg.wasm $OUT/pareniste-web.zip
[ "${1:-}" = "--jen" ] && exit 0
echo "http://127.0.0.1:8094/target/web/"
exec python3 -m http.server 8094 --bind 127.0.0.1 --directory "$ROOT"
