# Sıralama raporu

`sort`, `sort_by` ve `sort_by_key` için inceleme, değişiklikler ve Rust karşılaştırması. API değişmedi; sıralama kararlı kalır.

## Sonuç

36 ölçümün 17 tanesinde NeT Rust'ın `sort`undan %5'ten fazla hızlı, 10 tanesinde eşit (±%5), 9 tanesinde %5'ten fazla yavaştır. Tepe bellek kullanımı Rust'la aynıdır.

Geride kalınanlar: ters sıralı veride 1.000 ve üstü (1,19-1,41; iki dilde de 4 milyon eleman için 4-9 ms) ve tekrarlı veride 10.000 - 1 milyon arası (1,10-1,17), bir de çok eşit veride 100.000 (1,06).

## Nasıl ölçüldü?

`ESKI=<eski net> bench/siralama/calistir.sh 11`

- Aygıt: Android/Termux, aarch64; clang 21 `-O2`, rustc 1.99.1 `-C opt-level=2`. Bütün programlar aynı, en hızlı çekirdeğe sabitlendi. Telefon hızını ısıya göre değiştirir; satırları kendi içinde karşılaştırın, milisaniyeleri satırlar arasında değil.
- Girdi iki dilde aynı üreteçten gelir (`Int`/`i64`). Her turda bütün programların sonuç özeti karşılaştırılır.
- 10 milyondan küçük boylarda toplam 4 milyon elemanlık ayrı liste sıralanır ve toplam süre yazılır. Yalnızca sıralama ölçülür.
- 11 tur, her ölçüm ayrı süreç, programların sırası her turda döner, ilk tur sayılmaz. Hücreler: medyan (en düşük-en yüksek) ms.
- RAM: sürecin tepe değeri; girdi listeleri dahildir.
- "Rust, NeT algoritması" NeT'in yeni algoritmasının birebir Rust çevirisidir (`bench/siralama/ayni.rs`). Rust'ın kendi `sort`u aynı ailedendir ama aynı algoritma değildir (driftsort).
- `rastgele / 10.000.000` satırı yeniden ölçüldü: ilk ölçümde telefon hızı tur ortasında değişti (NeT 386,60, Rust 307,00; en düşükler 280,68 ve 291,94). Tablodaki ikinci ölçüm de oynaktır.

