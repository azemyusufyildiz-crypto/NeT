# Mimari ve teknik kararlar

```text
.nt -> lexer -> token -> parser -> AST -> resolve -> check -> HIR
     -> exhaust -> lower -> MIR -> own -> borrowck -> codegen (monomorfizasyon) -> LLVM IR
     -> clang (en iyileştirme, makine kodu) + libnet_rt.a -> çalıştırılabilir dosya
```

| Aşama | Dosya | Not |
|---|---|---|
| Lexer | `lexer.rs` | satır sonu ve satır girintisi token üzerindedir |
| Parser | `parser.rs` | özyinelemeli iniş; blokları girintiden bulur, hatadan sonra deyim/öğe düzeyinde toparlanır |
| Semantic analyzer | `resolve.rs` | modül yükleme, imzalar, tutarlılık (coherence), sonsuz boyut |
| Type checker | `infer.rs`, `check.rs` | birleştirme, geciktirilmiş trait yükümlülükleri |
| Desen denetimi | `exhaust.rs` | Maranget'in "useful" algoritması |
| IR | `mir.rs`, `lower.rs` | CFG; `Drop` deyimleri açık |
| Sahiplik geçişi | `own.rs` | çakışan taşımaları ödünce ya da kopyaya çevirir |
| Borrow checker | `borrowck.rs` | aşağıya bakın |
| Code generator | `codegen.rs` | kendi bellek yerleşimimiz, metin LLVM IR |
| Hata ayıklama bilgisi | `dwarf.rs` | LLVM metadata; değişken kapsamları `StorageDead`den okunur |
| WebAssembly arka ucu | `wasm.rs` | Üretilen LLVM IR alt kümesini doğrudan wasm'a çevirir |
| Runtime | `net_rt` | işletim sistemi çağrıları, iş parçacığı, ağ |

## Kendi kendine derleme

`derleyici/`, yukarıdaki hattın NeT ile yazılmış karşılığıdır (`lexer`dan `codegen` ve `dwarf`a kadar) ve dosya adları Rust sürümüyle aynıdır. Kendini derler:

```text
net (Rust) -> aşama 1 -> aşama 2
```

```sh
net build --release derleyici/src/main.nt -o build/net1
build/net1 build --release derleyici/src/main.nt -o build/net2
```

`cargo test --release --test onyukleme` şunları denetler: Rust derleyicisi, aşama 1 ve aşama 2 derleyicinin kendi kaynağından **bayt bayt aynı** LLVM IR'yi üretir; `tests/pass` ve `examples` programlarının IR'si ile `tests/fail` hata iletileri iki derleyicide aynıdır. Bu yüzden Rust sürümünde yapılan bir değişiklik `derleyici/`ye de yansıtılmalıdır.

NeT sürümünün komutları `check`, `ir` ve `build`dir. Paket bağımlılıkları, `run`, `test`, formatter, dil sunucusu, belge üretici ve WebAssembly arka ucu yalnızca Rust sürümündedir. Çalışma zamanı (`net_rt`) ikisinde de Rust'tır, makine kodunu ikisinde de clang üretir. Standart kütüphane kaynağı ve `libnet_rt.a`, `NET_HOME` altından ya da çalışılan klasörden okunur.

## Ödünç denetleyicisi

1. **İç doğrulama:** hiçbir yolda başlatılmamış yer okunmamalı/yok edilmemeli (`E9999`; kullanıcı hatası değil, derleyici güvenlik ağı).
   Aynı aşamada `&` arkasındaki yerlere yazılmadığı da doğrulanır (`E0207`).
2. **Taşıma analizi:** alan yolları üzerinde ileri veri akışı. Kesin taşınmış yerlerin `Drop`u silinir, belirsizler için kod üretici bayrak kullanır.
3. **Bölge çıkarımı:** her referansa bir bölge değişkeni verilir. Atama ve çağrılar `a ⊇ b` kısıtı üretir, canlılık noktaları eklenir, sabit noktaya kadar yayılır.
4. **Çakışma:** canlı ödünçler ileri akışla izlenir, her erişim onlarla karşılaştırılır.
5. **Kapanışlar** ayrı denetlenir; dışarıdan istedikleri ilişkiler kuran fonksiyona kısıt olarak aktarılır. `Fn(&T)` parametreleri "her ömür için" sayılır (yer tutucu bölge).

## Kararlar

**Girintiyle blok.** Blok ayraçları ve girinti aynı bilgiyi iki kez taşır; yalnızca girinti kaldı. Lexer ayrı "girinti" tokenı üretmez: her token bulunduğu satırın girintisini taşır (`col`), parser içinde bulunduğu bloğunkini bilir (`indent`). Daha içerideki satır ya bloktur ya da ifadenin devamıdır; hangisi olduğuna gramer karar verir. Bu yüzden kapanışlar çağrı parantezinin içinde de çok satırlı olabilir. Bedeli: formatter girintiyi tahmin edemez, yalnızca düzeyleri eşitler ve sonucu yeniden ayrıştırıp doğrular.

