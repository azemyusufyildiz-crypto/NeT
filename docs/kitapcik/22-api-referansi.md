# 22. API referansı

Bu bölüm standart kütüphane kaynağından üretilmiştir (`docs/uret.sh`). `T?` = `Option[T]`, `Result[T, Error]` = `T!`.

## Prelude (her zaman görünür)

### trait `Show`

Metne dönüştürme. `print` ve metin içi `{x}` bunu kullanır.

- `fn show(&self, out: &mut String)`
- `fn debug(&self, out: &mut String)` — Koleksiyon içinde gösterim (metinler tırnaklı yazılır).

### trait `Eq`

- `fn eq(&self, other: &Self) -> Bool`

### trait `Ord`

Sıralama: negatif küçük, sıfır eşit, pozitif büyük.

- `fn cmp(&self, other: &Self) -> Int`

### trait `Clone`

- `fn clone(&self) -> Self`

### trait `Hash`

- `fn hash(&self) -> U64`

### trait `Default`

- `fn default() -> Self`

### trait `Drop`

Değer kapsamdan çıkarken çağrılır.

- `fn drop(&mut self)`

### trait `Add`

- `fn add(&self, other: &Self) -> Self`

### trait `Sub`

- `fn sub(&self, other: &Self) -> Self`

### trait `Mul`

- `fn mul(&self, other: &Self) -> Self`

### trait `Div`

- `fn div(&self, other: &Self) -> Self`

### trait `Rem`

- `fn rem(&self, other: &Self) -> Self`

### trait `Neg`

- `fn neg(&self) -> Self`

### trait `Deref[T]`

- `fn deref(&self) -> &T`

### trait `DerefMut[T]`

- `fn deref_mut(&mut self) -> &mut T`

### trait `Index[K, V]`

- `fn index(&self, key: K) -> &V from self`

### trait `IndexMut[K, V]`

- `fn index_mut(&mut self, key: K) -> &mut V from self`

### enum `Option[T]`

Olmayabilecek bir değer. `T?` olarak yazılır.

Varyantlar: `None`, `Some(T)`

- `fn is_some(&self) -> Bool`
- `fn is_none(&self) -> Bool`
- `fn unwrap(self) -> T` — İçteki değeri verir; None ise panikler.
- `fn expect(self, message: &String) -> T`
- `fn unwrap_or(self, other: T) -> T`
- `fn unwrap_or_else[F: FnOnce() -> T](self, f: F) -> T`
- `fn map[U, F: FnOnce(T) -> U](self, f: F) -> U?`
- `fn and_then[U, F: FnOnce(T) -> U?](self, f: F) -> U?`
- `fn otherwise(self, other: T?) -> T?`
- `fn filter[F: FnOnce(&T) -> Bool](self, f: F) -> T?`
- `fn ok_or(self, message: &String) -> Result[T, Error]` — None'ı verilen iletiyle hataya çevirir.
- `fn as_ref(&self) -> &T?` — İçerideki değere ödünç erişim.
- `fn as_mut(&mut self) -> &mut T?`
- `fn take(&mut self) -> T?` — Değeri alır, yerine None bırakır.
- `fn cloned(self) -> T?`

Uyguladığı trait'ler: Clone, Default, Eq, Hash, Ord, Show, ToJson

### enum `Result[T, E]`

Başarı ya da hata. `T!`, `Result[T, Error]` demektir.

Varyantlar: `Ok(T)`, `Err(E)`

- `fn is_ok(&self) -> Bool`
- `fn is_err(&self) -> Bool`
- `fn ok(self) -> T?`
- `fn err(self) -> E?`
- `fn unwrap_or(self, other: T) -> T`
- `fn map[U, F: FnOnce(T) -> U](self, f: F) -> Result[U, E]`
- `fn map_err[G, F: FnOnce(E) -> G](self, f: F) -> Result[T, G]`
- `fn and_then[U, F: FnOnce(T) -> Result[U, E]](self, f: F) -> Result[U, E]`
- `fn unwrap(self) -> T` — İçteki değeri verir; hata ise iletisiyle panikler.
- `fn expect(self, message: &String) -> T`
- `fn context(self, message: &String) -> Result[T, Error]` — Hatanın önüne açıklama ekler.

Uyguladığı trait'ler: Clone, Eq, Show

### struct `Error`

Genel amaçlı hata tipi: bir ileti taşır.

Alanlar: `message: String`

- `fn new(message: &String) -> Error`

Uyguladığı trait'ler: Clone, Eq, Show

### struct `String`

UTF-8 metin. Sabitler bellek ayırmaz (cap = 0); ilk değişiklikte kopyalanır.

