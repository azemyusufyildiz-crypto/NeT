# 11. Ownership (sahiplik) ve Borrowing (ödünç alma)

Kısa cevap: çoğu programda bunu düşünmeniz gerekmez. Bir değeri verdikten sonra yine kullanabilirsiniz, gerekeni derleyici yapar:

```net
ortalama(l: List[Float]) -> Float = l.iter().sum() / l.len() as Float
ekle(l: ~List[Float], x: Float) = l.push(x)

main()
    var puan = [80.0, 100.0]
    print(ortalama(puan))
    eski := puan  // bağımsız bir değer
    ekle(puan, 60.0)
    print(ortalama(puan))
    print("{eski} {puan}")
```
```çıktı
90.0
80.0
[80.0, 100.0] [80.0, 100.0, 60.0]
```

Çöp toplayıcı yoktur. Aşağıdaki kurallar, derleyicinin ne yaptığını ve ne zaman size iş düştüğünü anlatır.

## Kural 1: Her değerin tek sahibi vardır

Değer başka bir değişkene ya da fonksiyona verilince derleyici sonrasına bakar:

| Durum | Ne olur | Bedeli |
|---|---|---|
| Değer bir daha kullanılmıyor | taşınır | yok |
| Kullanılıyor, ama fonksiyon onu yalnızca okuyor | ödünç verilir | yok |
| Kullanılıyor ve iki sahip gerekiyor | kopyalanır | kopya kadar |

Kopyaların yerini görmek için `net check --kopyalar` yazın. Düzenleyicide de aynı yerlerde ipucu çıkar. Çok kopyalanan büyük bir liste görürseniz parametreyi `&T` yapmak kopyayı kesin olarak önler.

**Kaynaklar kopyalanmaz.** Dosya, bağlantı, kilit ve `Drop` uygulayan her tip böyledir. Bunlarda taşıma görünür olur ve eski ad artık kullanılamaz:

```net-hata E0401
type Baglanti(ad: String)
Baglanti: Drop
    drop(~self) = print("{.ad} kapandı")

kullan(b: Baglanti) = print(b.ad)

main()
    b := Baglanti(ad: "sunucu")
    kullan(b)
    print(b.ad)
```

```text
hata[E0401]: taşınmış değer kullanılıyor: 'b'
```

Çözüm, parametreyi `b: &Baglanti` yapıp ödünç vermektir.

Kendi tipleriniz, bütün alanları kopyalanabiliyorsa kendiliğinden kopyalanabilir olur, `: Clone` yazmak gerekmez.

## Kural 2: `&` okuduğunuz andaki değerdir

`&x`, `x`i kopyalamadan okutur. `x` sonradan değişirse referans **eski değeri** göstermeyi sürdürür:

```net
main()
    var sayilar = [1, 2, 3]
    ilk := &sayilar[0]
    sayilar[0] = 99
    sayilar.push(4)
    print("{ilk} {sayilar}")
```
```çıktı
1 [99, 2, 3, 4]
```

Derleyici burada `sayilar`ın o anki halini saklar. Değişiklik yoksa ya da referans artık kullanılmıyorsa hiçbir şey kopyalanmaz. Referans sahibinden uzun yaşıyorsa da aynısı olur:

```net
main()
    var r = &"boş"
    do
        gecici := "a" + "b"
        r = &gecici
    print(r)
```
```çıktı
ab
```

Saklanan değer de bir kopyadır, `net check --kopyalar` onu da listeler. Döngünün her turunda bir liste, harita ya da küme kopyalanıyorsa derleyici ayrıca uyarır (`U0005`).

## Kural 3: Tek yazan

Bir değeri aynı anda iki yerden **değiştiremezsiniz** ve değiştirilirken başka yoldan okuyamazsınız. Hangisinin geçerli olacağı belli olmadığından bunu derleyici sizin yerinize çözmez:

```net-hata E0403
iki(a, b: ~List[Int])
    a.push(1)
    b.push(2)

main()
    var l = [1]
    iki(l, l)
```

Kopyalanamayan bir kaynak ödünçteyken taşınamaz ve değiştirilemez, sahibinden uzun yaşayan referansı da olamaz.

## Ne zaman `&` yazmalıyım?

- Parametre `&T` ise çağırırken bir şey yazmazsınız, ödünç kendiliğinden alınır.
- Parametre `T` ise ve fonksiyon onu yalnızca okuyorsa ödünç yine kendiliğindendir. `&T` bunu imzada kesinleştirir.
- Parametre `~T` ise `f(x)` de `f(~x)` de yazılabilir. `net fmt`, `f(x)` yazdığınız yeri `f(~x)` yapar; böylece neyin değiştiği okurken görünür.
- Metotlarda (`x.push(1)`) ikisi de kendiliğinden yapılır.

## Referans döndürmek ve `from`

Dönen referansın nereden ödünç alındığı bilinmelidir. Kural basittir: metotta `self`, fonksiyonda tüm referans parametreler kaynak sayılır.

```net
uzun_olan(a, b: &String) -> &String = if a.len() > b.len(): a else b

main() = print(uzun_olan("kısa", "daha uzun"))
```
```çıktı
daha uzun
```

Yalnızca birinden döndürüyorsanız `from` ile söyleyin. Böylece diğeri gereksiz yere kilitlenmez:

```net
sec(l: &List[String], i: &Int) -> &String from l = &l[*i]

main()
    l := ["a", "b"]
    s := do
        i := 1
        sec(l, i)
    // i çoktan yok oldu, sorun değil
    print(s)
```
```çıktı
b
```

## Dilimler: `&[T]`

Bir listenin bir bölümünü **kopyalamadan** ödünç almak için dilim kullanılır. `&[T]` okur, `~[T]` değiştirir:

```net
topla(s: &[Int]) -> Int = s.iter().sum()
sifirla(s: ~[Int])
    for x in s: *x = 0

main()
    var l = [1, 2, 3, 4, 5]
    print(topla(l))  // listenin tümü
    print(topla(l[1..4]))  // [2, 3, 4]
    sifirla(~l[0..2])
    print(l)
    for p in l.chunks(2): print(p)
```
```çıktı
15
9
[0, 0, 3, 4, 5]
[0, 0]
[3, 4]
[5]
```

`&[T]` bekleyen fonksiyona liste, sabit dizi ya da başka bir dilim verilebilir. Aralığın iki ucu da yazılır, sınır dışıysa program panikler. Liste sonradan değişirse dilim eski halini gösterir.

Aynı listenin iki parçasını birlikte değiştirmek için `split_at_mut` kullanılır:

```net
main()
    var l = [1, 2, 3, 4]
    (a, b) := (~l[0..4]).split_at_mut(2)
    a[0] = b[1]
    b[0] = 9
    print(l)
```
```çıktı
[4, 2, 9, 4]
```

Sahipli kopya gerekiyorsa `l[1..3].to_list()` ya da `l.slice(1, 3)` yazın. Metinlerde dilim yoktur, `s.slice(a, b)` kopyalar.

## Tip içinde referans

Doğrudan yazılır, ek işaret gerekmez. Derleyici, tipin gösterdiği değerden uzun yaşamasını önler:

```net
type Bakis(metin: &String)
    ilk_kelime(self) -> String = .metin.words()[0].clone()

main()
    t := "merhaba dünya"
    b := Bakis(metin: t)
    print(b.ilk_kelime())
```
```çıktı
merhaba
```

`self` dışında, tipin *içindeki* referansın ömrüyle döndürmek için `-> &String from Self` yazılır.