**LLVM IR metni + clang.** Kendi kod üreticimiz en iyileştirmede yıllarca geride kalırdı. IR'yi metin olarak üretmek, derleyiciyi LLVM kütüphanesine bağlamaz. Bedeli: clang gerekir. Rust kaynağına çeviri hiçbir aşamada yoktur; NeT programı derlemek için rustc gerekmez.

**Standart kütüphane NeT ile.** Koleksiyonlar, metin, JSON ve yineleyiciler dilin kendisiyle yazıldı. Böylece hem generic kod programla birlikte en iyileştirilir hem de derleyici her derlemede ~3000 satır gerçek kodla sınanır. Çalışma zamanı Rust'tır ve yalnızca işletim sistemi işlerini yapar.

`std/prelude.nt` üretilen bir dosyadır: elle yazılan kısım `prelude.base.nt`, sayı tiplerinin tekrarlı uygulamaları `prelude.py` ile eklenir.

**Küçük parçalar için kendi ayırıcımız.** JSON okurken sürenin %78'i sistemin `malloc`/`free`sinde geçiyordu. `net_rt/src/ayir.rs`, 1024 bayta kadar istekleri iş parçacığına özel boş listelerden karşılar. Program `-Wl,--wrap=malloc,...` ile bağlanır: üretilen IR `malloc` çağırmayı sürdürür, böylece LLVM'in ayırma bilgisi, WebAssembly arka ucu ve AddressSanitizer derlemesi etkilenmez. Bedeli: küçük parçaların belleği işletim sistemine dönmez ve sistem ayırıcısının sertleştirme denetimleri (çift bırakmayı yakalama gibi) `unsafe` kodda kaybolur; bu tür hatalar için `NET_SANITIZE=1` kullanın.

**Tek metin tipi.** `String`/`&str` ayrımı yeni başlayanların en sık takıldığı yerdir. Sabitler `cap = 0` ile statik belleği gösterir ve ayırma yapmaz. Bedeli: `slice` kopyalar.

**Ödünç veren çağrı fonksiyonun bir eşine gider.** `f(x)` çağrısında `x` sonra da kullanılıyorsa ve `f` onu yalnızca okuyorsa çağrı, o parametreyi yok etmeyen bir eşe (`Lends`) yönlenir. Hangi parametrenin yalnızca okunduğu bütün fonksiyonlar üzerinde sabit noktayla bulunur. `own` denetleyiciden önce çalışır ve ondan bağımsızdır: ürettiği ödünç ve kopyalar yine `borrowck`tan geçer, bu yüzden buradaki bir yanlışlık çoğunlukla derleme hatasıdır.

**Çakışan ödünç anlık kopyaya çevrilir.** `check_or_snapshot` gövdeyi denetler; paylaşımlı bir ödünç çakışıyorsa `own::snapshot`, ödünç alınan yerin kopyasını fonksiyon boyunca yaşayan bir `Option` yereline koyar ve gövde **baştan denetlenir**. `tests/fail/odunc.nt` denetleyiciyi `NET_KATI=1` ile sınar; `tests/anlik.rs` aynı programları normal kipte derleyip AddressSanitizer ile çalıştırır.

**İletiler iki dilde.** İletiler kodda Türkçedir, yazdırılırken `std/en.txt` sözlüğündeki kalıplarla çevrilir (`dil.rs`). Yeni ileti eklerken sözlüğe satırını da ekleyin; `english_messages` testi eksik kalanı bulur. Çalışma zamanında yalnızca kütüphanenin kendi iletileri (başında `\x01` olanlar) çevrilir, programın yazdığı metne dokunulmaz.

**Kütüphane gövdeleri tembeldir.** Standart kütüphane fonksiyonları, kod üretici ilk istediğinde indirgenir ve denetlenir. `NET_STD=1` hepsini denetler.

**Eş fonksiyonlar birleşir.** Release derlemesinde gövdeleri eşdeğer olan fonksiyonlardan biri kalır (`merge_same`).

**Dilim bir kütüphane tipidir.** `&[T]` ve `~[T]`, prelude'daki `Slice[T]` ve `SliceMut[T]` tiplerinin yazımıdır (ilk elemana referans + uzunluk). İçlerinde gerçek bir referans olduğu için ödünç denetleyicisinde özel durum gerekmez. Derleyici yalnızca dönüşümleri, `l[a..b]` yazımını ve `~[T]`in yeniden ödünç alınmasını bilir.

