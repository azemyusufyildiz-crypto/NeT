# Tarayıcıda deneme sayfası

Derleyici WebAssembly olarak tarayıcıda çalışır, sunucu gerekmez.

```sh
rustup target add wasm32-unknown-unknown
./web/derle.sh                       # web/dist klasörünü üretir
node web/sina.js                     # örnekleri dener
python3 -m http.server -d web/dist   # http://localhost:8000
```

`web/dist` herhangi bir statik sunucuya (ör. GitHub Pages) konabilir. `rustup` yoksa ama Rust kaynağı kuruluysa (Termux: `pkg install rust-src`) `WEB_STD=1 ./web/derle.sh` standart kütüphaneyi de derler.

Yerelden farkları: iş parçacıkları açıldıkları anda sırayla çalışır, `sleep` beklemez, dosyalar bellektedir, ağ yoktur.

Komut satırından: `yalin build --wasm program.yal -o program.wasm && node web/dugum.js program.wasm`
