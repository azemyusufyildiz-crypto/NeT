# 3. İlk program

`merhaba.nt` adlı bir dosya oluşturun:

```net
print("Merhaba, Dünya!")
```
```çıktı
Merhaba, Dünya!
```

Çalıştırın:

```sh
net run merhaba.nt
```

- Fonksiyon dışına yazılan kod yukarıdan aşağı çalışır.
- `print` değeri ve bir satır sonunu yazar. `print("a", 5)` değerlerin arasına boşluk koyar. Satır sonu istemiyorsanız `write` kullanın.
- Deyimler satır sonunda biter, noktalı virgül gerekmez. Bir satıra iki deyim yazacaksanız araya `;` koyun.

## Metin içine değer gömmek

```net
ad = "Ayşe"
yas = 30
print("{ad} {yas} yaşında, seneye {yas + 1} olacak")
```
```çıktı
Ayşe 30 yaşında, seneye 31 olacak
```

Metinde gerçek bir süslü parantez gerekiyorsa `\{` yazın.

## `main`

Program büyüyünce kodu `main` adlı fonksiyona alabilirsiniz. Program oradan başlar:

```net
main()
    ad = "Ayşe"
    print("Merhaba,", ad)
```
```çıktı
Merhaba, Ayşe
```

İkisi birlikte kullanılmaz: `main` varsa fonksiyon dışında kod olamaz. Fonksiyon dışındaki kod yalnızca ana dosyada olabilir ve oradaki değişkenler `main`in yerel değişkenleridir, fonksiyonların içinden görünmez. Fonksiyonlara değer parametreyle verilir.

## Yorumlar

```net
// Tek satırlık yorum
/* Birden çok
   satırlık yorum */

/// Belge yorumu: `net doc` ve editörler gösterir.
topla(a, b: Int) -> Int = a + b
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
   2 |     sayac := 0
     |     ----- burada değişmez olarak tanımlandı
  = yardım: değiştirilebilir yapmak için `:=` yerine `=` kullanın ya da `var sayac` yazın
```
