# Dil belirtimi (0.1)

## Sözcük yapısı

- Kaynak UTF-8'dir. Adlar Unicode harf ya da `_` ile başlar; tipler ve varyantlar büyük harfle başlamalıdır.
- Yorumlar: `//`, iç içe geçebilen `/* */`, belge için `///`.
- Metin: `"..."` (kaçışlar `\n \t \r \0 \e \\ \" \' \{ \} \u{...}`, gömme `{ifade}` ve `{ifade:biçim}`) ya da ham `` `...` ``.
- Anahtar kelimeler: `fn let var const struct enum trait impl for in if else while loop match return break continue use pub macro test async await unsafe extern move mut and or not as true false self Self dyn`. Bağlama bağlı: `with`, `from`, `type`, `Fn`, `FnOnce`.

### Satır sonu kuralı

Deyim satır sonunda ya da `;` ile biter. Şu durumlarda sürer: `(` ya da `[` içindeyken, satır ikili operatörle bitiyorsa, sonraki satır `.` ile başlıyorsa.

## Gramer (EBNF)

```ebnf
dosya     = { öğe } ;
öğe       = fn | tip | trait | impl | use | const | makro | test ;
fn        = { "@" AD } ["pub"] ["unsafe"] ["async"] ["extern" [METİN]] "fn" AD [generics]
            "(" [param { "," param }] ")" ["->" T ["from" AD { "," AD }]] [blok] ;
param     = ["&" ["mut"] | "var"] "self" | ["var"] AD ":" T ;
generics  = "[" AD [":" sınır { "+" sınır }] { "," ... } "]" ;
sınır     = T | ("Fn" | "FnOnce") "(" [T {"," T}] ")" ["->" T] ;
tip       = ["pub"] "struct" AD [generics] ["with" AD {"," AD}] ["{" {["pub"] AD ":" T} "}"]
          | ["pub"] "enum" AD [generics] ["with" ...] "{" { AD ["(" [AD ":"] T {"," ...} ")"] } "}" ;
trait     = ["pub"] "trait" AD [generics] [":" T {"+" T}] "{" {fn | "type" AD [":" sınır {"+" sınır}]} "}" ;
impl      = ["unsafe"] "impl" [generics] [T "for"] T "{" {fn | "type" AD "=" T} "}" ;
use       = ["pub"] "use" AD {"." AD} [".{" AD {"," AD} "}" | ".*" | "as" AD] ;
const     = ["pub"] "const" AD [":" T] "=" ifade ;
makro     = ["pub"] "macro" AD "(" [AD {"," AD} ["..."]] ")" "{" tokenlar "}" ;
test      = "test" METİN blok ;

T         = ( yol ["[" targ {"," targ} "]"] | "Self" ["." AD] | "&" ["mut"] "[" T "]" | "&" ["mut"] T | "*" T | "(" [T {"," T}] ")"
            | "[" T ";" TAMSAYI "]" | "Fn" "(" ... ")" ["->" T] | "dyn" yol | "_" ) { "?" | "!" } ;
targ      = T | AD "=" T ;

blok      = "{" { deyim } "}" ;
deyim     = ("let" | "var") desen [":" T] "=" ifade ["else" blok] | ifade ;
ifade     = if | while | for | loop | match | blok | "unsafe" blok | kapanış
          | "return" [ifade] | "break" [ifade] | "continue" | operatörlü ifade ;
kapanış   = ["move"] "|" [desen [":" T] {"," ...}] "|" ["->" T] ifade ;
desen     = tekil { "|" tekil } ;
tekil     = "_" | ["var"] AD | sabit | sabit (".." | "..=") sabit | yol ["(" desen {"," desen} ")"]
          | yol "{" AD [":" desen] {"," ...} [".."] "}" | "(" desen {"," desen} ")" ;
```

`T?` = `Option[T]`, `T!` = `Result[T, Error]`. `?`/`!` en içteki tipe değil, yazılan tipin tümüne uygulanır; `&T?` ise `&(T?)` demektir, isteğe bağlı referans `Option[&T]` yazılır.

## Tip çıkarımı