| Veri | n | NeT (eski) | NeT (yeni) | Rust `sort` | Rust, NeT algoritması | Eskiye göre | NeT / Rust | RAM: eski, yeni, Rust (MB) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| rastgele | 100 | 65,60 (65,08–65,86) | 61,75 (61,47–62,08) | 62,82 (62,33–64,97) | 73,03 (72,32–73,53) | 1,1× | 0,98 | 35, 35, 46 |
| rastgele | 1.000 | 86,38 (80,45–89,44) | 79,39 (73,98–81,50) | 78,76 (74,29–80,02) | 82,77 (78,22–85,49) | 1,1× | 1,01 | 37, 37, 37 |
| rastgele | 10.000 | 95,62 (95,24–96,11) | 84,77 (84,28–85,11) | 84,34 (83,63–85,14) | 89,64 (89,16–91,28) | 1,1× | 1,01 | 41, 41, 41 |
| rastgele | 100.000 | 122,44 (114,31–122,85) | 106,97 (100,67–108,65) | 107,28 (104,57–108,73) | 114,13 (109,53–117,13) | 1,1× | 1,00 | 34, 34, 34 |
| rastgele | 1.000.000 | 117,89 (112,73–143,87) | 103,76 (93,50–122,16) | 112,00 (90,07–145,08) | 110,55 (100,42–136,50) | 1,1× | 0,93 | 41, 41, 41 |
| rastgele | 10.000.000 | 454,56 (312,76–496,26) | 398,73 (281,87–433,84) | 426,27 (292,45–451,80) | 414,90 (281,77–433,19) | 1,1× | 0,94 | 156, 117, 117 |
| sıralı | 100 | 2,90 (2,67–3,72) | 3,05 (2,66–3,44) | 7,15 (5,95–8,75) | 7,06 (6,34–8,83) | 1,0× | 0,43 | 35, 35, 46 |
| sıralı | 1.000 | 3,69 (2,98–6,20) | 3,78 (2,95–4,33) | 5,32 (3,66–6,26) | 4,50 (3,06–5,37) | 1,0× | 0,71 | 37, 37, 36 |
| sıralı | 10.000 | 3,56 (2,52–5,96) | 3,29 (2,34–4,15) | 4,46 (4,01–5,17) | 3,67 (2,48–4,55) | 1,1× | 0,74 | 41, 41, 41 |
| sıralı | 100.000 | 2,89 (2,67–3,07) | 3,01 (2,81–3,16) | 4,06 (3,75–4,40) | 3,14 (3,01–3,71) | 1,0× | 0,74 | 34, 34, 34 |
| sıralı | 1.000.000 | 2,81 (2,58–2,93) | 2,71 (2,58–3,10) | 3,63 (3,40–4,08) | 3,12 (2,64–3,52) | 1,0× | 0,75 | 34, 34, 34 |
| sıralı | 10.000.000 | 6,34 (4,44–6,90) | 6,58 (4,45–9,76) | 7,61 (6,93–10,50) | 6,71 (5,61–7,51) | 1,0× | 0,86 | 79, 79, 79 |
| ters sıralı | 100 | 28,34 (25,84–42,31) | 5,36 (4,18–6,28) | 8,23 (7,15–9,32) | 8,37 (6,73–22,42) | 5,3× | 0,65 | 35, 35, 46 |
| ters sıralı | 1.000 | 40,83 (39,84–49,70) | 6,70 (6,11–7,46) | 5,27 (4,94–8,77) | 4,65 (3,68–6,24) | 6,1× | 1,27 | 36, 37, 36 |
| ters sıralı | 10.000 | 50,48 (49,78–51,66) | 8,83 (6,84–11,38) | 6,27 (5,21–12,80) | 6,41 (3,99–7,15) | 5,7× | 1,41 | 41, 41, 41 |
| ters sıralı | 100.000 | 67,54 (60,39–71,66) | 5,31 (4,63–8,29) | 3,96 (3,60–7,88) | 3,88 (2,65–6,12) | 12,7× | 1,34 | 34, 34, 34 |
| ters sıralı | 1.000.000 | 96,86 (83,19–135,51) | 5,20 (4,87–7,08) | 4,37 (3,62–7,02) | 3,98 (3,18–6,31) | 18,6× | 1,19 | 41, 34, 34 |
| ters sıralı | 10.000.000 | 305,21 (272,98–502,20) | 13,32 (10,14–14,69) | 11,19 (9,09–14,39) | 10,18 (8,79–14,49) | 22,9× | 1,19 | 156, 79, 79 |
| tekrarlı (√n farklı değer) | 100 | 81,17 (63,83–82,24) | 69,15 (56,38–69,80) | 70,90 (58,87–76,62) | 82,75 (66,54–88,85) | 1,2× | 0,98 | 35, 35, 46 |
| tekrarlı (√n farklı değer) | 1.000 | 75,70 (71,72–76,96) | 53,93 (52,00–54,85) | 51,83 (39,07–56,20) | 51,65 (49,43–53,59) | 1,4× | 1,04 | 37, 37, 37 |
| tekrarlı (√n farklı değer) | 10.000 | 50,21 (49,72–50,80) | 35,44 (31,76–46,32) | 32,14 (29,56–32,66) | 35,39 (24,43–35,62) | 1,4× | 1,10 | 41, 41, 41 |
| tekrarlı (√n farklı değer) | 100.000 | 67,10 (65,71–69,81) | 51,95 (51,54–53,46) | 45,73 (44,01–47,23) | 52,46 (50,85–53,78) | 1,3× | 1,14 | 34, 34, 34 |
| tekrarlı (√n farklı değer) | 1.000.000 | 79,74 (58,95–80,68) | 62,46 (46,66–63,86) | 53,27 (45,71–54,79) | 62,73 (48,15–64,01) | 1,3× | 1,17 | 41, 41, 41 |
| tekrarlı (√n farklı değer) | 10.000.000 | 148,01 (142,75–152,13) | 135,56 (131,81–138,30) | 156,48 (148,51–157,70) | 128,65 (124,63–130,63) | 1,1× | 0,87 | 156, 117, 117 |
| çok eşit (4 farklı değer) | 100 | 33,02 (31,63–42,15) | 23,11 (22,42–25,81) | 23,95 (23,27–25,66) | 30,47 (29,09–36,21) | 1,4× | 0,96 | 35, 35, 46 |
| çok eşit (4 farklı değer) | 1.000 | 20,86 (19,36–21,90) | 14,52 (13,79–16,51) | 15,49 (14,46–20,74) | 17,36 (16,36–19,34) | 1,4× | 0,94 | 37, 37, 37 |
| çok eşit (4 farklı değer) | 10.000 | 19,27 (17,98–21,63) | 13,00 (12,39–13,39) | 13,57 (11,28–14,26) | 16,02 (12,08–17,07) | 1,5× | 0,96 | 41, 41, 41 |
| çok eşit (4 farklı değer) | 100.000 | 30,42 (23,94–34,65) | 25,57 (21,21–26,51) | 24,19 (22,35–25,74) | 29,76 (23,93–31,64) | 1,2× | 1,06 | 34, 34, 34 |
| çok eşit (4 farklı değer) | 1.000.000 | 34,02 (24,46–39,59) | 27,31 (22,51–36,39) | 29,37 (25,75–34,55) | 31,36 (27,21–44,74) | 1,2× | 0,93 | 41, 41, 41 |
| çok eşit (4 farklı değer) | 10.000.000 | 70,35 (64,34–92,92) | 70,07 (64,35–82,78) | 92,37 (82,73–138,48) | 65,51 (59,22–92,81) | 1,0× | 0,76 | 156, 117, 118 |
| neredeyse sıralı (%1 takas) | 100 | 37,15 (33,07–39,22) | 27,80 (20,99–31,53) | 27,13 (21,11–32,71) | 33,20 (29,87–34,69) | 1,3× | 1,02 | 35, 35, 46 |
| neredeyse sıralı (%1 takas) | 1.000 | 44,42 (37,85–50,17) | 33,93 (26,31–37,90) | 53,46 (47,62–63,44) | 39,04 (30,30–41,34) | 1,3× | 0,63 | 36, 36, 37 |
| neredeyse sıralı (%1 takas) | 10.000 | 59,01 (47,49–63,89) | 48,32 (44,38–56,14) | 85,14 (76,88–95,24) | 48,72 (39,88–51,51) | 1,2× | 0,57 | 41, 41, 41 |
| neredeyse sıralı (%1 takas) | 100.000 | 76,47 (62,67–80,69) | 62,97 (50,06–70,23) | 75,90 (71,40–85,16) | 68,93 (58,65–74,41) | 1,2× | 0,83 | 34, 34, 34 |
| neredeyse sıralı (%1 takas) | 1.000.000 | 90,32 (88,27–97,05) | 74,23 (72,03–80,09) | 78,28 (66,88–85,77) | 80,12 (77,25–93,42) | 1,2× | 0,95 | 41, 41, 41 |
| neredeyse sıralı (%1 takas) | 10.000.000 | 251,69 (218,72–309,94) | 199,82 (183,92–235,20) | 222,47 (198,78–378,32) | 196,78 (178,14–308,09) | 1,3× | 0,90 | 155, 117, 117 |

