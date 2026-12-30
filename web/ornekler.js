// Sayfadaki örnekler. Her biri testte derlenir; `hatali: true` olanların derlenmemesi beklenir.
"use strict";
const ORNEKLER = [
{ ad: "paralel", baslik: "Ödünç alan iş parçacıkları", kod: `use std.thread

sayilar = [5, 3, 8, 1, 9, 2]

// Kapsam, içindeki bütün iş parçacıkları bitmeden kapanmaz.
// Bu yüzden liste kopyalanmadan ödünç verilebilir.
thread.scope(s =>
    (sol, sag) := (~sayilar[0..6]).split_at_mut(3)
    s.spawn(() => sol.sort())
    s.spawn(() => sag.sort()))
print(sayilar)

toplam = sayilar.par_iter().map(x => x * x).sum()
print("karelerin toplamı: {toplam}")
` },
{ ad: "yaris", baslik: "Derlenmeyen veri yarışı", hatali: true, kod: `use std.thread

sayac = 0

// İki iş parçacığı aynı değişkeni değiştirmek istiyor.
// Derleyici programı çalıştırmadan yakalar.
thread.scope(s =>
    s.spawn(() => sayac += 1)
    s.spawn(() => sayac += 1))
print(sayac)
` },
{ ad: "merhaba", baslik: "Merhaba dünya", kod: `ad = "Dünya"
print("Merhaba, {ad}!")

for i in 1..=3: print("{i} x {i} = {i * i}")
` },
{ ad: "sekiller", baslik: "Tipler ve desen eşleme", kod: `type Sekil
    Daire(yaricap: Float)
    Dikdortgen(en: Float, boy: Float)
    Nokta

alan(s: &Sekil) -> Float = when s
    Daire(r) -> 3.14159 * r * r
    Dikdortgen(en, boy) -> en * boy
    Nokta -> 0.0

sekiller = [Sekil.Daire(2.0), Sekil.Dikdortgen(3.0, 4.5), Sekil.Nokta]
for s in &sekiller: print(alan(s).to_fixed(2))
` },
{ ad: "metin", baslik: "Kopyasız metin parçaları", kod: `metin = "elma, armut ,  kiraz,armut"
sayac: Map[StringView, Int] = [:]

// Parçalar metni ödünç alır, yeni metin oluşturulmaz.
for parca in metin.split_views(",")
    ad = parca.trim_view()
    eski = when sayac.get(&ad): Some(n) -> *n, None -> 0
    sayac[ad] = eski + 1
for ad in ["elma", "armut", "kiraz"]
    print("{ad}: {sayac.get(&ad.as_view()).unwrap()}")
print(metin[0..4])
` },
{ ad: "async", baslik: "Birlikte bekleyen görevler", kod: `use std.task

async pisir(ad: String, sure: Int) -> String
    print("{ad} ocakta")
    await task.sleep(sure)
    print("{ad} hazır")
    ad

demlik = task.spawn(pisir("çay", 300))
tabak = await task.all([pisir("yumurta", 200), pisir("ekmek", 100)])
print(tabak)
print(await demlik.join())
` },
{ ad: "girdi", baslik: "Girdi okuma ve hatalar", kod: `// Alttaki girdi kutusuna her satıra bir sayı yazın.
oku(satir: &String) -> Int! = satir.trim().to_int().ok_or("sayı değil: '{satir}'")

toplam = 0
while Some(satir) := read_line()
    when oku(satir)
        Ok(n) -> toplam += n
        Err(e) -> print("atlandı, {e}")
print("toplam: {toplam}")
`, girdi: "12\n30\nkırk\n" },
];
// Aynı örneklerin İngilizcesi; `kod` yoksa Türkçesi gösterilir.
const EXAMPLES = {
paralel: { baslik: "Threads that borrow", kod: `use std.thread

numbers = [5, 3, 8, 1, 9, 2]

// The scope does not end until every thread inside it is done,
// so the list can be lent out without copying.
thread.scope(s =>
    (left, right) := (~numbers[0..6]).split_at_mut(3)
    s.spawn(() => left.sort())
    s.spawn(() => right.sort()))
print(numbers)

total = numbers.par_iter().map(x => x * x).sum()
print("sum of squares: {total}")
` },
yaris: { baslik: "A data race that won't compile", kod: `use std.thread

counter = 0

// Two threads want to change the same variable.
// The compiler catches it before the program runs.
thread.scope(s =>
    s.spawn(() => counter += 1)
    s.spawn(() => counter += 1))
print(counter)
` },
merhaba: { baslik: "Hello world", kod: `name = "World"
print("Hello, {name}!")

for i in 1..=3: print("{i} x {i} = {i * i}")
` },
sekiller: { baslik: "Types and pattern matching", kod: `type Shape
    Circle(radius: Float)
    Rectangle(width: Float, height: Float)
    Point

area(s: &Shape) -> Float = when s
    Circle(r) -> 3.14159 * r * r
    Rectangle(w, h) -> w * h
    Point -> 0.0

shapes = [Shape.Circle(2.0), Shape.Rectangle(3.0, 4.5), Shape.Point]
for s in &shapes: print(area(s).to_fixed(2))
` },
metin: { baslik: "Text pieces without copying", kod: `text = "apple, pear ,  cherry,pear"
counts: Map[StringView, Int] = [:]

// The pieces borrow the text, no new strings are created.
for piece in text.split_views(",")
    name = piece.trim_view()
    old = when counts.get(&name): Some(n) -> *n, None -> 0
    counts[name] = old + 1
for name in ["apple", "pear", "cherry"]
    print("{name}: {counts.get(&name.as_view()).unwrap()}")
print(text[0..5])
` },
async: { baslik: "Tasks that wait together", kod: `use std.task

async cook(name: String, time: Int) -> String
    print("{name} on the stove")
    await task.sleep(time)
    print("{name} ready")
    name

pot = task.spawn(cook("tea", 300))
plate = await task.all([cook("egg", 200), cook("toast", 100)])
print(plate)
print(await pot.join())
` },
girdi: { baslik: "Reading input and errors", kod: `// Write one number per line in the input box below.
parse(line: &String) -> Int! = line.trim().to_int().ok_or("not a number: '{line}'")

total = 0
while Some(line) := read_line()
    when parse(line)
        Ok(n) -> total += n
        Err(e) -> print("skipped, {e}")
print("total: {total}")
`, girdi: "12\n30\nforty\n" },
};
const orneklerDilde = en => en ? ORNEKLER.map(o => ({ ...o, ...EXAMPLES[o.ad] })) : ORNEKLER;
if (typeof module !== "undefined") module.exports = { orneklerDilde };
