# 10. Tipler

## Alanlı tipler

`type`, ilişkili değerleri tek tipte toplar. Metotlar alanların altına yazılır:

```net
type Hesap: Show
    sahip: String
    bakiye: Int

    /// self almayan fonksiyon, tipin adıyla çağrılır.

    yeni(sahip: String) -> Hesap = Hesap(sahip:, bakiye: 0)
    yatir(~self, miktar: Int) = .bakiye += miktar
    ozet(self) -> String = "{.sahip}: {.bakiye} TL"

h = Hesap.yeni("Deniz")
h.yatir(150)
print(h.ozet())
print(h)
```
```çıktı
Deniz: 150 TL
Hesap(sahip: "Deniz", bakiye: 150)
```

- `self` okur, `~self` değiştirir, `move self` tüketir.
- Metot içinde `.bakiye`, `self.bakiye` demektir.
- `Hesap("Deniz", 0)` da yazılabilir: alanlar tanımdaki sırayla ve eksiksiz verilir.
- `sahip:` tek başına yazılırsa `sahip: sahip` demektir.
- Metodu olmayan küçük tipler tek satıra sığar: `type Nokta(x, y: Int)`.
- `Hesap(sahip: "Ece", ..eski)` kalan alanları `eski`den alır.

## Hazır davranışlar

Tip adından sonra `:` ile yazılan bu adlar için kodu derleyici üretir:

| Ad | Kazandırdığı |
|---|---|
| `Show` | yazdırma |
| `Eq`, `Ord` | karşılaştırma, sıralama |
| `Clone` | `.clone()`; alanları kopyalanabilen tiplere kendiliğinden eklenir |
| `Copy` | atamada kendiliğinden kopyalanma |
| `Hash` | `Map` anahtarı, `Set` elemanı olabilme (`Eq` ile birlikte) |
| `Default` | `Tip.default()` |

## Seçenekli tipler (enum)

Birkaç seçenekten biri olan değer. Her seçenek veri taşıyabilir:

```net
type Sekil
    Daire(Float)
    Dikdortgen(en: Float, boy: Float)
    Nokta

    alan(self) -> Float = when self
        Daire(r) -> 3.14 * r * r
        Dikdortgen(en, boy) -> en * boy
        Nokta -> 0

for s in [Sekil.Daire(1.0), Sekil.Dikdortgen(2.0, 3.0), Sekil.Nokta]: print(s.alan())
```
```çıktı
3.14
6.0
0.0
```

Kurarken `Sekil.Daire(...)`, desende yalnızca `Daire(...)` yazılır.

## Özyinelemeli tipler

Kendini içeren bir tip için araya `Box` gerekir. `Box`, değeri heap'te tutar:

```net
type Agac = Yaprak | Dugum(Box[Agac], Int, Box[Agac])

toplam(a: &Agac) -> Int = when a: Yaprak -> 0, Dugum(sol, n, sag) -> toplam(sol) + n + toplam(sag)

dal = n => Box.new(Agac.Dugum(Box.new(Agac.Yaprak), n, Box.new(Agac.Yaprak)))
print(toplam(&Agac.Dugum(dal(1), 5, dal(3))))
```
```çıktı
9
```

## Trait: ortak davranış

```net
trait Hayvan
    ses(self) -> String
    tanit(self) -> String = "bu hayvan {.ses()} der"
type Kedi
type Inek(ad: String)
Kedi: Hayvan
    ses(self) -> String = "miyav"
Inek: Hayvan
    ses(self) -> String = "möö"
    tanit(self) -> String = "{.ad}: {.ses()}"

// dyn: farklı tipler aynı listede
ciftlik: List[dyn Hayvan] = [Kedi(), Inek(ad: "Sarıkız")]
for h in ciftlik: print(h.tanit())
```
```çıktı
bu hayvan miyav der
Sarıkız: möö
```

`dyn Hayvan` zaten kutuludur, `Box[dyn Hayvan]` yazmayın: bellek iki kez ayrılır. Derleyici bunu `U0006` ile söyler.

## Tip takma adı

Uzun bir tipe kısa bir ad verebilirsiniz. Yeni bir tip oluşmaz: `Tablo` ile `Map[String, List[Int]]` aynı şeydir.

```net
type Tablo = Map[String, List[Int]]
type Ikili[T] = (T, T)

toplam(t: Tablo, ad: String) -> Int = t.get(ad).map(l => l.iter().sum()).unwrap_or(0)
ters(p: Ikili[Int]) -> Ikili[Int] = (p.1, p.0)

print(toplam(["Ada": [3, 4]], "Ada"), ters((1, 2)))
```

`type Renk = Kirmizi | Mavi` ise takma ad değil, varyantları olan yeni bir tiptir.

## Yapıcıyı fonksiyon gibi vermek

Fonksiyon beklenen yerde `x => Some(x)` yerine `Some` yazılabilir. Kendi tiplerinizde de geçerlidir:

```net
type Sekil = Daire(Float) | Kare(Float)
type Para(tutar: Int)

print([1, 2].into_iter().map(Some).collect())
print([1.5, 2.0].into_iter().map(Sekil.Daire).collect().len())
print([5, 10].into_iter().map(Para).map(p => p.tutar).sum())
```