## İnceleme

1. **Karmaşıklık.** Ortalama ve en kötü durum O(n log n): bölmeler `2 log n` derinliğini aşarsa birleştirmeli sıralamaya dönülür. Sıralı ve kesin ters sıralı veri O(n).
2. **Karşılaştırma maliyeti.** `Int` için `cmp(..) < 0` tek karşılaştırma komutuna iner, fonksiyon çağrısı kalmaz. `String` için `memcmp` baskındır.
3. **Bellek ayırma.** Sıralama başına bir tampon; 20 elemana kadar hiç yok.
4. **Kopyalama.** Her bölme düzeyi elemanı iki kez taşır (tampona ve geri); kararlı ve tamponlu bölmenin bedelidir, Rust da aynısını yapar.
5. **Önbellek.** Bölme ve birleştirme belleği sırayla gezer. Alt parçalar aynı tamponun başını yeniden kullanır.
6. **Dal tahmini.** Bölme, dörtlü sıralama ve birleştirme dallanmaz (`csel`/`cinc`). Yalnızca en çok 16 elemanlık araya sokma adımı dallanır.
7. **Yineleyici zinciri.** Sıralama işaretçiyle çalışır, yineleyici kullanmaz; ek maliyet yok.
8. **LLVM.** Eski bölme döngüsü pivotu her adımda bellekten okuyordu, çünkü LLVM tampona yazmanın onu değiştirmediğini kanıtlayamıyordu; döngü de açılmıyordu. Aynı algoritmanın Rust çevirisiyle süreler yakındır: kod üretiminde belirgin bir kayıp görünmüyor.
9. **Boylar.** Küçük listelerde araya sokma ve küçük parça sıralaması, büyüklerde bölme baskındır.
10. **Eşdeğerlik.** Yukarıdaki üçüncü program bunun içindir.

## Ne değişti?

| Değişiklik | Etkisi |
|---|---|
| Pivotun kopyası döngü dışında, döngü dörderli açılır | rastgele veride boya göre %6-13 |
| Kesin azalan baş parça ters çevrilir | ters sıralı veride 5-23 kat |
| Pivot, üst bölmenin pivotuna eşitse doğrudan eşitler ayrılır | tekrarlı veride boş bölme turu kalkar |
| 32 elemana kadar iki yarı ayrı sıralanıp bir kez birleştirilir | küçük ve neredeyse sıralı veri |
| 8 MB'tan büyük veri iki yarıda sıralanıp birleştirilir | tampon yarıya iner: 10 milyonda 155 MB yerine 117 MB |

Denenip bırakılan: açılma sayısını koşulla seçen bölme döngüsü (LLVM açmadı, yavaşladı).

## Güvenlik ve doğruluk

- `tests/pass/sirala.nt`: 608 boy/biçim birleşiminde ve 8 MB üstünde kararlılık; tutarsız karşılaştırma fonksiyonunda hiçbir elemanın kaybolmadığı. Hata ayıklama, release ve AddressSanitizer altında çalışır.
- Pivotun bit kopyası yalnızca okunur ve yok edilmez. Panik süreci bitirdiğinden yarım kalmış durum görülmez.

## Yapılabilecekler

- Birden çok sıralı parçadan oluşan veri (art arda eklenmiş listeler) için parçaları doğrudan birleştirmek; Rust'ın `sort`u bunu yapar, NeT yapmaz ve bu tabloda ölçülmedi.
- `Int` gibi tiplerde kararlılık fark edilmez; onlara özel bir yol denenebilir.
