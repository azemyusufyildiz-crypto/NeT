# 12. Generics

Aynı kodu farklı tipler için yazmamak için tip parametresi kullanılır. Köşeli parantezle yazılır:

```net
type Kutu[T](icerik: T)
    yeni(icerik: T) -> Kutu[T] = Kutu(icerik:)
    ac(move self) -> T = .icerik

print(Kutu.yeni(5).ac() + 1)
print(Kutu.yeni("metin").ac())
```
```çıktı
6
metin
```

## Sınırlar

`T` herhangi bir tip olabileceği için onunla ne yapabileceğinizi trait sınırı belirler:

```net
en_buyuk[T: Ord + Show](l: &List[T]) -> String = when l.iter().max(): Some(x) -> "en büyük: {x}", None -> "boş"

print(en_buyuk([3, 9, 2]))
print(en_buyuk(["b", "a"]))
```
```çıktı
en büyük: 9
en büyük: b
```

Sınır sağlanmazsa çağrıda açık bir hata alırsınız:

```net-hata E0203
type Araba(hiz: Int)

print(Araba(hiz: 90))
```

## Generic trait

```net
trait Donustur[T]
    donustur(self) -> T
type Derece(c: Float)
Derece: Donustur[Float]
    donustur(self) -> Float = .c * 1.8 + 32.0

print(Derece(c: 100.0).donustur())
```
```çıktı
212.0
```

Bir tip, bir trait'i yalnızca **bir kez** uygulayabilir. Yani `Donustur[Float]` ve `Donustur[Int]` aynı tipe birlikte verilemez.

## İlişkili tip

Bir trait'in kullandığı tipi, onu uygulayan tip belirleyecekse `type` yazılır:

```net
trait Kap
    type Oge: Show
    al(self, i: Int) -> Self.Oge
    boy(self) -> Int

type Kareler(n: Int)
Kareler: Kap
    type Oge = Int
    al(self, i: Int) -> Int = i * i
    boy(self) -> Int = .n

hepsi[K: Kap](k: &K) -> List[K.Oge] = (0..k.boy()).map(i => k.al(i)).collect()
topla[K: Kap[Oge = Int]](k: &K) -> Int = hepsi(k).iter().sum()

print(hepsi(Kareler(n: 4)))
print(topla(Kareler(n: 4)))
```
```çıktı
[0, 1, 4, 9]
14
```

- Trait içinde ve uygulamasında `Self.Oge`, sınırı `K: Kap` olan generic kodda `K.Oge` yazılır.
- `Kap[Oge = Int]` ilişkili tipi sabitler. `dyn Kap[Oge = Int]` için bu zorunludur.
- Tip alanında `K.Oge` kullanılamaz; tipe ayrı bir tip parametresi ekleyin.

## Statik mi, dinamik mi?

| | `[T: Sekil]` | `dyn Sekil` |
|---|---|---|
| Kod | her tip için ayrı üretilir | tek kopya |
| Çağrı | doğrudan, satır içine alınabilir | tablo üzerinden |
| Farklı tipler aynı listede | hayır | evet |

Varsayılan seçiminiz generic olsun, karışık tip gerekiyorsa `dyn` kullanın.

## Bir trait'i farklı argümanlarla uygulamak

Parametresi olan bir trait aynı tipe birden çok kez uygulanabilir. Hangisinin çalışacağını beklenen tip belirler:

```net
trait Cevir[T]
    cevir(self) -> T

Int: Cevir[String]
    cevir(self) -> String = "<{*self}>"
Int: Cevir[Float]
    cevir(self) -> Float = *self / 2.0

s: String = 7.cevir()
f: Float = 7.cevir()
print(s, f)
```
```çıktı
<7> 3.5
```

Beklenen tip belli değilse derleyici seçim yapmaz, hata verir.