- `fn new() -> String`
- `fn with_capacity(n: Int) -> String`
- `fn len(&self) -> Int` — Bayt cinsinden uzunluk. Karakter sayısı için `char_count`.
- `fn is_empty(&self) -> Bool`
- `fn char_count(&self) -> Int`
- `fn push(&mut self, other: &String)` — Sonuna metin ekler.
- `fn push_char(&mut self, c: Char)`
- `fn clear(&mut self)`
- `fn as_ptr(&self) -> *Byte` — Ham baytların adresi (FFI için); metin yaşadığı sürece geçerlidir.
- `fn byte_at(&self, i: Int) -> Byte?` — Bayt; sınır dışındaysa None.
- `fn bytes(&self) -> List[Byte]`
- `fn from_bytes(b: &List[Byte]) -> Result[String, Error]` — Baytlardan metin; geçerli UTF-8 değilse hata.
- `fn slice(&self, start: Int, end: Int) -> String` — [start, end) bayt aralığının kopyası.
- `fn as_view(&self) -> StringView` — Tümünün kopyasız görünümü.
- `fn chars(&self) -> Chars`
- `fn iter(&self) -> Chars`
- `fn find(&self, p: &String) -> Int?` — İlk geçtiği yerin bayt konumu.
- `fn find_from(&self, p: &String, start: Int) -> Int?`
- `fn contains(&self, p: &String) -> Bool`
- `fn starts_with(&self, p: &String) -> Bool`
- `fn ends_with(&self, p: &String) -> Bool`
- `fn replace(&self, from: &String, to: &String) -> String`
- `fn split(&self, sep: &String) -> List[String]` — Ayraçla böler. Boş ayraç karakterlere böler.
- `fn split_once(&self, sep: &String) -> (String, String)?` — İlk ayraçtan ikiye böler.
- `fn lines(&self) -> List[String]`
- `fn words(&self) -> List[String]` — Boşluklarla ayrılmış sözcükler.
- `fn trim(&self) -> String`
- `fn trim_start(&self) -> String`
- `fn trim_end(&self) -> String`
- `fn trim_view(&self) -> StringView`
- `fn split_views(&self, sep: &String) -> SplitViews`
- `fn line_views(&self) -> LineViews`
- `fn word_views(&self) -> WordViews`
- `fn to_upper(&self) -> String`
- `fn to_lower(&self) -> String`
- `fn repeat(&self, n: Int) -> String`
- `fn reversed(&self) -> String`
- `fn to_int(&self) -> Int?` — Onluk tamsayı; geçersizse ya da taşarsa None.
- `fn to_float(&self) -> Float?`

Uyguladığı trait'ler: Add, Clone, Default, Drop, Eq, Hash, Ord, Show, ToJson

### struct `StringView`

Bir metnin kopyasız parçası: `s[a..b]`, `s.trim_view()`. `&String` beklenen her yerde kullanılabilir; saklamak için `to_string()`. İlk üç alanın yerleşimi `String` ile aynı olmalıdır.

- `fn to_string(self) -> String` — Sahipli kopya.
- `fn as_view(self) -> StringView`
- `fn trim_view(self) -> StringView`
- `fn split_views(self, sep: &String) -> SplitViews from self` — Ayraçla böler. Boş ayraç karakterlere böler.
- `fn line_views(self) -> LineViews`
- `fn word_views(self) -> WordViews` — Boşluklarla ayrılmış sözcükler.

Uyguladığı trait'ler: Deref, Eq, Hash, Ord, Show

### struct `SplitViews`

Uyguladığı trait'ler: Iterator

### struct `LineViews`

Uyguladığı trait'ler: Iterator

### struct `WordViews`

Uyguladığı trait'ler: Iterator

### struct `Chars`

Metnin karakterleri üzerinde yineleyici.

- `fn position(&self) -> Int`

Uyguladığı trait'ler: Iterator

### struct `List[T]`

Heap'te büyüyebilen dizi.

- `fn new() -> List[T]`
- `fn with_capacity(n: Int) -> List[T]`
- `fn len(&self) -> Int`
- `fn is_empty(&self) -> Bool`
- `fn capacity(&self) -> Int`
- `fn reserve(&mut self, extra: Int)`
- `fn push(&mut self, value: T)`
- `fn pop(&mut self) -> T?` — Son elemanı çıkarır.
- `fn get(&self, i: Int) -> &T?`
- `fn get_mut(&mut self, i: Int) -> &mut T?`
- `fn first(&self) -> &T?`
- `fn last(&self) -> &T?`
- `fn insert(&mut self, i: Int, value: T)`
- `fn remove(&mut self, i: Int) -> T`
- `fn swap_remove(&mut self, i: Int) -> T` — Son elemanı araya koyarak O(1) siler; sıra bozulur.
- `fn swap(&mut self, i: Int, j: Int)`
- `fn truncate(&mut self, n: Int)`
- `fn clear(&mut self)`
- `fn reverse(&mut self)`
- `fn append(&mut self, other: List[T])` — Diğer listenin elemanlarını sona taşır.
- `fn retain[F: Fn(&T) -> Bool](&mut self, f: F)` — Koşulu sağlamayanları siler.
- `fn iter(&self) -> ListIter[T]`
- `fn iter_mut(&mut self) -> ListIterMut[T]`
- `fn into_iter(self) -> ListInto[T]` — Listeyi tüketir, elemanları sahipliğiyle verir.
- `fn as_slice(&self) -> &[T]` — Tüm liste üzerinde dilim. `&[T]` beklenen yerde kendiliğinden alınır.
- `fn as_slice_mut(&mut self) -> &mut [T]`
- `fn sort_by[F: Fn(&T, &T) -> Int](&mut self, f: F)` — Kararlı sıralama (birleştirmeli); `f` negatifse a önce gelir.
- `fn sort_by_key[K: Ord, F: Fn(&T) -> K](&mut self, f: F)` — Verilen anahtara göre küçükten büyüğe sıralar.
- `fn sort(&mut self)`
- `fn binary_search(&self, x: &T) -> Int?` — Sıralı listede arama.
- `fn contains(&self, x: &T) -> Bool`
- `fn index_of(&self, x: &T) -> Int?`
- `fn filled(value: T, n: Int) -> List[T]` — Aynı değerden n tane.
- `fn slice(&self, start: Int, end: Int) -> List[T]` — [start, end) aralığının kopyası.
- `fn join(&self, sep: &String) -> String` — Elemanları araya `sep` koyarak birleştirir.
- `fn par_iter(&self) -> ParSlice[T]`
- `fn par_each_mut[F: Fn(&mut T) -> () + Copy + SendRef](&mut self, f: F)`
- `fn par_sort_by[F: Fn(&T, &T) -> Int + Copy + SendRef](&mut self, f: F)`
- `fn par_sort(&mut self)`

Uyguladığı trait'ler: Clone, Default, Drop, Eq, Hash, Index, IndexMut, Ord, Show, ToJson

