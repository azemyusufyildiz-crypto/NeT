# 22. API referansı

Bu bölüm standart kütüphane kaynağından üretilmiştir (`docs/uret.sh`). `T?` = `Option[T]`, `Result[T, Error]` = `T!`.

## Prelude (her zaman görünür)

### trait `Show`

Metne dönüştürme. `print` ve metin içi `{x}` bunu kullanır.

- `show(self, out: ~String)`
- `debug(self, out: ~String)` — Koleksiyon içinde gösterim (metinler tırnaklı yazılır).
- `to_string(self) -> String` — Metin karşılığı; `"{x}"` ile aynı sonuç.

### trait `Eq`

- `eq(self, other: &Self) -> Bool`

### trait `Ord`

Sıralama: negatif küçük, sıfır eşit, pozitif büyük.

- `cmp(self, other: &Self) -> Int`

### trait `Clone`

- `clone(self) -> Self`

### trait `Hash`

- `hash(self) -> U64`

### trait `Default`

- `default() -> Self`

### trait `Drop`

Değer kapsamdan çıkarken çağrılır.

- `drop(~self)`

### trait `Add[R = Self]`

Aritmetik: `R` sağdaki tip, `Out` sonucun tipi. İkisi de yazılmazsa `Self` olur.

- `type Out = Self`
- `add(self, other: &R) -> Self.Out`

### trait `Sub[R = Self]`

- `type Out = Self`
- `sub(self, other: &R) -> Self.Out`

### trait `Mul[R = Self]`

- `type Out = Self`
- `mul(self, other: &R) -> Self.Out`

### trait `Div[R = Self]`

- `type Out = Self`
- `div(self, other: &R) -> Self.Out`

### trait `Rem[R = Self]`

- `type Out = Self`
- `rem(self, other: &R) -> Self.Out`

### trait `Neg`

- `neg(self) -> Self`

### trait `Deref[T]`

- `deref(self) -> &T`

### trait `DerefMut[T]`

- `deref_mut(~self) -> ~T`

### trait `Index[K, V]`

- `index(self, key: K) -> &V from self`

### trait `IndexMut[K, V]`

- `index_mut(~self, key: K) -> ~V from self`

### type `Option[T]`

Olmayabilecek bir değer. `T?` olarak yazılır.

Varyantlar: `None`, `Some(T)`

- `is_some(self) -> Bool`
- `is_none(self) -> Bool`
- `unwrap(move self) -> T` — İçteki değeri verir; None ise panikler.
- `expect(move self, message: &String) -> T`
- `unwrap_or(move self, other: T) -> T`
- `unwrap_or_else[F: FnOnce() -> T](move self, f: F) -> T`
- `map[U, F: FnOnce(T) -> U](move self, f: F) -> U?`
- `and_then[U, F: FnOnce(T) -> U?](move self, f: F) -> U?`
- `otherwise(move self, other: T?) -> T?`
- `filter[F: FnOnce(&T) -> Bool](move self, f: F) -> T?`
- `ok_or(move self, message: &String) -> Result[T, Error]` — None'ı verilen iletiyle hataya çevirir.
- `as_ref(self) -> &T?` — İçerideki değere ödünç erişim.
- `as_mut(~self) -> ~T?`
- `take(~self) -> T?` — Değeri alır, yerine None bırakır.
- `cloned(move self) -> T?`

Uyguladığı trait'ler: Clone, Default, Eq, Hash, Ord, Show, ToJson

### type `Result[T, E]`

Başarı ya da hata. `T!`, `Result[T, Error]` demektir.

Varyantlar: `Ok(T)`, `Err(E)`

- `is_ok(self) -> Bool`
- `is_err(self) -> Bool`
- `ok(move self) -> T?`
- `err(move self) -> E?`
- `unwrap_or(move self, other: T) -> T`
- `map[U, F: FnOnce(T) -> U](move self, f: F) -> Result[U, E]`
- `map_err[G, F: FnOnce(E) -> G](move self, f: F) -> Result[T, G]`
- `and_then[U, F: FnOnce(T) -> Result[U, E]](move self, f: F) -> Result[U, E]`
- `unwrap(move self) -> T` — İçteki değeri verir; hata ise iletisiyle panikler.
- `expect(move self, message: &String) -> T`
- `context(move self, message: &String) -> Result[T, Error]` — Hatanın önüne açıklama ekler.

Uyguladığı trait'ler: Clone, Eq, Show

### type `Error`

Genel amaçlı hata tipi: bir ileti taşır.

Alanlar: `message: String`

- `new(message: &String) -> Error`

Uyguladığı trait'ler: Clone, Eq, Show

### type `String`

UTF-8 metin. Sabitler bellek ayırmaz (cap = 0); ilk değişiklikte kopyalanır.

- `new() -> String`
- `with_capacity(n: Int) -> String`
- `len(self) -> Int` — Bayt cinsinden uzunluk. Karakter sayısı için `char_count`.
- `is_empty(self) -> Bool`
- `char_count(self) -> Int`
- `push(~self, other: &String)` — Sonuna metin ekler.
- `push_char(~self, c: Char)`
- `clear(~self)`
- `as_ptr(self) -> *Byte` — Ham baytların adresi (FFI için); metin yaşadığı sürece geçerlidir.
- `byte_at(self, i: Int) -> Byte?` — Bayt; sınır dışındaysa None.
- `bytes(self) -> List[Byte]`
- `from_bytes(b: &List[Byte]) -> Result[String, Error]` — Baytlardan metin; geçerli UTF-8 değilse hata.
- `slice(self, start: Int, end: Int) -> String` — [start, end) bayt aralığının kopyası.
- `as_view(self) -> StringView` — Tümünün kopyasız görünümü.
- `chars_from(self, start: Int) -> Chars` — `start` bayt konumundan başlayan karakterler.
- `chars(self) -> Chars`
- `iter(self) -> Chars`
- `find(self, p: &String) -> Int?` — İlk geçtiği yerin bayt konumu.
- `find_from(self, p: &String, start: Int) -> Int?`
- `contains(self, p: &String) -> Bool`
- `starts_with(self, p: &String) -> Bool`
- `ends_with(self, p: &String) -> Bool`
- `replace(self, from: &String, to: &String) -> String`
- `split(self, sep: &String) -> List[String]` — Ayraçla böler. Boş ayraç karakterlere böler.
- `split_once(self, sep: &String) -> (String, String)?` — İlk ayraçtan ikiye böler.
- `lines(self) -> List[String]`
- `words(self) -> List[String]` — Boşluklarla ayrılmış sözcükler.
- `trim(self) -> String`
- `trim_start(self) -> String`
- `trim_end(self) -> String`
- `trim_view(self) -> StringView`
- `split_views(self, sep: &String) -> SplitViews`
- `line_views(self) -> LineViews`
- `word_views(self) -> WordViews`
- `to_upper(self) -> String`
- `to_lower(self) -> String`
- `repeat(self, n: Int) -> String`
- `reversed(self) -> String`
- `to_int(self) -> Int?` — Onluk tamsayı; geçersizse ya da taşarsa None.
- `to_float(self) -> Float?`

