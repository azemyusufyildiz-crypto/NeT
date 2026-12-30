<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo/net-yazi-koyu.svg">
    <img src="docs/logo/net-yazi-acik.svg" alt="NeT" width="420">
  </picture>
</p>

<p align="center"><b>Rust'ın bellek güvenliği, C++'ın hızı hedefiyle; daha az sözdizimi.</b></p>

<p align="center">
  <a href="README.md">English</a> · <b>Türkçe</b>
</p>

<p align="center">
  <a href="#hızlı-başlangıç">Başlangıç</a> ·
  <a href="#dil-turu">Dil turu</a> ·
  <a href="docs/kitapcik/README.md">Kitapçık</a> ·
  <a href="docs/kitapcik/22-api-referansi.md">API</a> ·
  <a href="#başarım">Başarım</a> ·
  <a href="#ne-kadar-basit">Basitlik puanı</a> ·
  <a href="docs/durum.md">Durum</a>
</p>

---

**NeT**, yerel makine koduna derlenen genel amaçlı bir programlama dilidir. Çöp toplayıcısı yoktur. Bellek hatalarını ve veri yarışlarını program çalışmadan, derleme sırasında yakalar.

```net
use std.thread

type Gorev(ad: String, sure: Int): Show

gorevler = [Gorev(ad: "test", sure: 30), Gorev(ad: "derle", sure: 12)]
gorevler.sort_by_key(g => g.sure)
for g in gorevler: print("{g.ad}: {g.sure} sn")

toplam = gorevler.par_iter().map(g => g.sure).sum()  // bütün çekirdeklerde
print("toplam {toplam} sn")
```
```çıktı
derle: 12 sn
test: 30 sn
toplam 42 sn
```

