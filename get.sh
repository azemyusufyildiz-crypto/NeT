#!/bin/sh
# Downloads a prebuilt NeT release and installs it. Rust is not needed; clang is.
#   curl -fsSL https://raw.githubusercontent.com/azemyusufyildiz-crypto/NeT/main/get.sh | sh
# NET_PREFIX: install folder (default: $PREFIX on Termux, otherwise ~/.net)
# NET_VERSION: a release tag such as v0.2.1 (default: latest)
set -eu

# Everything runs from main, so a download that is cut off does nothing.
main() {
  repo=https://github.com/azemyusufyildiz-crypto/NeT/releases
  if [ -n "${TERMUX_VERSION:-}" ]; then os=termux; base=$PREFIX; else os=$(uname -s | tr 'A-Z' 'a-z'); base=$HOME/.net; fi
  prefix=${NET_PREFIX:-$base}
  name=net-$os-$(uname -m)
  case $name in
    net-termux-aarch64 | net-linux-x86_64 | net-linux-aarch64) ;;
    *) die "no prebuilt package for $name; build from source with ./install.sh" ;;
  esac
  for t in curl tar sha256sum; do command -v $t >/dev/null || die "'$t' is needed"; done
  if [ -n "${NET_VERSION:-}" ]; then url=$repo/download/$NET_VERSION; else url=$repo/latest/download; fi
  url=${NET_URL:-$url}

  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  curl -fsSL "$url/$name.tar.gz" -o "$tmp/$name.tar.gz" || die "could not download $url/$name.tar.gz"
  curl -fsSL "$url/$name.tar.gz.sha256" -o "$tmp/$name.tar.gz.sha256" || die "could not download the checksum"
  (cd "$tmp" && sha256sum -c "$name.tar.gz.sha256" >/dev/null) || die "checksum does not match; nothing was installed"
  tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
  "$tmp/$name/bin/net" --version >/dev/null || die "the downloaded program does not run on this system"

  mkdir -p "$prefix/bin" "$prefix/lib/net"
  # Move into place, so an older version that is running is not disturbed.
  cp "$tmp/$name/lib/net/libnet_rt.a" "$prefix/lib/net/.libnet_rt.a.new"
  mv "$prefix/lib/net/.libnet_rt.a.new" "$prefix/lib/net/libnet_rt.a"
  cp "$tmp/$name/bin/net" "$prefix/bin/.net.new"
  mv "$prefix/bin/.net.new" "$prefix/bin/net"

  echo "installed: $("$prefix/bin/net" --version) -> $prefix/bin/net"
  command -v clang >/dev/null || echo "NeT needs clang to compile programs (Termux: pkg install clang, Debian/Ubuntu: sudo apt install clang)"
  case ":$PATH:" in *":$prefix/bin:"*) ;; *) echo "add to PATH: export PATH=\"$prefix/bin:\$PATH\"" ;; esac
}
die() {
  echo "error: $1" >&2
  exit 1
}
main
