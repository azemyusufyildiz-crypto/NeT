# 20. Gelişmiş özellikler

## Makrolar

Makro, derleme sırasında kod üretir ve `!` ile çağrılır:

```net
macro kontrol(kosul, ileti) = if not kosul: print("UYARI: {ileti}")
macro topla(ilk, digerleri...) = [ilk, digerleri].iter().sum()

main()
    x := 3
    kontrol!(x > 5, "x küçük")
    print(topla!(1, 2, 3))
```
```çıktı
UYARI: x küçük
6
```

- Argüman yerine ifade olarak konur, öncelik sorunu yaşanmaz.
- Makro içinde `:=` ile tanımlanan adlar dışarıdakilerle karışmaz (hijyen).
- `son...` kalan tüm argümanları alır.
- Argüman gövdede kaç kez geçiyorsa o kadar kez hesaplanır. Yan etkisi varsa önce `:=` ile bağlayın.

Çoğu iş için fonksiyon ya da generic yeterlidir, makroyu en son düşünün.

## Kendi yineleyiciniz

```net
type Fib(a, b: Int)

Fib: Iterator[Int]
    next(~self) -> Int?
        x := .a
        .a = .b
        .b += x
        Some(x)

main() = print(Fib(a: 0, b: 1).take_while(x => *x < 50).collect())
```
```çıktı
[0, 1, 1, 2, 3, 5, 8, 13, 21, 34]
```

`next` yazınca `map`, `filter`, `sum` ve diğer tüm metotlar bedavaya gelir.

## `unsafe` ve C kütüphaneleri

Derleyicinin doğrulayamadığı işlemler yalnızca `unsafe` içinde yapılabilir: ham işaretçi (`*T`) okuma/yazma ve `extern` ya da `unsafe` fonksiyon çağrıları.

```net
extern abs(x: I32) -> I32
extern strlen(s: *Byte) -> Int

main()
    n := unsafe: abs(-7)
    s := "selam\0"
    print("{n} {(unsafe: strlen(s.as_ptr()))}")
```
```çıktı
7 5
```

`unsafe` kuralları kaldırmaz, sorumluluğu size verir. Küçük tutun ve güvenli bir fonksiyonun içine saklayın:

```net
/// Güvenli arayüz: iki konumun farklı ve geçerli olduğu önce denetlenir.
iki_konum[T](l: ~List[T], i, j: Int) -> (~T, ~T)
    assert(i != j)
    a := ptr_of(&l[i])
    b := ptr_of(&l[j])
    unsafe: (~*a, ~*b)

main()
    var l = [1, 2, 3]
    (a, b) := iki_konum(~l, 0, 2)
    swap(a, b)
    print(l)
```
```çıktı
[3, 2, 1]
```

C'ye yalnızca sayılar ve işaretçiler geçirin. Struct'ların C ile aynı biçimde geçeceği garanti edilmez.

## Otomatik deref

`Deref[T]` ve `DerefMut[T]` uygulayan tipler (`Box`, `Shared`, kilit koruyucusu) içindeki değer gibi davranır: `kutu.metot()` doğrudan içeriğe ulaşır.

## Çağıranın konumu

`@track` ile işaretlenen fonksiyondaki panik, fonksiyonun içini değil çağrıldığı yeri gösterir:

```net
@track
pozitif(n: Int) -> Int
    if n <= 0: panic("pozitif olmalı: {n}")
    n

main() = print(pozitif(3))
```
```çıktı
3
```

## Hata ayıklayıcı

Varsayılan derleme (`--release` olmadan) DWARF bilgisi içerir. `gdb` ve `lldb` satır satır ilerler, değişkenleri adıyla gösterir:

```sh
net build program.nt -o program
gdb ./program
(gdb) break program.nt:5
(gdb) run
(gdb) info locals
(gdb) bt
```

Tipler C görünümündedir: `String` ve `List` iç alanlarıyla (`ptr`, `len`, `cap`), değer taşıyan seçenekli tipler `varyant` ve `veri` alanlarıyla görünür.

## Üretilen kodu görmek

`net ir dosya.nt --release` üretilen LLVM IR'yi yazar.
