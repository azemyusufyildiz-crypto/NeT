# Dil belirtimi (0.1)

## Sözcük yapısı

- Kaynak UTF-8'dir. Adlar Unicode harf ya da `_` ile başlar; tipler ve varyantlar büyük harfle başlamalıdır.
- Yorumlar: `//`, iç içe geçebilen `/* */`, belge için `///`.
- Metin: `"..."` (kaçışlar `\n \t \r \0 \e \\ \" \' \{ \} \u{...}`, gömme `{ifade}` ve `{ifade:biçim}`) ya da ham `` `...` ``.
- Anahtar kelimeler: `var const trait for in if else while loop when do return break continue use pub macro test async await unsafe extern move and or not as true false self Self dyn`. Bağlama bağlı: `type`, `is`, `from`, `Fn`, `FnOnce`.

### Yerleşim kuralı

Bloklar girintiyle belirlenir; süslü parantez ve noktalı virgül yoktur. Bir bloğun satırları aynı girintidedir.

- Bloktan **daha içeride** başlayan satır, önceki satırın devamıdır; gövde beklenen yerde yeni bir blok açar.
- `if`, `while`, `for` ve `when` başlığı satır sonunda biter. Sürdürmek için parantez kullanın ya da satırı bir operatörle bitirin.
- `(` ve `[` içinde satır sonları anlamsızdır. İçerideki kapanış ve `when` blokları yine girintiyle ayrışır.
- Tek deyimlik gövde aynı satıra yazılabilir: fonksiyonda `=`, denetim yapılarında `:`, `else`, `->` ve `=>` sonrasında doğrudan. Boş gövde `()` ile yazılır.
- Alt satırdaki `else`, aynı bloktaki en yakın `if`e aittir; tek satırlık gövdedeki bir `if`e bağlanmaz.

## Gramer (EBNF)

`GÖVDE(s)` = girintili blok ya da `s` ve aynı satırda tek deyim. `ALT{x}` = daha içeride, her satırda bir `x`.

```ebnf
dosya     = { öğe } ;
öğe       = fn | tip | takma ad | trait | uygulama | use | const | makro | test ;
fn        = { "@" AD } ["pub"] ["unsafe"] ["async"] ["extern" [METİN]] ad [generics]
            "(" [param { "," param }] ")" ["->" T ["from" AD { "," AD }]] [GÖVDE("=")] ;
param     = ["~" | "move" | "var"] "self" | ["var"] ad { "," ["var"] ad } ":" T ;
generics  = "[" AD [":" sınır { "+" sınır }] { "," ... } "]" ;
sınır     = T | ("Fn" | "FnOnce") "(" [T {"," T}] ")" ["->" T] ;
tip       = ["pub"] "type" AD [generics] ["(" alanlar {"," alanlar} ")"] [":" AD {"," AD}]
            ["=" varyant {"|" varyant}] [ALT{ alanlar | varyant | fn }] ;
takma ad  = ["pub"] "type" AD ["[" AD {"," AD} "]"] "=" T ;   (* tek ad da takma addır; `A(..)`, `A | B` ve blok varyanttır *)
alanlar   = ["pub"] ad { "," ["pub"] ad } ":" T ;
varyant   = AD ["(" (T | alanlar) {"," ...} ")"] ;
trait     = ["pub"] "trait" AD [generics] [":" T {"+" T}] [ALT{ fn | "type" AD [":" sınır {"+" sınır}] ["=" T] }] ;
            (* trait generics'inde `AD = T` varsayılanı yazılabilir; varsayılanlar yalnızca Self'i görür *)
uygulama  = ["unsafe"] [generics] T [":" T] [ALT{ fn | "type" AD "=" T }] ;   (* Tip: Trait *)
use       = ["pub"] "use" AD {"." AD} [".(" AD {"," AD} ")" | ".*" | "as" AD] ;
const     = ["pub"] "const" AD [":" T] "=" ifade ;
makro     = ["pub"] "macro" AD "(" [AD {"," AD} ["..."]] ")" GÖVDE("=") ;
test      = "test" METİN GÖVDE(":") ;

T         = ( yol ["[" targ {"," targ} "]"] | "Self" ["." AD] | ("&" | "~") "[" T "]" | ("&" | "~") T | "*" T | "(" [T {"," T}] ")"
            | "[" T ";" TAMSAYI "]" | "Fn" "(" ... ")" ["->" T] | "dyn" yol | "_" ) { "?" | "!" } ;
targ      = T | AD "=" T ;

deyim     = ad ":" ("for" | "while" | "loop") ...   (* adlı döngü: `break ad`, `continue ad` *)
          | desen ":=" ifade [DEĞİLSE] | "var" desen [":" T] "=" ifade [DEĞİLSE] | desen ":" T "=" ifade [DEĞİLSE] | ifade ;
            (* `x = ifade`: x tanımsızsa değiştirilebilir yeni bir yerel, değilse atama. `(a, b) = ...` için de geçerlidir.
               `x = ifade DEĞİLSE`: ifade `T?`/`T!` ise x içindeki değerdir, yoksa DEĞİLSE çalışır; her değere uyan desenlerde de böyledir. *)
DEĞİLSE   = "else" GÖVDE("") ;
ifade     = "if" başlık GÖVDE(":") ["else" (if | GÖVDE(""))] | "while" başlık GÖVDE(":")
          | "for" desen "in" ifade GÖVDE(":") | "loop" GÖVDE(":") | "do" GÖVDE(":") | "unsafe" GÖVDE(":")
          | "when" ifade (ALT{ dal } | ":" dal {"," dal}) | kapanış
          | "return" [ifade] | "break" [ifade | ad] | "continue" [ad] | operatörlü ifade
          | ifade "is" desen                       (* Bool; değişken bağlamak için `if desen := değer` *)
          | "[" ifade ":" ifade {"," ifade ":" ifade} "]" | "[:]"   (* Map *)
          | AD "(" ifade {"," ifade} ")"   (* alanlar sırayla *)
          | yol "(" [ad ":" [ifade] {"," ...}] [".." ifade] ")" ;   (* alanlı değer; `x:` = `x: x` *)
başlık    = [desen ":="] ifade ;
dal       = desen ["if" ifade] "->" GÖVDE("") ;
kapanış   = ["move"] (ad | "(" [desen [":" T] {"," ...}] ")" ["->" T]) "=>" GÖVDE("") ;
desen     = tekil { "|" tekil } ;   (* bütün seçenekler aynı değişkenleri aynı tiplerle bağlar *)
tekil     = "_" | ["var"] ad | sabit | sabit (".." | "..=") sabit | yol ["(" [desen | ".."] {"," (desen | "..")} ")"]
          | yol "(" ad ":" [desen] {"," ...} [".."] ")" | "(" desen {"," desen} ")" ;
```