### struct `ListIter[T]`

- `fn rev(self) -> ListRev[T]` — Sondan başa yineler.

Uyguladığı trait'ler: Iterator

### struct `ListRev[T]`

Uyguladığı trait'ler: Iterator

### struct `ListIterMut[T]`

Uyguladığı trait'ler: Iterator

### struct `ListInto[T]`

Uyguladığı trait'ler: Drop, Iterator

### struct `Slice[T]`

Ardışık elemanlara ödünç bakış: `&[T]`. Kopyalamaz; `l[a..b]` ile alınır.

- `fn len(self) -> Int`
- `fn is_empty(self) -> Bool`
- `fn view(self, start: Int, end: Int) -> &[T]` — [start, end) aralığı; `s[start..end]` ile aynıdır.
- `fn get(self, i: Int) -> &T?`
- `fn first(self) -> &T?`
- `fn last(self) -> &T?`
- `fn iter(self) -> SliceIter[T]`
- `fn split_at(self, i: Int) -> (&[T], &[T])` — İkiye böler: [0, i) ve [i, len).
- `fn chunks(self, n: Int) -> SliceChunks[T]` — Art arda n'lik parçalar; sonuncusu kısa olabilir.
- `fn windows(self, n: Int) -> SliceWindows[T]` — Birer kayan n'lik pencereler.
- `fn to_list(self) -> List[T]` — Elemanları kopyalayarak sahipli liste kurar.
- `fn contains(self, x: &T) -> Bool`
- `fn index_of(self, x: &T) -> Int?`
- `fn starts_with(self, p: &[T]) -> Bool`
- `fn binary_search(self, x: &T) -> Int?` — Sıralı dilimde arama.
- `fn join(self, sep: &String) -> String`
- `fn par_iter(self) -> ParSlice[T]`

Uyguladığı trait'ler: Clone, Eq, Show

### struct `SliceMut[T]`

Değiştirilebilir bakış: `&mut [T]`. `&mut l[a..b]` ile alınır.

- `fn as_slice(&self) -> &[T]` — Salt okunur bakış; `&[T]` beklenen yerde kendiliğinden alınır.
- `fn freeze(self) -> &[T]` — Değiştirme hakkını bırakıp salt okunur dilime çevirir.
- `fn view_mut(self, start: Int, end: Int) -> &mut [T]`
- `fn get_mut(self, i: Int) -> &mut T?`
- `fn iter_mut(self) -> SliceIterMut[T]`
- `fn split_at_mut(self, i: Int) -> (&mut [T], &mut [T])` — Örtüşmeyen iki parça: [0, i) ve [i, len).
- `fn swap(self, i: Int, j: Int)`
- `fn reverse(self)`
- `fn sort_by[F: Fn(&T, &T) -> Int](self, f: F)` — Kararlı sıralama (birleştirmeli); `f` negatifse a önce gelir.
- `fn sort_by_key[K: Ord, F: Fn(&T) -> K](self, f: F)` — Verilen anahtara göre küçükten büyüğe sıralar.
- `fn sort(self)`
- `fn fill(self, value: &T)`
- `fn par_each_mut[F: Fn(&mut T) -> () + Copy + SendRef](self, f: F)` — Her elemanı paralel olarak yerinde değiştirir.
- `fn par_sort_by[F: Fn(&T, &T) -> Int + Copy + SendRef](self, f: F)` — Kararlı paralel sıralama.
- `fn par_sort(self)`

Uyguladığı trait'ler: Show

### struct `SliceIter[T]`

- `fn rev(self) -> SliceRev[T]` — Sondan başa yineler.

Uyguladığı trait'ler: Iterator

### struct `SliceRev[T]`

Uyguladığı trait'ler: Iterator

### struct `SliceIterMut[T]`

Uyguladığı trait'ler: Iterator

### struct `SliceChunks[T]`

Uyguladığı trait'ler: Iterator

### struct `SliceWindows[T]`

Uyguladığı trait'ler: Iterator

### trait `Iterator[T]`

- `fn next(&mut self) -> T?` — Sıradaki eleman; bitince None.
- `fn map[U, F: Fn(T) -> U](self, f: F) -> Mapped[Self, F]`
- `fn filter[F: Fn(&T) -> Bool](self, f: F) -> Filtered[Self, F]`
- `fn flat_map[U, J: Iterator[U], F: Fn(T) -> J](self, f: F) -> FlatMapped[Self, J, F]` — Her elemanı yineleyiciye çevirip art arda ekler.
- `fn enumerate(self) -> Enumerated[Self]`
- `fn zip[U, J: Iterator[U]](self, other: J) -> Zipped[Self, J]`
- `fn chain[J: Iterator[T]](self, other: J) -> Chained[Self, J]`
- `fn take(self, n: Int) -> Taken[Self]`
- `fn skip(self, n: Int) -> Skipped[Self]`
- `fn take_while[F: Fn(&T) -> Bool](self, f: F) -> TakenWhile[Self, F]`
- `fn step_by(self, n: Int) -> Stepped[Self]`
- `fn fold[A, F: Fn(A, T) -> A](self, init: A, f: F) -> A`
- `fn for_each[F: Fn(T) -> ()](self, f: F)`
- `fn count(self) -> Int`
- `fn any[F: Fn(T) -> Bool](self, f: F) -> Bool`
- `fn all[F: Fn(T) -> Bool](self, f: F) -> Bool`
- `fn find[F: Fn(&T) -> Bool](self, f: F) -> T?`
- `fn position[F: Fn(T) -> Bool](self, f: F) -> Int?`
- `fn last(self) -> T?`
- `fn collect(self) -> List[T]` — Tüm elemanları listeye toplar.

### struct `Mapped[I, F]`

Uyguladığı trait'ler: Iterator

