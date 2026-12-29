# 3. İlk program

`merhaba.nt` adlı bir dosya oluşturun:

```net
fn main() {
    print("Merhaba, Dünya!")
}
```
```çıktı
Merhaba, Dünya!
```

Çalıştırın:

```sh
net run merhaba.nt
```

- `fn main()` programın başladığı yerdir.
- `print` değeri ve bir satır sonunu yazar. Satır sonu istemiyorsanız `write` kullanın.
- Deyimler satır sonunda biter, noktalı virgül gerekmez. Bir satıra iki deyim yazacaksanız araya `;` koyun.

## Metin içine değer gömmek

```net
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

```net
// Tek satırlık yorum
/* Birden çok
   satırlık yorum */

/// Belge yorumu: `net doc` ve editörler gösterir.
fn topla(a: Int, b: Int) -> Int { a + b }
```

## Sık kullanılan komutlar

| Komut | İşi |
|---|---|
| `net run dosya.nt` | derle ve çalıştır |
| `net check dosya.nt` | yalnızca denetle (en hızlısı) |
| `net build --release dosya.nt` | en hızlı çalışan sürümü üret |
| `net fmt .` | kodu biçimlendir |
| `net test` | testleri çalıştır |

## Hata iletileri

Derleyici hatayı, nedenini ve çoğu zaman çözümünü gösterir:

```text
hata[E0207]: 'sayac' değiştirilemez
  --> ornek.nt:3:5
   3 |     sayac += 1
     |     ^^^^^ 
   2 |     let sayac = 0
     |         ----- burada değişmez olarak tanımlandı
  = yardım: değiştirilebilir yapmak için `var sayac` yazın
```