`ad` küçük harfle, `AD` tiplerde ve varyantlarda büyük harfle başlar; ayrıştırma buna dayanır. Metot içinde `.x`, `self.x` demektir. `~x` değiştirilebilir ödünç alır, `^x` bitleri ters çevirir.

`T?` = `Option[T]`, `T!` = `Result[T, Error]`. `?`/`!` en içteki tipe değil, yazılan tipin tümüne uygulanır; `&T?` ise `&(T?)` demektir, isteğe bağlı referans `Option[&T]` yazılır.

## Tip çıkarımı

Fonksiyon imzaları açık yazılır, gövde içi birleştirme (unification) ile çıkarılır. Tamsayı sabitinin varsayılanı `Int`, gerektiğinde `Float`'tır. Beklenen tip biliniyorsa şu dönüşümler kendiliğinden yapılır:

1. `T` → `&T` (paylaşımlı ödünç)
2. `~T` → `&T`, `&Box[T]` → `&T` (deref)
3. `&T` ya da `&Box[T]` → `T`, `T` kopyalanabiliyorsa; `T` → `~T`, değiştirilebilir bir yer ise; `List[&T]` → `List[T]` ve `Option[&T]` → `T?`, `T` kopyalanabiliyorsa
4. `T` → `dyn Trait`, kapanış → `Fn(..)`
5. `List[T]`, `[T; N]`, `~[T]` ve bunlara referanslar → `&[T]`; `~List[T]`, `~[T; N]` → `~[T]`
6. `T` → `T?` (`Some`) ve `T` → `T!` (`Ok`), `T` kendisi `Result` ya da `Future` değilse; `()!` beklenirken değer atılır ve `Ok(())` olur
7. `StringView` → `String` (kopyalanır)
8. `Result[&T, E]` → `Result[T, E]`, `T` kopyalanabiliyorsa

Aritmetikte ve karşılaştırmada bir yan `Float`, öteki `Int` ise `Int` olan `Float`a çevrilir (2^53 üstünde yuvarlanabilir). Dar tamsayılar açık `as` ister.

`print` ve `eprint` birden çok değeri aralarına boşluk koyarak yazar. `m[k] = v`, `m` bir `Map` ise `m.insert(k, v)` demektir.

