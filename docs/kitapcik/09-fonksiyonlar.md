# 9. Fonksiyonlar

Parametre ve dönüş tipleri yazılır. Son ifade dönüş değeridir:

```yalin
fn alan(en: Int, boy: Int) -> Int { en * boy }

fn mutlak(n: Int) -> Int {
    if n < 0 { return -n }
    n
}

fn main() { print("{alan(3, 4)} {mutlak(-5)}") }
```
```çıktı
12 5
```

## Parametre biçimleri

| Yazım | Anlamı | Çağrı |
|---|---|---|
| `x: T` | sahipliği alır | `f(x)` |
| `x: &T` | okumak için ödünç alır | `f(x)` |
| `x: &mut T` | değiştirmek için ödünç alır | `f(&mut x)` |
| `var x: T` | sahipliği alır, içeride değiştirebilir | `f(x)` |

```yalin
fn uzunluk(s: &String) -> Int { s.len() }
fn unlem(s: &mut String) { s.push("!") }

fn main() {
    var mesaj = "selam"
    unlem(&mut mesaj)
    print("{mesaj} {uzunluk(mesaj)}")
}
```
```çıktı
selam! 6
```

## Kapanışlar

Kapanış, çevresindeki değişkenleri kullanabilen adsız fonksiyondur:

```yalin
fn main() {
    let carpan = 3
    let carp = |x| x * carpan
    print(carp(5))

    var sayac = 0
    let artir = || { sayac += 1 }
    artir()
    artir()
    print(sayac)
}
```
```çıktı
15
2
```

Kapanış, yakaladığı değişkenleri gerektiği kadar ödünç alır. `move |x| ...` yazarsanız sahipliklerini alır.

## Fonksiyon alan fonksiyonlar

```yalin
fn iki_kez[F: Fn(Int) -> Int](f: F, x: Int) -> Int { f(f(x)) }
fn arttir(x: Int) -> Int { x + 1 }

fn main() {
    print(iki_kez(|x| x * 10, 5))
    print(iki_kez(arttir, 5))
}
```
```çıktı
500
7
```

- `F: Fn(..) -> ..` sınırı ek yük getirmez; her kapanış için ayrı kod üretilir.
- `F: FnOnce(..) -> ..` yalnızca bir kez çağrılacak kapanış içindir. Yakaladığı değeri dışarı verebilir.
- `Fn(Int) -> Int` bir **tip** olarak da yazılabilir. O zaman kapanış heap'te saklanır ve listelere, struct alanlarına konabilir:

```yalin
fn toplayici(n: Int) -> Fn(Int) -> Int { move |x| x + n }

fn main() {
    let islemler: List[Fn(Int) -> Int] = [toplayici(1), toplayici(10), |x| x * x]
    var l = islemler
    var x = 3
    for f in &mut l { x = f(x) }
    print(x)
}
```
```çıktı
196
```

Çağrı, kapanışın sakladığı durumu değiştirebileceği için `&mut` erişim ister.