Uyguladığı trait'ler: Add, Clone, Default, Drop, Eq, Hash, Ord, Show, ToJson

### type `StringView`

Bir metnin kopyasız parçası: `s[a..b]`, `s.trim_view()`. `&String` beklenen her yerde kullanılabilir; saklamak için `to_string()`. İlk üç alanın yerleşimi `String` ile aynı olmalıdır.

- `to_string(move self) -> String` — Sahipli kopya.
- `as_view(move self) -> StringView`
- `trim_view(move self) -> StringView`
- `split_views(move self, sep: &String) -> SplitViews from self` — Ayraçla böler. Boş ayraç karakterlere böler.
- `line_views(move self) -> LineViews`
- `word_views(move self) -> WordViews` — Boşluklarla ayrılmış sözcükler.

Uyguladığı trait'ler: Deref, Eq, Hash, Ord, Show

### type `SplitViews`

Uyguladığı trait'ler: Iterator

### type `LineViews`

Uyguladığı trait'ler: Iterator

### type `WordViews`

Uyguladığı trait'ler: Iterator

### type `Chars`

Metnin karakterleri üzerinde yineleyici.

- `position(self) -> Int`

Uyguladığı trait'ler: Iterator

### type `List[T]`

Heap'te büyüyebilen dizi.

- `new() -> List[T]`
- `with_capacity(n: Int) -> List[T]`
- `len(self) -> Int`
- `is_empty(self) -> Bool`
- `capacity(self) -> Int`
- `reserve(~self, extra: Int)`
- `push(~self, value: T)`
- `pop(~self) -> T?` — Son elemanı çıkarır.
- `get(self, i: Int) -> &T?`
- `get_mut(~self, i: Int) -> ~T?`
- `first(self) -> &T?`
- `last(self) -> &T?`
- `insert(~self, i: Int, value: T)`
- `remove(~self, i: Int) -> T`
- `swap_remove(~self, i: Int) -> T` — Son elemanı araya koyarak O(1) siler; sıra bozulur.
- `swap(~self, i: Int, j: Int)`
- `truncate(~self, n: Int)`
- `clear(~self)`
- `reverse(~self)`
- `append(~self, other: List[T])` — Diğer listenin elemanlarını sona taşır.
- `retain[F: Fn(&T) -> Bool](~self, f: F)` — Koşulu sağlamayanları siler.
- `iter(self) -> ListIter[T]`
- `iter_mut(~self) -> ListIterMut[T]`
- `into_iter(move self) -> ListInto[T]` — Listeyi tüketir, elemanları sahipliğiyle verir.
- `as_slice(self) -> &[T]` — Tüm liste üzerinde dilim. `&[T]` beklenen yerde kendiliğinden alınır.
- `as_slice_mut(~self) -> ~[T]`
- `sort_by[F: Fn(&T, &T) -> Int](~self, f: F)` — Kararlı sıralama (birleştirmeli); `f` negatifse a önce gelir.
- `sort_by_key[K: Ord, F: Fn(&T) -> K](~self, f: F)` — Verilen anahtara göre küçükten büyüğe sıralar.
- `sort(~self)`
- `binary_search(self, x: &T) -> Int?` — Sıralı listede arama.
- `contains(self, x: &T) -> Bool`
- `index_of(self, x: &T) -> Int?`
- `filled(value: T, n: Int) -> List[T]` — Aynı değerden n tane.
- `repeat(self, n: Int) -> List[T]` — Listenin art arda n kopyası; n ≤ 0 ise boş liste.
- `slice(self, start: Int, end: Int) -> List[T]` — [start, end) aralığının kopyası.
- `join(self, sep: &String) -> String` — Elemanları araya `sep` koyarak birleştirir.
- `par_iter(self) -> ParSlice[T]`
- `par_each_mut[F: Fn(~T) -> () + Copy + SendRef](~self, f: F)`
- `par_sort_by[F: Fn(&T, &T) -> Int + Copy + SendRef](~self, f: F)`
- `par_sort(~self)`

Uyguladığı trait'ler: Clone, Default, Drop, Eq, Hash, Index, IndexMut, Ord, Show, ToJson

### type `ListIter[T]`

- `rev(move self) -> ListRev[T]` — Sondan başa yineler.

Uyguladığı trait'ler: Iterator

### type `ListRev[T]`

Uyguladığı trait'ler: Iterator

### type `ListIterMut[T]`

Uyguladığı trait'ler: Iterator

### type `ListInto[T]`

Uyguladığı trait'ler: Drop, Iterator

### type `Slice[T]`

Ardışık elemanlara ödünç bakış: `&[T]`. Kopyalamaz; `l[a..b]` ile alınır.

