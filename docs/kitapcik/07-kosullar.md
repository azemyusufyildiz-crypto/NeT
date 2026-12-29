# 7. If / Else ve match

```yalin
fn main() {
    let sicaklik = 28
    if sicaklik > 30 {
        print("çok sıcak")
    } else if sicaklik > 20 {
        print("güzel")
    } else {
        print("serin")
    }
}
```
```çıktı
güzel
```

Koşul mutlaka `Bool` olmalıdır, `if 1` yazılamaz.

## `if` bir değer üretir

```yalin
fn main() {
    let n = 7
    let tur = if n % 2 == 0 { "çift" } else { "tek" }
    print(tur)
}
```
```çıktı
tek
```

Bir bloğun değeri, son ifadesidir. Aynı kural fonksiyonlar için de geçerlidir.

## `match`

Bir değeri birçok desenle karşılaştırır:

```yalin
fn acikla(n: Int) -> String {
    match n {
        0 => "sıfır"
        1 | 2 | 3 => "birkaç"
        4..=99 => "epey"
        x if x < 0 => "negatif ({x})"
        _ => "çok"
    }
}

fn main() {
    for n in [0, 2, 50, -7, 1000] { print(acikla(*n)) }
}
```
```çıktı
sıfır
birkaç
epey
negatif (-7)
çok
```

Derleyici **tüm durumların** ele alındığını denetler. Unutulan bir durum hatadır:

```yalin-hata E0301
enum Isik { Kirmizi, Sari, Yesil }

fn main() {
    let i = Isik.Sari
    match i {
        Kirmizi => print("dur")
        Yesil => print("geç")
    }
}
```

## `if let` ve `let ... else`

Yalnızca bir desenle ilgileniyorsanız:

```yalin
fn ilk_sayi(s: &String) -> Int {
    let Some(ilk) = s.words().into_iter().next() else { return -1 }
    if let Some(n) = ilk.to_int() { n } else { 0 }
}

fn main() { print("{ilk_sayi("12 elma")} {ilk_sayi("elma")} {ilk_sayi("")}") }
```
```çıktı
12 0 -1
```

`let ... else` deseninin gövdesi `return`, `break`, `continue` ya da `panic` ile bitmelidir.
