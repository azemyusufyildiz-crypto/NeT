# 10. Struct ve Enum

## Struct

İlişkili değerleri tek tipte toplar. Metotlar `impl` içine yazılır:

```yalin
struct Hesap with Show {
    sahip: String
    bakiye: Int
}

impl Hesap {
    /// self almayan fonksiyon, tipin adıyla çağrılır.
    fn yeni(sahip: String) -> Hesap { Hesap { sahip, bakiye: 0 } }
    fn yatir(&mut self, miktar: Int) { self.bakiye += miktar }
    fn ozet(&self) -> String { "{self.sahip}: {self.bakiye} TL" }
}

fn main() {
    var h = Hesap.yeni("Deniz")
    h.yatir(150)
    print(h.ozet())
    print(h)
}
```
```çıktı
Deniz: 150 TL
Hesap { sahip: "Deniz", bakiye: 150 }
```

- `&self` okur, `&mut self` değiştirir, `self` tüketir.
- Alanlar satırla ya da virgülle ayrılır.
- `Hesap { sahip: "Ece", ..eski }` kalan alanları `eski`den alır.

## `with`: hazır davranışlar

| Ad | Kazandırdığı |
|---|---|
| `Show` | yazdırma |
| `Eq`, `Ord` | karşılaştırma, sıralama |
| `Clone` | `.clone()` |
| `Copy` | atamada kendiliğinden kopyalanma |
| `Hash` | `Map` anahtarı, `Set` elemanı olabilme (`Eq` ile birlikte) |
| `Default` | `Tip.default()` |

## Enum

Birkaç seçenekten biri olan değer. Her seçenek veri taşıyabilir:

```yalin
enum Sekil {
    Daire(Float)
    Dikdortgen(en: Float, boy: Float)
    Nokta
}

impl Sekil {
    fn alan(&self) -> Float {
        match self {
            Daire(r) => 3.14 * r * r
            Dikdortgen(en, boy) => en * boy
            Nokta => 0
        }
    }
}

fn main() {
    for s in [Sekil.Daire(1.0), Sekil.Dikdortgen(2.0, 3.0), Sekil.Nokta] { print(s.alan()) }
}
```
```çıktı
3.14
6.0
0.0
```

Kurarken `Sekil.Daire(...)`, desende yalnızca `Daire(...)` yazılır.

## Özyinelemeli tipler

Kendini içeren bir tip için araya `Box` gerekir. `Box`, değeri heap'te tutar:

```yalin
enum Agac { Yaprak, Dugum(Box[Agac], Int, Box[Agac]) }

fn toplam(a: &Agac) -> Int {
    match a { Yaprak => 0, Dugum(sol, n, sag) => toplam(sol) + n + toplam(sag) }
}

fn main() {
    let yap = |n| Box.new(Agac.Dugum(Box.new(Agac.Yaprak), n, Box.new(Agac.Yaprak)))
    print(toplam(&Agac.Dugum(yap(1), 5, yap(3))))
}
```
```çıktı
9
```

## Trait: ortak davranış

```yalin
trait Hayvan {
    fn ses(&self) -> String
    fn tanit(&self) -> String { "bu hayvan {self.ses()} der" }
}
struct Kedi {}
struct Inek { ad: String }
impl Hayvan for Kedi { fn ses(&self) -> String { "miyav" } }
impl Hayvan for Inek {
    fn ses(&self) -> String { "möö" }
    fn tanit(&self) -> String { "{self.ad}: {self.ses()}" }
}

fn main() {
    // dyn: farklı tipler aynı listede
    let ciftlik: List[dyn Hayvan] = [Kedi {}, Inek { ad: "Sarıkız" }]
    for h in ciftlik { print(h.tanit()) }
}
```
```çıktı
bu hayvan miyav der
Sarıkız: möö
```
