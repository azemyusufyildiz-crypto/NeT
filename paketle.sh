#!/bin/sh
# Hazır sürüm paketi: dist/net-<sistem>-<işlemci>.tar.gz ve sha256 özeti.
set -e
cd "$(dirname "$0")"
case ${TERMUX_VERSION:+termux} in termux) os=termux ;; *) os=$(uname -s | tr 'A-Z' 'a-z') ;; esac
ad=net-$os-$(uname -m)
# Derleyen kişinin klasör yolları ikili dosyaya yazılmaz.
RUSTFLAGS="--remap-path-prefix=$PWD=net --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo" \
  cargo build --release --locked --target-dir target/paket
rm -rf "dist/$ad"
mkdir -p "dist/$ad/bin" "dist/$ad/lib/net"
cp target/paket/release/net "dist/$ad/bin/net"
cp target/paket/release/libnet_rt.a "dist/$ad/lib/net/"
cp LICENSE "dist/$ad/"
strip "dist/$ad/bin/net"
tar -C dist -czf "dist/$ad.tar.gz" "$ad"
(cd dist && sha256sum "$ad.tar.gz" >"$ad.tar.gz.sha256")
echo "dist/$ad.tar.gz"
