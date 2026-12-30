#!/bin/sh
# NeT (release) ile eşdeğer Rust (-C opt-level=2) programlarını derler ve ölçer.
# Kullanım: bench/calistir.sh [tekrar]   (varsayılan 7)
# Önce sonucu sayılmayan bir ısınma turu yapılır. Sonraki turlarda önce çalışan dil
# değişir; böylece cihazın ısınması hep aynı dili yavaşlatmaz.
cd "$(dirname "$0")/.." || exit 1
N=${1:-7}
case $N in ''|*[!0-9]*|0) echo "tekrar sayısı pozitif bir tamsayı olmalı" >&2; exit 2;; esac
Y=${NET:-target/release/net}; [ -x "$Y" ] || Y=target/debug/net
D=build/bench; mkdir -p $D
for b in sayisal koleksiyon cesitli; do
  rm -f $D/$b.y $D/$b.r
  "$Y" build --release bench/$b.nt -o $D/$b.y >/dev/null &
  rustc -C opt-level=2 bench/rust/$b.rs -o $D/$b.r &
done; wait
for b in sayisal koleksiyon cesitli; do
  [ -x $D/$b.y ] && [ -x $D/$b.r ] || { echo "$b derlenemedi" >&2; exit 1; }
done

# olc <program> <uzantı> <dil>: süreleri "dil yük ms" satırları olarak yazar.
olc() {
  $D/$1.$2 2>$D/sure >$D/$1.$2o || { echo "$1 ($3) hata verdi" >&2; exit 1; }
  sed "s/^/$3 /" $D/sure
}
: >$D/hepsi
i=0
while [ $i -le "$N" ]; do
  for b in sayisal koleksiyon cesitli; do
    if [ $((i % 2)) = 0 ]; then olc $b y NeT; olc $b r Rust; else olc $b r Rust; olc $b y NeT; fi >$D/tur || exit 1
    [ $i = 0 ] || cat $D/tur >>$D/hepsi
    cmp $D/$b.yo $D/$b.ro || { echo "$b: çıktılar farklı" >&2; exit 1; }
  done
  i=$((i + 1))
done

echo "$N tur, medyan (en düşük-en yüksek), ms"
sort -k2,2 -k1,1 -k3,3n $D/hepsi | awk '
  { k = $1 " " $2; v[k, ++n[k]] = $3; if (!($2 in g)) { g[$2] = 1; ad[++m] = $2 } }
  function med(k, c) { c = n[k]; return c % 2 ? v[k, (c + 1) / 2] : (v[k, c / 2] + v[k, c / 2 + 1]) / 2 }
  function yaz(k) { return sprintf("%g (%d-%d)", med(k), v[k, 1], v[k, n[k]]) }
  END {
    printf "%-8s %-18s %-18s %s\n", "yük", "NeT", "Rust", "NeT/Rust"
    for (i = 1; i <= m; i++) { a = "NeT " ad[i]; b = "Rust " ad[i]; printf "%-8s %-18s %-18s %.2f\n", ad[i], yaz(a), yaz(b), med(a) / med(b) }
  }'
