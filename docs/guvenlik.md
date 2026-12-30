# Güvenlik notları

## Güvence ve sınırları

`unsafe` içermeyen NeT kodunun şunları yapamaması amaçlanır: serbest bırakılmış ya da başlatılmamış belleğe erişim, çift bırakma, sınır dışı erişim, veri yarışı.

Bu güvence **biçimsel olarak kanıtlanmamıştır**. Dayandığı güvenilir parçalar: ödünç denetleyicisi, kod üretici, `std/` içindeki `unsafe` bloklar, çalışma zamanı ve LLVM. Kritik sistemlerde kullanmayın.

## Nasıl sınandı?

- `tests/fail/`: katı kipte (`NET_KATI=1`) reddedilmesi gereken 225 program (120 tanesi sahiplik; `swap` ile ömür kaçırma, trait/fonksiyon öğesi üzerinden sızdırma, kapanıştan kaçış gibi denetleyiciyi atlatma denemeleri dahil).
- `crates/net/tests/anlik.rs`: aynı sahiplik programları normal kipte derlenir; derleyicinin kopyayla çözüp kabul ettikleri (şu an 35) AddressSanitizer altında çalıştırılır.
- `tests/pass/` hata ayıklama, release ve **AddressSanitizer** altında çalışır.
- Ön yüz bulandırması: 2800 bozulmuş programda çökme yok (`NET_FUZZ`, `NET_SEED` ile sürdürülebilir).
- Bellek büyümesi: 10.000 yinelemelik karma yükte 24 KB (sızıntı yok).

- Kapsamlı iş parçacıkları için 26 ayrı kaçış denemesi yazıldı (`tests/fail/odunc.nt`, "kapsam:" başlıkları). ThreadSanitizer ile **sınanmadı**; Android'de çalışmıyor.

### Geliştirme sırasında bulunan önemli hatalar

**`& ~T` üzerinden yazma.** Tip denetleyicisi, `&self` arkasındaki `~` alanı değiştirilebilir sayıyordu. `unsafe` içermeyen bir program aynı listeye iki `~` alıp serbest bırakılmış bellek okuyabiliyordu. Tip denetimi düzeltildi. Ayrıca aynı kuralı MIR üzerinde bağımsız denetleyen ikinci bir geçiş (`verify_mut`) eklendi ve kaçış yolları `tests/fail/odunc.nt`'a yazıldı.

**Kapanıştan kaçan referans (0.2.0 ve öncesi).** Derleyici, çakışan bir ödüncü çözmek için sakladığı basit (`Copy`) değerin kopyasını fonksiyon sonunda ölmüş saymıyordu; kapanış ya da fonksiyon bu kopyaya referans döndürüp geçersiz bellek okutabiliyordu. 0.2.1'de düzeltildi (`saved_copies_do_not_escape_closures`).

**Erken dönüş.** `f(g()?)` gibi ifadelerde erken dönüş, henüz başlatılmamış geçiciyi yok ediyordu (geçersiz `free`). Düzeltildi, `tests/pass/erken.nt` eklendi ve aynı türden hataları derleme anında yakalayan MIR doğrulayıcısı yazıldı.

## Standart kütüphane ve araçlar

- `os.run` kabuk kullanmaz.
- `Map` tohumu her haritada rastgeledir; karma fonksiyonu kriptografik **değildir**.
- `json.parse` derinliği 256 ile sınırlar, `read_line` (ağ) satırı 1 MB ile.
- `random.Random` kriptografik değildir; `random.secure_int` işletim sistemi kaynağını kullanır.
- `Send`, "başka iş parçacığına taşınabilir" ile birlikte "ortak okunabilir" anlamına da gelir. `unsafe Tip: Send` yazan ikisini de garanti etmelidir.
- `net` şifresizdir. TLS yoktur; gizli veri göndermeyin.
- Küçük parçaları NeT'in kendi ayırıcısı verir ve bunlarda sertleştirme yoktur: `unsafe` koddaki çift bırakma çalışırken yakalanmaz. `NET_ALLOC=system` sistem ayırıcısına döner.
- Paket yöneticisi git'te yalnızca `https, http, ssh, git, file` taşıyıcılarına izin verir (`ext::` komut çalıştırma engelli), `-` ile başlayan adresleri reddeder, commit'i `net.lock` ile sabitler. Paketlerde derleme betiği yoktur; yine de bağımlılık kodu programınızın yetkileriyle çalışır.

## Bilinen riskler

- `--release` taşmada panik yerine sarar; boyut hesaplarında `checked_*` kullanın.
- Sonsuz özyineleme yığını taşırır ve süreç sinyalle ölür.
- Aynı kilidi iki kez almak ya da çapraz kilitlemek programı dondurur.
- `Shared` döngüsü bellek sızdırır.