### struct `Filtered[I, F]`

Uyguladığı trait'ler: Iterator

### struct `FlatMapped[I, J, F]`

Uyguladığı trait'ler: Iterator

### struct `Enumerated[I]`

Uyguladığı trait'ler: Iterator

### struct `Zipped[I, J]`

Uyguladığı trait'ler: Iterator

### struct `Chained[I, J]`

Uyguladığı trait'ler: Iterator

### struct `Taken[I]`

Uyguladığı trait'ler: Iterator

### struct `Skipped[I]`

Uyguladığı trait'ler: Iterator

### struct `TakenWhile[I, F]`

Uyguladığı trait'ler: Iterator

### struct `Stepped[I]`

Uyguladığı trait'ler: Iterator

### trait `Summable[N]`

`sum` için: elemanın toplam tipine nasıl eklendiği.

- `fn zero() -> N`
- `fn add_to(self, acc: N) -> N`

### trait `SumIter[N]`

- `fn sum(self) -> N`

### trait `OrdIter[T]`

- `fn min(self) -> T?`
- `fn max(self) -> T?`
- `fn sorted(self) -> List[T]`

### trait `ShowIter`

- `fn join(self, sep: &String) -> String`
- `fn collect_string(self) -> String` — Ayraçsız birleştirme.

### trait `SetIter[T]`

- `fn to_set(self) -> Set[T]`

### trait `MapIter[K, V]`

- `fn to_map(self) -> Map[K, V]`

### struct `Range`

`a..b`: b hariç.

Alanlar: `start: Int`, `end: Int`

- `fn contains(&self, x: Int) -> Bool`
- `fn rev(self) -> RangeRev`
- `fn par_iter(self) -> ParRange`

Uyguladığı trait'ler: Clone, Eq, Iterator

### struct `RangeInclusive`

`a..=b`: b dahil.

Alanlar: `start: Int`, `end: Int`

- `fn contains(&self, x: Int) -> Bool`
- `fn rev(self) -> RangeRev`
- `fn par_iter(self) -> ParRange`

Uyguladığı trait'ler: Clone, Iterator

### struct `RangeRev`

Uyguladığı trait'ler: Iterator

### struct `Map[K, V]`

Karma tablo. Yineleme sırası eklenme sırasıdır (silme sırayı bozabilir).

- `fn new() -> Map[K, V]` — Tohum rastgeledir: dışarıdan gelen anahtarlarla bilerek çakışma üretmek zorlaşır.
- `fn len(&self) -> Int`
- `fn is_empty(&self) -> Bool`
- `fn iter(&self) -> MapIterator[K, V]`
- `fn iter_mut(&mut self) -> MapIterMut[K, V]`
- `fn into_iter(self) -> MapInto[K, V]`
- `fn keys(&self) -> MapKeys[K, V]`
- `fn values(&self) -> MapValues[K, V]`
- `fn clear(&mut self)`
- `fn insert(&mut self, key: K, value: V) -> V?` — Ekler ya da günceller; önceki değeri döndürür.
- `fn get(&self, key: &K) -> &V? from self`
- `fn get_mut(&mut self, key: &K) -> &mut V? from self`
- `fn contains(&self, key: &K) -> Bool`
- `fn remove(&mut self, key: &K) -> V?`
- `fn get_or_insert[F: FnOnce() -> V](&mut self, key: K, f: F) -> &mut V from self` — Anahtar yoksa `f()` ekler; değere değiştirilebilir erişim verir.

Uyguladığı trait'ler: Clone, Default, Eq, Index, IndexMut, Show, ToJson

### struct `MapIterator[K, V]`

Uyguladığı trait'ler: Iterator

### struct `MapIterMut[K, V]`

Uyguladığı trait'ler: Iterator

### struct `MapInto[K, V]`

Uyguladığı trait'ler: Iterator

### struct `MapKeys[K, V]`

Uyguladığı trait'ler: Iterator

### struct `MapValues[K, V]`

Uyguladığı trait'ler: Iterator

### struct `Set[T]`

Yinelenmeyen değerler kümesi.

- `fn new() -> Set[T]`
- `fn len(&self) -> Int`
- `fn is_empty(&self) -> Bool`
- `fn iter(&self) -> MapKeys[T, ()]`
- `fn insert(&mut self, x: T) -> Bool` — Yeni eklendiyse true.
- `fn contains(&self, x: &T) -> Bool`
- `fn remove(&mut self, x: &T) -> Bool`
- `fn union(&self, other: &Set[T]) -> Set[T]`
- `fn intersection(&self, other: &Set[T]) -> Set[T]`
- `fn difference(&self, other: &Set[T]) -> Set[T]`

Uyguladığı trait'ler: Clone, Default, Eq, Show

### struct `Box[T]`

Heap'te tek sahipli değer. Özyinelemeli tipler için gereklidir.

- `fn new(value: T) -> Box[T]`
- `fn leak(self) -> *T` — Sahipliği bırakır; bellek artık `free` ile elle yönetilir.
- `fn into_inner(self) -> T` — Değeri kutudan çıkarır.

Uyguladığı trait'ler: Clone, Deref, DerefMut, Drop, Eq, Hash, Ord, Show

### struct `Shared[T]`

Atomik sayaçlı ortak sahiplik. İçerik yalnızca okunur; değişim için `Shared[Mutex[T]]`.

- `fn new(value: T) -> Shared[T]`
- `fn count(&self) -> Int` — Kaç sahibi var?

Uyguladığı trait'ler: Clone, Deref, Drop, Eq, Show

### struct `Future[T]`

`async fn` çağrısının sonucu; `await` ya da `task.run` ile çalışır. Çerçevesi her türden yerel tutabildiği için başka iş parçacığına geçemez.

Uyguladığı trait'ler: Drop

