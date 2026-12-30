//! Küçük parçalar (1024 bayta kadar) için bellek ayırıcı.
//!
//! Derleyici programı `--wrap=malloc,calloc,realloc,free` ile bağlar; programın ve çalışma zamanının
//! çağrıları buraya gelir, büyük istekler sistemin ayırıcısına geçer. `NET_SANITIZE` ve
//! `NET_ALLOC=system` derlemelerinde kullanılmaz.
//!
//! - 16 baytlık adımlarla 64 boyut sınıfı. Bütün parçalar tek bir adres aralığından (`BASE`) gelir;
//!   aralık 64 KB'lık bloklara bölünür, her blok tek sınıfa aittir. Böylece `free` hem parçanın
//!   buradan gelip gelmediğini hem de sınıfını adresten bulur.
//! - Her iş parçacığının kendi `Heap`i vardır, olağan yolda kilit yoktur. Bir sınıfta `limit` kadar
//!   boş parça biriken iş parçacığı bunları ortak yığına bırakır: üreten ve bırakan ayrı iş
//!   parçacıklarıysa bellek sınırsız büyümez.
//! - Biten iş parçacığının `Heap`i saklanır ve sonraki yenisine verilir.
//! - Küçük parçaların belleği yeniden kullanılır ama işletim sistemine geri verilmez.
use std::ffi::{c_int, c_void};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, AtomicU8, AtomicUsize, Ordering::*};
use std::sync::{Mutex, Once};