**Üst düzey kod.** Ana dosyada fonksiyon dışındaki deyimler sırayla `main`in gövdesi olur; `main` ayrıca tanımlanamaz. İçlerinde `?` geçiyorsa `main`, `()!` döndürür; `await` geçiyorsa `async` olur. Dönüş tipi yazılmamış ve içinde `?` geçen `main()` de `()!` döndürür. `f(x)` çağrıdır; ardından `=`, `->` ya da girintili gövde gelirse veya parametrelerinde tip varsa fonksiyon tanımıdır.

`l[a..b]` ve `l[a..=b]` dilim (`&[T]`), `~l[a..b]` değiştirilebilir dilim üretir. Uçlar atlanabilir: `l[a..]`, `l[..b]`, `l[..]`. `String` ve `StringView` için `s[a..b]`, bayt aralığını gösteren `StringView` verir. Aralık indeks yerinde doğrudan yazılmalıdır; bir değişkende tutulan `Range` ile dilim alınamaz.

## Sahiplik kuralları

1. `Copy` olmayan değer atama, argüman ve dönüşle taşınır. Taşınan yer sonra kullanılıyorsa ya da ödünç arkasındaysa ve tipi `Clone` ise taşıma yerine: hedef, parametresini yalnızca okuyan bir fonksiyonsa çağrı boyunca ödünç verilir (parametreyi desenle parçalamak da okumaktır; dışarı taşınan parça varsa yalnızca o kopyalanır); değilse `clone` çağrılır. `Clone`, `Drop` uygulamayan ve bütün alanları `Clone` olan tiplere kendiliğinden eklenir. Yerelin alanları ayrı ayrı taşınabilir; `Drop` uygulayan tipten alan taşınamaz.
2. `&` arkasındaki hiçbir yer değiştirilemez ya da `~` ödünç alınamaz; araya giren bir `~` alan bunu değiştirmez. Bir yer, canlı bir `~` varken başka yolla kullanılamaz; canlı bir `&` varken değiştirilemez. Ödünç son kullanımda biter (akışa duyarlı).
3. Değer yok edilirken ödünçte olamaz.
   2 ve 3, `&` ödünç için çiğneniyorsa ve ödünç alınan yer kopyalanabiliyorsa ödünç, yerin o anki bir kopyasından alınmış sayılır. `NET_KATI=1` bunu kapatır.
4. Metot alıcısının `~` ödüncü, argümanlar hesaplandıktan sonra başlar.
5. **Dönen referansın kaynağı:** `from` varsa orada sayılanlar; `self`/`~self` metodunda `self`; diğerlerinde tüm parametreler. `from Self`, `self`in yalnızca içindeki referanslardır.
6. Referans içeren tipin tek ve gizli bir yaşam süresi vardır.
7. `dyn Trait`, `Fn(..)` ve iş parçacığı kapanışları `Send` olmalıdır: referans içeremez, ham işaretçi içeremez (`unsafe Tip: Send` dışında).

Yok etme sırası: yereller ters tanım sırasıyla; tip alanları tanım sırasıyla; geçiciler deyim sonunda. `x := &geçici` geçiciyi blok sonuna uzatır.

## Trait kuralları

- Bir tip bir trait'i (parametreleri ne olursa olsun) en çok bir kez uygular.
- Paket dışı trait, paket dışı tipe uygulanamaz.
- İlişkili tip (`type Ad`) her uygulamada tam bir kez tanımlanır ve trait'te yazılı sınırları sağlar. `K.Ad`, `K`'nin sınırındaki trait'ten çözülür.
- `dyn` için ilişkili tiplerin tümü bağlanmalıdır: `dyn Trait[Ad = T]`.
- `dyn` için tüm metotlar `self`/`~self` almalı, generic olmamalı ve `Self` içermemelidir.

## Çalışma zamanı davranışı

| Durum | Hata ayıklama | `--release` |
|---|---|---|
| Tamsayı taşması, büyük kaydırma | panik | sarar |
| Sıfıra bölme, `MIN / -1` | panik | panik |
| Sınır dışı indeks | panik | panik |

Panik, iletiyi yazar ve süreci 101 koduyla bitirir; yığın geri sarılmaz, `Drop` çalışmaz.

## Hata kodları

`E00xx` sözcük/sözdizimi/makro, `E01xx` isim ve tanım, `E02xx` tip, `E03xx` desen, `E04xx` sahiplik ve ödünç (`E0401` taşınmış değer, `E0402` ödünçten taşıma, `E0403` çakışan ödünç, `E0404` kısa ömür, `E0405` yanlış kaynak, `E0406` kapanıştan kaçış), `U00xx` uyarı, `E9999` derleyici iç hatası.
