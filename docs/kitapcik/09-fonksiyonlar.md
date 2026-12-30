# 9. Fonksiyonlar

Parametre ve dönüş tipleri yazılır. Son ifade dönüş değeridir:

```net
alan(en, boy: Int) -> Int = en * boy

mutlak(n: Int) -> Int
    if n < 0: return -n
    n

print("{alan(3, 4)} {mutlak(-5)}")
```
```çıktı
12 5
```

## Parametre biçimleri

| Yazım | Anlamı | Çağrı |
|---|---|---|
| `x: T` | değeri alır; yalnızca okuyorsa ödünç alır | `f(x)` |
| `x: &T` | okumak için ödünç alır | `f(x)` |
| `x: ~T` | değiştirmek için ödünç alır | `f(~x)` ya da `f(x)` |
| `var x: T` | sahipliği alır, içeride değiştirebilir | `f(x)` |

```net
uzunluk(s: &String) -> Int = s.len()
unlem(s: ~String) = s.push("!")

mesaj = "selam"
unlem(~mesaj)
print("{mesaj} {uzunluk(mesaj)}")
```
```çıktı
selam! 6
```

## Kapanışlar

Kapanış, çevresindeki değişkenleri kullanabilen adsız fonksiyondur:

```net
carpan = 3
carp = x => x * carpan
print(carp(5))

sayac = 0
artir = () => sayac += 1
artir()
artir()
print(sayac)
```
```çıktı
15
2
```

Kapanış, yakaladığı değişkenleri gerektiği kadar ödünç alır. `move x => ...` yazarsanız sahipliklerini alır.

## Fonksiyon alan fonksiyonlar

```net
iki_kez[F: Fn(Int) -> Int](f: F, x: Int) -> Int = f(f(x))
arttir(x: Int) -> Int = x + 1

print(iki_kez(x => x * 10, 5))
print(iki_kez(arttir, 5))
```
```çıktı
500
7
```

- `F: Fn(..) -> ..` sınırı ek yük getirmez; her kapanış için ayrı kod üretilir.
- `F: FnOnce(..) -> ..` yalnızca bir kez çağrılacak kapanış içindir. Yakaladığı değeri dışarı verebilir.
- `Fn(Int) -> Int` bir **tip** olarak da yazılabilir. O zaman kapanış heap'te saklanır ve listelere, tip alanlarına konabilir:

```net
toplayici(n: Int) -> Fn(Int) -> Int = move x => x + n

islemler: List[Fn(Int) -> Int] = [toplayici(1), toplayici(10), x => x * x]
l = islemler
x = 3
for f in ~l: x = f(x)
print(x)
```
```çıktı
196
```

Çağrı, kapanışın sakladığı durumu değiştirebileceği için `~` erişim ister.
