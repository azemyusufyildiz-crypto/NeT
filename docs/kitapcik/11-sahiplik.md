# 11. Ownership (sahiplik) ve Borrowing (ödünç alma)

Yalın'ın en önemli konusu budur. Üç kural vardır.

## Kural 1: Her değerin tek sahibi vardır

Değer başka bir değişkene ya da fonksiyona verildiğinde sahiplik **taşınır**. Eski ad artık kullanılamaz:

```yalin-hata E0401
fn tuket(s: String) { print(s) }

fn main() {
    let ad = "Can"
    tuket(ad)
    print(ad)
}
```

```text
hata[E0401]: taşınmış değer kullanılıyor: 'ad'
```

Neden? Sahip kapsamdan çıkınca değer yok edilir. İki sahip olsaydı aynı bellek iki kez bırakılırdı.

Üç çözüm vardır: ödünç vermek, kopyalamak ya da `Copy` bir tip kullanmak.

```yalin
fn oku(s: &String) { print(s) }

fn main() {
    let ad = "Can"
    oku(ad)                 // ödünç: parametre & olduğu için taşınmaz
    let kopya = ad.clone()  // açık kopya
    print("{ad} {kopya}")
    let a = 5
    let b = a               // Int Copy'dir, kendiliğinden kopyalanır
    print(a + b)
}
```
```çıktı
Can
Can Can
10
```

Sayılar, `Bool`, `Char`, `&T` ve `with Copy` yazılmış struct'lar `Copy`'dir. `String`, `List` ve `Map` değildir.

## Kural 2: Ya çok okuyan ya tek yazan

Bir değer aynı anda ya istenen sayıda `&` ile okunabilir ya da **tek bir** `&mut` ile değiştirilebilir:

```yalin-hata E0403
fn main() {
    var sayilar = [1, 2, 3]
    let ilk = &sayilar[0]
    sayilar.push(4)
    print(ilk)
}
```

`push` listeyi bellekte başka yere taşıyabilir; o zaman `ilk` boş bir adresi gösterirdi. C'de bu sessiz bir hatadır, Yalın derlemez.

Ödünç, **son kullanıldığı yerde** biter. Sırayı değiştirmek yeterlidir:

```yalin
fn main() {
    var sayilar = [1, 2, 3]
    let ilk = &sayilar[0]
    print(ilk)          // ödünç burada bitti
    sayilar.push(4)
    print(sayilar)
}
```
```çıktı
1
[1, 2, 3, 4]
```

## Kural 3: Ödünç, sahibinden uzun yaşayamaz

```yalin-hata E0404
fn main() {
    var r = &"boş"
    {
        let gecici = "a" + "b"
        r = &gecici
    }
    print(r)
}
```

## Ne zaman `&` yazmalıyım?

- Parametre `&T` ise çağırırken bir şey yazmazsınız, ödünç kendiliğinden alınır.
- Değiştirme her zaman görünür: `f(&mut x)`.
- Metotlarda (`x.push(1)`) ikisi de kendiliğinden yapılır.

## Referans döndürmek ve `from`

Dönen referansın nereden ödünç alındığı bilinmelidir. Kural basittir: metotta `self`, fonksiyonda tüm referans parametreler kaynak sayılır.

```yalin
fn uzun_olan(a: &String, b: &String) -> &String { if a.len() > b.len() { a } else { b } }

fn main() { print(uzun_olan("kısa", "daha uzun")) }
```
```çıktı
daha uzun
```

Yalnızca birinden döndürüyorsanız `from` ile söyleyin. Böylece diğeri gereksiz yere kilitlenmez:

```yalin
fn sec(l: &List[String], i: &Int) -> &String from l { &l[*i] }

fn main() {
    let l = ["a", "b"]
    let s = { let i = 1; sec(l, i) }    // i çoktan yok oldu, sorun değil
    print(s)
}
```
```çıktı
b
```

## Dilimler: `&[T]`

Bir listenin bir bölümünü **kopyalamadan** ödünç almak için dilim kullanılır. `&[T]` okur, `&mut [T]` değiştirir:

```yalin
fn topla(s: &[Int]) -> Int { s.iter().sum() }
fn sifirla(s: &mut [Int]) { for x in s { *x = 0 } }

fn main() {
    var l = [1, 2, 3, 4, 5]
    print(topla(l))             // listenin tümü
    print(topla(l[1..4]))       // [2, 3, 4]
    sifirla(&mut l[0..2])
    print(l)
    for p in l.chunks(2) { print(p) }
}
```
```çıktı
15
9
[0, 0, 3, 4, 5]
[0, 0]
[3, 4]
[5]
```

`&[T]` bekleyen fonksiyona liste, sabit dizi ya da başka bir dilim verilebilir. Aralığın iki ucu da yazılır, sınır dışıysa program panikler. Ödünç kuralları aynen geçerlidir:

```yalin-hata E0403
fn main() {
    var l = [1, 2, 3]
    let s = l[0..2]
    l.push(4)
    print(s)
}
```

Aynı listenin iki parçasını birlikte değiştirmek için `split_at_mut` kullanılır:

```yalin
fn main() {
    var l = [1, 2, 3, 4]
    let (a, b) = (&mut l[0..4]).split_at_mut(2)
    a[0] = b[1]
    b[0] = 9
    print(l)
}
```
```çıktı
[4, 2, 9, 4]
```

Sahipli kopya gerekiyorsa `l[1..3].to_list()` ya da `l.slice(1, 3)` yazın. Metinlerde dilim yoktur, `s.slice(a, b)` kopyalar.

## Struct içinde referans

Doğrudan yazılır, ek işaret gerekmez. Derleyici, struct'ın gösterdiği değerden uzun yaşamasını önler:

```yalin
struct Bakis { metin: &String }

impl Bakis { fn ilk_kelime(&self) -> String { self.metin.words()[0].clone() } }

fn main() {
    let t = "merhaba dünya"
    let b = Bakis { metin: t }
    print(b.ilk_kelime())
}
```
```çıktı
merhaba
```

`&self` dışında, struct'ın *içindeki* referansın ömrüyle döndürmek için `-> &String from Self` yazılır.
