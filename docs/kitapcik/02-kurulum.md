# 2. Kurulum

## Hazır paket (Termux, aarch64)

Rust gerekmez, clang yeterlidir:

```sh
pkg install clang
curl -fsSL https://raw.githubusercontent.com/azemyusufyildiz-crypto/NeT/main/get.sh | sh
```

Betik paketi indirir, sha256 özetini doğrular ve `$PREFIX` içine kurar. Başka klasör için `NET_PREFIX`, belirli bir sürüm için `NET_VERSION=v0.2.0` verin.

## Kaynaktan derlemek için gerekenler

- **Rust** (yalnızca NeT derleyicisinin kendisini derlemek için)
- **clang** (makine kodu üretimi ve bağlama için)

Kurulumdan sonra NeT programı yazmak için Rust gerekmez, yalnızca clang yeterlidir.

Termux'ta:

```sh
pkg install rust clang git
```

Debian ya da Ubuntu'da `clang`, `git` ve rustup ile Rust kurun.

## Derleme ve kurma

```sh
cd net
./install.sh            # $PREFIX varsa oraya, yoksa ~/.net içine kurar
net version
```

Kurmadan denemek için:

```sh
cargo build --release
./target/release/net run examples/merhaba.nt
```

> Bu sürüm yalnızca Android/Termux üzerinde (aarch64) denenmiştir. Tasarım Linux'a da uygundur ama orada henüz sınanmamıştır. Windows desteklenmez.

## Editör desteği

**VS Code:** `editors/vscode` klasöründeki eklenti renklendirme, hata gösterme, tip bilgisi, tanıma gitme, tamamlama, biçimlendirme ve çalıştırma düğmesi ekler. Klasörün içindeki README kurulumunu anlatır; sürüm sayfasındaki hazır `.vsix` dosyası da kurulabilir: `code --install-extension net-lang-0.1.0.vsix`.

**Diğerleri:** `net lsp` standart bir dil sunucusudur: hataları gösterir, tip bilgisi verir, tanıma gider, tamamlar ve biçimlendirir. LSP destekleyen her editörde "komut: `net`, argüman: `lsp`" olarak tanıtılabilir. Neovim için:

```lua
vim.filetype.add({ extension = { nt = "net" } })
vim.lsp.config("net", { cmd = { "net", "lsp" }, filetypes = { "net" } })
vim.lsp.enable("net")
```
