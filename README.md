# Yalın

Rust'ın bellek güvenliğini ve hızını daha az sözdizimiyle sunan, yerel koda derlenen bir programlama dili.

```yalin
use std.thread

struct Gorev with Show { ad: String, sure: Int }

fn en_uzun(l: &List[Gorev]) -> Option[&Gorev] {
    l.iter().fold(None, |iyi: Option[&Gorev], g| match iyi {
        Some(b) if b.sure >= g.sure => Some(b)
        _ => Some(g)
    })
}

fn main() {
    let gorevler = [Gorev { ad: "derle", sure: 12 }, Gorev { ad: "test", sure: 30 }]
    if let Some(g) = en_uzun(gorevler) { print("en uzun: {g.ad} ({g.sure} sn)") }

    let toplam = thread.spawn(move || gorevler.iter().map(|g| g.sure).sum())
    print("toplam {toplam.join()} sn")
}
```
```çıktı
en uzun: test (30 sn)
toplam 42 sn
```

İş parçacıkları çevredeki veriyi kopyalamadan ödünç alabilir; veri yarışı olan program derlenmez:

```yalin
use std.thread

fn main() {
    var l = [5, 3, 8, 1, 9, 2]
    thread.scope(|s| {
        let (a, b) = (&mut l[0..6]).split_at_mut(3)
        s.spawn(|| a.sort())
        s.spawn(|| b.sort())
    })
    print(l)
    print(l.par_iter().map(|x| x * x).sum())
}
```
```çıktı
[3, 5, 8, 1, 2, 9]
184
```

Çöp toplayıcı yok, yaşam süresi işareti (`'a`) yok, noktalı virgül yok. Sahiplik ve ödünç kuralları yine de derleme sırasında denetlenir.

## Neler var?

- Sahiplik ve ödünç denetimi, Türkçe hata iletileri
- Generics, trait'ler, ilişkili tipler, enum ve desen eşleme, dilimler
- İş parçacıkları, `par_iter`, `async`/`await` ve async ağ
- Biçimlendirici, dil sunucusu (LSP), test çalıştırıcı, paket yöneticisi
- `gdb`/`lldb` için hata ayıklama bilgisi, WebAssembly çıktısı ve tarayıcıda deneme sayfası

> Yalın deneyseldir. Şimdiye dek yalnızca Android/Termux (aarch64) üzerinde çalıştırıldı; üretimde kullanmayın. Ayrıntılar: [durum](docs/durum.md), [güvenlik notları](docs/guvenlik.md).

## Başlangıç

Gerekenler: Rust (derleyiciyi derlemek için) ve clang (kod üretimi için).

```sh
./install.sh                          # ya da: cargo build --release
yalin run examples/merhaba.yal
yalin new uygulama && cd uygulama && yalin run
```

## Belgeler

- **[Türkçe kitapçık](docs/kitapcik/README.md)**: 22 bölüm, tüm örnekleri testten geçer
- [Tarayıcıda deneme sayfası](web/README.md)
- [Dil belirtimi ve gramer](docs/dil-belirtimi.md)
- [Mimari ve teknik kararlar](docs/mimari.md)
- [Güvenlik notları](docs/guvenlik.md)
- **[Durum: ne hazır, ne eksik](docs/durum.md)**

## Depo yapısı

```text
crates/yalin/src/     derleyici ve araçlar (Rust, harici bağımlılık yok)
  lexer, parser, ast          kaynak -> AST
  resolve, derive             modüller, isimler, imzalar
  infer, check, exhaust       tip çıkarımı, denetim, desen eksiksizliği -> HIR
  lower, mir, borrowck        MIR, sahiplik ve ödünç denetimi
  codegen, dwarf, driver      LLVM IR, hata ayıklama bilgisi, bağlama
  wasm                        LLVM IR -> WebAssembly
  fmt, lsp, pkg, doc          biçimlendirici, dil sunucusu, paketler, belge
crates/yalin_rt/      çalışma zamanı (işletim sistemi katmanı)
crates/yalin_web/     derleyicinin tarayıcı sürümü
web/                  deneme sayfası
std/                  standart kütüphane (Yalın ile yazılmış)
examples/  tests/  bench/  docs/
```

## Test ve ölçüm

```sh
cargo test            # tüm testler
./bench/calistir.sh   # eşdeğer Rust programlarıyla karşılaştırma
```

## Lisans

[MIT](LICENSE)
