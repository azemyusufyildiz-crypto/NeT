# Teknik denetim ve uygulama planı

Tarih: 30 Aralık 2026. Taban: `cb17ac1` + gönderilmemiş bellek güvenliği ve `collect` düzeltmesi.
Aygıt: Android/Termux, aarch64, 10 çekirdek, clang 21, rustc 1.99.1.

Bu belgedeki "var" ifadeleri kod okunarak ya da program çalıştırılarak doğrulandı. Denetim sırasında kaynak koda dokunulmadı.

## 1. Özet

Hat uçtan uca çalışıyor ve kendini derliyor. Yeniden yazılması gereken bir parça yok. Denetimde çıkan, önce ele alınması gereken bulgular:

| # | Bulgu | Tür | Kanıt |
|---|---|---|---|
| B1 | Kapanış ya da fonksiyon, basit (`Copy`) bir yerelin referansını kaçırabiliyordu | bellek güvenliği | yerelde düzeltildi ve `saved_copies_do_not_escape_closures` testi eklendi; **GitHub'daki sürümde ve 0.2.0 paketinde duruyor** |
| B2 | `json.parse`, vekil çiftin ikinci yarısını denetlemiyor: `"\ud83d\n0041"` sessizce yanlış karakter oluyor | doğruluk | çalıştırıldı |
| B3 | Boş bir `Map` oluşturmak bile pahalı; bu yüzden çok nesneli 11 MB JSON 675 ms'de okunuyor (aynı metin: Python 159 ms, Node 124 ms) | başarım | 300 bin boş nesne 659 ms, 300 bin sayı 68 ms. Neden: her `Map.new()` rastgele tohum için `/dev/urandom` dosyasını açıyor (`y_entropy`) |
| B4 | Küçük işte `par_iter` sıralıdan yavaş: 100 elemanda 2,09 ms'ye karşı 0,09 ms | başarım | çalıştırıldı |
| B5 | CI GitHub'da hiç çalışmadı; Linux desteği doğrulanmadı | altyapı | `gh run list` boş; dosyalar `workflow` yetkisi bekliyor |

JSON karşılaştırması tek boyut ve birkaç koşudur; kesin ölçüm Aşama 5'te 11 turla yapılacak.

## 2. Özellik durum matrisi

Durum: **hazır**, **kısmi**, **yok**.

| Alan | Durum | Bugün ne var | Eksik |
|---|---|---|---|
| Lexer, parser, AST | hazır | elle yazılmış özyinelemeli iniş, hatadan toparlanma, 200 (ayarlanabilir) bozuk programla bulandırma testi | |
| Tip sistemi | hazır | generic, trait, ilişkili tip, `dyn`, dilim | const generic, `where`, tip takma adı |
| Sahiplik ve ödünç | hazır | MIR üzerinde bölge çıkarımı, çakışmayı kopyayla çözme, katı kipte 204 ret testi | biçimsel kanıt; `unsafe` std kodu güvenilen taban |
| IR ve LLVM | hazır | kendi MIR'i, metin LLVM IR, clang `-O2`; `noalias` var | `readonly`, `nonnull`, `dereferenceable` nitelikleri; artımlı derleme |
| Runtime | hazır | işletim sistemi çağrıları (Rust), sistem `malloc`u | özel ayırıcı, bellek sayacı |
| Kendi kendine derleme | hazır | iki derleyici bayt bayt aynı IR | araçlar yalnızca Rust sürümünde |
| Net Insight (`analyze`) | yok | temeli var: `check --kopyalar`, W-kopya uyarıları, U0006 | komut, JSON çıktısı, ayırma ve döngü çözümlemesi |
| Öngörülebilir bellek | yok | öznitelik sözdizimi var (`cold`, `track`) | ayırma yasağı, sabit kapasiteli kap |
| Bellek profili | yok | | sayaçlar, tepe değer, fonksiyon başına dağılım |
| CPU profili, alev grafiği | yok | DWARF (yalnızca debug) | hepsi |
| Paralellik | kısmi | `thread.scope`, `par_iter`, `par_sort`, kanal, `Mutex`, `Atomic`; veri yarışı derlemede engelleniyor; parçalar çekirdeklere dinamik dağıtılıyor | küçük işte sıralıya düşme, paralelleştirme önerisi |
| JSON | kısmi | ayrıştırma, yazma, `derive`, satır/sütunlu hata | B2, B3, akışlı okuma; `Int` 2^53 üstünde duyarlık yitiriyor |
| Paket yöneticisi | kısmi | `new add remove update`, yol ve git kaynağı, commit'e sabitleyen `net.lock`, betik çalıştırmaz | sürüm aralığı çözümü, ağaç gösterimi, kayıt |
| Dil sunucusu | kısmi | tanı, hover, tanıma git, tamamlama, belge sembolleri, biçimlendirme | kullanımlar, yeniden adlandırma, imza yardımı, çalışma alanı sembolleri, anlamsal renklendirme |
| VS Code eklentisi | kısmi | renklendirme, sunucu, dosya çalıştırma, ayar | snippet, derle/test komutları; gerçek VS Code'da denenmedi |
| Belgeler | hazır | 22 bölümlük kitapçık, üretilen API belgesi, örnekler testte çalışıyor, tarayıcıda deneme | bellek modeli, çapraz derleme ve sistem programlama bölümleri |
| Benchmark | kısmi | 16 iş, NeT ve Rust, 11 tur medyan | C, Java, Python, JS karşılaştırması; JSON, dosya, paralel işler; tek boyut |

