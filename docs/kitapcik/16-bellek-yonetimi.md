# 16. Bellek yönetimi

## Stack ve heap

- **Stack:** yerel değişkenler, sayılar, struct'lar ve `[T; N]` diziler. Ayırma bedavadır.
- **Heap:** boyutu değişen ya da uzun yaşayan veriler. `List`, `Map`, `String` içeriği, `Box`, `Shared`, `dyn Trait` ve `Fn(..)` değerleri burada durur.

`free` çağırmazsınız ve çöp toplayıcı yoktur. Değer, sahibi kapsamdan çıkınca hemen bırakılır.

## Drop: kapsam sonunda iş yapmak

```yalin
struct Dosya { ad: String }
impl Drop for Dosya { fn drop(&mut self) { print("{self.ad} kapandı") } }

fn main() {
    let _a = Dosya { ad: "a" }
    {
        let _b = Dosya { ad: "b" }
        print("iç kapsam")
    }
    let c = Dosya { ad: "c" }
    drop(c)
    print("son")
}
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

```yalin
fn main() {
    let ayar = Shared.new(["tr", "en"])
    let diger = ayar.clone()      // liste kopyalanmaz, sayaç artar
    print("{ayar.count()} {diger.len()}")
    drop(diger)
    print(ayar.count())
}
```
```çıktı
2 2
1
```

İçerik yalnızca okunur. Değiştirmek için `Shared[Mutex[T]]` kullanın (17. bölüm).

> `Shared` değerleri birbirini döngüsel tutarsa bellek hiç bırakılmaz (sızıntı). Bu güvensiz değildir ama israftır. Zayıf referans henüz yoktur.

## Yerinden almak ve değiştirmek

`&mut` arkasındaki bir değer taşınamaz ama yerine yenisi konabilir:

```yalin
struct Kuyruk { bekleyen: List[Int], son: Int? }
impl Kuyruk {
    fn bosalt(&mut self) -> List[Int] { replace(&mut self.bekleyen, []) }
}

fn main() {
    var k = Kuyruk { bekleyen: [1, 2], son: Some(3) }
    print("{k.bosalt()} {k.bekleyen} {k.son.take()} {k.son}")
}
```
```çıktı
[1, 2] [] Some(3) None
```
