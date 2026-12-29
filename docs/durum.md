# Durum (0.1)

Bu bir ilk sürümdür: uçtan uca çalışır ve sınanmıştır, ama üretim için olgun değildir.

## Hazır

| İstenen | Durum |
|---|---|
| Lexer, token, parser, AST, semantic analyzer, type checker | hazır |
| Ownership, borrow checker | hazır |
| IR, code generator, runtime | hazır (makine kodu clang/LLVM ile) |
| Hata iletileri | hazır, Türkçe, konum ve öneri içerir |
| Struct, enum, pattern matching, trait, ilişkili tip, `dyn`, generics, dilim (`&[T]`) | hazır |
| Option/Result, `?` | hazır |
| Closures, modules, makro, `unsafe`, FFI | hazır |
| Thread, mutex, kanal, atomik, async/await | hazır: `thread.scope`, `par_iter`, async TCP/HTTP dahil |
| Standart kütüphane: dosya, klasör, metin, koleksiyon, matematik, tarih, ağ, JSON, sistem | hazır |
| Paket yöneticisi | yol ve git bağımlılıkları, kilit dosyası |
| Formatter, language server, test çalıştırıcı, belge üretici | hazır |
| Tarayıcıda deneme sayfası (`web/`) | hazır: ağ ve gerçek paralellik yok |
| Hata ayıklama bilgisi (DWARF) | hazır: satır, değişken, tip |

## Eksik ya da kısıtlı

**Dil**
- Const generic, `where`, etiketli `break`, tip takma adı yok.
- Bir trait bir tipe yalnızca bir kez uygulanır (`Add` farklı sağ tarafla kullanılamaz).
- Dilim aralığının iki ucu da yazılmalıdır (`l[2..]` yok).
- `StringView` değerleri `match` içinde doğrudan metinle eşleşmez, `match *v` yazılır.
- `scope` içinde açılan iş parçacığı aynı kapsamda yenisini açamaz (kendi `scope`unu açabilir). Kullanıcı generic fonksiyonunda `s.spawn(f)` için `F: Send` gerekir.
- Async yürütücü tek iş parçacıklıdır ve her uyanışta bütün görevleri yoklar; aynı anda on binlerce bağlantı için uygun değildir. Bağlanma ve ad çözümleme arka planda iş parçacığı açar.
- İlişkili tip struct alanında kullanılamaz (`K.Oge`); kendi parametresi olan ilişkili tip yok.
- Fonksiyona tip argümanı açıkça verilemez; sonuç değişkeninin tipi yazılır.
- Varyant adı fonksiyon gibi geçirilemez: `map(Some)` yerine `map(|x| Some(x))`.
- Referans içeren struct'ın tek yaşam süresi vardır; iki parametrenin ömürleri bağlanamaz.
- Koşullu (`if`) match dalında değer taşınarak bağlanamaz.
- Makrolar başka bir modülden yalnızca `use modül.makro` ile alınır, `modül.makro!()` yazılamaz.

**Çalışma zamanı ve kütüphane**
- Async ağ/dosya yok; kapsamlı (scoped) iş parçacığı yok; zayıf referans yok.
- TLS/HTTPS, UDP, saat dilimi, akışlı dosya okuma, düzenli ifade yok.
- Panik yakalanamaz.

**Araçlar**
- Merkezî paket kaydı ve sürüm aralığı çözümü yok.
- `gdb/lldb` için özel gösterim (pretty-printer) yok: `List` ve `String` iç alanlarıyla görünür. Release derlemesinde DWARF üretilmez.
- Artımlı derleme yok; her derleme standart kütüphaneyi de yeniden denetler (~0,1–0,2 sn).
- Formatter uzun satırları bölmez. Dil sunucusunda "tüm kullanımları bul" ve "yeniden adlandır" yok; editörlerde elle denenmedi, protokol düzeyinde sınandı.

**Platform**
- Yalnızca Android/Termux aarch64 üzerinde denendi. Linux x86-64 ve aarch64 için CI tanımı hazır (`.github/workflows/ci.yml`) ama henüz çalıştırılmadı; Windows ve macOS desteklenmiyor.

## Sonraki adımlar (öneri)

1. CI'yi çalıştırıp Linux'ta çıkan sorunları gidermek
2. Paket kaydı
3. Const generic ve `where`
