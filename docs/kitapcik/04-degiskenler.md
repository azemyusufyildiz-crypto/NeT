# 4. Değişkenler

İki sözcük vardır: `let` değişmez, `var` değişebilir.

```yalin
fn main() {
    let sabit = 10
    var sayac = 0
    sayac += sabit
    sayac = sayac * 2
    print(sayac)
}
```
```çıktı
20
```

`let` ile tanımlanan değer sonradan değiştirilemez:

```yalin-hata E0207
fn main() {
    let x = 1
    x = 2
}
```

Bu bir kısıtlama değil, kolaylıktır: `let` gördüğünüzde değerin hep aynı kalacağını bilirsiniz.

## Tip yazmak

Tipler çoğunlukla kendiliğinden bulunur. İsterseniz açıkça yazabilirsiniz:

```yalin
fn main() {
    let oran: Float = 1
    let harfler: List[Char] = []
    print("{oran} {harfler.len()}")
}
```
```çıktı
1.0 0
```

## Aynı adı yeniden kullanmak

Yeni bir `let`, eski adı gölgeler. Değeri dönüştürürken yeni ad bulmanız gerekmez:

```yalin
fn main() {
    let girdi = " 42 "
    let girdi = girdi.trim().to_int().unwrap()
    print(girdi + 1)
}
```
```çıktı
43
```

## Birden çok değişken

```yalin
fn main() {
    let (en, boy) = (3, 4)
    print(en * boy)
}
```
```çıktı
12
```

## Sabitler

`const` dosya düzeyinde tanımlanır ve kullanıldığı yere yerleştirilir:

```yalin
const KDV = 0.20

fn main() { print(100.0 * KDV) }
```
```çıktı
20.0
```

Kullanılmayan değişkenler için derleyici uyarı verir. Bilerek kullanmıyorsanız adını `_` ile başlatın.
