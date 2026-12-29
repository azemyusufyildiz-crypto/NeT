# 2. Kurulum

## Gerekenler

- **Rust** (yalnızca Yalın derleyicisinin kendisini derlemek için)
- **clang** (makine kodu üretimi ve bağlama için)

Kurulumdan sonra Yalın programı yazmak için Rust gerekmez, yalnızca clang yeterlidir.

Termux'ta:

```sh
pkg install rust clang git
```

Debian ya da Ubuntu'da `clang`, `git` ve rustup ile Rust kurun.

## Derleme ve kurma

```sh
cd yalin
./install.sh            # $PREFIX varsa oraya, yoksa ~/.yalin içine kurar
yalin version
```

Kurmadan denemek için:

```sh
cargo build --release
./target/release/yalin run examples/merhaba.yal
```

> Bu sürüm yalnızca Android/Termux üzerinde (aarch64) denenmiştir. Tasarım Linux'a da uygundur ama orada henüz sınanmamıştır. Windows desteklenmez.

## Editör desteği

`yalin lsp` standart bir dil sunucusudur: hataları gösterir, tip bilgisi verir, tanıma gider, tamamlar ve biçimlendirir. LSP destekleyen her editörde "komut: `yalin`, argüman: `lsp`" olarak tanıtılabilir. Neovim için:

```lua
vim.filetype.add({ extension = { yal = "yalin" } })
vim.lsp.config("yalin", { cmd = { "yalin", "lsp" }, filetypes = { "yalin" } })
vim.lsp.enable("yalin")
```
