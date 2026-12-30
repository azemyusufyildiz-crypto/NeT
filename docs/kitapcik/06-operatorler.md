# 6. Operatörler

## Aritmetik

`+ - * / %` bilinen anlamdadır. Tamsayı bölmesi kesirli kısmı atar.

```net
print("{7 / 2} {7 % 2} {7.0 / 2.0} {2.pow(10)}")
```
```çıktı
3 1 3.5 1024
```

`Int` ile `Float` birlikte kullanılırsa tamsayı kendiliğinden `Float` olur. Tersi olmaz: `Int` bir değişkene kesirli sonuç yazılmaz, `as Int` gerekir.

```net
toplam = 7.5
adet = 2
print(toplam / adet)
```
```çıktı
3.75
```

**Taşma:** Normal derlemede taşan işlem programı iletiyle durdurur. `--release` derlemesinde sonuç sarar. Taşmayı kendiniz ele almak için:

```net
print(Int.max_value().checked_add(1))
b: Byte = 250
print(b.wrapping_add(10))
```
```çıktı
None
4
```

Sıfıra bölme her iki derlemede de programı durdurur.

## Karşılaştırma ve mantık

`== != < <= > >=` ile `and`, `or`, `not` kullanılır:

```net
yas = 20
print(yas >= 18 and yas < 65)
print(not (yas == 20) or "abc" < "abd")
```
```çıktı
true
true
```

`and` ve `or` gerekmedikçe sağ tarafı hesaplamaz. `0 < x < 10` gibi zincirler yazılamaz, `0 < x and x < 10` yazın.

## Bit işlemleri

`&` ve, `|` veya, `^` özel veya, başta `^` tersi (`^x`), `<<` ve `>>` kaydırma.

```net
print("{6 & 3} {6 | 3} {6 ^ 3} {1 << 4} {^0}")
```
```çıktı
2 7 5 16 -1
```

## Atama

`= += -= *= /= %= &= |= ^= <<= >>=`. Atama bir değer üretmez, bu yüzden `if x = 5` gibi yanlışlıklar derlenmez.

## Öncelik (yüksekten düşüğe)

| Sıra | Operatörler |
|---|---|
| 1 | `x.y` `f(x)` `x[i]` `x?` |
| 2 | `-x` `~x` `&x` `*x` `await x` |
| 3 | `as` |
| 4 | `* / %` |
| 5 | `+ -` |
| 6 | `<< >>` |
| 7 | `&` , sonra `^` , sonra `\|` |
| 8 | `== != < <= > >=` |
| 9 | `not` |
| 10 | `and`, sonra `or` |
| 11 | `..` `..=` |
| 12 | atamalar |

## Kendi tiplerinizde operatörler

`Add`, `Sub`, `Mul`, `Div`, `Rem`, `Neg`, `Eq` ve `Ord` trait'lerini uygulayın:

```net
type Vektor(x, y: Int): Copy, Show, Eq

Vektor: Add
    add(self, other: &Self) -> Self = Vektor(x: .x + other.x, y: .y + other.y)

a = Vektor(x: 1, y: 2)
print(a + a)
print(a == a)
```
```çıktı
Vektor(x: 2, y: 4)
true
```

Uzun bir ifadeyi bölerken operatörü satırın **sonunda** bırakın. Satır başındaki `-` ya da `*` yeni bir deyim başlatır.
