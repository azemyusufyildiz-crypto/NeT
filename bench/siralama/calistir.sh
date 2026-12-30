#!/bin/sh
# Sıralama ölçümü: 6 veri türü, 6 boy; NeT, Rust `sort` ve NeT algoritmasının Rust çevirisi.
# Kullanım: calistir.sh [tur] [boylar]   ör. calistir.sh 11 100,1000,10000
# TUR=rastgele,ters yalnızca o veri türlerini ölçer.
# ESKI=<net> verilirse o derleyicinin kütüphanesi de ölçülür. Sonuç Markdown tablosudur.
set -e
cd "$(dirname "$0")/../.."
D=build/bench; mkdir -p $D
"${NET:-target/release/net}" build --release bench/siralama/sirala.nt -o $D/s.net >&2
[ -z "$ESKI" ] || "$ESKI" build --release bench/siralama/sirala.nt -o $D/s.eski >&2
rustc -C opt-level=2 bench/siralama/sirala.rs -o $D/s.rust
rustc -C opt-level=2 --cfg ayni bench/siralama/sirala.rs -o $D/s.ayni
exec python3 bench/siralama/olc.py "${1:-11}" "${2:-100,1000,10000,100000,1000000,10000000}" ${ESKI:+eski} net rust ayni
