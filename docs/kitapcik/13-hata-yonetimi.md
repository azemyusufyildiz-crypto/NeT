# 13. Hata yönetimi

Yalın'da istisna (exception) yoktur. Olabilecek her durum tipte görünür.

## `T?`: değer olmayabilir

`Int?`, `Option[Int]` demektir: ya `Some(değer)` ya `None`.

```yalin
fn bul(l: &List[String], ad: &String) -> Int? { l.index_of(ad) }

fn main() {
    let l = ["a", "b"]
    match bul(l, "b") { Some(i) => print("sıra {i}"), None => print("yok") }
    print(bul(l, "z").unwrap_or(-1))
}
```
```çıktı
sıra 1
-1
```

## `T!`: işlem başarısız olabilir

`Int!`, `Result[Int, Error]` demektir: ya `Ok(değer)` ya `Err(hata)`.

```yalin
fn bol(a: Int, b: Int) -> Int! {
    if b == 0 { return fail("sıfıra bölünemez") }
    Ok(a / b)
}

fn main() {
    print(bol(10, 2))
    print(bol(1, 0))
}
```
```çıktı
Ok(5)
Err(sıfıra bölünemez)
```

## `?` ile iletmek

`?`, başarılıysa değeri çıkarır. Değilse hatayı hemen çağırana döndürür:

```yalin
fn oku(s: &String) -> Int! { s.trim().to_int().ok_or("sayı değil: '{s}'") }

fn topla(metin: &String) -> Int! {
    var t = 0
    for p in metin.split("+") { t += oku(p)? }
    Ok(t)
}

fn main() -> ()! {
    print(topla("1 + 2 + 3")?)
    if let Err(e) = topla("1 + x") { print("hata: {e}") }
    Ok(())
}
```
```çıktı
6
hata: sayı değil: ' x'
```

`main` de `()!` döndürebilir. O zaman hata ekrana yazılır ve program 1 koduyla biter.

Yararlı metotlar: `ok_or(ileti)`, `unwrap_or(varsayılan)`, `map`, `map_err`, `context(açıklama)`.

## Kendi hata tipiniz

```yalin
enum GirisHatasi { BosAd, KisaSifre(Int) }

impl Show for GirisHatasi {
    fn show(&self, out: &mut String) {
        match self {
            BosAd => out.push("ad boş olamaz")
            KisaSifre(n) => out.push("şifre en az {n} karakter olmalı")
        }
    }
}

fn dogrula(ad: &String, sifre: &String) -> Result[(), GirisHatasi] {
    if ad.is_empty() { return Err(GirisHatasi.BosAd) }
    if sifre.char_count() < 8 { return Err(GirisHatasi.KisaSifre(8)) }
    Ok(())
}

fn kaydol() -> ()! {
    dogrula("ali", "123")?      // Show uygulayan hata, Error'a kendiliğinden çevrilir
    Ok(())
}

fn main() { print(kaydol()) }
```
```çıktı
Err(şifre en az 8 karakter olmalı)
```

## `panic`

Programcı hatası gibi sürdürülemez durumlar içindir. Programı ileti ve konumla **tümüyle** durdurur, yakalanamaz. `unwrap()`, `expect("...")`, `assert(...)` ve sınır dışı indeks de panikler. Beklenebilir hatalar için `Result` kullanın.

`Result` döndüren bir çağrının sonucunu kullanmazsanız derleyici uyarır.