### tip `Int`

Diğer tamsayı tipleri (I8, I16, I32, Byte, U16, U32, U64) aynı metotlara sahiptir; `abs` ve `sign` yalnızca işaretlilerde vardır.

- `fn min_value() -> Int`
- `fn max_value() -> Int`
- `fn abs(self) -> Int` — Mutlak değer.
- `fn sign(self) -> Int` — İşaret: -1, 0 ya da 1.
- `fn min(self, other: Int) -> Int`
- `fn max(self, other: Int) -> Int`
- `fn clamp(self, low: Int, high: Int) -> Int`
- `fn pow(self, exp: Int) -> Int` — Tamsayı üs alma; taşarsa panikler (release'te sarar).
- `fn checked_add(self, other: Int) -> Int?` — Taşma olursa None döner.
- `fn checked_sub(self, other: Int) -> Int?`
- `fn checked_mul(self, other: Int) -> Int?`
- `fn wrapping_add(self, other: Int) -> Int`
- `fn wrapping_sub(self, other: Int) -> Int`
- `fn wrapping_mul(self, other: Int) -> Int`
- `fn to_string(self) -> String`

Uyguladığı trait'ler: Add, Clone, Default, Div, Eq, Hash, Mul, Neg, Ord, Rem, Show, Sub, Summable, ToJson

### tip `Float`

- `fn abs(self) -> Float`
- `fn min(self, other: Float) -> Float`
- `fn max(self, other: Float) -> Float`
- `fn clamp(self, low: Float, high: Float) -> Float`
- `fn sqrt(self) -> Float`
- `fn pow(self, exp: Float) -> Float`
- `fn floor(self) -> Float`
- `fn ceil(self) -> Float`
- `fn round(self) -> Float`
- `fn trunc(self) -> Float`
- `fn is_nan(self) -> Bool`
- `fn is_finite(self) -> Bool`
- `fn to_fixed(self, digits: Int) -> String` — Belirli ondalık basamakla metin.

Uyguladığı trait'ler: Add, Clone, Default, Div, Eq, Mul, Neg, Ord, Show, Sub, Summable, ToJson

### tip `Char`

- `fn from(code: Int) -> Char?` — Unicode kod noktasından karakter; geçersizse None.
- `fn is_letter(self) -> Bool`
- `fn is_number(self) -> Bool`
- `fn is_space(self) -> Bool`
- `fn is_upper(self) -> Bool`
- `fn is_lower(self) -> Bool`
- `fn to_upper(self) -> Char`
- `fn to_lower(self) -> Char`
- `fn digit(self) -> Int?` — '0'-'9' için 0-9.
- `fn byte_len(self) -> Int` — UTF-8'de kaç bayt tuttuğu.

Uyguladığı trait'ler: Clone, Eq, Hash, Ord, Show

### Fonksiyonlar

- `fn panic(message: &String) -> Never` — Kurtarılamaz hata: iletiyi yazar ve programı 101 koduyla bitirir.
- `fn todo() -> Never` — Henüz yazılmamış kod için yer tutucu.
- `fn assert(condition: Bool)`
- `fn assert_eq[T: Eq + Show](left: &T, right: &T)`
- `fn print[T: Show](value: &T)` — Değeri ve satır sonunu standart çıktıya yazar.
- `fn write[T: Show](value: &T)` — Satır sonu eklemeden yazar.
- `fn eprint[T: Show](value: &T)` — Standart hataya yazar.
- `fn flush()`
- `fn read_line() -> String?` — Standart girdiden bir satır okur; girdi bittiyse None.
- `fn input(prompt: &String) -> String` — Soruyu yazar, yanıtı okur.
- `fn to_string[T: Show](value: &T) -> String`
- `fn drop[T](value: T)` — Değeri hemen yok eder.
- `fn min[T: Ord](a: T, b: T) -> T`
- `fn max[T: Ord](a: T, b: T) -> T`
- `fn swap[T](a: &mut T, b: &mut T)`
- `fn replace[T](place: &mut T, value: T) -> T` — Yerine yeni değer koyar, eskisini döndürür.
- `fn fail[T](message: &String) -> Result[T, Error]` — `Err(Error.new(..))` kısaltması.

## Modül `std.mem`

### Fonksiyonlar

- `fn take[T: Default](place: &mut T) -> T` — Bellek araçları. Ham işaretçi işlemleri `unsafe` ister.
- `fn leak[T](value: T)` — Değeri yok etmeden unutur (belleği sızabilir; güvenlidir).
- `fn size[T](value: &T) -> Int` — Değerin bellekte kapladığı bayt.
- `unsafe fn allocate(n: Int) -> *Byte` — n baytlık ham bellek ayırır.
- `unsafe fn release(p: *Byte)`

## Modül `std.fs`

### Fonksiyonlar

- `fn read(path: &String) -> Result[String, Error]` — Dosyayı UTF-8 metin olarak okur.
- `fn read_bytes(path: &String) -> Result[List[Byte], Error]`
- `fn read_lines(path: &String) -> Result[List[String], Error]`
- `fn write(path: &String, text: &String) -> Result[(), Error]` — Dosyayı oluşturur ya da üzerine yazar.
- `fn write_bytes(path: &String, data: &List[Byte]) -> Result[(), Error]`
- `fn append(path: &String, text: &String) -> Result[(), Error]` — Dosyanın sonuna ekler; yoksa oluşturur.
- `fn exists(path: &String) -> Bool`
- `fn is_file(path: &String) -> Bool`
- `fn is_dir(path: &String) -> Bool`
- `fn size(path: &String) -> Result[Int, Error]` — Bayt cinsinden boyut.
- `fn modified(path: &String) -> Result[Int, Error]` — Son değişiklik (1970'ten beri milisaniye).
- `fn remove(path: &String) -> Result[(), Error]`
- `fn create_dir(path: &String) -> Result[(), Error]` — Klasörü, eksik üst klasörleriyle oluşturur.
- `fn remove_dir(path: &String) -> Result[(), Error]` — Boş klasörü siler.
- `fn remove_dir_all(path: &String) -> Result[(), Error]` — Klasörü tüm içeriğiyle siler. Geri alınamaz.
- `fn rename(from: &String, to: &String) -> Result[(), Error]`
- `fn copy(from: &String, to: &String) -> Result[(), Error]`
- `fn list_dir(path: &String) -> Result[List[String], Error]` — Klasördeki girdi adları (sıralı).
- `fn join(a: &String, b: &String) -> String` — Yol parçalarını '/' ile birleştirir.
- `fn file_name(path: &String) -> String` — Yolun son parçası.
- `fn extension(path: &String) -> String?` — Uzantı (noktasız); yoksa None.

## Modül `std.math`

### Sabitler

- `const PI`
- `const E`
- `const TAU`

### Fonksiyonlar

- `fn sine(x: Float) -> Float` — Açılar radyandır.
- `fn cosine(x: Float) -> Float`
- `fn tangent(x: Float) -> Float`
- `fn arcsin(x: Float) -> Float`
- `fn arccos(x: Float) -> Float`
- `fn arctan(x: Float) -> Float`
- `fn angle(y: Float, x: Float) -> Float` — (x, y) noktasının açısı.
- `fn exponential(x: Float) -> Float`
- `fn ln(x: Float) -> Float` — Doğal logaritma.
- `fn lg2(x: Float) -> Float`
- `fn lg10(x: Float) -> Float`
- `fn sqrt(x: Float) -> Float`
- `fn cube_root(x: Float) -> Float`
- `fn hypotenuse(x: Float, y: Float) -> Float` — Dik üçgenin hipotenüsü.
- `fn radians(degrees: Float) -> Float`
- `fn degrees(radians: Float) -> Float`
- `fn gcd(a: Int, b: Int) -> Int` — En büyük ortak bölen.
- `fn lcm(a: Int, b: Int) -> Int` — En küçük ortak kat.
- `fn is_prime(n: Int) -> Bool`
- `fn factorial(n: Int) -> Int?`
- `fn mean(v: &List[Float]) -> Float?` — Ortalama; liste boşsa None.

## Modül `std.time`

### struct `Timer`

Geçen süreyi ölçmek için kronometre.

- `fn start() -> Timer`
- `fn elapsed_ns(&self) -> Int`
- `fn elapsed_ms(&self) -> Float`

Uyguladığı trait'ler: Clone

### struct `DateTime`

Miladi takvimde tarih ve saat (saat dilimi içermez; `now` UTC verir).

Alanlar: `year: Int`, `month: Int`, `day: Int`, `hour: Int`, `minute: Int`, `second: Int`

- `fn now() -> DateTime`
- `fn new(year: Int, month: Int, day: Int, hour: Int, minute: Int, second: Int) -> Result[DateTime, Error]` — Geçersiz tarihte hata döner.
- `fn date(year: Int, month: Int, day: Int) -> Result[DateTime, Error]`
- `fn from_unix(secs: Int) -> DateTime` — Unix saniyesinden.
- `fn to_unix(&self) -> Int`
- `fn weekday(&self) -> Int` — 1 pazartesi ... 7 pazar.
- `fn weekday_name(&self) -> String`
- `fn add_days(&self, n: Int) -> DateTime`
- `fn add_seconds(&self, n: Int) -> DateTime`
- `fn days_since(&self, other: &DateTime) -> Int` — İki tarih arasındaki gün farkı (self - other).
- `fn parse(s: &String) -> Result[DateTime, Error]` — `YYYY-AA-GG` ya da `YYYY-AA-GG SS:DD:ss` metnini okur.

Uyguladığı trait'ler: Clone, Eq, Hash, Ord, Show

### Fonksiyonlar

- `fn now_ms() -> Int` — 1970-01-01 UTC'den beri milisaniye.
- `fn sleep(ms: Int)`
- `fn is_leap_year(y: Int) -> Bool`
- `fn days_in_month(year: Int, month: Int) -> Int`

## Modül `std.net`

### struct `Connection`

Açık TCP bağlantısı; kapsamdan çıkınca kapanır.

- `fn open(host: &String, port: Int) -> Result[Connection, Error]`
- `fn write(&mut self, text: &String) -> Result[(), Error]`
- `fn read_bytes(&mut self) -> Result[List[Byte], Error]` — Tek seferde gelen baytlar; boş liste karşı tarafın kapattığını gösterir.
- `fn read_line(&mut self) -> Result[String?, Error]` — '\n'e kadar okur (satır sonu hariç); bağlantı bittiyse None. Satır en çok 1 MB olabilir.
- `fn read_all(&mut self) -> Result[String, Error]` — Bağlantı kapanana dek tümünü okur.
- `fn set_timeout(&mut self, ms: Int) -> Result[(), Error]` — Okuma/yazma zaman aşımı; 0 sınırsız.
- `fn finish(&mut self) -> Result[(), Error]` — Yazma yönünü kapatır (karşı taraf dosya sonu görür).
- `fn peer(&self) -> Result[String, Error]`

Uyguladığı trait'ler: Drop

### struct `Listener`

Gelen bağlantıları dinleyen soket.

- `fn bind(host: &String, port: Int) -> Result[Listener, Error]` — port 0 verilirse sistem boş bir port seçer (`port()` ile öğrenilir).
- `fn accept(&self) -> Result[Connection, Error]`
- `fn port(&self) -> Result[Int, Error]`

Uyguladığı trait'ler: Drop

### struct `AsyncConnection`

`await` ile kullanılan bağlantı; çoğaltılabilir, son kopya bırakılınca kapanır. `task.timeout` ile kesilen okuma veri yitirmez.

- `fn open(host: &String, port: Int) -> Future[Result[AsyncConnection, Error]]`
- `fn write(&self, text: &String) -> Future[Result[(), Error]]`
- `fn read_bytes(&self) -> Future[Result[List[Byte], Error]]` — Tek seferde gelen baytlar; boş liste karşı tarafın kapattığını gösterir.
- `fn read_line(&self) -> Future[Result[String?, Error]]` — '\n'e kadar okur; bağlantı bittiyse None.
- `fn read_all(&self) -> Future[Result[String, Error]]` — Bağlantı kapanana dek tümünü okur.
- `fn finish(&self) -> Result[(), Error]` — Yazma yönünü kapatır (karşı taraf dosya sonu görür).
- `fn peer(&self) -> Result[String, Error]`

Uyguladığı trait'ler: Clone

### struct `AsyncListener`

`await l.accept()` ile bağlantı bekleyen dinleyici.

- `fn bind(host: &String, port: Int) -> Result[AsyncListener, Error]` — port 0 verilirse sistem boş bir port seçer.
- `fn port(&self) -> Result[Int, Error]`
- `fn accept(&self) -> Future[Result[AsyncConnection, Error]]`

Uyguladığı trait'ler: Clone

### struct `Response`

Alanlar: `status: Int`, `headers: Map[String, String]`, `body: String`

### Fonksiyonlar

- `fn http_get(url: &String) -> Result[Response, Error]` — Şifresiz HTTP GET (`http://`). HTTPS desteklenmez.
- `fn http_get_async(url: &String) -> Future[Result[Response, Error]]` — `http_get`in `await` ile kullanılanı. Süre sınırı için `task.timeout` ile sarın.

## Modül `std.task`

### struct `Task[T]`

Arka planda ilerleyen görev. Bırakılırsa görev sürer.

- `fn join(self) -> Future[T]` — Görevin sonucunu bekler: `await t.join()`.

### Fonksiyonlar

- `fn run[T](f: Future[T]) -> T` — Görevi sonuna kadar çalıştırır; beklerken işlemciyi bırakır. `spawn` ile açılan görevler de birlikte ilerler; ana görev bitince kalanlar iptal edilir.
- `fn spawn[T: Owned](f: Future[T]) -> Task[T]` — Görevi arka planda başlatır; `async` kod içinden çağrılmalıdır.
- `async fn blocking[T: Send + Owned, F: FnOnce() -> T + Send + Owned](f: F) -> T` — Engelleyen işi (dosya, uzun hesap) ayrı iş parçacığında çalıştırır; öteki görevler sürer.
- `async fn ready(fd: Int, write: Bool)` — Soket hazır olana dek bekler (yalnızca std için).
- `async fn yield_now()` — Sırayı diğer görevlere bırakır.
- `async fn sleep(ms: Int)` — İş parçacığını kilitlemeden bekler.
- `async fn all[T: Owned](tasks: List[Future[T]]) -> List[T]` — Tüm görevleri birlikte yürütür; sonuçlar verilen sıradadır.
- `async fn both[A: Owned, B: Owned](a: Future[A], b: Future[B]) -> (A, B)` — İki farklı tipte görevi birlikte yürütür.
- `async fn timeout[T: Owned](ms: Int, f: Future[T]) -> T?` — Süre dolarsa None döner ve görevi iptal eder (yerelleri yok edilir).

## Modül `std.thread`

### struct `Thread[T]`

Çalışan iş parçacığı; `join` ile sonucu alınır. Bırakılırsa arka planda sürer.

- `fn join(self) -> T` — Bitmesini bekler ve sonucu döndürür.

Uyguladığı trait'ler: Drop

### struct `Mutex[T]`

Karşılıklı dışlama kilidi. Değere yalnızca `lock()` ile erişilir.

- `fn new(value: T) -> Mutex[T]`
- `fn lock(&self) -> Guard[T]` — Kilidi alır; dönen koruyucu kapsamdan çıkınca kilit bırakılır.
- `fn try_lock(&self) -> Guard[T]?`

Uyguladığı trait'ler: Drop

### struct `Guard[T]`

- `fn wait(&mut self)` — Kilidi bırakıp `notify` bekler, sonra kilidi geri alır.
- `fn notify(&self)` — Bu kilitte bekleyenleri uyandırır.

Uyguladığı trait'ler: Deref, DerefMut, Drop

### struct `Sender[T]`

Kanalın gönderen ucu; çoğaltılabilir.

- `fn send(&self, value: T)`

Uyguladığı trait'ler: Clone, Drop

### struct `Receiver[T]`

Kanalın alan ucu.

- `fn receive(&self) -> T?` — Sıradaki değer; tüm göndericiler kapandıysa None. Gerekirse bekler.
- `fn try_receive(&self) -> T?` — Beklemeden dener.

Uyguladığı trait'ler: Iterator

### struct `Atomic`

Kilitsiz, iş parçacığı güvenli sayaç.

- `fn new(n: Int) -> Atomic`
- `fn add(&self, n: Int) -> Int` — Ekler, eski değeri döndürür.
- `fn load(&self) -> Int`
- `fn store(&self, n: Int)`
- `fn swap_if(&self, old: Int, new: Int) -> Bool` — Değer `old` ise `new` yazar; başarılıysa true.

Uyguladığı trait'ler: Drop

### struct `Scope`

`scope` içinde iş parçacığı açmaya yarar.

- `fn spawn[T: SendRef, F: FnOnce() -> T + SendRef](&self, f: F) -> ScopedThread[T]` — Kapanıştaki referanslar kapsamdan uzun yaşamalıdır.

### struct `ScopedThread[T]`

Kapsam içinde başlatılan iş parçacığı.

- `fn join(self) -> T` — Bitmesini bekler ve sonucu döndürür.

### trait `ParIterator[T]`

Birden çok çekirdekte işlenen dizi: `liste.par_iter()`, `(0..n).par_iter()`. Kapanışlar her iş parçacığına kopyalanır; dışarıyı değiştiren kapanış derlenmez.

- `fn par_len(&self) -> Int`
- `fn feed[G: Fn(T) -> ()](&self, from: Int, to: Int, g: G)` — [from, to) aralığındaki elemanları sırayla `g`ye verir.
- `fn map[U, F: Fn(T) -> U + Copy + SendRef](self, f: F) -> ParMapped[Self, F]`
- `fn filter[F: Fn(&T) -> Bool + Copy + SendRef](self, f: F) -> ParFiltered[Self, F]`

### struct `ParSlice[T]`

Uyguladığı trait'ler: ParIterator

### struct `ParRange`

Uyguladığı trait'ler: ParIterator

### struct `ParMapped[I, F]`

Uyguladığı trait'ler: ParIterator

### struct `ParFiltered[I, F]`

Uyguladığı trait'ler: ParIterator

### trait `ParRun[T]`

Paralel dizilerin sonuç metotları.

- `fn collect(self) -> List[T]` — Sonuçlar özgün sıradadır.
- `fn for_each[F: Fn(T) -> () + Copy + SendRef](self, f: F)`
- `fn count(self) -> Int`
- `fn any[F: Fn(T) -> Bool + Copy + SendRef](self, f: F) -> Bool`
- `fn all[F: Fn(T) -> Bool + Copy + SendRef](self, f: F) -> Bool`

### trait `ParReduce[T]`

- `fn reduce[F: Fn(T, T) -> T + Copy + SendRef](self, init: T, f: F) -> T` — `f` birleşmeli, `init` etkisiz eleman olmalıdır (toplama için 0, çarpma için 1).

### trait `ParSum[N]`

- `fn sum(self) -> N`

### trait `ParMinMax[T]`

- `fn min(self) -> T?`
- `fn max(self) -> T?`

### Fonksiyonlar

- `fn spawn[T: Send, F: FnOnce() -> T + Send](f: F) -> Thread[T]` — Yeni iş parçacığı başlatır. Kapanış yalnızca sahipli değer taşıyabilir (`move`).
- `fn cpu_count() -> Int`
- `fn sleep(ms: Int)`
- `fn channel[T]() -> (Sender[T], Receiver[T])` — İş parçacıkları arasında sınırsız kuyruk.
- `fn scope[R, F: FnOnce(&Scope) -> R](f: F) -> R` — Kapsam: içinde `s.spawn` ile açılan iş parçacıkları çevredeki değişkenleri ödünç alabilir. Hepsi bitmeden dönmez.

## Modül `std.json`

### enum `Json`

JSON okuma ve yazma.

Varyantlar: `Null`, `Bool(Bool)`, `Number(Float)`, `Text(String)`, `Array(List[Json])`, `Object(Map[String, Json])`

- `fn get(&self, key: &String) -> &Json? from self` — Nesne alanı; yoksa ya da nesne değilse None.
- `fn at(&self, i: Int) -> &Json?`
- `fn as_text(&self) -> &String?`
- `fn as_number(&self) -> Float?`
- `fn as_int(&self) -> Int?` — Yalnızca kesirsiz sayılar.
- `fn as_bool(&self) -> Bool?`
- `fn as_array(&self) -> &List[Json]?`
- `fn as_object(&self) -> &Map[String, Json]?`
- `fn pretty(&self) -> String` — Girintili, okunaklı metin.

Uyguladığı trait'ler: Clone, Eq, Show, ToJson

### trait `ToJson`

JSON'a çevrilebilen tipler.

- `fn to_json(&self) -> Json`

### Fonksiyonlar

- `fn object(fields: List[(String, Json)]) -> Json` — Nesne kurmayı kolaylaştırır: `object([("ad", "x".to_json())])`
- `fn parse(text: &String) -> Result[Json, Error]` — JSON metnini ayrıştırır. Hata iletisi satır ve sütun içerir.

## Modül `std.os`

### struct `Output`

Alanlar: `code: Int`, `stdout: String`, `stderr: String`

Uyguladığı trait'ler: Show

### Fonksiyonlar

- `fn args() -> List[String]` — Program adından sonraki komut satırı argümanları.
- `fn env(name: &String) -> String?`
- `fn current_dir() -> Result[String, Error]`
- `fn name() -> String`
- `fn process_id() -> Int`
- `fn exit(code: Int) -> Never` — Programı hemen bitirir; kapsam sonu temizlikleri çalışmaz.
- `fn run(program: &String, args: &List[String]) -> Result[Output, Error]` — Programı çalıştırıp bitmesini bekler. Kabuk kullanılmaz; argümanlar olduğu gibi iletilir.

## Modül `std.random`

### struct `Random`

- `fn new() -> Random` — İşletim sisteminden tohumlanır.
- `fn seeded(seed: Int) -> Random` — Aynı tohum hep aynı diziyi üretir.
- `fn bits(&mut self) -> U64`
- `fn int(&mut self, low: Int, high: Int) -> Int` — [low, high) aralığında yansız tamsayı.
- `fn float(&mut self) -> Float` — [0, 1) aralığında.
- `fn bool(&mut self) -> Bool`
- `fn shuffle[T](&mut self, l: &mut List[T])`
- `fn pick[T](&mut self, l: &List[T]) -> &T? from l` — Listeden rastgele bir eleman; liste boşsa None.

### Fonksiyonlar

- `fn secure_int() -> Int` — İşletim sisteminin güvenli kaynağından 64 bit.

