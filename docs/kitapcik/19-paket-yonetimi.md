# 19. Paket yönetimi

## Yeni paket

```sh
yalin new uygulama          # çalıştırılabilir (src/main.yal)
yalin new arac --lib        # kütüphane (src/lib.yal)
cd uygulama && yalin run
```

`yalin.toml`:

```toml
[package]
name = "uygulama"
version = "0.1.0"

[dependencies]
arac = { path = "../arac" }
hizli = { git = "https://ornek.com/hizli.git", rev = "v1.2" }

[link]
libs = ["z"]                # isteğe bağlı C kütüphaneleri
```

## Bağımlılıklar

```sh
yalin add arac --path ../arac
yalin add hizli --git https://ornek.com/hizli.git --rev v1.2
yalin remove arac
yalin update                # git bağımlılıklarını yenile
```

Kodda bağımlılığın adıyla ulaşılır: `use arac` ya da `use arac.Oge`. `use arac`, paketin `src/lib.yal` dosyasını getirir.

- Git bağımlılıklarının tam commit'i `yalin.lock` dosyasına yazılır. Böylece herkes aynı kodu derler. Bu dosyayı sürüm denetimine ekleyin.
- Aynı paket iki farklı kaynaktan istenirse hata verilir.
- Merkezî paket kaydı ve sürüm aralığı (`^1.2`) henüz yoktur.

## Testler

Test, kodun yanına yazılır:

```yalin
fn iki_kat(n: Int) -> Int { n * 2 }

test "iki kat" {
    assert_eq(iki_kat(4), 8)
    assert(iki_kat(0) == 0)
}
```

```sh
yalin test                  # tümü
yalin test iki              # adında "iki" geçenler
```

Her test ayrı süreçte çalışır, birinin paniklemesi diğerlerini etkilemez.
