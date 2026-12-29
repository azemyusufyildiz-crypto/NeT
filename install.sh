#!/bin/sh
# Yalın'ı derler ve kurar. Hedef: YALIN_PREFIX, yoksa Termux'ta $PREFIX, yoksa ~/.yalin
set -e
cd "$(dirname "$0")"
for t in cargo clang; do
  command -v $t >/dev/null || { echo "hata: '$t' bulunamadı" >&2; exit 1; }
done
if [ -n "$YALIN_PREFIX" ]; then P=$YALIN_PREFIX
elif [ -n "$TERMUX_VERSION" ] && [ -n "$PREFIX" ]; then P=$PREFIX
else P=$HOME/.yalin; fi
cargo build --release
mkdir -p "$P/bin" "$P/lib/yalin"
cp target/release/yalin "$P/bin/yalin"
cp target/release/libyalin_rt.a "$P/lib/yalin/"
echo "kuruldu: $P/bin/yalin"
case ":$PATH:" in *":$P/bin:"*) ;; *) echo "PATH'e ekleyin: export PATH=\"$P/bin:\$PATH\"" ;; esac
