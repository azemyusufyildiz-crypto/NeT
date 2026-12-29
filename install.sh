#!/bin/sh
# NeT'i derler ve kurar. Hedef: NET_PREFIX, yoksa Termux'ta $PREFIX, yoksa ~/.net
set -e
cd "$(dirname "$0")"
for t in cargo clang; do
  command -v $t >/dev/null || { echo "hata: '$t' bulunamadı" >&2; exit 1; }
done
if [ -n "$NET_PREFIX" ]; then P=$NET_PREFIX
elif [ -n "$TERMUX_VERSION" ] && [ -n "$PREFIX" ]; then P=$PREFIX
else P=$HOME/.net; fi
cargo build --release
mkdir -p "$P/bin" "$P/lib/net"
cp target/release/net "$P/bin/net"
cp target/release/libnet_rt.a "$P/lib/net/"
echo "kuruldu: $P/bin/net"
case ":$PATH:" in *":$P/bin:"*) ;; *) echo "PATH'e ekleyin: export PATH=\"$P/bin:\$PATH\"" ;; esac