extern "C" {
    fn __real_malloc(n: usize) -> *mut c_void;
    fn __real_calloc(a: usize, b: usize) -> *mut c_void;
    fn __real_realloc(p: *mut c_void, n: usize) -> *mut c_void;
    fn __real_free(p: *mut c_void);
    fn mmap(p: *mut c_void, n: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void;
    fn pthread_key_create(k: *mut u32, f: unsafe extern "C" fn(*mut c_void)) -> c_int;
    fn pthread_getspecific(k: u32) -> *mut c_void;
    fn pthread_setspecific(k: u32, p: *const c_void) -> c_int;
}

const MAX: usize = 1024;
const CLASSES: usize = MAX / 16 + 1;
const BLOCK: usize = 1 << 16;
const REGION: usize = 1 << 36;

/// Boş parça. En küçük parça 16 bayttır: iki işaretçi sığar.
struct Node {
    next: *mut Node,
    /// Ortak yığındaki sonraki öbek (yalnızca öbeğin ilk parçasında).
    batch: *mut Node,
}
struct Heap {
    free: [*mut Node; CLASSES],
    count: [u32; CLASSES],
    bump: [*mut u8; CLASSES],
    end: [*mut u8; CLASSES],
    next: *mut Heap,
}

static INIT: Once = Once::new();
static BASE: AtomicPtr<u8> = AtomicPtr::new(null_mut());
/// Başlatıldıktan sonra değişmez; 0: henüz hazır değil, yoksa anahtar + 1.
static KEY: AtomicUsize = AtomicUsize::new(0);
static NEXT_BLOCK: AtomicUsize = AtomicUsize::new(0);
static CLASS: [AtomicU8; REGION / BLOCK] = [const { AtomicU8::new(0) }; REGION / BLOCK];
static SHARED: [AtomicPtr<Node>; CLASSES] = [const { AtomicPtr::new(null_mut()) }; CLASSES];
static LOCK: Mutex<()> = Mutex::new(());
static IDLE: AtomicPtr<Heap> = AtomicPtr::new(null_mut());

fn limit(c: usize) -> u32 {
    (BLOCK / (c * 16)) as u32
}

/// Biten iş parçacığının `Heap`i boşa çıkar. Sonraki yıkıcılar bellek kullanırsa yeniden alınır ve
/// pthread bu fonksiyonu bir daha çağırır.
unsafe extern "C" fn release(p: *mut c_void) {
    let h = p as *mut Heap;
    let _g = LOCK.lock();
    (*h).next = IDLE.load(Relaxed);
    IDLE.store(h, Relaxed);
}

#[cold]
unsafe fn adopt() -> *mut Heap {
    INIT.call_once(|| {
        let mut k = 0;
        // PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE: yalnızca adres ayrılır.
        let p = mmap(null_mut(), REGION, 3, 0x4022, -1, 0);
        if p as isize != -1 && pthread_key_create(&mut k, release) == 0 {
            BASE.store(p as *mut u8, Release);
            KEY.store(k as usize + 1, Release);
        }
    });
    let k = KEY.load(Acquire);
    if k == 0 {
        return null_mut();
    }
    let mut h = {
        let _g = LOCK.lock();
        let h = IDLE.load(Relaxed);
        if !h.is_null() {
            IDLE.store((*h).next, Relaxed);
        }
        h
    };
    if h.is_null() {
        h = __real_calloc(1, size_of::<Heap>()) as *mut Heap;
    }
    if !h.is_null() && pthread_setspecific((k - 1) as u32, h as *const c_void) != 0 {
        release(h as *mut c_void);
        return null_mut();
    }
    h
}
#[inline(always)]
unsafe fn heap() -> *mut Heap {
    let k = KEY.load(Acquire);
    if k != 0 {
        let h = pthread_getspecific((k - 1) as u32) as *mut Heap;
        if !h.is_null() {
            return h;
        }
    }
    adopt()
}

/// Sınıfın boş parçası kalmadı: önce ortak yığından öbek, yoksa yeni blok.
#[cold]
unsafe fn refill(h: *mut Heap, c: usize) -> *mut c_void {
    if !SHARED[c].load(Relaxed).is_null() {
        let _g = LOCK.lock();
        let b = SHARED[c].load(Relaxed);
        if !b.is_null() {
            SHARED[c].store((*b).batch, Relaxed);
            (*h).free[c] = (*b).next;
            (*h).count[c] = limit(c) - 1;
            return b as *mut c_void;
        }
    }
    let i = NEXT_BLOCK.fetch_add(1, Relaxed);
    if i >= REGION / BLOCK {
        NEXT_BLOCK.store(REGION / BLOCK, Relaxed);
        return __real_malloc(c * 16);
    }
    CLASS[i].store(c as u8, Relaxed);
    let p = BASE.load(Relaxed).add(i * BLOCK);
    (*h).bump[c] = p.add(c * 16);
    (*h).end[c] = p.add(BLOCK / (c * 16) * (c * 16));
    p as *mut c_void
}
/// Parçanın sınıfı; sistemin ayırıcısından geldiyse 0.
#[inline(always)]
fn class_of(p: *mut c_void) -> usize {
    let b = BASE.load(Relaxed);
    let o = (p as usize).wrapping_sub(b as usize);
    if b.is_null() || o >= REGION { 0 } else { CLASS[o / BLOCK].load(Relaxed) as usize }
}

#[no_mangle]
pub unsafe extern "C" fn __wrap_malloc(n: usize) -> *mut c_void {
    if n > MAX {
        return __real_malloc(n);
    }
    let h = heap();
    if h.is_null() {
        return __real_malloc(n);
    }
    let c = n.div_ceil(16).max(1);
    let f = (*h).free[c];
    if !f.is_null() {
        (*h).free[c] = (*f).next;
        (*h).count[c] -= 1;
        return f as *mut c_void;
    }
    let p = (*h).bump[c];
    if p != (*h).end[c] {
        (*h).bump[c] = p.add(c * 16);
        return p as *mut c_void;
    }
    refill(h, c)
}
#[no_mangle]
pub unsafe extern "C" fn __wrap_free(p: *mut c_void) {
    let c = class_of(p);
    if c == 0 {
        return __real_free(p);
    }
    let h = heap();
    if h.is_null() {
        // Yalnızca bellek bittiğinde: parça kullanılmaz kalır.
        return;
    }
    let f = p as *mut Node;
    (*f).next = (*h).free[c];
    (*h).free[c] = f;
    (*h).count[c] += 1;
    if (*h).count[c] == limit(c) {
        (*h).free[c] = null_mut();
        (*h).count[c] = 0;
        let _g = LOCK.lock();
        (*f).batch = SHARED[c].load(Relaxed);
        SHARED[c].store(f, Relaxed);
    }
}
#[no_mangle]
pub unsafe extern "C" fn __wrap_calloc(a: usize, b: usize) -> *mut c_void {
    match a.checked_mul(b) {
        Some(n) if n <= MAX => {
            let p = __wrap_malloc(n);
            if !p.is_null() {
                std::ptr::write_bytes(p as *mut u8, 0, n);
            }
            p
        }
        _ => __real_calloc(a, b),
    }
}
#[no_mangle]
pub unsafe extern "C" fn __wrap_realloc(p: *mut c_void, n: usize) -> *mut c_void {
    let c = class_of(p);
    if c == 0 {
        return if p.is_null() { __wrap_malloc(n) } else { __real_realloc(p, n) };
    }
    if n.div_ceil(16).max(1) == c {
        return p;
    }
    let q = __wrap_malloc(n);
    if !q.is_null() {
        std::ptr::copy_nonoverlapping(p as *const u8, q as *mut u8, n.min(c * 16));
        __wrap_free(p);
    }
    q
}