**İlişkili tip gizli bir trait parametresidir.** Bir tip bir trait'i zaten en çok bir kez uygulayabildiği için trait parametreleri tipten belirlenir. `f[K: Kap](..) -> K.Oge`, içeride `f[K: Kap[$], $](..) -> $` olur; çıkarım, ödünç denetimi ve kod üretimi değişmedi. Bedeli: tip tanımında `K.Oge` kullanılamaz.

**Kapsamlı iş parçacığı bir bölge kısıtıdır.** `Scope` gizli bir bölge taşır; `s.spawn(f)` çağrısında `f`in bütün bölgeleri onu kapsamak zorundadır (`borrowck.rs`, `scoped_spawn`). Kapsam gövdesi bu bölgeyi evrensel görür, bu yüzden gövdedeki yereller ödünç verilemez. Yalnızca `thread.scope` çağrısında bölge serbest bırakılır; başka her `Fn(&Scope)` sınırında yer tutucudur. Panik süreci bitirdiği için yığın çözülürken kapsamdan kaçma sorunu yoktur.

**Metin görünümü `String` gibi yerleşir.** `StringView`in ilk üç alanı `String` ile aynıdır, `cap = -1` "ödünç" demektir. Bu sayede `&StringView` maliyetsizce `&String` olur ve bütün metin fonksiyonları tek sürüm kalır.

**Tarayıcı arka ucu LLVM kullanmaz.** `wasm.rs`, `codegen.rs`in yazdığı IR metnini okur ve yapısal wasm üretir. İşaretçiler 64 bit kaldığından yerleşim hesabı ortaktır. `codegen.rs`e yeni bir komut eklenirse `wasm.rs`e de eklenmelidir; `cargo test --test pass wasm` bunu yakalar.

**Görünür değiştirme, görünmez okuma.** `&` ödüncü kendiliğinden alınır, `~` yazılır. Okurken önemli olan soru "bu çağrı değerimi değiştirir mi?" sorusudur.

**`'a` yerine `from`.** İmzaların çoğu işaretsiz çalışır. Bedeli: iki parametrenin ömürlerini birbirine bağlamak (`v.push(r)` türü yardımcı fonksiyonlar) generic olmadan ifade edilemez.

**Tek `Fn`, tekil erişimle.** `Fn`/`FnMut` ayrımı kaldırıldı; kapanış çağırmak `~` erişim ister. `FnOnce` ayrı kaldı.

**Tek referans sayacı.** `Rc`/`Arc` yerine atomik `Shared`. `Send` kuralı sadeleşir, küçük bir atomik işlem bedeli ödenir.

**Panik = süreç sonu.** Yığın geri sarma yok; kod küçülür, "yarım kalmış durum" sorunu doğmaz. Bedeli: panik yakalanamaz. Testler bu yüzden ayrı süreçlerde çalışır.

**async = durum makinesi.** Her `async` fonksiyonun yerelleri heap'te bir çerçevede durur, `await` durumu kaydedip döner. Referans parametre yasağı, çerçevenin ömrünü basit tutar.

**Taşma:** hata ayıklamada panik, release'te sarma (Rust ile aynı denge).

**Biçimlendirici token tabanlıdır** ve çıktısını yeniden tarayıp aynı tokenları doğrulamadan dosyaya yazmaz.

## Başarım

`bench/calistir.sh 21`, telefonda (aarch64, Termux), Rust `-C opt-level=2` ile. Oranlar 21 turun medyanlarındandır; ısınma turu sayılmaz, her turda önce çalışan dil değişir. Süreler README'dedir.

| Yük | NeT / Rust |
|---|---:|
| n-body | 0,82 |
| matris çarpımı | 1,33 |
| asal eleme | 1,06 |
| harita (2 milyon güncelleme) | 0,83 |
| metin üretme + harita | 0,83 |
| 1 milyon tamsayı sıralama | 1,00 |

Farkların bir kısmı LLVM ayarlarından ve karma fonksiyonlarından gelir; tablo "NeT Rust'tan hızlıdır" demek değildir. Çoğu yükte süreler birbirine yakındır.

Sıralama kararlı bir hızlı sıralamadır: bölme adımında elemanlar birbirini beklemez, 32 elemandan kısa parçalar iki uçtan birleştirilir, bölmeler kötü giderse tümüyle birleştirmeye dönülür (en kötü durum n·log n). Tutarsız bir karşılaştırma sırayı bozar ama belleği bozmaz.

Bulunan ve giderilen bir darboğaz: indeks hatasının ileti hazırlığı, liste başlığının adresini sızdırıp vektörleştirmeyi engelliyordu. Soğuk bir fonksiyona alınınca matris çarpımı 163 ms'den 20 ms'ye indi.
