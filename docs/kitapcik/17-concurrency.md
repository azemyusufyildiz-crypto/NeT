# 17. Concurrency (eşzamanlılık)

Yalın'da veri yarışı içeren güvenli kod derlenmez. Kurallar 11. bölümdekilerle aynıdır.

## İş parçacıkları

```yalin
use std.thread

fn main() {
    let sayilar = [1, 2, 3, 4]
    let is = thread.spawn(move || sayilar.iter().sum())
    print(is.join())
}
```
```çıktı
10
```

`move` gereklidir. İş parçacığı ödünç alınmış değer taşıyamaz, çünkü sahibi ondan önce bitebilir:

```yalin-hata E0203
use std.thread

fn main() {
    let l = [1]
    thread.spawn(|| l.len()).join()
}
```

## Kapsam: ödünç alan iş parçacıkları

`thread.scope` içindeki bütün iş parçacıkları bitmeden dönmez. Bu yüzden `s.spawn` çevredeki değişkenleri ödünç alabilir, kopya ya da `Shared` gerekmez:

```yalin
use std.thread

fn main() {
    var l = [5, 3, 8, 1, 9, 2]
    let ek = 10
    thread.scope(|s| {
        let (a, b) = (&mut l[0..6]).split_at_mut(3)
        s.spawn(|| a.sort())
        s.spawn(|| { for x in b { *x += ek } })
    })
    print(l)
    let toplam = thread.scope(|s| {
        let t = s.spawn(|| l.iter().sum())
        t.join()
    })
    print(toplam)
}
```
```çıktı
[3, 5, 8, 11, 19, 12]
58
```

Ödünç kuralları iş parçacıkları arasında da geçerlidir, veri yarışı derlenmez:

```yalin-hata E0403
use std.thread

fn main() {
    var n = 0
    thread.scope(|s| {
        s.spawn(|| { n += 1 })
        s.spawn(|| { n += 1 })
    })
}
```

- Kapsam kapanışının **içinde** tanımlanan değişken ödünç verilemez, çünkü kapsamdan önce yok olur. Değişkeni dışarıda tanımlayın ya da `move` ile verin.
- `Int` gibi `Copy` değerler ve referanslar kendiliğinden kopyalanarak yakalanır, `for i in ..` içinde `move` gerekmez.
- Kendi generic fonksiyonunuzda ödünç taşıyabilen kapanış için sınır `SendRef`'tir. `Send` ise ödünç kabul etmez.

## Paralel döngüler: `par_iter`

```yalin
use std.thread

fn asal(n: Int) -> Bool { n > 1 and (2..n).take_while(|i| i * i <= n).all(|i| n % i != 0) }

fn main() {
    print((0..10000).par_iter().filter(|x| asal(*x)).count())
    var l = [4, 1, 3]
    l.par_each_mut(|x| { *x *= 2 })
    l.par_sort()
    print(l)
    print(l.par_iter().map(|x| "{x}").collect())
}
```
```çıktı
1229
[2, 6, 8]
["2", "6", "8"]
```

`map`, `filter`, `collect`, `for_each`, `count`, `any`, `all`, `sum`, `min`, `max` ve `reduce` vardır. `collect` sırayı korur. Kapanış dışarıdaki bir değişkeni değiştiremez. Her çağrı iş parçacığı açar; birkaç bin basit işlemden azında sıradan `iter()` daha hızlıdır.

## Ortak veri: `Shared[Mutex[T]]`

```yalin
use std.thread
use std.thread.Mutex

fn main() {
    let toplam = Shared.new(Mutex.new(0))
    var isler = []
    for i in 1..=4 {
        let toplam = toplam.clone()
        isler.push(thread.spawn(move || { *toplam.lock() += i }))
    }
    for i in isler.into_iter() { i.join() }
    print(*toplam.lock())
}
```
```çıktı
10
```

Değere yalnızca `lock()` ile ulaşılır, kilidi unutamazsınız. Kilit, `lock()` sonucu yok olunca açılır. Aynı iş parçacığında aynı kilidi iki kez almak programı kilitler (deadlock). Derleyici bunu yakalamaz.

Basit sayaçlar için kilitsiz `thread.Atomic` vardır.

## Kanallar

```yalin
use std.thread

fn main() {
    let (gonder, al) = thread.channel()
    for i in 0..3 {
        let gonder = gonder.clone()
        thread.spawn(move || gonder.send(i * i))
    }
    drop(gonder)            // tüm göndericiler kapanınca döngü biter
    var gelen = al.collect()
    gelen.sort()
    print(gelen)
}
```
```çıktı
[0, 1, 4]
```

## async / await

Çok sayıda *bekleyen* iş için iş parçacığı yerine `async` kullanılır. Görevler tek iş parçacığında sırayla ilerler:

```yalin
use std.task

async fn hazirla(ad: String, sure: Int) -> String {
    await task.sleep(sure)
    print("{ad} hazır")
    ad
}

async fn main() {
    let l = await task.all([hazirla("çay", 40), hazirla("su", 5)])
    print(l)
    print(await task.timeout(5, hazirla("yemek", 5000)))
}
```
```çıktı
su hazır
çay hazır
["çay", "su"]
None
```

- `async fn` çağrısı bir `Future` döndürür, `await` edilene kadar çalışmaz.
- Normal fonksiyondan başlatmak için `task.run(...)` kullanın.
- `task.all` ve `task.both` birlikte yürütür. `task.timeout` süre dolunca görevi iptal eder ve yerel değişkenlerini temizler.
- `async` fonksiyonlar referans parametre alamaz, değeri ya da `Shared` verin.
- `task.spawn(gorev)` görevi arka planda başlatır, `await t.join()` sonucunu verir. Ana görev bitince kalan görevler iptal edilir.
- `await task.blocking(|| ...)` engelleyen işi (dosya okuma, uzun hesap) ayrı iş parçacığında yapar.

### Async ağ

`net.AsyncListener` ve `net.AsyncConnection` binlerce bağlantıyı tek iş parçacığında bekleyebilir:

```yalin
use std.{net, task}
use std.net.{AsyncConnection, AsyncListener}

async fn yanki(c: AsyncConnection) -> ()! {
    while let Some(satir) = await c.read_line()? { await c.write("{satir}!\n")? }
    Ok(())
}

async fn dinle(l: AsyncListener) -> ()! {
    loop { task.spawn(yanki(await l.accept()?)) }
}

async fn sor(port: Int, soz: String) -> String! {
    let c = await AsyncConnection.open("127.0.0.1", port)?
    await c.write("{soz}\n")?
    Ok(await c.read_line()?.unwrap_or("yanıt yok"))
}

async fn main() -> ()! {
    let l = AsyncListener.bind("127.0.0.1", 0)?
    let port = l.port()?
    task.spawn(dinle(l))
    let yanitlar = await task.all([sor(port, "selam"), sor(port, "merhaba")])
    for y in yanitlar.into_iter() { print(y?) }
    Ok(())
}
```
```çıktı
selam!
merhaba!
```

Süre sınırı için `await task.timeout(ms, c.read_line())` yazın; kesilen okuma veri yitirmez. `net.http_get_async` da vardır.
