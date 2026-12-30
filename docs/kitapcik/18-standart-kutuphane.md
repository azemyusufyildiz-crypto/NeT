# 18. Standart kütüphane

| Modül | İçeriği |
|---|---|
| (prelude) | `print`, `String`, `List`, `Map`, `Set`, `Option`, `Result`, `Box`, `Shared`, yineleyiciler |
| `std.fs` | dosya ve klasör, büyük dosyayı parça parça okuma/yazma |
| `std.regex` | düzenli ifadeler |
| `std.json` | JSON |
| `std.math` | matematik |
| `std.time` | tarih, saat, kronometre |
| `std.net` | TCP (engelleyen ve async), HTTP/HTTPS istemcisi |
| `std.thread` | iş parçacığı, `scope`, `par_iter`, `Mutex`, kanal, `Atomic` |
| `std.task` | async yürütücü |
| `std.os` | argümanlar, ortam, süreç çalıştırma |
| `std.random` | rastgele sayılar |
| `std.mem` | düşük düzey bellek |

## Tarih ve saat

```net
use std.time
use std.time.DateTime

d = DateTime.parse("2024-02-28 23:30:00")?
sonra = d.add_seconds(3600)
print("{sonra} {sonra.weekday_name()}")
print(DateTime.date(2024, 12, 31)?.days_since(&DateTime.date(2024, 1, 1)?))
t = time.Timer.start()
print(t.elapsed_ms() < 1000.0)
```
```çıktı
2024-02-29 00:30:00 Perşembe
365
true
```

`DateTime.now()` UTC verir. Saat dilimi desteği yoktur.

## Matematik ve rastgelelik

```net
use std.(math, random)

print("{math.sqrt(2.0):.4} {math.sine(math.PI / 2.0)} {math.factorial(5)}")
r = random.Random.seeded(1)  // aynı tohum, aynı dizi
zar = r.int(1, 7)
print(zar >= 1 and zar <= 6)
l = (0..5).collect()
r.shuffle(~l)
print(l.len())
```
```çıktı
1.4142 1.0 Some(120)
true
5
```

Şifre ya da anahtar üretmek için `Random` değil `random.secure_int()` kullanın.

## Sistem

```net
use std.os

r = os.run("echo", ["merhaba", "dünya"])?
print("{r.code} {r.stdout.trim()}")
print(os.env("OLMAYAN_DEGISKEN"))
print(os.args().len())
```
```çıktı
0 merhaba dünya
None
0
```

`os.run` kabuk kullanmaz. Argümanlar olduğu gibi iletildiği için komut enjeksiyonu olmaz.

## Ağ

```net
use std.(net, thread)

dinleyici = net.Listener.bind("127.0.0.1", 0)?  // 0: boş port seç
port = dinleyici.port()?
sunucu = thread.spawn(move () =>
    c = dinleyici.accept().unwrap()
    ad = c.read_line().unwrap().unwrap_or("?")
    c.write("selam {ad}\n").unwrap())
var c = net.Connection.open("127.0.0.1", port)?
c.write("Ada\n")?
print(c.read_line()?)
sunucu.join()
```
```çıktı
Some("selam Ada")
```

`net.http_get("https://...")` GET isteği yapar; `http_post` ve başlık verilebilen `http_request` de vardır:

```net
use std.net

r = net.http_get("https://example.com/")?
print(r.status, r.headers.get("content-type"))
r = net.http_request("PUT", "https://ornek.com/veri", &["Authorization": "Bearer ..."], "gövde")?
```

HTTPS için sistemde OpenSSL (`libssl`) kurulu olmalıdır; program onu ilk HTTPS isteğinde yükler. Sertifika ve sunucu adı her zaman doğrulanır, bunu kapatan bir seçenek yoktur. Yönlendirmeler izlenmez: 3xx yanıtın `location` başlığına bakın. Kendi protokolünüz için `net.Connection.open_secure(ad, port)` kullanın.

## Düzenli ifadeler

Deseni ters tırnaklı ham metinle yazın; böylece `\` ve `{` için kaçış gerekmez.

```net
use std.regex.Regex

r = Regex.new(`(?<yil>\d{4})-(\d{2})`)?
metin = "2024-05 ve 1999-12"
for m in r.find_all(metin): print(m, m.name("yil"), m.group(2), m.start)
print(r.replace(metin, "$2/$yil"))
print(Regex.new(`\s*[,;]\s*`)?.split("a , b;c"), Regex.new("(?i)çay")?.is_match("ÇAY"))
```
```çıktı
2024-05 Some("2024") Some("05") 0
1999-12 Some("1999") Some("12") 11
05/2024 ve 12/1999
["a", "b", "c"] true
```

Arama süresi metnin uzunluğuyla orantılıdır: dışarıdan gelen bir desen ya da metin programı kilitleyemez. Bunun karşılığında geri başvuru (`\1`) ve bakınma (`(?=...)`) yoktur.

## Büyük dosyalar

`fs.read` dosyanın tümünü belleğe alır. `Reader` parça parça okur, `Writer` parça parça yazar:

```net
use std.fs

w = fs.Writer.create("build/gunluk.txt")?
for i in 1..=3: w.write_line("satır {i}")?
w.close()?
r = fs.Reader.open("build/gunluk.txt")?
for l in r.lines(): print(l?)
```
```çıktı
satır 1
satır 2
satır 3
```

`close` çağırmazsanız dosya yine kapanır ama son yazmanın hatasını göremezsiniz.
