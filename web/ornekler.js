// Sayfadaki örnekler. Her biri testte derlenir; `hatali: true` olanların derlenmemesi beklenir.
"use strict";
const ORNEKLER = [
{ ad: "paralel", baslik: "Ödünç alan iş parçacıkları", kod: `use std.thread

fn main() {
    var sayilar = [5, 3, 8, 1, 9, 2]

    // Kapsam, içindeki bütün iş parçacıkları bitmeden kapanmaz.
    // Bu yüzden liste kopyalanmadan ödünç verilebilir.
    thread.scope(|s| {
        let (sol, sag) = (&mut sayilar[0..6]).split_at_mut(3)
        s.spawn(|| sol.sort())
        s.spawn(|| sag.sort())
    })
    print(sayilar)

    let toplam = sayilar.par_iter().map(|x| x * x).sum()
    print("karelerin toplamı: {toplam}")
}
` },
{ ad: "yaris", baslik: "Derlenmeyen veri yarışı", hatali: true, kod: `use std.thread

fn main() {
    var sayac = 0

    // İki iş parçacığı aynı değişkeni değiştirmek istiyor.
    // Derleyici programı çalıştırmadan yakalar.
    thread.scope(|s| {
        s.spawn(|| { sayac += 1 })
        s.spawn(|| { sayac += 1 })
    })
    print(sayac)
}
` },
{ ad: "merhaba", baslik: "Merhaba dünya", kod: `fn main() {
    let ad = "Dünya"
    print("Merhaba, {ad}!")

    for i in 1..=3 {
        print("{i} x {i} = {i * i}")
    }
}
` },
{ ad: "sekiller", baslik: "Enum ve desen eşleme", kod: `enum Sekil {
    Daire(yaricap: Float)
    Dikdortgen(en: Float, boy: Float)
    Nokta
}

fn alan(s: &Sekil) -> Float {
    match s {
        Daire(r) => 3.14159 * r * r
        Dikdortgen(en, boy) => en * boy
        Nokta => 0.0
    }
}

fn main() {
    let sekiller = [Sekil.Daire(2.0), Sekil.Dikdortgen(3.0, 4.5), Sekil.Nokta]
    for s in &sekiller {
        print(alan(s).to_fixed(2))
    }
}
` },
{ ad: "metin", baslik: "Kopyasız metin parçaları", kod: `fn main() {
    let metin = "elma, armut ,  kiraz,armut"
    var sayac: Map[StringView, Int] = Map.new()

    // Parçalar metni ödünç alır, yeni metin oluşturulmaz.
    for parca in metin.split_views(",") {
        let ad = parca.trim_view()
        let eski = match sayac.get(&ad) { Some(n) => *n, None => 0 }
        sayac.insert(ad, eski + 1)
    }
    for ad in ["elma", "armut", "kiraz"] {
        print("{ad}: {sayac.get(&ad.as_view()).unwrap()}")
    }
    print(metin[0..4])
}
` },
{ ad: "async", baslik: "Birlikte bekleyen görevler", kod: `use std.task

async fn pisir(ad: String, sure: Int) -> String {
    print("{ad} ocakta")
    await task.sleep(sure)
    print("{ad} hazır")
    ad
}

async fn main() {
    let demlik = task.spawn(pisir("çay", 300))
    let tabak = await task.all([pisir("yumurta", 200), pisir("ekmek", 100)])
    print(tabak)
    print(await demlik.join())
}
` },
{ ad: "girdi", baslik: "Girdi okuma ve hatalar", kod: `// Alttaki girdi kutusuna her satıra bir sayı yazın.
fn oku(satir: &String) -> Int! {
    satir.trim().to_int().ok_or("sayı değil: '{satir}'")
}

fn main() {
    var toplam = 0
    while let Some(satir) = read_line() {
        match oku(satir) {
            Ok(n) => { toplam += n }
            Err(e) => print("atlandı, {e}")
        }
    }
    print("toplam: {toplam}")
}
`, girdi: "12\n30\nkırk\n" },
];
if (typeof module !== "undefined") module.exports = { ORNEKLER };
