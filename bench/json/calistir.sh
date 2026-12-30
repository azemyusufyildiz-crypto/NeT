#!/bin/sh
# JSON okuma ve yazma: NeT, Python, Node. Kullanım: calistir.sh [tur]. Diller her turda dönüşümlü çalışır.
set -e
cd "$(dirname "$0")/../.."
NET=${NET:-target/release/net}
mkdir -p build/bench
"$NET" build --release bench/json/oku.nt -o build/bench/json.y
python3 - "${1:-11}" <<'P'
import statistics as st, subprocess, sys
prog = {"NeT": ["build/bench/json.y"], "Python": ["python3", "bench/json/oku.py"], "Node": ["node", "bench/json/oku.js"]}
v = {k: [] for k in prog}
names = list(prog)
for i in range(int(sys.argv[1])):
    for k in names[i % 3:] + names[:i % 3]:
        r = subprocess.run(prog[k], capture_output=True, text=True, check=True).stdout.split()
        assert r[2] == "200000"
        v[k].append((float(r[0]), float(r[1])))
print(f"{sys.argv[1]} tur, medyan (en düşük-en yüksek), ms\n{'':8}{'okuma':<22}yazma")
for k, x in v.items():
    c = [f"{st.median(y):.0f} ({min(y):.0f}-{max(y):.0f})" for y in zip(*x)]
    print(f"{k:8}{c[0]:<22}{c[1]}")
P
