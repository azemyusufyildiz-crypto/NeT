# 4. Değişkenler

`x := değer` değişmez, `var x = değer` değişebilir bir değişken tanımlar.

```net
main()
    sabit := 10
    var sayac = 0
    sayac += sabit
    sayac = sayac * 2
    print(sayac)
```
```çıktı
20
```

`:=` ile tanımlanan değer sonradan değiştirilemez:

```net-hata E0207
main()
    x := 1
    x = 2
```

Bu bir kısıtlama değil, kolaylıktır: `:=` gördüğünüzde değerin hep aynı kalacağını bilirsiniz.

## Tip yazmak

Tipler çoğunlukla kendiliğinden bulunur. İsterseniz açıkça yazabilirsiniz:

```net
main()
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
main()
    girdi := " 42 "
    girdi := girdi.trim().to_int().unwrap()
    print(girdi + 1)
```
```çıktı
43
```

## Birden çok değişken

```net
main()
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

main() = print(100.0 * KDV)
```
```çıktı
20.0
```

Kullanılmayan değişkenler için derleyici uyarı verir. Bilerek kullanmıyorsanız adını `_` ile başlatın.
