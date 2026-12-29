#!/usr/bin/env python3
"""Logoyu üretir: yarısı dişli, yarısı altıgen; ikisini N'nin çaprazı birleştirir."""
import math, os

BURA = os.path.dirname(os.path.abspath(__file__))
P = lambda r, a: (r * math.cos(math.radians(a)), r * math.sin(math.radians(a)))
yol = lambda n: "M" + "L".join(f"{x:.2f} {y:.2f}" for x, y in n) + "Z"

A = math.degrees(math.atan2(50, 37))   # N çaprazının açısı
ALT = 100 * math.cos(math.radians(30)) # altıgenin iç yarıçapı
R = ALT / math.cos(math.radians(A - 60))  # dişli gövdesi, birleşme yerinde altıgenle aynı

# Dişli yarısı: açı A'dan A+180'e (ekranda sol alt)
adim = 180 / 8
dis = [P(R, A)]
for k in range(8):
    o = A + adim * (k + .5)
    for r, d in ((R, -.27), (R + 13, -.17), (R + 13, .17), (R, .27)):
        dis.append(P(r, o + d * adim))
    for j in range(1, 5):      # dişler arası yay
        a = o + adim * (.27 + .46 * j / 5)
        if a < A + 180: dis.append(P(R, a))
dis.append(P(R, A + 180))
# Altıgen yarısı: A+180'den A+360'a
alt = [P(R, A + 180)] + [P(100, a) for a in (270, 330, 390)] + [P(R, A)]

ISARET = f'''<path d="{yol(dis)}" fill="url(#t)" stroke="url(#t)" stroke-width="4" stroke-linejoin="round"/>
<path d="{yol(alt)}" fill="url(#m)" stroke="url(#m)" stroke-width="4" stroke-linejoin="round"/>
<path d="M-37 50V-50L37 50V-50" fill="none" stroke="#fff" stroke-width="21" stroke-linejoin="round" stroke-linecap="round"/>'''
RENK = '''<defs>
<linearGradient id="t" gradientUnits="userSpaceOnUse" x1="-90" y1="-40" x2="40" y2="100"><stop stop-color="#f4793b"/><stop offset="1" stop-color="#c23b16"/></linearGradient>
<linearGradient id="m" gradientUnits="userSpaceOnUse" x1="-20" y1="-100" x2="90" y2="60"><stop stop-color="#3f93e6"/><stop offset="1" stop-color="#12529c"/></linearGradient>
</defs>'''

def yaz(ad, kutu, ic):
    x, y, w, h = kutu
    with open(os.path.join(BURA, ad), "w") as f:
        f.write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x} {y} {w} {h}" width="{w}" height="{h}" role="img" aria-label="NeT">\n<title>NeT</title>\n{RENK}\n{ic}\n</svg>\n')

yaz("net.svg", (-112, -112, 224, 224), ISARET)
# Yazı da çizgilerden oluşur: yazı tipine bağımlı değildir.
for ad, renk in (("net-yazi-acik.svg", "#16202b"), ("net-yazi-koyu.svg", "#f3f6fa")):
    harf = (f'<g fill="none" stroke="{renk}" stroke-width="22" stroke-linejoin="round" stroke-linecap="round">'
            '<path d="M154 50V-50L230 50V-50"/>'
            '<path d="M273 15H345A36 36 0 1 0 334 41"/>'
            '<path d="M374 -50H458M416 -50V50"/></g>')
    yaz(ad, (-112, -112, 596, 224), ISARET + "\n" + harf)
