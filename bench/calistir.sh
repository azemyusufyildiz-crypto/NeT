#!/bin/sh
# Yalın (release) ile eşdeğer Rust (-O2) programlarını derler ve sırayla ölçer.
cd "$(dirname "$0")/.." || exit 1
Y=${YALIN:-target/release/yalin}; [ -x "$Y" ] || Y=target/debug/yalin
mkdir -p build/bench
for b in sayisal koleksiyon; do
  "$Y" build --release bench/$b.yal -o build/bench/$b.y 2>/dev/null &
  rustc -O -C opt-level=2 bench/rust/$b.rs -o build/bench/$b.r &
done; wait
for b in sayisal koleksiyon; do
  echo "== $b: Yalın"; build/bench/$b.y > build/bench/$b.yo
  echo "== $b: Rust"; build/bench/$b.r > build/bench/$b.ro
  cmp build/bench/$b.yo build/bench/$b.ro && echo "(çıktılar aynı)"
done
