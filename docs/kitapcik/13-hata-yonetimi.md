# 13. Hata yönetimi

NeT'te istisna (exception) yoktur. Olabilecek her durum tipte görünür.

## `T?`: değer olmayabilir

`Int?`, `Option[Int]` demektir: ya `Some(değer)` ya `None`.

```net
bul(l: &List[String], ad: &String) -> Int? = l.index_of(ad)

l = ["a", "b"]
when bul(l, "b"): Some(i) -> print("sıra {i}"), None -> print("yok")
print(bul(l, "z").unwrap_or(-1))
```
```çıktı
sıra 1
-1
```

## `T!`: işlem başarısız olabilir

`Int!`, `Result[Int, Error]` demektir: ya `Ok(değer)` ya `Err(hata)`. Başarılı değeri olduğu gibi döndürürsünüz, `Ok(...)` kendiliğinden eklenir. Aynısı `Int?` dönen fonksiyonda `Some(...)` için geçerlidir. Açıkça yazmak da serbesttir.

```net
bol(a, b: Int) -> Int!
    if b == 0: return fail("sıfıra bölünemez")
    a / b

print(bol(10, 2))
print(bol(1, 0))
```
```çıktı
Ok(5)
Err(sıfıra bölünemez)
```

## `?` ile iletmek

`?`, başarılıysa değeri çıkarır. Değilse hatayı hemen çağırana döndürür:

```net
oku(s: &String) -> Int! = s.trim().to_int().ok_or("sayı değil: '{s}'")

topla(metin: &String) -> Int!
    t = 0
    for p in metin.split("+"): t += oku(p)?
    t

print(topla("1 + 2 + 3")?)
if Err(e) := topla("1 + x"): print("hata: {e}")
```
```çıktı
6
hata: sayı değil: ' x'
```

`?`, fonksiyon dışındaki kodda ve `main` içinde de kullanılabilir. Hata olursa ekrana yazılır ve program 1 koduyla biter.

Yararlı metotlar: `ok_or(ileti)`, `unwrap_or(varsayılan)`, `map`, `map_err`, `context(açıklama)`.

## Kendi hata tipiniz

```net
type GirisHatasi = BosAd | KisaSifre(Int)

GirisHatasi: Show
    show(self, out: ~String) = when self
        BosAd -> out.push("ad boş olamaz")
        KisaSifre(n) -> out.push("şifre en az {n} karakter olmalı")

dogrula(ad, sifre: &String) -> Result[(), GirisHatasi]
    if ad.is_empty(): return Err(GirisHatasi.BosAd)
    if sifre.char_count() < 8: return Err(GirisHatasi.KisaSifre(8))

kaydol() -> ()!
    dogrula("ali", "123")?  // Show uygulayan hata, Error'a kendiliğinden çevrilir

print(kaydol())
```
```çıktı
Err(şifre en az 8 karakter olmalı)
```

## `panic`

Programcı hatası gibi sürdürülemez durumlar içindir. Programı ileti ve konumla **tümüyle** durdurur, yakalanamaz. `unwrap()`, `expect("...")`, `assert(...)` ve sınır dışı indeks de panikler. Beklenebilir hatalar için `Result` kullanın.

`Result` döndüren bir çağrının sonucunu kullanmazsanız derleyici uyarır.
