# 16. Bellek yönetimi

## Stack ve heap

- **Stack:** yerel değişkenler, sayılar, tipler ve `[T; N]` diziler. Ayırma bedavadır.
- **Heap:** boyutu değişen ya da uzun yaşayan veriler. `List`, `Map`, `String` içeriği, `Box`, `Shared`, `dyn Trait` ve `Fn(..)` değerleri burada durur.

`free` çağırmazsınız ve çöp toplayıcı yoktur. Değer, sahibi kapsamdan çıkınca hemen bırakılır.

1024 bayta kadar olan parçaları NeT'in kendi ayırıcısı verir; bu, küçük nesnelerle dolu programları belirgin hızlandırır. Bilmeniz gereken iki şey:

- Bırakılan küçük parçalar program içinde yeniden kullanılır ama işletim sistemine geri verilmez. Programın bellek kullanımı en yoğun andaki düzeyde kalabilir.
- NeT'in ayırdığı belleği bir C kütüphanesi `free` ile bırakamaz; NeT'e geri verip orada bırakın. C'nin ayırdığını NeT'in bırakması sorun değildir.

Sistemin ayırıcısını kullanmak için programı `NET_ALLOC=system` ortam değişkeniyle derleyin.

## Drop: kapsam sonunda iş yapmak

```net
type Dosya(ad: String)
Dosya: Drop
    drop(~self) = print("{.ad} kapandı")

_a := Dosya(ad: "a")
do
    _b := Dosya(ad: "b")
    print("iç kapsam")
c = Dosya(ad: "c")
drop(c)
print("son")
```
```çıktı
iç kapsam
b kapandı
c kapandı
son
a kapandı
```

Değişkenler tanımlanma sırasının tersiyle yok edilir.

## `Box`: heap'te tek sahip

Özyinelemeli tipler için ve büyük değerleri ucuza taşımak için kullanılır. `*kutu` içindeki değerdir.

## `Shared`: birden çok sahip

`Shared[T]` sahipleri sayar. Son sahip gidince değer yok edilir:

```net
ayar = Shared.new(["tr", "en"])
diger = ayar.clone()  // liste kopyalanmaz, sayaç artar
print("{ayar.count()} {diger.len()}")
drop(diger)
print(ayar.count())
```
```çıktı
2 2
1
```

İçerik yalnızca okunur. Değiştirmek için `Shared[Mutex[T]]` kullanın (17. bölüm).

> `Shared` değerleri birbirini döngüsel tutarsa bellek hiç bırakılmaz (sızıntı). Bu güvensiz değildir ama israftır. Zayıf referans henüz yoktur.

## Yerinden almak ve değiştirmek

`~` arkasındaki bir değer taşınamaz ama yerine yenisi konabilir:

```net
type Kuyruk(bekleyen: List[Int], son: Int?)
    bosalt(~self) -> List[Int] = replace(~.bekleyen, [])

k = Kuyruk(bekleyen: [1, 2], son: Some(3))
print("{k.bosalt()} {k.bekleyen} {k.son.take()} {k.son}")
```
```çıktı
[1, 2] [] Some(3) None
```
