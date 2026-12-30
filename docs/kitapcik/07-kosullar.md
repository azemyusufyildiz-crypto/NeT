# 7. If / Else ve when

```net
sicaklik = 28
if sicaklik > 30
    print("çok sıcak")
else if sicaklik > 20
    print("güzel")
else
    print("serin")
```
```çıktı
güzel
```

Koşul mutlaka `Bool` olmalıdır, `if 1` yazılamaz.

## `if` bir değer üretir

```net
n = 7
tur = if n % 2 == 0: "çift" else "tek"
print(tur)
```
```çıktı
tek
```

Bir bloğun değeri, son ifadesidir. Aynı kural fonksiyonlar için de geçerlidir.

## `when`

Bir değeri birçok desenle karşılaştırır:

```net
acikla(n: Int) -> String = when n
    0 -> "sıfır"
    1 | 2 | 3 -> "birkaç"
    4..=99 -> "epey"
    x if x < 0 -> "negatif ({x})"
    _ -> "çok"

for n in [0, 2, 50, -7, 1000]: print(acikla(*n))
```
```çıktı
sıfır
birkaç
epey
negatif (-7)
çok
```

Derleyici **tüm durumların** ele alındığını denetler. Unutulan bir durum hatadır:

```net-hata E0301
type Isik = Kirmizi | Sari | Yesil

i := Isik.Sari
when i
    Kirmizi -> print("dur")
    Yesil -> print("geç")
```

### Birkaç alan, birkaç dal

`..` kalan alanları atlar. `|` ile birleştirilen desenler değişken de bağlayabilir; her dal aynı adları aynı tiplerle bağlamalıdır. `is`, yalnızca "uyuyor mu?" sorusunu sorar ve `Bool` verir:

```net
type Sekil
    Kare(Int)
    Kutu(Int, Int, Int)
    Nokta

en(s: &Sekil) -> Int = when s
    Kare(a) | Kutu(a, ..) -> *a
    Nokta -> 0

k = Sekil.Kutu(4, 5, 6)
print("{en(&k)} {en(&Sekil.Kare(9))}")
if k is Kutu(..) and not k is Nokta: print("kutu")
```
```çıktı
4 9
kutu
```

## `if desen := değer` ve `else`

Yalnızca bir desenle ilgileniyorsanız:

```net
ilk_sayi(s: &String) -> Int
    ilk = s.words().into_iter().next() else return -1
    if Some(n) := ilk.to_int(): n else 0

print("{ilk_sayi("12 elma")} {ilk_sayi("elma")} {ilk_sayi("")}")
```
```çıktı
12 0 -1
```

`x = değer else ...`, değer `T?` ya da `T!` ise içindekini `x`e verir, yoksa `else` gövdesini çalıştırır. `Some((a, b)) := ... else return` gibi bir desen de yazılabilir. `else` gövdesi `return`, `break`, `continue` ya da `panic` ile bitmelidir.