- `len(move self) -> Int`
- `is_empty(move self) -> Bool`
- `view(move self, start: Int, end: Int) -> &[T]` — [start, end) aralığı; `s[start..end]` ile aynıdır.
- `get(move self, i: Int) -> &T?`
- `first(move self) -> &T?`
- `last(move self) -> &T?`
- `iter(move self) -> SliceIter[T]`
- `split_at(move self, i: Int) -> (&[T], &[T])` — İkiye böler: [0, i) ve [i, len).
- `chunks(move self, n: Int) -> SliceChunks[T]` — Art arda n'lik parçalar; sonuncusu kısa olabilir.
- `windows(move self, n: Int) -> SliceWindows[T]` — Birer kayan n'lik pencereler.
- `to_list(move self) -> List[T]` — Elemanları kopyalayarak sahipli liste kurar.
- `contains(move self, x: &T) -> Bool`
- `index_of(move self, x: &T) -> Int?`
- `starts_with(move self, p: &[T]) -> Bool`
- `binary_search(move self, x: &T) -> Int?` — Sıralı dilimde arama.
- `join(move self, sep: &String) -> String`
- `par_iter(move self) -> ParSlice[T]`

Uyguladığı trait'ler: Clone, Eq, Show

### type `SliceMut[T]`

Değiştirilebilir bakış: `~[T]`. `~l[a..b]` ile alınır.

- `as_slice(self) -> &[T]` — Salt okunur bakış; `&[T]` beklenen yerde kendiliğinden alınır.
- `freeze(move self) -> &[T]` — Değiştirme hakkını bırakıp salt okunur dilime çevirir.
- `view_mut(move self, start: Int, end: Int) -> ~[T]`
- `get_mut(move self, i: Int) -> ~T?`
- `iter_mut(move self) -> SliceIterMut[T]`
- `split_at_mut(move self, i: Int) -> (~[T], ~[T])` — Örtüşmeyen iki parça: [0, i) ve [i, len).
- `swap(move self, i: Int, j: Int)`
- `reverse(move self)`
- `sort_by[F: Fn(&T, &T) -> Int](move self, f: F)` — Kararlı sıralama (birleştirmeli); `f` negatifse a önce gelir.
- `sort_by_key[K: Ord, F: Fn(&T) -> K](move self, f: F)` — Verilen anahtara göre küçükten büyüğe sıralar.
- `sort(move self)`
- `fill(move self, value: &T)`
- `par_each_mut[F: Fn(~T) -> () + Copy + SendRef](move self, f: F)` — Her elemanı paralel olarak yerinde değiştirir.
- `par_sort_by[F: Fn(&T, &T) -> Int + Copy + SendRef](move self, f: F)` — Kararlı paralel sıralama.
- `par_sort(move self)`

Uyguladığı trait'ler: Show

### type `SliceIter[T]`

- `rev(move self) -> SliceRev[T]` — Sondan başa yineler.

Uyguladığı trait'ler: Iterator

### type `SliceRev[T]`

Uyguladığı trait'ler: Iterator

### type `SliceIterMut[T]`

Uyguladığı trait'ler: Iterator

### type `SliceChunks[T]`

Uyguladığı trait'ler: Iterator

### type `SliceWindows[T]`

Uyguladığı trait'ler: Iterator

### trait `Iterator[T]`

- `next(~self) -> T?` — Sıradaki eleman; bitince None.
- `size_hint(self) -> Int` — Kaç eleman beklendiği; bilinmiyorsa 0. Yalnızca yer ayırmak için kullanılır, yanlış olması sonucu bozmaz.
- `map[U, F: Fn(T) -> U](move self, f: F) -> Mapped[Self, F]`
- `filter[F: Fn(&T) -> Bool](move self, f: F) -> Filtered[Self, F]`
- `flat_map[U, J: Iterator[U], F: Fn(T) -> J](move self, f: F) -> FlatMapped[Self, J, F]` — Her elemanı yineleyiciye çevirip art arda ekler.
- `enumerate(move self) -> Enumerated[Self]`
- `zip[U, J: Iterator[U]](move self, other: J) -> Zipped[Self, J]`
- `chain[J: Iterator[T]](move self, other: J) -> Chained[Self, J]`
- `take(move self, n: Int) -> Taken[Self]`
- `skip(move self, n: Int) -> Skipped[Self]`
- `take_while[F: Fn(&T) -> Bool](move self, f: F) -> TakenWhile[Self, F]`
- `step_by(move self, n: Int) -> Stepped[Self]`
- `fold[A, F: Fn(A, T) -> A](move self, init: A, f: F) -> A`
- `for_each[F: Fn(T) -> ()](move self, f: F)`
- `count(move self) -> Int`
- `any[F: Fn(T) -> Bool](move self, f: F) -> Bool`
- `all[F: Fn(T) -> Bool](move self, f: F) -> Bool`
- `find[F: Fn(&T) -> Bool](move self, f: F) -> T?`
- `position[F: Fn(T) -> Bool](move self, f: F) -> Int?`
- `last(move self) -> T?`
- `collect(move self) -> List[T]` — Tüm elemanları listeye toplar.

### type `Mapped[I, F]`

Uyguladığı trait'ler: Iterator

### type `Filtered[I, F]`

Uyguladığı trait'ler: Iterator

### type `FlatMapped[I, J, F]`

Uyguladığı trait'ler: Iterator

### type `Enumerated[I]`

Uyguladığı trait'ler: Iterator

### type `Zipped[I, J]`

Uyguladığı trait'ler: Iterator

### type `Chained[I, J]`

Uyguladığı trait'ler: Iterator

### type `Taken[I]`

Uyguladığı trait'ler: Iterator

### type `Skipped[I]`

Uyguladığı trait'ler: Iterator

### type `TakenWhile[I, F]`

Uyguladığı trait'ler: Iterator

### type `Stepped[I]`

Uyguladığı trait'ler: Iterator

### trait `Summable[N]`

`sum` için: elemanın toplam tipine nasıl eklendiği.

- `zero() -> N`
- `add_to(move self, acc: N) -> N`

### trait `SumIter[N]`

- `sum(move self) -> N`

### trait `OrdIter[T]`

- `min(move self) -> T?`
- `max(move self) -> T?`
- `sorted(move self) -> List[T]`

### trait `ShowIter`

- `join(move self, sep: &String) -> String`
- `collect_string(move self) -> String` — Ayraçsız birleştirme.