> [!WARNING]
> NeT deneyseldir (sürüm 0.1). Şimdiye dek yalnızca Android/Termux (aarch64) üzerinde çalıştırıldı. Üretimde kullanmayın. Eksikler [aşağıda](#sınırlar) ve [durum sayfasında](docs/durum.md) açıkça yazılıdır.

> [!NOTE]
> NeT'in Microsoft .NET ile bir ilgisi yoktur.

## İçindekiler

- [Neden NeT?](#neden-net)
- [Hızlı başlangıç](#hızlı-başlangıç)
- [Dil turu](#dil-turu)
- [Hata iletileri](#hata-iletileri)
- [Standart kütüphane](#standart-kütüphane)
- [Araçlar](#araçlar)
- [Rust ve C++ ile karşılaştırma](#rust-ve-c-ile-karşılaştırma)
- [Ne kadar basit?](#ne-kadar-basit)
- [Başarım](#başarım)
- [Güvenlik](#güvenlik)
- [Nasıl çalışır?](#nasıl-çalışır)
- [Sınırlar](#sınırlar)
- [Geliştirme](#geliştirme)

## Neden NeT?

| | |
|---|---|
| **Güvenli** | Serbest bırakılmış belleğe erişim, çift bırakma ve veri yarışı derlenmez. Dizi sınırları çalışırken denetlenir. |
| **Hızlı** | LLVM ile makine koduna derlenir. Çöp toplayıcı ve sanal makine yoktur. |
| **Sade** | Yaşam süresi işareti (`'a`), süslü parantez, noktalı virgül, `fn` ve `let` yoktur; bloklar girintiyle ayrılır. |
| **Açık iletiler** | Derleyici iletileri sistem diline göre Türkçe ya da İngilizcedir (`NET_LANG=tr` / `en`). 22 bölümlük kitapçık Türkçedir. |
| **Tek araç** | Derleyici, biçimlendirici, test, paket yöneticisi ve dil sunucusu tek `net` komutundadır. |

## Hızlı başlangıç

**Termux'ta (aarch64)** hazır paket vardır, yalnızca **clang** gerekir:

```sh
pkg install clang
curl -fsSL https://raw.githubusercontent.com/azemyusufyildiz-crypto/NeT/main/get.sh | sh
```

Diğer sistemlerde kaynaktan derleyin. Derleyici için **Rust**, programlarınız için **clang** gerekir.

```sh
# Termux:          pkg install rust clang git
# Debian/Ubuntu:   sudo apt install clang git   (Rust için: https://rustup.rs)

git clone https://github.com/azemyusufyildiz-crypto/NeT.git
cd NeT
./install.sh
```

İlk program:

```sh
echo 'print("Merhaba, Dünya!")' > merhaba.nt
net run merhaba.nt
```

İlk paket:

```sh
net new uygulama
cd uygulama
net run
net test
```

Kurmadan denemek için `cargo build --release` yapıp `./target/release/net run examples/merhaba.nt` çalıştırın. Tarayıcıda çalışan bir [deneme sayfası](web/README.md) da var.

## Dil turu

### Değişkenler ve metin

İlk `x = 5` değişkeni oluşturur, sonrakiler değiştirir. Hiç değişmeyecek değer için `x := 5` yazılır. Tipler kendiliğinden bulunur ama program çalışmadan denetlenir, değişkenin tipi sonradan değişmez. Küçük programda `main` gerekmez: fonksiyon dışındaki kod yukarıdan aşağı çalışır.

```net
ad = "Ada"
puan = 10
puan += 5
oran: Float = 2.0 / 3.0
print("{ad}: {puan}, oran {oran:.2}")
```
```çıktı
Ada: 15, oran 0.67
```

### Fonksiyonlar ve koşullar

Son ifade dönüş değeridir. `if` ve `when` de değer üretir.

```net
harf_notu(puan: Int) -> String = when puan
    90..=100 -> "A"
    70..=89 -> "B"
    _ -> "C"

for p in [95, 72, 40]: print("{p} -> {harf_notu(p)}")
```
```çıktı
95 -> A
72 -> B
40 -> C
```

### Listeler, sözlükler ve kayıtlar

```net
type Kisi(ad: String, yas: Int): Show

kisiler = [Kisi("Ada", 36), Kisi("Can", 41)]
kisiler.push(Kisi("Ece", 25))
kisiler.sort_by_key(k => k.yas)
print(kisiler.len(), kisiler[0])

stok = ["elma": 5, "armut": 2]
stok["kiraz"] = 9
stok["elma"] += 1
for (ad, n) in &stok: print(ad, n)
```
```çıktı
3 Kisi(ad: "Ece", yas: 25)
elma 6
armut 2
kiraz 9
```

### Tipler ve trait'ler

Seçenekli tipler veri taşıyabilir. `when` bir durumu unutursa program derlenmez.

```net
trait Alan
    alan(self) -> Float

type Sekil
    Daire(r: Float)
    Kutu(en: Float, boy: Float)

Sekil: Alan
    alan(self) -> Float = when self
        Daire(r) -> 3.14159 * r * r
        Kutu(en, boy) -> en * boy

toplam[T: Alan](l: &List[T]) -> Float = l.iter().map(s => s.alan()).sum()

l = [Sekil.Daire(1.0), Sekil.Kutu(2.0, 3.0)]
print("{toplam(l):.2}")
```
```çıktı
9.14
```

### Hata yönetimi

İstisna yoktur. `T?` "değer olmayabilir", `T!` "başarısız olabilir" demektir. Değeri olduğu gibi döndürürsünüz, `Ok(...)` ve `Some(...)` kendiliğinden eklenir. `?` hatayı çağırana iletir.

```net
oku(s: &String) -> Int! = s.trim().to_int().ok_or("sayı değil: '{s}'")

topla(metin: &String) -> Int!
    t = 0
    for p in metin.split("+"): t += oku(p)?
    t

print(topla("1 + 2 + 3"))
print(topla("1 + x"))
```
```çıktı
Ok(6)
Err(sayı değil: ' x')
```

### Sahiplik

Her değerin tek sahibi vardır. Ama bunu çoğu zaman düşünmezsiniz: değeri yalnızca okuyan fonksiyona derleyici ödünç verir, gerçekten iki sahip gerekiyorsa kopyalar. Çöp toplayıcı yoktur, sahibi kapsamdan çıkınca bellek bırakılır. `&x`, `x` sonradan değişse de okunduğu andaki değeri gösterir. `net check --kopyalar` bütün gizli kopyaları listeler, döngüde büyük bir kopya varsa derleyici kendisi uyarır. `net fmt`, değiştiren çağrıları `f(~x)` olarak işaretler.

```net
uzunluk(l: List[Int]) -> Int = l.len()  // yalnızca okur: ödünç alır
ekle(l: ~List[Int]) = l.push(4)  // değiştirir

l = [1, 2, 3]
print(uzunluk(l))
eski = l  // kopya
ekle(l)
print("{eski} {l}")
```
```çıktı
3
[1, 2, 3] [1, 2, 3, 4]
```

Dosya, bağlantı ve kilit gibi kaynaklar kopyalanmaz. Onları verdikten sonra kullanmak derleme hatasıdır:

```net-hata E0401
use std.net.Connection

kapat(c: Connection) = ()

c := Connection.open("ornek.com", 80)?
kapat(c)
kapat(c)
```

### Paralellik

`thread.scope` içindeki iş parçacıkları çevredeki veriyi kopyalamadan ödünç alabilir:

```net
use std.thread

l = [5, 3, 8, 1, 9, 2]
thread.scope(s =>
    (a, b) := (~l[0..6]).split_at_mut(3)
    s.spawn(() => a.sort())
    s.spawn(() => b.sort()))
print(l)
```
```çıktı
[3, 5, 8, 1, 2, 9]
```

İki iş parçacığı aynı değişkeni değiştirmeye kalkarsa program derlenmez:

```net-hata E0403
use std.thread

var sayac = 0
thread.scope(s =>
    s.spawn(() => sayac += 1)
    s.spawn(() => sayac += 1))
```

### Async

```net
use std.task

async pisir(ad: String, sure: Int) -> String
    await task.sleep(sure)
    "{ad} hazır"

// Sırayla değil, birlikte beklenir.
print(await task.all([pisir("çay", 30), pisir("yumurta", 10)]))
```
```çıktı
["çay hazır", "yumurta hazır"]
```

### C ile konuşmak

```net
extern abs(x: I32) -> I32

print(unsafe: abs(-7))
```
```çıktı
7
```

Makrolar, `dyn`, kapanışlar, yineleyiciler ve modüller [kitapçıkta](docs/kitapcik/README.md) anlatılır.

## Hata iletileri

Derleyici neyin yanlış olduğunu, nerede olduğunu ve çoğu zaman nasıl düzeleceğini söyler:

```text
hata[E0207]: 'sayac' değiştirilemez
  --> iki.nt:3:5
   3 |     sayac += 1
     |     ^^^^^
   2 |     sayac := 0
     |     ----- burada değişmez olarak tanımlandı
  = yardım: değiştirilebilir yapmak için `:=` yerine `=` kullanın ya da `var sayac` yazın

hata[E0101]: tanımsız isim: 'saya'
  --> iki.nt:4:11
   4 |     print(saya)
     |           ^^^^
  = yardım: bunu mu demek istediniz: 'sayac'?
```

## Standart kütüphane

| Modül | İçeriği |
|---|---|
| *(her yerde hazır)* | `print`, `String`, `List`, `Map`, `Set`, `Option`, `Result`, `Box`, `Shared`, yineleyiciler |
| `std.fs` | dosya ve klasör işlemleri |
| `std.json` | JSON okuma ve yazma |
| `std.net` | TCP (engelleyen ve async), HTTP/HTTPS istemcisi |
| `std.regex` | düzenli ifadeler (doğrusal süre) |
| `std.thread` | iş parçacığı, `scope`, `par_iter`, `Mutex`, kanal, `Atomic` |
| `std.task` | async görevler, süre sınırı, arka plan işleri |
| `std.time` | tarih, saat, kronometre |
| `std.math`, `std.random` | matematik ve rastgele sayılar |
| `std.os` | argümanlar, ortam değişkenleri, süreç çalıştırma |
| `std.mem` | düşük düzey bellek |

Tamamı: [API referansı](docs/kitapcik/22-api-referansi.md)

## Araçlar

| Komut | İş |
|---|---|
| `net run [dosya]` | derler ve çalıştırır |
| `net build --release` | en iyileştirilmiş çalıştırılabilir dosya üretir |
| `net build --wasm` | WebAssembly modülü üretir |
| `net check` | yalnızca denetler |
| `net analyze` | kopyaları, döngüdeki bellek ayırmalarını ve sanal çağrıları satır satır gösterir, hiç bellek ayırmayan fonksiyonları listeler (araçlar için `--json`) |
| `net test [süzgeç]` | `test "..."` bloklarını çalıştırır |
| `net fmt` | kodu biçimlendirir |
| `net new`, `add`, `remove`, `update` | paket ve bağımlılık yönetimi (yol ya da git) |
| `net doc` | `///` açıklamalarından belge üretir |
| `net lsp` | editörler için dil sunucusu |

Paket ayarları `net.toml` dosyasındadır. Neovim ayarı için [kurulum bölümüne](docs/kitapcik/02-kurulum.md#editör-desteği) bakın.

## Rust ve C++ ile karşılaştırma

| | NeT | Rust | C++ |
|---|---|---|---|
| Bellek yönetimi | sahiplik, derlemede denetlenir | sahiplik, derlemede denetlenir | RAII ve elle, denetim programcıda |
| Veri yarışı | güvenli kodda derlenmez | güvenli kodda derlenmez | tanımsız davranış |
| Yaşam süresi yazımı | yok; gerekince `from ad` | bazen `'a` gerekir | yok, denetlenmez |
| Blok | girinti | `{ }` | `{ }` |
| Değiştirilebilir ödünç | `~x` ya da `x` | `&mut x` | `x` (çağrıda görünmez) |
| Değişken | `x = 1`, değişmezse `x := 1` | `let` / `let mut` | `const auto` / `auto` |
| Metne değer koyma | `"{ad}: {x:.2}"` | `format!("{ad}: {x:.2}")` | `std::format("{}: {:.2f}", ad, x)` |
| Hata | `Int!`, `?` | `Result<i64, E>`, `?` | istisna ya da `std::expected` |
| Generics | `List[Int]` | `Vec<i64>` | `std::vector<long>` |
| Hazır kütüphaneler | çok az | çok geniş | çok geniş |
| Olgunluk | deneysel | üretimde kanıtlanmış | üretimde kanıtlanmış |

Bugün gerçek bir ürün yazacaksanız Rust ya da C++ seçin. NeT, aynı fikirlerin ne kadar sade anlatılabileceğini araştırır.

## Ne kadar basit?

**Basitlik puanı: 7,5 / 10.** Bu, dili geliştirirken yapılmış bir öz değerlendirmedir, bağımsız bir ölçüm değildir.

| Ölçüt | Puan | Neden |
|---|:---:|---|
| İlk program | 9 | Tek satır yeter; `main`, başlık ya da ayar gerekmez |
| Araçlar | 9 | Her iş tek `net` komutunda |
| Sözdizimi | 8 | Süslü parantez, noktalı virgül ve `'a` yok; `~` ve `=>` işaretlerini öğrenmek gerekir |
| Hata iletileri | 8 | Türkçe ya da İngilizce, konumlu, çoğu öneri içerir |
| Kuralların tutarlılığı | 7 | Birkaç özel durum var, ör. `map(Some)` yazılır ama `f = Some` yazılamaz |
| Kurulum ve ekosistem | 5 | Rust ve clang ister, hazır paket çok az |
| Sahipliği öğrenmek | 6 | En zor kısım; yazımı sade ama kavram Rust'taki kadar yeni |

Elle ölçülebilen tek kısım kod uzunluğudur. `bench/` içindeki iki eşdeğer programda NeT, Rust'tan toplam %24 daha az simge kullanır (836'ya karşı 1097). İki program genelleme için azdır.

Python ya da Go kadar kolay değildir, çünkü kaynaklarda ve referanslarda sahiplik kuralları öğrenmek gerekir. Karşılığında çöp toplayıcısız hız ve derleme sırasında güvenlik alırsınız.

## Başarım

Aynı işi yapan NeT ve Rust programları, 11 koşunun ortancası (parantezde en hızlı ve en yavaş koşu), milisaniye (küçük olan iyi):

| Yük | NeT | Rust | NeT / Rust |
|---|---:|---:|---:|
| tree (çok sayıda küçük bellek ayırma) | 26 (26–27) | 176 (175–193) | 0,15 |
| string (metin anahtarlı tablo) | 16 (16–16) | 46 (46–47) | 0,35 |
| dyn (trait nesnesi üzerinden çağrı) | 23 (22–24) | 59 (59–61) | 0,39 |
| text (metin kurma ve bölme) | 20 (20–21) | 26 (25–27) | 0,77 |
| map (karma tablo) | 99 (92–109) | 117 (107–125) | 0,85 |
| nbody (kayan nokta) | 126 (123–137) | 143 (140–151) | 0,88 |
| bfs (ızgarada arama) | 32 (32–33) | 32 (31–32) | 1,00 |
| collatz (tamsayı döngüsü) | 100 (99–101) | 100 (100–102) | 1,00 |
| fib (özyineleme) | 93 (83–106) | 93 (87–104) | 1,00 |
| hash (bit işlemleri) | 78 (77–78) | 78 (78–78) | 1,00 |
| mandel (fraktal, kayan nokta) | 38 (38–38) | 38 (38–38) | 1,00 |
| queens (bitlerle geri izleme) | 5 (5–5) | 5 (5–5) | 1,00 |
| sieve (asal eleği) | 71 (70–72) | 71 (70–73) | 1,00 |
| sort (1 milyon sayı) | 30 (27–59) | 29 (27–55) | 1,03 |
| matmul (matris çarpımı) | 12 (12–12) | 11 (11–12) | 1,09 |
| edit (metin farkı) | 10 (9–11) | 9 (9–9) | 1,11 |

`sort`, yeniden yazıldıktan sonra ayrı ve daha oynak bir koşuda ölçüldü. 6 veri türü ve 6 boyda ayrıntılı karşılaştırma: [sıralama raporu](docs/siralama.md).

**`tree`, `string` ve `dyn` neden bu kadar önde?** NeT programları küçük nesneler için kendi bellek ayırıcısını taşır; Rust ise varsayılan olarak sistemin ayırıcısını kullanır ve Android'inki yavaştır. Rust programlarına hızlı bir ayırıcı konursa ya da NeT `NET_ALLOC=system` ile derlenirse farkın çoğu kapanır. Bu, üretilen kodun daha iyi olduğunu göstermez.

JSON, 200.000 nesneli 11 MB metin, dönüşümlü 11 çalıştırmanın medyanı (`bench/json/calistir.sh`; aynı süreçteki ikinci geçiş ölçülür, yani üçü de ısınmıştır):

| | Okuma (ms) | Yazma (ms) |
|---|---:|---:|
| NeT | 43 (41–45) | 53 (49–55) |
| Node 24 | 117 (98–128) | 53 (50–59) |
| Python 3.14 | 186 (177–191) | 186 (174–191) |

Telefonda (aarch64, Termux) ölçüldü, Rust `-C opt-level=2` ile derlendi. Önce sonucu sayılmayan bir ısınma turu yapılır, her turda önce çalışan dil değişir. Telefon ölçüm sırasında boşta değildi, bu yüzden küçük farklar anlamlı sayılmaz; milisaniyeye değil orana bakın. En oynak iş `fib`: beş ayrı ölçümde oran 0,73 ile 1,43 arasında çıktı. Tablo işlerindeki fark karma fonksiyonu seçiminden de gelebilir; Rust'ın varsayılanı saldırılara karşı daha dayanıklıdır. Aynı ölçümü yapmak için: `./bench/calistir.sh 11` (sayı verilmezse 7 tur)

## Güvenlik

- Hatalı **225 program** denetleyicinin katı kipinde (`NET_KATI=1`) tek tek denenir, hepsi reddedilmelidir. Bunların 120 tanesi sahiplik kurallarını atlatmaya çalışır. Normal kipte bunlardan 36 tanesini derleyici kopyayla çözüp kabul eder; onlar da AddressSanitizer altında çalıştırılır.
- Geçerli programlar ayrıca **AddressSanitizer** altında çalıştırılır.
- Derleyicinin ön yüzü bozulmuş programlarla sınanır.
- Güvence biçimsel olarak **kanıtlanmamıştır** ve ThreadSanitizer ile henüz sınanmamıştır.

Geliştirme sırasında bulunan önemli açıklar dahil ayrıntılar: [güvenlik notları](docs/guvenlik.md)

## Nasıl çalışır?

```text
kaynak (.nt)
  -> lexer, parser            AST
  -> resolve, check           isimler ve tipler (HIR)
  -> exhaust, lower           desen denetimi, MIR
  -> own                      sahipliği çözer: ödünç ya da kopya
  -> borrowck                 sahiplik ve ödünç denetimi
  -> codegen                  LLVM IR
       -> clang               çalıştırılabilir dosya
       -> wasm                WebAssembly (LLVM gerekmez)
```

Asıl derleyici Rust ile yazılmıştır ve harici Rust paketi kullanmaz. Aynı derleyicinin çekirdeği NeT ile de yazıldı (`derleyici/`): kendini derler ve Rust sürümüyle bayt bayt aynı LLVM IR'yi üretir. Standart kütüphane NeT'in kendisiyle yazılmıştır. Kararların nedenleri: [mimari](docs/mimari.md)

```text
crates/net/           derleyici ve araçlar
derleyici/            NeT ile yazılmış, kendini derleyen derleyici
crates/net_rt/        çalışma zamanı (işletim sistemi katmanı)
crates/net_web/       derleyicinin tarayıcı sürümü
std/                  standart kütüphane
examples/             örnek programlar
tests/  bench/        testler ve ölçümler
web/                  deneme sayfası
docs/                 kitapçık, belirtim, mimari, logo
```

## Sınırlar

- Windows ve macOS desteklenmez. Linux için CI tanımı hazırdır ama henüz çalıştırılmamıştır.
- Merkezî paket kaydı yoktur. HTTPS için programın çalıştığı makinede OpenSSL (`libssl`) gerekir.
- Const generic ve `where` yoktur.
- Async yürütücü tek iş parçacıklıdır, on binlerce eşzamanlı bağlantı için uygun değildir.
- Sürüm 1.0'a kadar dil değişebilir.

Tam liste: [durum](docs/durum.md)

## Geliştirme

```sh
cargo build --release
cargo test --release      # bütün testler; bu README'deki örnekler dahil
./bench/calistir.sh       # Rust ile karşılaştırma
sh docs/uret.sh           # API referansını yeniler
```

Hata bildirirken en küçük örneği, `net version` çıktısını ve işletim sisteminizi ekleyin. Derleyici davranışını değiştiren katkılarda `tests/pass` ya da `tests/fail` altına bir örnek bekleriz.

| Belge | İçerik |
|---|---|
| [Kitapçık](docs/kitapcik/README.md) | 22 bölümlük Türkçe kılavuz |
| [Dil belirtimi](docs/dil-belirtimi.md) | gramer ve kurallar |
| [Mimari](docs/mimari.md) | derleyicinin içi ve teknik kararlar |
| [Güvenlik notları](docs/guvenlik.md) | güvence, sınırlar, bulunan hatalar |
| [Durum](docs/durum.md) | hazır olanlar ve eksikler |

## Yapay zekâ desteğiyle, testlerle denetlenerek

NeT, Anthropic'in kodlama yardımcısı [Claude Code](https://claude.com/claude-code) ile geliştiriliyor. Yöne, sözdizimine ve önceliklere proje sahibi karar verir; kodun, testlerin ve belgelerin çoğunu Claude yazar.

Projeyi kimin yazdığına göre değil, kendiniz denetleyebildiklerinize göre değerlendirin:

- Derleyici kendini derler. Rust sürümü ile NeT sürümü bayt bayt aynı LLVM IR'yi üretmek zorundadır.
- 225 hatalı program reddedilmek zorundadır; geçerli programlar AddressSanitizer altında da çalıştırılır.
- Benchmark'lar depodadır ve tekrarlanabilir. NeT'in Rust'tan yavaş kaldığı sonuçlar da yayımlanır, örneğin [sıralama raporunda](docs/siralama.md).
- Bulunan hatalar, bellek güvenliği açıkları dahil, [sürüm notlarına](https://github.com/azemyusufyildiz-crypto/NeT/releases) ve [güvenlik notlarına](docs/guvenlik.md) yazılır.

Proje henüz genç: bağımsız bir uzman tarafından incelenmedi, kritik sistemlerde kullanmayın.

## Lisans

[MIT](LICENSE)
