# calistir.sh'nin ölçen kısmı. Her ölçüm ayrı süreçtir; her turda programların sırası döner.
import os, statistics as st, subprocess, sys
from pathlib import Path

turlar, boylar, prog = int(sys.argv[1]), [int(x) for x in sys.argv[2].split(",")], sys.argv[3:]
ad = {"eski": "NeT (eski)", "net": "NeT", "rust": "Rust `sort`", "ayni": "Rust, NeT algoritması"}
try:  # Hepsi aynı, en hızlı çekirdekte.
    hz = {c: int(Path(f"/sys/devices/system/cpu/cpu{c}/cpufreq/cpuinfo_max_freq").read_text()) for c in os.sched_getaffinity(0)}
    os.sched_setaffinity(0, {max(hz, key=hz.get)})
except (OSError, AttributeError):
    pass


def kos(p, tur, n):
    o = subprocess.run([f"build/bench/s.{p}", tur, str(n)], capture_output=True, text=True, check=True).stdout.split()
    return float(o[0]), o[1], int(o[2]) / 1024


print("| Veri | n |" + "".join(f" {ad[p]} |" for p in prog) + " NeT / Rust |" + " RAM: " + ", ".join(ad[p] for p in prog if p != "ayni") + " (MB) |")
print("|---|---:|" + "---:|" * (len(prog) + 2))
for tur in os.environ.get("TUR", "rastgele,sirali,ters,tekrarli,esit,neredeyse").split(","):
    for n in boylar:
        ms, ram = {p: [] for p in prog}, {p: 0 for p in prog}
        for i in range(turlar + 1):
            ozet = set()
            for p in prog[i % len(prog):] + prog[: i % len(prog)]:
                t, h, r = kos(p, tur, n)
                ozet.add(h)
                if i:  # 0. tur ısınmadır.
                    ms[p].append(t)
                    ram[p] = max(ram[p], r)
            assert len(ozet) == 1, (tur, n, ozet)
        m = {p: st.median(v) for p, v in ms.items()}
        f = lambda p: f" {m[p]:.2f} ({min(ms[p]):.2f}–{max(ms[p]):.2f}) |"
        print(f"| {tur} | {n} |" + "".join(f(p) for p in prog) + f" {m['net'] / m['rust']:.2f} | " + ", ".join(f"{ram[p]:.0f}" for p in prog if p != "ayni") + " |", flush=True)