### trait `SetIter[T]`

- `to_set(move self) -> Set[T]`

### trait `MapIter[K, V]`

- `to_map(move self) -> Map[K, V]`

### type `Range`

`a..b`: b hariç.

Alanlar: `start: Int`, `end: Int`

- `contains(self, x: Int) -> Bool`
- `rev(move self) -> RangeRev`
- `par_iter(move self) -> ParRange`

Uyguladığı trait'ler: Clone, Eq, Iterator

### type `RangeInclusive`

`a..=b`: b dahil.

Alanlar: `start: Int`, `end: Int`

- `contains(self, x: Int) -> Bool`
- `rev(move self) -> RangeRev`
- `par_iter(move self) -> ParRange`

Uyguladığı trait'ler: Clone, Iterator

### type `RangeRev`

Uyguladığı trait'ler: Iterator

### type `Map[K, V]`

Karma tablo. Yineleme sırası eklenme sırasıdır (silme sırayı bozabilir).

- `new() -> Map[K, V]` — Tohum rastgeledir: dışarıdan gelen anahtarlarla bilerek çakışma üretmek zorlaşır.
- `len(self) -> Int`
- `is_empty(self) -> Bool`
- `iter(self) -> MapIterator[K, V]`
- `iter_mut(~self) -> MapIterMut[K, V]`
- `into_iter(move self) -> MapInto[K, V]`
- `keys(self) -> MapKeys[K, V]`
- `values(self) -> MapValues[K, V]`
- `clear(~self)`
- `insert(~self, key: K, value: V) -> V?` — Ekler ya da günceller; önceki değeri döndürür.
- `get(self, key: &K) -> &V? from self`
- `get_mut(~self, key: &K) -> ~V? from self`
- `contains(self, key: &K) -> Bool`
- `remove(~self, key: &K) -> V?`
- `get_or_insert[F: FnOnce() -> V](~self, key: K, f: F) -> ~V from self` — Anahtar yoksa `f()` ekler; değere değiştirilebilir erişim verir.

Uyguladığı trait'ler: Clone, Default, Eq, Index, IndexMut, Show, ToJson

### type `MapIterator[K, V]`

Uyguladığı trait'ler: Iterator

### type `MapIterMut[K, V]`

Uyguladığı trait'ler: Iterator

### type `MapInto[K, V]`

Uyguladığı trait'ler: Iterator

### type `MapKeys[K, V]`

Uyguladığı trait'ler: Iterator

### type `MapValues[K, V]`

Uyguladığı trait'ler: Iterator

### type `Set[T]`

Yinelenmeyen değerler kümesi.

- `new() -> Set[T]`
- `len(self) -> Int`
- `is_empty(self) -> Bool`
- `iter(self) -> MapKeys[T, ()]`
- `insert(~self, x: T) -> Bool` — Yeni eklendiyse true.
- `contains(self, x: &T) -> Bool`
- `remove(~self, x: &T) -> Bool`
- `union(self, other: &Set[T]) -> Set[T]`
- `intersection(self, other: &Set[T]) -> Set[T]`
- `difference(self, other: &Set[T]) -> Set[T]`

Uyguladığı trait'ler: Clone, Default, Eq, Show

### type `Box[T]`

Heap'te tek sahipli değer. Özyinelemeli tipler için gereklidir.

- `new(value: T) -> Box[T]`
- `leak(move self) -> *T` — Sahipliği bırakır; bellek artık `free` ile elle yönetilir.
- `into_inner(move self) -> T` — Değeri kutudan çıkarır.

Uyguladığı trait'ler: Clone, Deref, DerefMut, Drop, Eq, Hash, Ord, Show

### type `Shared[T]`

Atomik sayaçlı ortak sahiplik. İçerik yalnızca okunur; değişim için `Shared[Mutex[T]]`.

- `new(value: T) -> Shared[T]`
- `count(self) -> Int` — Kaç sahibi var?

Uyguladığı trait'ler: Clone, Deref, Drop, Eq, Show

### type `Future[T]`

`async fn` çağrısının sonucu; `await` ya da `task.run` ile çalışır. Çerçevesi her türden yerel tutabildiği için başka iş parçacığına geçemez.

Uyguladığı trait'ler: Drop

### tip `Int`

Diğer tamsayı tipleri (I8, I16, I32, Byte, U16, U32, U64) aynı metotlara sahiptir; `abs` ve `sign` yalnızca işaretlilerde vardır.

