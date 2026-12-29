#!/bin/sh
# Deneme sayfasını web/dist altına kurar; klasör herhangi bir statik sunucuya konabilir.
# Gerekli: wasm32-unknown-unknown hedefi (rustup target add wasm32-unknown-unknown).
# Hedef yoksa ama rust-src varsa: WEB_STD=1 ./web/derle.sh std'yi kaynaktan derler.
set -e
cd "$(dirname "$0")/.."
export RUSTFLAGS="-C link-arg=-zstack-size=8388608"
set -- cargo build --release -p net_web --target wasm32-unknown-unknown --target-dir "${WEB_TARGET:-target/web}"
if [ -n "$WEB_STD" ]; then export RUSTC_BOOTSTRAP=1; set -- "$@" -Zbuild-std=std,panic_abort; fi
"$@"
mkdir -p web/dist
cp web/index.html web/calisma.js web/derleyici.js web/ornekler.js docs/logo/net.svg web/dist/
cp "${WEB_TARGET:-target/web}/wasm32-unknown-unknown/release/net_web.wasm" web/dist/net.wasm
ls -l web/dist
