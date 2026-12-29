# 2. Kurulum

## Gerekenler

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

`net lsp` standart bir dil sunucusudur: hataları gösterir, tip bilgisi verir, tanıma gider, tamamlar ve biçimlendirir. LSP destekleyen her editörde "komut: `net`, argüman: `lsp`" olarak tanıtılabilir. Neovim için:

```lua
vim.filetype.add({ extension = { nt = "net" } })
vim.lsp.config("net", { cmd = { "net", "lsp" }, filetypes = { "net" } })
vim.lsp.enable("net")
```