Fonksiyon imzaları açık yazılır, gövde içi birleştirme (unification) ile çıkarılır. Tamsayı sabitinin varsayılanı `Int`, gerektiğinde `Float`'tır. Beklenen tip biliniyorsa şu dönüşümler kendiliğinden yapılır:

1. `T` → `&T` (paylaşımlı ödünç)
2. `&mut T` → `&T`, `&Box[T]` → `&T` (deref)
3. `&T` → `T`, yalnızca `T: Copy` ise
4. `T` → `dyn Trait`, kapanış → `Fn(..)`
5. `List[T]`, `[T; N]`, `&mut [T]` ve bunlara referanslar → `&[T]`; `&mut List[T]`, `&mut [T; N]` → `&mut [T]`

`l[a..b]` ve `l[a..=b]` dilim (`&[T]`), `&mut l[a..b]` değiştirilebilir dilim üretir. `String` ve `StringView` için `s[a..b]`, bayt aralığını gösteren `StringView` verir. Aralık indeks yerinde doğrudan yazılmalıdır; bir değişkende tutulan `Range` ile dilim alınamaz.

## Sahiplik kuralları

1. `Copy` olmayan değer atama, argüman ve dönüşle taşınır. Yerelin alanları ayrı ayrı taşınabilir; `Drop` uygulayan tipten alan taşınamaz.
2. `&` arkasındaki hiçbir yer değiştirilemez ya da `&mut` ödünç alınamaz; araya giren bir `&mut` alan bunu değiştirmez. Bir yer, canlı bir `&mut` varken başka yolla kullanılamaz; canlı bir `&` varken değiştirilemez. Ödünç son kullanımda biter (akışa duyarlı).
3. Değer yok edilirken ödünçte olamaz.
4. Metot alıcısının `&mut` ödüncü, argümanlar hesaplandıktan sonra başlar.
5. **Dönen referansın kaynağı:** `from` varsa orada sayılanlar; `&self`/`&mut self` metodunda `self`; diğerlerinde tüm parametreler. `from Self`, `self`in yalnızca içindeki referanslardır.
6. Referans içeren struct'ın tek ve gizli bir yaşam süresi vardır.
7. `dyn Trait`, `Fn(..)` ve iş parçacığı kapanışları `Send` olmalıdır: referans içeremez, ham işaretçi içeremez (`unsafe impl Send` dışında).

Yok etme sırası: yereller ters tanım sırasıyla; struct alanları tanım sırasıyla; geçiciler deyim sonunda. `let x = &geçici` geçiciyi blok sonuna uzatır.

## Trait kuralları

- Bir tip bir trait'i (parametreleri ne olursa olsun) en çok bir kez uygular.
- Paket dışı trait, paket dışı tipe uygulanamaz.
- İlişkili tip (`type Ad`) her uygulamada tam bir kez tanımlanır ve trait'te yazılı sınırları sağlar. `K.Ad`, `K`'nin sınırındaki trait'ten çözülür.
- `dyn` için ilişkili tiplerin tümü bağlanmalıdır: `dyn Trait[Ad = T]`.
- `dyn` için tüm metotlar `&self`/`&mut self` almalı, generic olmamalı ve `Self` içermemelidir.

## Çalışma zamanı davranışı

| Durum | Hata ayıklama | `--release` |
|---|---|---|
| Tamsayı taşması, büyük kaydırma | panik | sarar |
| Sıfıra bölme, `MIN / -1` | panik | panik |
| Sınır dışı indeks | panik | panik |

Panik, iletiyi yazar ve süreci 101 koduyla bitirir; yığın geri sarılmaz, `Drop` çalışmaz.

## Hata kodları

`E00xx` sözcük/sözdizimi/makro, `E01xx` isim ve tanım, `E02xx` tip, `E03xx` desen, `E04xx` sahiplik ve ödünç (`E0401` taşınmış değer, `E0402` ödünçten taşıma, `E0403` çakışan ödünç, `E0404` kısa ömür, `E0405` yanlış kaynak, `E0406` kapanıştan kaçış), `U00xx` uyarı, `E9999` derleyici iç hatası.
