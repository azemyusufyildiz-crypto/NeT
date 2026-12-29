# 1. Dile giriş

Yalın, hızlı ve güvenli programlar yazmak için tasarlanmış, derlenen bir dildir. Kaynak dosyaları `.yal` uzantılıdır ve doğrudan makine koduna çevrilir.

Yalın'ın üç sözü vardır:

1. **Bellek güvenliği.** Çöp toplayıcı yoktur. Serbest bırakılmış belleğe erişmek ya da bir değeri iki yerden aynı anda değiştirmek gibi hatalar derleme sırasında yakalanır.
2. **Hız.** Generic'ler ve kapanışlar çalışma zamanında ek yük getirmez.
3. **Sadelik.** Aynı güvenliği, Rust'a göre daha az işaretle sunar.

## Rust bilenler için kısa karşılaştırma

| Rust | Yalın |
|---|---|
| `String` ve `&str` | tek tip: `String` (sabitler bellek ayırmaz) |
| `Vec<T>`, `HashMap<K, V>` | `List[T]`, `Map[K, V]` |
| `foo(&x)` | `foo(x)`; paylaşımlı ödünç kendiliğinden alınır |
| `foo(&mut x)` | `foo(&mut x)`; değiştirme her zaman görünür |
| `fn f<'a>(a: &'a T, b: &T) -> &'a T` | `fn f(a: &T, b: &T) -> &T from a` |
| `struct P<'a> { t: &'a str }` | `struct P { t: &String }` |
| `Box<dyn Trait>` | `dyn Trait` |
| `Arc<T>` ve `Rc<T>` | `Shared[T]` |
| `a::b::c` | `a.b.c` |
| `println!("{}", x)` | `print("{x}")` |
| `;` | gerekmez |

## Bu kitapçık nasıl okunur?

Bölümler sırayla ilerler ve her yeni kavram küçük bir örnekle anlatılır. **Buradaki tüm örnekler otomatik testten geçer.** Yani derlenir, çalıştırılır ve çıktıları karşılaştırılır.
