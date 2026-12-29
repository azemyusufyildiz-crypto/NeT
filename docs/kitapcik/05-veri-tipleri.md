# 5. Veri tipleri

## Temel tipler

| Tip | Açıklama | Örnek |
|---|---|---|
| `Int` | 64 bit işaretli tamsayı | `42`, `1_000_000`, `0xFF`, `0b101` |
| `I8` `I16` `I32` | daha küçük işaretli tamsayılar | `let x: I32 = 5` |
| `Byte` `U16` `U32` `U64` | işaretsiz tamsayılar | `let b: Byte = 255` |
| `Float` | 64 bit ondalık | `3.14`, `1e-3` |
| `F32` | 32 bit ondalık | `let f: F32 = 0.5` |
| `Bool` | `true` ya da `false` | |
| `Char` | tek Unicode karakter | `'ğ'`, `'\n'` |
| `String` | UTF-8 metin | `"selam"` |
| `()` | "değer yok" | |

## Dönüşümler

Tipler sessizce dönüşmez, `as` yazmanız gerekir:

```yalin
fn main() {
    let adet = 7
    print(adet as Float / 2.0)
    print(3.99 as Int)
    print('A' as Int)
    print(Char.from(231))
}
```
```çıktı
3.5
3
65
Some('ç')
```

`Float` → `Int` dönüşümü sıfıra doğru keser. Sığmayan değerler en yakın sınıra çekilir.

## Metinler

```yalin
fn main() {
    let s = "çay ve kahve"
    print(s.len())          // bayt sayısı
    print(s.char_count())   // karakter sayısı
    print(s.to_upper())
    print(s.split(" "))
    print(s.contains("kahve"))
    print(s.slice(0, 4))
}
```
```çıktı
13
12
ÇAY VE KAHVE
["çay", "ve", "kahve"]
true
çay
```

`len`, `find` ve `slice` **bayt** konumuyla çalışır. `slice` bir karakterin ortasından kesmeye çalışırsa program panikler. Karakter karakter ilerlemek için `for c in s` yazın.

Ham metin için ters tırnak kullanılır. İçinde `\` ve `{` özel anlam taşımaz: `` `{"ad": "x"}` ``.

### Biçimlendirme

`{değer:biçim}` yazımında `<` sola, `>` sağa, `^` ortaya hizalar; `.2` ondalık basamak sayısıdır:

```yalin
fn main() {
    print("[{42:>6}] [{"sol":<6}] [{"orta":^8}]")
    print("{3.14159:.2} {7:0>3}")
}
```
```çıktı
[    42] [sol   ] [  orta  ]
3.14 007
```

### Kopyasız parça: `StringView`

`s[a..b]` ve adı `_view`/`_views` ile biten metotlar metni kopyalamaz, ödünç alır:

```yalin
fn uzunluk(s: &String) -> Int { s.len() }

fn main() {
    let satir = "ad = Ayşe ; yaş = 30"
    for parca in satir.split_views(";") { print("[{parca.trim_view()}]") }
    print(satir[0..2])
    print(uzunluk(satir[5..10]))        // &String beklenen yere verilebilir
    let ad = satir[5..10].to_string()   // sahipli kopya
    print(ad)
}
```
```çıktı
[ad = Ayşe]
[yaş = 30]
ad
5
Ayşe
```

Aralık bayt cinsindendir, karakterin ortasına denk gelirse program panikler. Görünüm yaşadıkça kaynak metin değiştirilemez. Saklanacak metinler için `String` kullanın; `StringView` yalnızca kısa ömürlü parçalar içindir.

## Demetler

Farklı tipteki birkaç değeri bir arada tutar:

```yalin
fn main() {
    let kisi = ("Ali", 25)
    print("{kisi.0} {kisi.1}")
}
```
```çıktı
Ali 25
```

## Listeler ve sabit diziler

`List[T]` büyüyebilir ve heap'te durur. `[T; N]` sabit boyutludur ve stack'te durur.

```yalin
fn main() {
    var liste = [3, 1, 2]
    liste.push(4)
    liste.sort()
    print("{liste} ilk={liste[0]} son={liste.last()}")

    var dizi = [0; 4]
    dizi[2] = 9
    print(dizi[2] + dizi.len())
}
```
```çıktı
[1, 2, 3, 4] ilk=1 son=Some(4)
13
```

Sınır dışı indeks her zaman yakalanır ve program açıklayıcı bir iletiyle durur. Emin değilseniz `Option` döndüren `liste.get(i)` kullanın.

## Haritalar ve kümeler

```yalin
fn main() {
    var stok = Map.new()
    stok.insert("elma", 5)
    stok.insert("armut", 2)
    stok["elma"] += 1
    print(stok)
    print(stok.get("kiraz"))

    let kume = [1, 2, 2, 3].into_iter().to_set()
    print(kume.len())
}
```
```çıktı
{"elma": 6, "armut": 2}
None
3
```
