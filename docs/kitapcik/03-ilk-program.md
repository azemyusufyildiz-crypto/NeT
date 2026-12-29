# 3. İlk program

`merhaba.yal` adlı bir dosya oluşturun:

```yalin
fn main() {
    print("Merhaba, Dünya!")
}
```
```çıktı
Merhaba, Dünya!
```

Çalıştırın:

```sh
yalin run merhaba.yal
```

- `fn main()` programın başladığı yerdir.
- `print` değeri ve bir satır sonunu yazar. Satır sonu istemiyorsanız `write` kullanın.
- Deyimler satır sonunda biter, noktalı virgül gerekmez. Bir satıra iki deyim yazacaksanız araya `;` koyun.

## Metin içine değer gömmek

```yalin
fn main() {
    let ad = "Ayşe"
    let yas = 30
    print("{ad} {yas} yaşında, seneye {yas + 1} olacak")
}
```
```çıktı
Ayşe 30 yaşında, seneye 31 olacak
```

Metinde gerçek bir süslü parantez gerekiyorsa `\{` yazın.

## Yorumlar

```yalin
// Tek satırlık yorum
/* Birden çok
   satırlık yorum */

/// Belge yorumu: `yalin doc` ve editörler gösterir.
fn topla(a: Int, b: Int) -> Int { a + b }
```

## Sık kullanılan komutlar

| Komut | İşi |
|---|---|
| `yalin run dosya.yal` | derle ve çalıştır |
| `yalin check dosya.yal` | yalnızca denetle (en hızlısı) |
| `yalin build --release dosya.yal` | en hızlı çalışan sürümü üret |
| `yalin fmt .` | kodu biçimlendir |
| `yalin test` | testleri çalıştır |

## Hata iletileri

Derleyici hatayı, nedenini ve çoğu zaman çözümünü gösterir:

```text
hata[E0207]: 'sayac' değiştirilemez
  --> ornek.yal:3:5
   3 |     sayac += 1
     |     ^^^^^ 
   2 |     let sayac = 0
     |         ----- burada değişmez olarak tanımlandı
  = yardım: değiştirilebilir yapmak için `var sayac` yazın
```
