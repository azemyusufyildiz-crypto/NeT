# 4. Değişkenler

İlk `x = değer` değişkeni oluşturur, sonrakiler değerini değiştirir:

```net
taban = 10
sayac = 0
sayac += taban
sayac = sayac * 2
print(sayac)
```
```çıktı
20
```

Değişkenin tipi değişmez. `sayac = "yirmi"` derlenmez:

```net-hata E0201
sayac = 20
sayac = "yirmi"
```

Değişken, oluşturulduğu blokta yaşar. `if` içinde oluşturduğunuzu dışarıda da kullanacaksanız önce dışarıda değer verin.

## Değişmeyen değerler

`:=` ile tanımlanan değer sonradan değiştirilemez:

```net-hata E0207
x := 1
x = 2
```

Kullanmak zorunda değilsiniz. Okuyana "bu değer hep aynı kalacak" demenin yoludur. `var x = 1` de geçerlidir ve `x = 1` ile aynı işi yapar; farkı, dışarıda aynı adlı bir değişken olsa bile yenisini oluşturmasıdır.

## Tip yazmak

Tipler çoğunlukla kendiliğinden bulunur. İsterseniz açıkça yazabilirsiniz:

```net
oran: Float = 1
harfler: List[Char] = []
print("{oran} {harfler.len()}")
```
```çıktı
1.0 0
```

## Aynı adı yeniden kullanmak

Aynı adla yeni bir `:=`, eskisini gölgeler. Değeri dönüştürürken yeni ad bulmanız gerekmez:

```net
girdi := " 42 "
girdi := girdi.trim().to_int().unwrap()
print(girdi + 1)
```
```çıktı
43
```

## Birden çok değişken

```net
(en, boy) := (3, 4)
print(en * boy)
```
```çıktı
12
```

## Sabitler

`const` dosya düzeyinde tanımlanır ve kullanıldığı yere yerleştirilir:

```net
const KDV = 0.20

print(100.0 * KDV)
```
```çıktı
20.0
```

Kullanılmayan değişkenler için derleyici uyarı verir. Bilerek kullanmıyorsanız adını `_` ile başlatın.