- `min_value() -> Int`
- `max_value() -> Int`
- `abs(move self) -> Int` — Mutlak değer.
- `sign(move self) -> Int` — İşaret: -1, 0 ya da 1.
- `min(move self, other: Int) -> Int`
- `max(move self, other: Int) -> Int`
- `clamp(move self, low: Int, high: Int) -> Int`
- `pow(move self, exp: Int) -> Int` — Tamsayı üs alma; taşarsa panikler (release'te sarar).
- `checked_add(move self, other: Int) -> Int?` — Taşma olursa None döner.
- `checked_sub(move self, other: Int) -> Int?`
- `checked_mul(move self, other: Int) -> Int?`
- `wrapping_add(move self, other: Int) -> Int`
- `wrapping_sub(move self, other: Int) -> Int`
- `wrapping_mul(move self, other: Int) -> Int`
- `to_string(move self) -> String`

Uyguladığı trait'ler: Add, Clone, Default, Div, Eq, Hash, Mul, Neg, Ord, Rem, Show, Sub, Summable, ToJson

### tip `Float`

- `abs(move self) -> Float`
- `min(move self, other: Float) -> Float`
- `max(move self, other: Float) -> Float`
- `clamp(move self, low: Float, high: Float) -> Float`
- `sqrt(move self) -> Float`
- `pow(move self, exp: Float) -> Float`
- `floor(move self) -> Float`
- `ceil(move self) -> Float`
- `round(move self) -> Float`
- `trunc(move self) -> Float`
- `is_nan(move self) -> Bool`
- `is_finite(move self) -> Bool`
- `to_fixed(move self, digits: Int) -> String` — Belirli ondalık basamakla metin.

Uyguladığı trait'ler: Add, Clone, Default, Div, Eq, Mul, Neg, Ord, Show, Sub, Summable, ToJson

### tip `Char`

- `from(code: Int) -> Char?` — Unicode kod noktasından karakter; geçersizse None.
- `is_letter(move self) -> Bool`
- `is_number(move self) -> Bool`
- `is_space(move self) -> Bool`
- `is_upper(move self) -> Bool`
- `is_lower(move self) -> Bool`
- `to_upper(move self) -> Char`
- `to_lower(move self) -> Char`
- `digit(move self) -> Int?` — '0'-'9' için 0-9.
- `byte_len(move self) -> Int` — UTF-8'de kaç bayt tuttuğu.

Uyguladığı trait'ler: Clone, Eq, Hash, Ord, Show

### Fonksiyonlar

- `panic(message: &String) -> Never` — Kurtarılamaz hata: iletiyi yazar ve programı 101 koduyla bitirir.
- `todo() -> Never` — Henüz yazılmamış kod için yer tutucu.
- `assert(condition: Bool)`
- `assert_eq[T: Eq + Show](left: &T, right: &T)`
- `print[T: Show](value: &T)` — Değeri ve satır sonunu standart çıktıya yazar.
- `write[T: Show](value: &T)` — Satır sonu eklemeden yazar.
- `eprint[T: Show](value: &T)` — Standart hataya yazar.
- `flush()`
- `read_line() -> String?` — Standart girdiden bir satır okur; girdi bittiyse None.
- `input(prompt: &String) -> String` — Soruyu yazar, yanıtı okur.
- `to_string[T: Show](value: &T) -> String`
- `drop[T](value: T)` — Değeri hemen yok eder.
- `min[T: Ord](a: T, b: T) -> T`
- `max[T: Ord](a: T, b: T) -> T`
- `swap[T](a: ~T, b: ~T)`
- `replace[T](place: ~T, value: T) -> T` — Yerine yeni değer koyar, eskisini döndürür.
- `local_text(m: String) -> String` — Kütüphane iletisini kullanıcının diline çevirir (NET_LANG ya da sistem dili).
- `option_copied[T: Clone](o: &T?) -> T?` — Ödünç içeriğin kopyası; derleyici `Option[&T]` yerine `T?` beklenince kendisi çağırır.
- `result_copied[T: Clone, E](r: Result[&T, E]) -> Result[T, E]`
- `fail[T](message: &String) -> Result[T, Error]` — `Err(Error.new(..))` kısaltması.
- `view_copied(s: StringView) -> String` — Derleyici, `String` beklenen yerde metin parçası bulunca kendisi çağırır.
- `unsafe merge_halves[T, F: Fn(&T, &T) -> Int](v: *T, t: *T, m: Int, n: Int, f: ~F)`

## Modül `std.mem`

### Fonksiyonlar

- `take[T: Default](place: ~T) -> T` — Bellek araçları. Ham işaretçi işlemleri `unsafe` ister.
- `leak[T](value: T)` — Değeri yok etmeden unutur (belleği sızabilir; güvenlidir).
- `size[T](value: &T) -> Int` — Değerin bellekte kapladığı bayt.
- `unsafe allocate(n: Int) -> *Byte` — n baytlık ham bellek ayırır.
- `unsafe release(p: *Byte)`

## Modül `std.fs`

### type `Reader`

Parça parça okunan dosya; büyük dosyayı belleğe almadan işler. Kapsamdan çıkınca kapanır.

- `open(path: &String) -> Result[Reader, Error]`
- `read_line(~self) -> Result[String?, Error]` — Satır sonu hariç bir satır; dosya bittiyse None.
- `read_bytes(~self, n: Int) -> Result[List[Byte], Error]` — En çok `n` bayt; boş liste dosyanın bittiğini gösterir.
- `seek(~self, at: Int) -> Result[(), Error]` — Baştan `at`. bayta gider.
- `lines(~self) -> Lines` — Satırlar üzerinde yineleyici: `for l in r.lines(): print(l?)`.

Uyguladığı trait'ler: Drop

### type `Lines`

Uyguladığı trait'ler: Iterator

### type `Writer`

Parça parça yazılan dosya. `close` çağırın: yazma hatası ancak öyle görülür.

- `create(path: &String) -> Result[Writer, Error]` — Dosyayı oluşturur ya da içeriğini siler.
- `append(path: &String) -> Result[Writer, Error]` — Var olanın sonuna ekler; yoksa oluşturur.
- `write(~self, text: &String) -> Result[(), Error]`
- `write_line(~self, text: &String) -> Result[(), Error]`
- `flush(~self) -> Result[(), Error]` — Bekleyen veriyi işletim sistemine verir.
- `close(move self) -> Result[(), Error]`

Uyguladığı trait'ler: Drop

### Fonksiyonlar

- `read(path: &String) -> Result[String, Error]` — Dosyayı UTF-8 metin olarak okur.
- `read_bytes(path: &String) -> Result[List[Byte], Error]`
- `read_lines(path: &String) -> Result[List[String], Error]`
- `write(path: &String, text: &String) -> Result[(), Error]` — Dosyayı oluşturur ya da üzerine yazar.
- `write_bytes(path: &String, data: &List[Byte]) -> Result[(), Error]`
- `append(path: &String, text: &String) -> Result[(), Error]` — Dosyanın sonuna ekler; yoksa oluşturur.
- `exists(path: &String) -> Bool`
- `is_file(path: &String) -> Bool`
- `is_dir(path: &String) -> Bool`
- `size(path: &String) -> Result[Int, Error]` — Bayt cinsinden boyut.
- `modified(path: &String) -> Result[Int, Error]` — Son değişiklik (1970'ten beri milisaniye).
- `remove(path: &String) -> Result[(), Error]`
- `create_dir(path: &String) -> Result[(), Error]` — Klasörü, eksik üst klasörleriyle oluşturur.
- `remove_dir(path: &String) -> Result[(), Error]` — Boş klasörü siler.
- `remove_dir_all(path: &String) -> Result[(), Error]` — Klasörü tüm içeriğiyle siler. Geri alınamaz.
- `rename(from: &String, to: &String) -> Result[(), Error]`
- `copy(from: &String, to: &String) -> Result[(), Error]`
- `list_dir(path: &String) -> Result[List[String], Error]` — Klasördeki girdi adları (sıralı).
- `join(a: &String, b: &String) -> String` — Yol parçalarını '/' ile birleştirir.
- `file_name(path: &String) -> String` — Yolun son parçası.
- `extension(path: &String) -> String?` — Uzantı (noktasız); yoksa None.

## Modül `std.math`

### Sabitler

- `const PI`
- `const E`
- `const TAU`

### Fonksiyonlar

- `sine(x: Float) -> Float` — Açılar radyandır.
- `cosine(x: Float) -> Float`
- `tangent(x: Float) -> Float`
- `arcsin(x: Float) -> Float`
- `arccos(x: Float) -> Float`
- `arctan(x: Float) -> Float`
- `angle(y: Float, x: Float) -> Float` — (x, y) noktasının açısı.
- `exponential(x: Float) -> Float`
- `ln(x: Float) -> Float` — Doğal logaritma.
- `lg2(x: Float) -> Float`
- `lg10(x: Float) -> Float`
- `sqrt(x: Float) -> Float`
- `cube_root(x: Float) -> Float`
- `hypotenuse(x: Float, y: Float) -> Float` — Dik üçgenin hipotenüsü.
- `radians(degrees: Float) -> Float`
- `degrees(radians: Float) -> Float`
- `gcd(a: Int, b: Int) -> Int` — En büyük ortak bölen.
- `lcm(a: Int, b: Int) -> Int` — En küçük ortak kat.
- `is_prime(n: Int) -> Bool`
- `factorial(n: Int) -> Int?`
- `mean(v: &List[Float]) -> Float?` — Ortalama; liste boşsa None.

## Modül `std.time`

### type `Timer`

Geçen süreyi ölçmek için kronometre.

- `start() -> Timer`
- `elapsed_ns(self) -> Int`
- `elapsed_ms(self) -> Float`

Uyguladığı trait'ler: Clone

### type `DateTime`

Miladi takvimde tarih ve saat (saat dilimi içermez; `now` UTC verir).

Alanlar: `year: Int`, `month: Int`, `day: Int`, `hour: Int`, `minute: Int`, `second: Int`

- `now() -> DateTime`
- `new(year: Int, month: Int, day: Int, hour: Int, minute: Int, second: Int) -> Result[DateTime, Error]` — Geçersiz tarihte hata döner.
- `date(year: Int, month: Int, day: Int) -> Result[DateTime, Error]`
- `from_unix(secs: Int) -> DateTime` — Unix saniyesinden.
- `to_unix(self) -> Int`
- `weekday(self) -> Int` — 1 pazartesi ... 7 pazar.
- `weekday_name(self) -> String`
- `add_days(self, n: Int) -> DateTime`
- `add_seconds(self, n: Int) -> DateTime`
- `days_since(self, other: &DateTime) -> Int` — İki tarih arasındaki gün farkı (self - other).
- `parse(s: &String) -> Result[DateTime, Error]` — `YYYY-AA-GG` ya da `YYYY-AA-GG SS:DD:ss` metnini okur.

Uyguladığı trait'ler: Clone, Eq, Hash, Ord, Show

### Fonksiyonlar

- `now_ms() -> Int` — 1970-01-01 UTC'den beri milisaniye.
- `sleep(ms: Int)`
- `is_leap_year(y: Int) -> Bool`
- `days_in_month(year: Int, month: Int) -> Int`

## Modül `std.net`

### type `Connection`

Açık TCP bağlantısı; kapsamdan çıkınca kapanır.

- `open(host: &String, port: Int) -> Result[Connection, Error]`
- `open_secure(host: &String, port: Int) -> Result[Connection, Error]` — Şifreli (TLS) bağlantı. Sertifika ve sunucu adı doğrulanır; sistemde OpenSSL kurulu olmalıdır.
- `write(~self, text: &String) -> Result[(), Error]`
- `read_bytes(~self) -> Result[List[Byte], Error]` — Tek seferde gelen baytlar; boş liste karşı tarafın kapattığını gösterir.
- `read_line(~self) -> Result[String?, Error]` — '\n'e kadar okur (satır sonu hariç); bağlantı bittiyse None. Satır en çok 1 MB olabilir.
- `read_all(~self) -> Result[String, Error]` — Bağlantı kapanana dek tümünü okur.
- `set_timeout(~self, ms: Int) -> Result[(), Error]` — Okuma/yazma zaman aşımı; 0 sınırsız.
- `finish(~self) -> Result[(), Error]` — Yazma yönünü kapatır (karşı taraf dosya sonu görür).
- `peer(self) -> Result[String, Error]`

Uyguladığı trait'ler: Drop

### type `Listener`

Gelen bağlantıları dinleyen soket.

- `bind(host: &String, port: Int) -> Result[Listener, Error]` — port 0 verilirse sistem boş bir port seçer (`port()` ile öğrenilir).
- `accept(self) -> Result[Connection, Error]`
- `port(self) -> Result[Int, Error]`

Uyguladığı trait'ler: Drop

### type `AsyncConnection`

`await` ile kullanılan bağlantı; çoğaltılabilir, son kopya bırakılınca kapanır. `task.timeout` ile kesilen okuma veri yitirmez.

- `open(host: &String, port: Int) -> Future[Result[AsyncConnection, Error]]`
- `write(self, text: &String) -> Future[Result[(), Error]]`
- `read_bytes(self) -> Future[Result[List[Byte], Error]]` — Tek seferde gelen baytlar; boş liste karşı tarafın kapattığını gösterir.
- `read_line(self) -> Future[Result[String?, Error]]` — '\n'e kadar okur; bağlantı bittiyse None.
- `read_all(self) -> Future[Result[String, Error]]` — Bağlantı kapanana dek tümünü okur.
- `finish(self) -> Result[(), Error]` — Yazma yönünü kapatır (karşı taraf dosya sonu görür).
- `peer(self) -> Result[String, Error]`

Uyguladığı trait'ler: Clone

### type `AsyncListener`

`await l.accept()` ile bağlantı bekleyen dinleyici.

- `bind(host: &String, port: Int) -> Result[AsyncListener, Error]` — port 0 verilirse sistem boş bir port seçer.
- `port(self) -> Result[Int, Error]`
- `accept(self) -> Future[Result[AsyncConnection, Error]]`

Uyguladığı trait'ler: Clone

### type `Response`

HTTP yanıtı. Başlık adları küçük harflidir.

Alanlar: `status: Int`, `headers: Map[String, String]`, `body: String`

### Fonksiyonlar

- `http_request(method: &String, url: &String, headers: &Map[String, String], body: &String) -> Result[Response, Error]` — HTTP isteği gönderir; `https://` adreslerinde sertifika ve sunucu adı doğrulanır. Yönlendirmeler izlenmez: 3xx yanıtın `location` başlığına bakın.
- `http_get(url: &String) -> Result[Response, Error]` — HTTP GET (`http://` ya da `https://`).
- `http_post(url: &String, content_type: &String, body: &String) -> Result[Response, Error]` — Gövdeyi `content_type` türüyle gönderir.
- `http_get_async(url: &String) -> Future[Result[Response, Error]]` — `http_get`in `await` ile kullanılanı. Süre sınırı için `task.timeout` ile sarın.

## Modül `std.task`

### type `Task[T]`

Arka planda ilerleyen görev. Bırakılırsa görev sürer.

- `join(move self) -> Future[T]` — Görevin sonucunu bekler: `await t.join()`.

### Fonksiyonlar

- `run[T](f: Future[T]) -> T` — Görevi sonuna kadar çalıştırır; beklerken işlemciyi bırakır. `spawn` ile açılan görevler de birlikte ilerler; ana görev bitince kalanlar iptal edilir.
- `spawn[T: Owned](f: Future[T]) -> Task[T]` — Görevi arka planda başlatır; `async` kod içinden çağrılmalıdır.
- `async blocking[T: Send + Owned, F: FnOnce() -> T + Send + Owned](f: F) -> T` — Engelleyen işi (dosya, uzun hesap) ayrı iş parçacığında çalıştırır; öteki görevler sürer.
- `async ready(fd: Int, write: Bool)` — Soket hazır olana dek bekler (yalnızca std için).
- `async yield_now()` — Sırayı diğer görevlere bırakır.
- `async sleep(ms: Int)` — İş parçacığını kilitlemeden bekler.
- `async all[T: Owned](tasks: List[Future[T]]) -> List[T]` — Tüm görevleri birlikte yürütür; sonuçlar verilen sıradadır.
- `async both[A: Owned, B: Owned](a: Future[A], b: Future[B]) -> (A, B)` — İki farklı tipte görevi birlikte yürütür.
- `async timeout[T: Owned](ms: Int, f: Future[T]) -> T?` — Süre dolarsa None döner ve görevi iptal eder (yerelleri yok edilir).

## Modül `std.thread`

### type `Thread[T]`

Çalışan iş parçacığı; `join` ile sonucu alınır. Bırakılırsa arka planda sürer.

- `join(move self) -> T` — Bitmesini bekler ve sonucu döndürür.

Uyguladığı trait'ler: Drop

### type `Mutex[T]`

Karşılıklı dışlama kilidi. Değere yalnızca `lock()` ile erişilir.

- `new(value: T) -> Mutex[T]`
- `lock(self) -> Guard[T]` — Kilidi alır; dönen koruyucu kapsamdan çıkınca kilit bırakılır.
- `try_lock(self) -> Guard[T]?`

Uyguladığı trait'ler: Drop

### type `Guard[T]`

- `wait(~self)` — Kilidi bırakıp `notify` bekler, sonra kilidi geri alır.
- `notify(self)` — Bu kilitte bekleyenleri uyandırır.

Uyguladığı trait'ler: Deref, DerefMut, Drop

### type `Sender[T]`

Kanalın gönderen ucu; çoğaltılabilir.

- `send(self, value: T)`

Uyguladığı trait'ler: Clone, Drop

### type `Receiver[T]`

Kanalın alan ucu.

- `receive(self) -> T?` — Sıradaki değer; tüm göndericiler kapandıysa None. Gerekirse bekler.
- `try_receive(self) -> T?` — Beklemeden dener.

Uyguladığı trait'ler: Iterator

### type `Atomic`

Kilitsiz, iş parçacığı güvenli sayaç.

- `new(n: Int) -> Atomic`
- `add(self, n: Int) -> Int` — Ekler, eski değeri döndürür.
- `load(self) -> Int`
- `store(self, n: Int)`
- `swap_if(self, old: Int, new: Int) -> Bool` — Değer `old` ise `new` yazar; başarılıysa true.

Uyguladığı trait'ler: Drop

### type `Scope`

`scope` içinde iş parçacığı açmaya yarar.

- `spawn[T: SendRef, F: FnOnce() -> T + SendRef](self, f: F) -> ScopedThread[T]` — Kapanıştaki referanslar kapsamdan uzun yaşamalıdır.

### type `ScopedThread[T]`

Kapsam içinde başlatılan iş parçacığı.

- `join(move self) -> T` — Bitmesini bekler ve sonucu döndürür.

### trait `ParIterator[T]`

Birden çok çekirdekte işlenen dizi: `liste.par_iter()`, `(0..n).par_iter()`. Kapanışlar her iş parçacığına kopyalanır; dışarıyı değiştiren kapanış derlenmez.

- `par_len(self) -> Int`
- `feed[G: Fn(T) -> ()](self, from: Int, to: Int, g: G)` — [from, to) aralığındaki elemanları sırayla `g`ye verir.
- `map[U, F: Fn(T) -> U + Copy + SendRef](move self, f: F) -> ParMapped[Self, F]`
- `filter[F: Fn(&T) -> Bool + Copy + SendRef](move self, f: F) -> ParFiltered[Self, F]`

### type `ParSlice[T]`

Uyguladığı trait'ler: ParIterator

### type `ParRange`

Uyguladığı trait'ler: ParIterator

### type `ParMapped[I, F]`

Uyguladığı trait'ler: ParIterator

### type `ParFiltered[I, F]`

Uyguladığı trait'ler: ParIterator

### trait `ParRun[T]`

Paralel dizilerin sonuç metotları.

- `collect(move self) -> List[T]` — Sonuçlar özgün sıradadır.
- `for_each[F: Fn(T) -> () + Copy + SendRef](move self, f: F)`
- `count(move self) -> Int`
- `any[F: Fn(T) -> Bool + Copy + SendRef](move self, f: F) -> Bool`
- `all[F: Fn(T) -> Bool + Copy + SendRef](move self, f: F) -> Bool`

### trait `ParReduce[T]`

- `reduce[F: Fn(T, T) -> T + Copy + SendRef](move self, init: T, f: F) -> T` — `f` birleşmeli, `init` etkisiz eleman olmalıdır (toplama için 0, çarpma için 1).

### trait `ParSum[N]`

- `sum(move self) -> N`

### trait `ParMinMax[T]`

- `min(move self) -> T?`
- `max(move self) -> T?`

### Fonksiyonlar

- `spawn[T: Send, F: FnOnce() -> T + Send](f: F) -> Thread[T]` — Yeni iş parçacığı başlatır. Kapanış yalnızca sahipli değer taşıyabilir (`move`).
- `cpu_count() -> Int`
- `sleep(ms: Int)`
- `channel[T]() -> (Sender[T], Receiver[T])` — İş parçacıkları arasında sınırsız kuyruk.
- `scope[R, F: FnOnce(&Scope) -> R](f: F) -> R` — Kapsam: içinde `s.spawn` ile açılan iş parçacıkları çevredeki değişkenleri ödünç alabilir. Hepsi bitmeden dönmez.

## Modül `std.json`

### type `Json`

JSON okuma ve yazma.

Varyantlar: `Null`, `Bool(Bool)`, `Number(Float)`, `Text(String)`, `Array(List[Json])`, `Object(Map[String, Json])`

- `get(self, key: &String) -> &Json? from self` — Nesne alanı; yoksa ya da nesne değilse None.
- `at(self, i: Int) -> &Json?`
- `as_text(self) -> &String?`
- `as_number(self) -> Float?`
- `as_int(self) -> Int?` — Yalnızca kesirsiz sayılar.
- `as_bool(self) -> Bool?`
- `as_array(self) -> &List[Json]?`
- `as_object(self) -> &Map[String, Json]?`
- `pretty(self) -> String` — Girintili, okunaklı metin.

Uyguladığı trait'ler: Clone, Eq, Show, ToJson

### trait `ToJson`

JSON'a çevrilebilen tipler.

- `to_json(self) -> Json`

### Fonksiyonlar

- `object(fields: List[(String, Json)]) -> Json` — Nesne kurmayı kolaylaştırır: `object([("ad", "x".to_json())])`
- `parse(text: &String) -> Result[Json, Error]` — JSON metnini ayrıştırır. Hata iletisi satır ve sütun içerir.

## Modül `std.os`

### type `Output`

Alanlar: `code: Int`, `stdout: String`, `stderr: String`

Uyguladığı trait'ler: Show

### Fonksiyonlar

- `args() -> List[String]` — Program adından sonraki komut satırı argümanları.
- `env(name: &String) -> String?`
- `current_dir() -> Result[String, Error]`
- `name() -> String`
- `process_id() -> Int`
- `exit(code: Int) -> Never` — Programı hemen bitirir; kapsam sonu temizlikleri çalışmaz.
- `run(program: &String, args: &List[String]) -> Result[Output, Error]` — Programı çalıştırıp bitmesini bekler. Kabuk kullanılmaz; argümanlar olduğu gibi iletilir.

## Modül `std.random`

### type `Random`

- `new() -> Random` — İşletim sisteminden tohumlanır.
- `seeded(seed: Int) -> Random` — Aynı tohum hep aynı diziyi üretir.
- `bits(~self) -> U64`
- `int(~self, low: Int, high: Int) -> Int` — [low, high) aralığında yansız tamsayı.
- `float(~self) -> Float` — [0, 1) aralığında.
- `bool(~self) -> Bool`
- `shuffle[T](~self, l: ~List[T])`
- `pick[T](~self, l: &List[T]) -> &T? from l` — Listeden rastgele bir eleman; liste boşsa None.

### Fonksiyonlar

- `secure_int() -> Int` — İşletim sisteminin güvenli kaynağından 64 bit.

## Modül `std.regex`

### type `Match`

Bulunan parça. Konumlar bayt cinsindendir: `text[m.start..m.end]`.

Alanlar: `start: Int`, `end: Int`, `text: String`

- `group(self, i: Int) -> String?` — `i`. grup; 0 tüm parçadır. Grup eşleşmeye katılmadıysa None.
- `name(self, n: &String) -> String?` — `(?<ad>...)` grubu.
- `group_count(self) -> Int` — Desendeki grup sayısı (0. dahil).

Uyguladığı trait'ler: Clone, Show

### type `Regex`

Derlenmiş desen. Aynı desen çok kez kullanılacaksa bir kez oluşturun.

- `new(pattern: &String) -> Result[Regex, Error]`
- `is_match(self, text: &String) -> Bool`
- `find(self, text: &String) -> Match?` — İlk eşleşme.
- `find_all(self, text: &String) -> List[Match]` — Örtüşmeyen tüm eşleşmeler.
- `replace(self, text: &String, with: &String) -> String` — Tüm eşleşmeleri değiştirir. `with` içinde `$1`, `$ad`, `${ad}` gruptur, `$$` dolar işaretidir.
- `replace_with[F: Fn(&Match) -> String](self, text: &String, f: F) -> String` — Her eşleşmenin yerine `f` sonucunu koyar.
- `split(self, text: &String) -> List[String]` — Eşleşmelerin arasında kalan parçalar.

Uyguladığı trait'ler: Clone

