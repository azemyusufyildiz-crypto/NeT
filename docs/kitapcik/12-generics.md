# 12. Generics

Aynı kodu farklı tipler için yazmamak için tip parametresi kullanılır. Köşeli parantezle yazılır:

```yalin
struct Kutu[T] { icerik: T }

impl[T] Kutu[T] {
    fn yeni(icerik: T) -> Kutu[T] { Kutu { icerik } }
    fn ac(self) -> T { self.icerik }
}

fn main() {
    print(Kutu.yeni(5).ac() + 1)
    print(Kutu.yeni("metin").ac())
}
```
```çıktı
6
metin
```

## Sınırlar

`T` herhangi bir tip olabileceği için onunla ne yapabileceğinizi trait sınırı belirler:

```yalin
fn en_buyuk[T: Ord + Show](l: &List[T]) -> String {
    match l.iter().max() { Some(x) => "en büyük: {x}", None => "boş" }
}

fn main() {
    print(en_buyuk([3, 9, 2]))
    print(en_buyuk(["b", "a"]))
}
```
```çıktı
en büyük: 9
en büyük: b
```

Sınır sağlanmazsa çağrıda açık bir hata alırsınız:

```yalin-hata E0203
struct Araba { hiz: Int }

fn main() { print(Araba { hiz: 90 }) }
```

## Generic trait

```yalin
trait Donustur[T] { fn donustur(&self) -> T }
struct Derece { c: Float }
impl Donustur[Float] for Derece { fn donustur(&self) -> Float { self.c * 1.8 + 32.0 } }

fn main() { print(Derece { c: 100.0 }.donustur()) }
```
```çıktı
212.0
```

Bir tip, bir trait'i yalnızca **bir kez** uygulayabilir. Yani `Donustur[Float]` ve `Donustur[Int]` aynı tipe birlikte verilemez.

## İlişkili tip

Bir trait'in kullandığı tipi, onu uygulayan tip belirleyecekse `type` yazılır:

```yalin
trait Kap {
    type Oge: Show
    fn al(&self, i: Int) -> Self.Oge
    fn boy(&self) -> Int
}

struct Kareler { n: Int }
impl Kap for Kareler {
    type Oge = Int
    fn al(&self, i: Int) -> Int { i * i }
    fn boy(&self) -> Int { self.n }
}

fn hepsi[K: Kap](k: &K) -> List[K.Oge] { (0..k.boy()).map(|i| k.al(i)).collect() }
fn topla[K: Kap[Oge = Int]](k: &K) -> Int { hepsi(k).iter().sum() }

fn main() {
    print(hepsi(Kareler { n: 4 }))
    print(topla(Kareler { n: 4 }))
}
```
```çıktı
[0, 1, 4, 9]
14
```

- Trait ve impl içinde `Self.Oge`, sınırı `K: Kap` olan generic kodda `K.Oge` yazılır.
- `Kap[Oge = Int]` ilişkili tipi sabitler. `dyn Kap[Oge = Int]` için bu zorunludur.
- Struct alanında `K.Oge` kullanılamaz; struct'a ayrı bir tip parametresi ekleyin.

## Statik mi, dinamik mi?

| | `[T: Sekil]` | `dyn Sekil` |
|---|---|---|
| Kod | her tip için ayrı üretilir | tek kopya |
| Çağrı | doğrudan, satır içine alınabilir | tablo üzerinden |
| Farklı tipler aynı listede | hayır | evet |

Varsayılan seçiminiz generic olsun, karışık tip gerekiyorsa `dyn` kullanın.
