# 18. Standart kütüphane

| Modül | İçeriği |
|---|---|
| (prelude) | `print`, `String`, `List`, `Map`, `Set`, `Option`, `Result`, `Box`, `Shared`, yineleyiciler |
| `std.fs` | dosya ve klasör |
| `std.json` | JSON |
| `std.math` | matematik |
| `std.time` | tarih, saat, kronometre |
| `std.net` | TCP (engelleyen ve async), basit HTTP istemcisi |
| `std.thread` | iş parçacığı, `scope`, `par_iter`, `Mutex`, kanal, `Atomic` |
| `std.task` | async yürütücü |
| `std.os` | argümanlar, ortam, süreç çalıştırma |
| `std.random` | rastgele sayılar |
| `std.mem` | düşük düzey bellek |

## Tarih ve saat

```net
use std.time
use std.time.DateTime

fn main() -> ()! {
    let d = DateTime.parse("2024-02-28 23:30:00")?
    let sonra = d.add_seconds(3600)
    print("{sonra} {sonra.weekday_name()}")
    print(DateTime.date(2024, 12, 31)?.days_since(&DateTime.date(2024, 1, 1)?))
    let t = time.Timer.start()
    print(t.elapsed_ms() < 1000.0)
    Ok(())
}
```
```çıktı
2024-02-29 00:30:00 Perşembe
365
true
```

`DateTime.now()` UTC verir. Saat dilimi desteği yoktur.

## Matematik ve rastgelelik

```net
use std.{math, random}

fn main() {
    print("{math.sqrt(2.0):.4} {math.sine(math.PI / 2.0)} {math.factorial(5)}")
    var r = random.Random.seeded(1)     // aynı tohum, aynı dizi
    let zar = r.int(1, 7)
    print(zar >= 1 and zar <= 6)
    var l = (0..5).collect()
    r.shuffle(&mut l)
    print(l.len())
}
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

fn main() -> ()! {
    let r = os.run("echo", ["merhaba", "dünya"])?
    print("{r.code} {r.stdout.trim()}")
    print(os.env("OLMAYAN_DEGISKEN"))
    print(os.args().len())
    Ok(())
}
```
```çıktı
0 merhaba dünya
None
0
```

`os.run` kabuk kullanmaz. Argümanlar olduğu gibi iletildiği için komut enjeksiyonu olmaz.

## Ağ

```net
use std.{net, thread}

fn main() -> ()! {
    let dinleyici = net.Listener.bind("127.0.0.1", 0)?      // 0: boş port seç
    let port = dinleyici.port()?
    let sunucu = thread.spawn(move || {
        var c = dinleyici.accept().unwrap()
        let ad = c.read_line().unwrap().unwrap_or("?")
        c.write("selam {ad}\n").unwrap()
    })
    var c = net.Connection.open("127.0.0.1", port)?
    c.write("Ada\n")?
    print(c.read_line()?)
    sunucu.join()
    Ok(())
}
```
```çıktı
Some("selam Ada")
```

`net.http_get("http://...")` basit GET isteği yapar. HTTPS desteklenmez.