Go ve Zig bu aygıtta kurulu değil; kurulmadan onlarla karşılaştırma yapılmayacak.

## 3. Hedef platformlar

Üretilen IR platformdan bağımsız. Aynı `.ll` dosyasından clang ile nesne üretildi; **nesne üretilmesi destek demek değildir**.

| Hedef | Nesne | Çalışan program | Engel |
|---|---|---|---|
| Android ARM64 | evet | **evet** | |
| WebAssembly | kendi arka ucu | **evet** (Node; ağ ve gerçek paralellik yok) | |
| Çıplak ARM64 (QEMU `virt`) | evet | **evet**, deneme | runtime yerine elle yazılmış 4 fonksiyon kullanıldı |
| Linux x86-64, ARM64 | evet | denenmedi | CI (B5) |
| Android x86-64 | evet | hayır | bu aygıtta hedefin Rust std'si ve clang kütüphaneleri yok |
| Windows, macOS | evet | hayır | runtime POSIX; SDK ve bağlayıcı yok |

`net build` içinde `--target` seçeneği yok.

## 4. VancOs incelemesi

Depo: C ve assembly ile yazılmış deneysel ARM64 çekirdeği; `clang --target=aarch64-unknown-none` ve `ld.lld` kullanıyor. NeT'in ürettiği IR bu araç zinciriyle doğrudan uyumlu.

Deneme: döngü, fonksiyon ve `extern "C"` çağrısı içeren bir NeT programı işletim sistemi olmadan QEMU ARM64'te açıldı ve UART'a beklenen `NeT 285` satırını yazdı.

Gerçek kullanım için eksikler:

- `net build --freestanding` benzeri bir kip: `main` yerine dışa açık fonksiyonlar, `y_init` çağrısının kalkması.
- NeT fonksiyonunu C'den çağrılır yapmak (dışa aktarma) ve C uyumlu yapı yerleşimi. Yalnızca basit sayı parametreleri denendi.
- Volatile okuma/yazma (MMIO için şart) ve satır içi assembly.
- Çekirdek `-mgeneral-regs-only` ile derleniyor; `Float` kullanan NeT kodu orada yasak olmalı.
- Ayırma yasağı ya da çekirdeğin `kheap`ine bağlanan `malloc`.

Bu yüzden "NeT, çekirdekte C/Rust yerine geçer" denemez. Gerçekçi ilk hedef, tek ve küçük bir VancOs modülüdür.

## 5. Yapılmayacaklar

- **Kendiliğinden paralelleştirme:** gözlenen davranışı değiştirebilir. `par_iter` zaten açık istekle çalışıyor; `parallel for` ikinci bir yol olurdu. Yalnızca öneri verilecek.
- **İş çalan zamanlayıcı:** parçalar bugün ortak sayaçtan dinamik dağıtılıyor. İç içe paralel işte yetersiz kaldığı ölçülürse yeniden bakılır.
- **LLVM'in yaptığı geçişler** (sabit katlama, ölü kod, ortak alt ifade): yinelenmeyecek.
- **Paket kaydı:** önce sürüm çözümü.

## 6. Bağımlılıklar ve sıra

Sıra değer/riske göredir. Her adım ayrı commit, iki derleyicide aynı değişiklik ve altı test takımıyla biter.

| Adım | İş | Aşama | Bağımlı olduğu | Risk |
|---|---|---|---|---|
| 1 | B1'i gönder, 0.2.1 çıkar | 2, 10 | | düşük |
| 2 | B2 ve B3: JSON doğruluğu, ucuz boş `Map` | 5 | | düşük |
| 3 | Benchmark'a JSON, dosya, ayırma, paralel iş; Java, Python, JS, C karşılaştırması; RAM sütunu | 10 | 2 | düşük |
| 4 | B4: küçük işte sıralı çalışma | 3 | 3 | düşük |
| 5 | `net analyze` ve `--json`: kopyalar, döngüde ayırma, `dyn` çağrısı | 1 | | orta |
| 6 | `net profile --memory`, sonra `--cpu` ve alev grafiği | 2, 4 | | orta |
| 7 | Dil sunucusu: kullanımlar, yeniden adlandırma, imza yardımı, anlamsal renk; `analyze` bulguları editörde | 7 | 5 | orta |
| 8 | Ayırma yapmayan fonksiyon özniteliği, ihlali derlemede yakalama | 2 | 5 | orta |
| 9 | `--target` ve `--freestanding`, volatile erişim | 6, 9 | 8 | yüksek |
| 10 | VancOs için küçük bir NeT modülü, QEMU testiyle | 9 | 9 | yüksek |
| 11 | Paketlerde sürüm aralığı, bağımlılık ağacı | 8 | | orta |
| 12 | Eksik belge bölümleri | 11 | ilgili adımlar | düşük |
