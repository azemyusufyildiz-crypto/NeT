# 8. Döngüler

## `for`

```yalin
fn main() {
    for i in 0..3 { write("{i} ") }      // 3 hariç
    for i in 1..=3 { write("{i} ") }     // 3 dahil
    for i in (0..3).rev() { write("{i} ") }
    print("")
    for meyve in ["elma", "armut"] { print(meyve) }
}
```
```çıktı
0 1 2 1 2 3 2 1 0 
elma
armut
```

Sıra numarası için `enumerate`, haritalar için anahtar ve değer çifti:

```yalin
fn main() {
    for (i, h) in "abc".chars().enumerate() { write("{i}:{h} ") }
    var m = Map.new()
    m.insert("a", 1)
    for (k, v) in m { print("{k}={v}") }
}
```
```çıktı
0:a 1:b 2:c a=1
```

`for x in liste` listeyi ödünç alır, döngüden sonra liste hâlâ sizindir. Elemanları değiştirmek için `&mut` yazın:

```yalin
fn main() {
    var fiyatlar = [10, 20]
    for f in &mut fiyatlar { *f *= 2 }
    print(fiyatlar)
}
```
```çıktı
[20, 40]
```

Elemanların sahipliğini almak için `liste.into_iter()` kullanın.

## `while` ve `loop`

```yalin
fn main() {
    var n = 27
    var adim = 0
    while n != 1 {
        n = if n % 2 == 0 { n / 2 } else { 3 * n + 1 }
        adim += 1
    }
    print(adim)

    // loop sonsuzdur; break ile değer döndürebilir
    var x = 1
    let sonuc = loop {
        x *= 2
        if x > 100 { break x }
    }
    print(sonuc)
}
```
```çıktı
111
128
```

`break` döngüden çıkar, `continue` sonraki tura geçer. `while let` bir desen uyduğu sürece döner:

```yalin
fn main() {
    var yigin = [1, 2, 3]
    while let Some(x) = yigin.pop() { write("{x} ") }
    print("bitti")
}
```
```çıktı
3 2 1 bitti
```

## Yineleyicilerle çalışmak

Birçok döngü, zincirleme işlemlerle daha açık yazılır:

```yalin
fn main() {
    let toplam = (1..=10).filter(|x| x % 2 == 0).map(|x| x * x).sum()
    print(toplam)
    let kelimeler = ["bir", "iki", "dört"]
    let uzunlar = kelimeler.iter().filter(|s| s.char_count() > 3).collect()
    print(uzunlar)
}
```
```çıktı
220
["dört"]
```

Bu zincirler `--release` derlemesinde elle yazılmış döngüye denk makine koduna iner.
