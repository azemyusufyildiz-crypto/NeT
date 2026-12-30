# Durum (0.1)

Bu bir ilk sürümdür: uçtan uca çalışır ve sınanmıştır, ama üretim için olgun değildir.

## Hazır

| İstenen | Durum |
|---|---|
| Lexer, token, parser, AST, semantic analyzer, type checker | hazır |
| Ownership, borrow checker | hazır |
| IR, code generator, runtime | hazır (makine kodu clang/LLVM ile) |
| Hata iletileri | hazır, Türkçe ve İngilizce, konum ve öneri içerir |
| Alanlı ve seçenekli tipler, pattern matching, trait, ilişkili tip, `dyn`, generics, dilim (`&[T]`) | hazır |
| Option/Result, `?` | hazır |
| Closures, modules, makro, `unsafe`, FFI | hazır |
| Thread, mutex, kanal, atomik, async/await | hazır: `thread.scope`, `par_iter`, async TCP/HTTP dahil |
| Standart kütüphane: dosya, klasör, metin, koleksiyon, matematik, tarih, ağ, JSON, sistem | hazır |
| Paket yöneticisi | yol ve git bağımlılıkları, kilit dosyası |
| Formatter, language server, test çalıştırıcı, belge üretici | hazır |
| Kendi kendine derleme (`derleyici/`) | derleyici çekirdeği hazır: `check`, `ir`, `build`. Araçlar yalnızca Rust sürümünde |
| Tarayıcıda deneme sayfası (`web/`) | hazır: ağ ve gerçek paralellik yok |
| Hata ayıklama bilgisi (DWARF) | hazır: satır, değişken, tip |

## Eksik ya da kısıtlı

**Dil**
- Const generic ve `where` yok. Tip takma adında sınır (`type A[K: Hash] = ..`) yazılamaz.
- Bir trait bir tipe farklı argümanlarla birden çok kez uygulanabilir (`Mul`, `Mul[Float]`), ama `Iterator`, `Deref` ve `Index` gibi standart trait'ler tek kez uygulanır. `Neg` sonucu her zaman aynı tiptir.
- `StringView` değerleri `when` içinde doğrudan metinle eşleşmez, `when *v` yazılır.
- `scope` içinde açılan iş parçacığı aynı kapsamda yenisini açamaz (kendi `scope`unu açabilir). Kullanıcı generic fonksiyonunda `s.spawn(f)` için `F: Send` gerekir.
- Async yürütücü tek iş parçacıklıdır ve her uyanışta bütün görevleri yoklar; aynı anda on binlerce bağlantı için uygun değildir. Bağlanma ve ad çözümleme arka planda iş parçacığı açar.
- İlişkili tip tip alanında kullanılamaz (`K.Oge`); kendi parametresi olan ilişkili tip yok.
- Fonksiyona tip argümanı açıkça verilemez; sonuç değişkeninin tipi yazılır.
- Yapıcı adı (`Some`, `Sekil.Daire`, `Nokta`) yalnızca fonksiyon beklenen yerde değer olur; `f = Some` yazılamaz.
- Referans içeren tipin tek yaşam süresi vardır; iki parametrenin ömürleri bağlanamaz.
- Koşullu (`if`) `when` dalında kopyalanamayan değer taşınarak bağlanamaz.
- İki `~` ödüncün ve kopyalanamayan kaynakların çakışmaları kendiliğinden çözülmez.
- Ödünçteki bir listenin tek elemanına referans varken liste değişirse listenin tamamı saklanır.
- Makrolar başka bir modülden yalnızca `use modül.makro` ile alınır, `modül.makro!()` yazılamaz.

**Çalışma zamanı ve kütüphane**
- Async dosya işlemi yok (`task.blocking` kullanın); zayıf referans yok.
- UDP, saat dilimi yok. HTTPS sistemdeki OpenSSL ile çalışır; HTTP istemcisi yönlendirme izlemez ve yalnızca UTF-8 gövde okur.
- Düzenli ifadelerde geri başvuru ve bakınma yok; `(a?)+` gibi boş eşleşebilen yinelemelerde sonuç Python/Perl ile aynı olmayabilir.
- Panik yakalanamaz.

**Araçlar**
- Merkezî paket kaydı ve sürüm aralığı çözümü yok.
- `gdb/lldb` için özel gösterim (pretty-printer) yok: `List` ve `String` iç alanlarıyla görünür. Release derlemesinde DWARF üretilmez.
- Artımlı derleme yok; her derleme standart kütüphaneyi de yeniden denetler (~0,1–0,2 sn).
- Formatter uzun satırları bölmez. Dil sunucusunda "tüm kullanımları bul" ve "yeniden adlandır" yok; VS Code eklentisi gerçek VS Code içinde denenmedi; renklendirme ve sunucu bağlantısı ayrı ayrı sınandı.

**Dil desteği**
- Kitapçık, API referansı ve kütüphane açıklamaları (`///`) yalnızca Türkçedir. Kütüphane isimleri tek dildedir (İngilizce).

**Platform**
- Yalnızca Android/Termux aarch64 üzerinde denendi. Linux x86-64 ve aarch64 için CI tanımı hazır (`.github/workflows/ci.yml`) ama henüz çalıştırılmadı; Windows ve macOS desteklenmiyor.

## Sonraki adımlar (öneri)

1. CI'yi çalıştırıp Linux'ta çıkan sorunları gidermek
2. Paket kaydı
3. Const generic ve `where`
