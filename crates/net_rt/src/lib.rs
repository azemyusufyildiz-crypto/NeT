//! NeT çalışma zamanı: derlenen programların işletim sistemiyle konuştuğu ince katman.
//! Dilin geri kalanı (koleksiyonlar, metin, JSON...) NeT'in kendisiyle yazılmıştır.
//!
//! Kural: tamsayılar i64, işaretçiler ham. Hata durumunda -1 döner ve ileti
//! iş parçacığına özel alanda saklanır (`y_last_error`).
#![allow(clippy::missing_safety_doc)]
#[path = "../../net/src/dil.rs"]
mod dil;
#[cfg(target_pointer_width = "64")]
mod ayir;
mod tls;
use std::cell::RefCell;
use std::ffi::{c_char, c_void, CStr};
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::fd::{FromRawFd, IntoRawFd};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

extern "C" {
    fn malloc(n: usize) -> *mut c_void;
    fn free(p: *mut c_void);
}

/// NeT `String` ile aynı yerleşim; cap 0 ise statik veridir.
#[repr(C)]
pub struct YStr {
    ptr: *mut u8,
    len: i64,
    cap: i64,
}

static ARGS: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
static OUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static TTY: OnceLock<bool> = OnceLock::new();
thread_local!(static ERR: RefCell<String> = const { RefCell::new(String::new()) });

unsafe fn bytes<'a>(p: *const u8, n: i64) -> &'a [u8] {
    if n <= 0 { &[] } else { std::slice::from_raw_parts(p, n as usize) }
}
unsafe fn text(p: *const u8, n: i64) -> String {
    String::from_utf8_lossy(bytes(p, n)).into_owned()
}
unsafe fn give(out: *mut YStr, b: &[u8]) {
    let p = if b.is_empty() { std::ptr::NonNull::dangling().as_ptr() } else { malloc(b.len()) as *mut u8 };
    if p.is_null() {
        std::process::abort();
    }
    std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
    out.write(YStr { ptr: p, len: b.len() as i64, cap: b.len() as i64 });
}
fn fail(e: impl std::fmt::Display) -> i64 {
    ERR.with(|x| *x.borrow_mut() = e.to_string());
    -1
}
fn io(e: std::io::Error) -> i64 {
    use std::io::ErrorKind::*;
    let m = match e.kind() {
        NotFound => "bulunamadı",
        PermissionDenied => "izin reddedildi",
        AlreadyExists => "zaten var",
        ConnectionRefused => "bağlantı reddedildi",
        ConnectionReset => "bağlantı karşı tarafça kesildi",
        TimedOut | WouldBlock => "zaman aşımı",
        AddrInUse => "adres kullanımda",
        _ => return fail(e),
    };
    fail(dil::rt(m, false))
}
fn unit(r: std::io::Result<()>) -> i64 {
    r.map_or_else(io, |_| 0)
}

#[no_mangle]
pub unsafe extern "C" fn y_last_error(out: *mut YStr) {
    ERR.with(|e| give(out, e.borrow().as_bytes()));
}

/// Kütüphanenin Türkçe iletisini seçili dile çevirir.
#[no_mangle]
pub unsafe extern "C" fn y_local(p: *const u8, n: i64, out: *mut YStr) {
    give(out, dil::rt(&text(p, n), true).as_bytes());
}

// ---------------------------------------------------------------- süreç

#[no_mangle]
pub unsafe extern "C" fn y_init(argc: i32, argv: *const *const c_char) {
    let v = (0..argc as usize).map(|i| CStr::from_ptr(*argv.add(i)).to_bytes().to_vec()).collect();
    let _ = ARGS.set(v);
    let _ = TTY.set(std::io::IsTerminal::is_terminal(&std::io::stdout()));
}
#[no_mangle]
pub extern "C" fn y_exit_flush(code: i32) -> i32 {
    y_flush();
    code
}
#[no_mangle]
pub extern "C" fn y_exit(code: i64) {
    y_flush();
    std::process::exit(code as i32)
}
#[no_mangle]
pub unsafe extern "C" fn y_panic(p: *const u8, n: i64, loc: *const c_char) {
    y_flush();
    let t = std::thread::current();
    let who = t.name().filter(|n| *n != "main").map(|n| format!(" ({n})")).unwrap_or_default();
    let l = if loc.is_null() { dil::rt("<bilinmiyor>", false).into() } else { CStr::from_ptr(loc).to_string_lossy() };
    // Kütüphanenin iletileri 1 baytıyla başlar ve çevrilir; programın kendi iletisi olduğu gibi yazılır.
    let m = text(p, n);
    let m = m.strip_prefix('\u{1}').map_or(m.clone(), |m| dil::rt(m, false));
    let _ = writeln!(std::io::stderr(), "{}{who}: {m}\n  --> {l}", dil::rt("panik", false));
    std::process::exit(101)
}
#[no_mangle]
pub extern "C" fn y_test_index() -> i64 {
    ARGS.get().and_then(|a| a.get(1)).and_then(|s| std::str::from_utf8(s).ok()?.parse().ok()).unwrap_or(-1)
}
#[no_mangle]
pub extern "C" fn y_args_len() -> i64 {
    ARGS.get().map_or(0, |a| a.len() as i64)
}
#[no_mangle]
pub unsafe extern "C" fn y_arg(i: i64, out: *mut YStr) {
    let e = vec![];
    let a = ARGS.get().and_then(|a| a.get(i as usize)).unwrap_or(&e);
    give(out, String::from_utf8_lossy(a).as_bytes());
}
#[no_mangle]
pub unsafe extern "C" fn y_env_get(p: *const u8, n: i64, out: *mut YStr) -> i64 {
    match std::env::var_os(text(p, n)) {
        Some(v) => {
            give(out, v.to_string_lossy().as_bytes());
            1
        }
        None => 0,
    }
}
#[no_mangle]
pub unsafe extern "C" fn y_cwd(out: *mut YStr) -> i64 {
    match std::env::current_dir() {
        Ok(d) => {
            give(out, d.to_string_lossy().as_bytes());
            0
        }
        Err(e) => io(e),
    }
}
#[no_mangle]
pub unsafe extern "C" fn y_os_name(out: *mut YStr) {
    give(out, std::env::consts::OS.as_bytes());
}
#[no_mangle]
pub extern "C" fn y_pid() -> i64 {
    std::process::id() as i64
}
/// `args`: '\0' ile ayrılmış program ve argümanlar. Kabuk kullanılmaz.
#[no_mangle]
pub unsafe extern "C" fn y_run(p: *const u8, n: i64, stdout: *mut YStr, stderr: *mut YStr) -> i64 {
    let s = text(p, n);
    let mut it = s.split('\0');
    y_flush();
    match std::process::Command::new(it.next().unwrap_or("")).args(it).output() {
        Ok(o) => {
            give(stdout, String::from_utf8_lossy(&o.stdout).as_bytes());
            give(stderr, String::from_utf8_lossy(&o.stderr).as_bytes());
            o.status.code().unwrap_or(255) as i64
        }
        Err(e) => {
            io(e);
            -1
        }
    }
}

// ---------------------------------------------------------------- giriş/çıkış

#[no_mangle]
pub unsafe extern "C" fn y_write(fd: i64, p: *const u8, n: i64) {
    let b = bytes(p, n);
    if fd == 2 {
        y_flush();
        let _ = std::io::stderr().write_all(b);
        return;
    }
    let mut o = OUT.lock().unwrap();
    o.extend_from_slice(b);
    if o.len() > 1 << 16 || (*TTY.get().unwrap_or(&false) && b.contains(&b'\n')) {
        let _ = std::io::stdout().write_all(&o);
        let _ = std::io::stdout().flush();
        o.clear();
    }
}
#[no_mangle]
pub extern "C" fn y_flush() {
    if let Ok(mut o) = OUT.lock() {
        let _ = std::io::stdout().write_all(&o);
        let _ = std::io::stdout().flush();
        o.clear();
    }
}
/// 1: satır okundu, 0: girdi bitti, -1: hata
#[no_mangle]
pub unsafe extern "C" fn y_read_line(out: *mut YStr) -> i64 {
    y_flush();
    let mut v = vec![];
    match std::io::stdin().lock().read_until(b'\n', &mut v) {
        Ok(0) => 0,
        Ok(_) => {
            while matches!(v.last(), Some(b'\n' | b'\r')) {
                v.pop();
            }
            give(out, String::from_utf8_lossy(&v).as_bytes());
            1
        }
        Err(e) => io(e),
    }
}

// ---------------------------------------------------------------- sayı ve karakter

#[no_mangle]
pub unsafe extern "C" fn y_float_show(f: f64, prec: i64, out: *mut YStr) {
    let s = if prec >= 0 {
        format!("{f:.*}", prec as usize)
    } else if f.is_finite() && f != 0.0 && !(1e-5..1e16).contains(&f.abs()) {
        format!("{f:e}")
    } else {
        format!("{f:?}")
    };
    give(out, s.as_bytes());
}
#[no_mangle]
pub unsafe extern "C" fn y_float_parse(p: *const u8, n: i64, out: *mut f64) -> i64 {
    match std::str::from_utf8(bytes(p, n)).ok().and_then(|s| s.parse().ok()) {
        Some(f) => {
            out.write(f);
            1
        }
        None => 0,
    }
}
fn ch(c: i32) -> char {
    char::from_u32(c as u32).unwrap_or('\u{fffd}')
}
#[no_mangle]
pub extern "C" fn y_char_upper(c: i32) -> i32 {
    let mut u = ch(c).to_uppercase();
    if u.len() == 1 { u.next().unwrap() as i32 } else { c }
}
#[no_mangle]
pub extern "C" fn y_char_lower(c: i32) -> i32 {
    if c == 'İ' as i32 {
        return 'i' as i32;
    }
    let mut u = ch(c).to_lowercase();
    if u.len() == 1 { u.next().unwrap() as i32 } else { c }
}
/// Bit alanı: 1 harf, 2 rakam, 4 boşluk, 8 büyük, 16 küçük
#[no_mangle]
pub extern "C" fn y_char_class(c: i32) -> i64 {
    let c = ch(c);
    c.is_alphabetic() as i64
        | (c.is_numeric() as i64) << 1
        | (c.is_whitespace() as i64) << 2
        | (c.is_uppercase() as i64) << 3
        | (c.is_lowercase() as i64) << 4
}
#[no_mangle]
pub unsafe extern "C" fn y_utf8_valid(p: *const u8, n: i64) -> i64 {
    std::str::from_utf8(bytes(p, n)).is_ok() as i64
}

// ---------------------------------------------------------------- dosya sistemi

#[no_mangle]
pub unsafe extern "C" fn y_fs_read(p: *const u8, n: i64, out: *mut YStr) -> i64 {
    match std::fs::read(text(p, n)) {
        Ok(b) => {
            give(out, &b);
            0
        }
        Err(e) => io(e),
    }
}
#[no_mangle]
pub unsafe extern "C" fn y_fs_write(p: *const u8, n: i64, d: *const u8, dn: i64, append: i64) -> i64 {
    let mut o = std::fs::OpenOptions::new();
    o.create(true).write(true);
    if append == 1 { o.append(true) } else { o.truncate(true) };
    unit(o.open(text(p, n)).and_then(|mut f| f.write_all(bytes(d, dn))))
}
/// `mode` 0: oku, 1: baştan yaz, 2: sonuna ekle. Dosya tanıtıcısını verir.
#[no_mangle]
pub unsafe extern "C" fn y_file_open(p: *const u8, n: i64, mode: i64) -> i64 {
    let mut o = std::fs::OpenOptions::new();
    match mode {
        0 => o.read(true),
        1 => o.create(true).write(true).truncate(true),
        _ => o.create(true).append(true),
    };
    // Klasör okumak için açılabilir ama okunamaz; hata açarken verilir.
    let r = o.open(text(p, n)).and_then(|f| if f.metadata()?.is_dir() { Err(std::io::Error::from_raw_os_error(21)) } else { Ok(f) });
    r.map_or_else(io, |f| f.into_raw_fd() as i64)
}
unsafe fn with_file<R>(fd: i64, f: impl FnOnce(&mut std::fs::File) -> R) -> R {
    f(&mut std::mem::ManuallyDrop::new(std::fs::File::from_raw_fd(fd as i32)))
}
#[no_mangle]
pub unsafe extern "C" fn y_file_read(fd: i64, buf: *mut u8, n: i64) -> i64 {
    let b = std::slice::from_raw_parts_mut(buf, n as usize);
    with_file(fd, |f| retry(|| f.read(b))).map_or_else(io, |n| n as i64)
}
#[no_mangle]
pub unsafe extern "C" fn y_file_write(fd: i64, p: *const u8, n: i64) -> i64 {
    unit(with_file(fd, |f| f.write_all(bytes(p, n))))
}
#[no_mangle]
pub unsafe extern "C" fn y_file_seek(fd: i64, at: i64) -> i64 {
    with_file(fd, |f| std::io::Seek::seek(f, std::io::SeekFrom::Start(at as u64))).map_or_else(io, |_| 0)
}
#[no_mangle]
pub unsafe extern "C" fn y_file_close(fd: i64) {
    drop(std::fs::File::from_raw_fd(fd as i32));
}
/// 0: yok, 1: dosya, 2: klasör
#[no_mangle]
pub unsafe extern "C" fn y_fs_kind(p: *const u8, n: i64) -> i64 {
    std::fs::metadata(text(p, n)).map_or(0, |m| if m.is_dir() { 2 } else { 1 })
}
#[no_mangle]
pub unsafe extern "C" fn y_fs_size(p: *const u8, n: i64) -> i64 {
    std::fs::metadata(text(p, n)).map_or_else(io, |m| m.len() as i64)
}
#[no_mangle]
pub unsafe extern "C" fn y_fs_modified(p: *const u8, n: i64) -> i64 {
    match std::fs::metadata(text(p, n)).and_then(|m| m.modified()) {
        Ok(t) => t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64),
        Err(e) => io(e),
    }
}
/// op 0: dosya sil, 1: klasör oluştur (üstlerle), 2: boş klasör sil, 3: klasörü içeriğiyle sil
#[no_mangle]
pub unsafe extern "C" fn y_fs_op(op: i64, p: *const u8, n: i64) -> i64 {
    let p = text(p, n);
    unit(match op {
        0 => std::fs::remove_file(p),
        1 => std::fs::create_dir_all(p),
        2 => std::fs::remove_dir(p),
        _ => std::fs::remove_dir_all(p),
    })
}
/// op 0: taşı, 1: kopyala
#[no_mangle]
pub unsafe extern "C" fn y_fs_op2(op: i64, a: *const u8, an: i64, b: *const u8, bn: i64) -> i64 {
    let (a, b) = (text(a, an), text(b, bn));
    unit(if op == 0 { std::fs::rename(a, b) } else { std::fs::copy(a, b).map(|_| ()) })
}
/// Girdi adları '\0' ile ayrılır, sıralıdır.
#[no_mangle]
pub unsafe extern "C" fn y_fs_list(p: *const u8, n: i64, out: *mut YStr) -> i64 {
    match std::fs::read_dir(text(p, n)) {
        Ok(d) => {
            let mut v: Vec<String> = d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            give(out, v.join("\0").as_bytes());
            v.len() as i64
        }
        Err(e) => io(e),
    }
}

// ---------------------------------------------------------------- zaman ve rastgelelik

#[no_mangle]
pub extern "C" fn y_now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
#[no_mangle]
pub extern "C" fn y_mono_ns() -> i64 {
    static S: OnceLock<Instant> = OnceLock::new();
    S.get_or_init(Instant::now).elapsed().as_nanos() as i64
}
#[no_mangle]
pub extern "C" fn y_sleep_ms(ms: i64) {
    y_flush();
    std::thread::sleep(Duration::from_millis(ms.max(0) as u64));
}
/// İşletim sisteminin güvenli rastgele kaynağından 64 bit.
#[no_mangle]
pub extern "C" fn y_entropy() -> i64 {
    let mut b = [0u8; 8];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_ok() {
        return i64::from_ne_bytes(b);
    }
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish() as i64
}

/// Karma tablo tohumu. İş parçacığı başına bir kez `y_entropy` okunur, sonrası SplitMix64 ile
/// türetilir. Gizli sayı üretmek için değildir.
#[no_mangle]
pub extern "C" fn y_seed() -> i64 {
    thread_local!(static S: std::cell::Cell<u64> = std::cell::Cell::new(y_entropy() as u64));
    let n = S.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
    S.set(n);
    let z = (n ^ (n >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)) as i64
}

// ---------------------------------------------------------------- iş parçacıkları

#[repr(C)]
pub struct DynFn {
    data: *mut u8,
    vt: *const [unsafe extern "C" fn(*mut u8); 2],
}
struct SendPtr(*mut DynFn);
unsafe impl Send for SendPtr {}

/// `f`: heap'teki `Fn()` değerinin adresi. Dönüş: tutamak ya da 0.
#[no_mangle]
pub unsafe extern "C" fn y_thread_spawn(f: *mut DynFn) -> *mut u8 {
    let p = SendPtr(f);
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let r = std::thread::Builder::new().name(dil::rt(&format!("iş parçacığı {n}"), false)).stack_size(4 << 20).spawn(move || {
        let p = p;
        let f = p.0.read();
        ((*f.vt)[1])(f.data);
        ((*f.vt)[0])(f.data);
        free(p.0 as *mut c_void);
    });
    match r {
        Ok(h) => Box::into_raw(Box::new(h)) as *mut u8,
        Err(e) => {
            fail(e);
            std::ptr::null_mut()
        }
    }
}
#[no_mangle]
pub unsafe extern "C" fn y_thread_join(h: *mut u8) {
    let _ = Box::from_raw(h as *mut std::thread::JoinHandle<()>).join();
}
#[no_mangle]
pub unsafe extern "C" fn y_thread_detach(h: *mut u8) {
    drop(Box::from_raw(h as *mut std::thread::JoinHandle<()>));
}
#[no_mangle]
pub extern "C" fn y_cpu_count() -> i64 {
    // Sorgu sistem dosyalarını okur (~0,1 ms); sonuç program boyunca saklanır.
    static N: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get() as i64))
}

/// Kilit: `lock`/`unlock` ayrı çağrılar olduğundan bayrak + koşul değişkeniyle kurulur.
#[derive(Default)]
pub struct Lock {
    held: Mutex<bool>,
    free: Condvar,
    /// `y_lock_wait` / `y_lock_notify` için kuşak sayacı.
    gen: Mutex<u64>,
    signal: Condvar,
}
#[no_mangle]
pub extern "C" fn y_lock_new() -> *mut Lock {
    Box::into_raw(Box::default())
}
#[no_mangle]
pub unsafe extern "C" fn y_lock_free(l: *mut Lock) {
    drop(Box::from_raw(l));
}
#[no_mangle]
pub unsafe extern "C" fn y_lock(l: *const Lock) {
    let l = &*l;
    let mut h = l.held.lock().unwrap();
    while *h {
        h = l.free.wait(h).unwrap();
    }
    *h = true;
}
#[no_mangle]
pub unsafe extern "C" fn y_try_lock(l: *const Lock) -> i64 {
    let mut h = (*l).held.lock().unwrap();
    !std::mem::replace(&mut *h, true) as i64
}
#[no_mangle]
pub unsafe extern "C" fn y_unlock(l: *const Lock) {
    *(*l).held.lock().unwrap() = false;
    (*l).free.notify_one();
}
/// Kilidi bırakır, bildirim bekler, kilidi geri alır.
#[no_mangle]
pub unsafe extern "C" fn y_lock_wait(p: *const Lock) {
    let l = &*p;
    let g = l.gen.lock().unwrap();
    let start = *g;
    y_unlock(p);
    let mut g = g;
    while *g == start {
        g = l.signal.wait(g).unwrap();
    }
    drop(g);
    y_lock(p);
}
#[no_mangle]
pub unsafe extern "C" fn y_lock_notify(l: *const Lock) {
    *(*l).gen.lock().unwrap() += 1;
    (*l).signal.notify_all();
}

// ---------------------------------------------------------------- async yürütücü

#[repr(C)]
#[derive(Clone, Copy)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}
extern "C" {
    // nfds_t Linux'ta unsigned long, Android'de unsigned int; 64 bit hedeflerde usize ikisine de uyar.
    fn poll(fds: *mut PollFd, n: usize, timeout: i32) -> i32;
}
/// Bir `task.run` çağrısının durumu: en yakın uyanma anı, beklenen soketler, arka plan görevleri.
struct Exec {
    wake: i64,
    fds: Vec<PollFd>,
    tasks: std::collections::VecDeque<*mut u8>,
}
// `run` iç içe çağrılabilir; içteki, dıştakinin beklediklerini silmemelidir.
thread_local!(static EXEC: RefCell<Vec<Exec>> = const { RefCell::new(vec![]) });
fn exec<R>(or: R, f: impl FnOnce(&mut Exec) -> R) -> R {
    EXEC.with(|e| match e.borrow_mut().last_mut() {
        Some(e) => f(e),
        None => or,
    })
}
#[no_mangle]
pub extern "C" fn y_exec_enter() {
    EXEC.with(|e| e.borrow_mut().push(Exec { wake: i64::MAX, fds: vec![], tasks: Default::default() }));
}
#[no_mangle]
pub extern "C" fn y_exec_leave() {
    EXEC.with(|e| e.borrow_mut().pop());
}
#[no_mangle]
pub extern "C" fn y_task_push(p: *mut u8) -> i64 {
    exec(0, |e| {
        e.tasks.push_back(p);
        1
    })
}
/// Sıradaki görev; yoksa null.
#[no_mangle]
pub extern "C" fn y_task_pop() -> *mut u8 {
    exec(None, |e| e.tasks.pop_front()).unwrap_or(std::ptr::null_mut())
}
#[no_mangle]
pub extern "C" fn y_task_count() -> i64 {
    exec(0, |e| e.tasks.len() as i64)
}
#[no_mangle]
pub extern "C" fn y_wake_hint(ns: i64) {
    exec((), |e| e.wake = e.wake.min(ns));
}
/// Soket okunabilir (`write` 1 ise yazılabilir) olunca uyan.
#[no_mangle]
pub extern "C" fn y_wake_fd(fd: i64, write: i64) {
    let events = if write == 1 { 4 } else { 1 };
    exec((), |e| e.fds.push(PollFd { fd: fd as i32, events, revents: 0 }));
}
/// Kaydedilen anlardan ya da soketlerden ilki hazır olana dek uyur ve kayıtları sıfırlar.
#[no_mangle]
pub extern "C" fn y_wake_wait() {
    let (t, mut fds) = exec((0, vec![]), |e| (std::mem::replace(&mut e.wake, i64::MAX), std::mem::take(&mut e.fds)));
    if t == i64::MAX && fds.is_empty() {
        return;
    }
    let d = if t == i64::MAX { i64::MAX } else { t.saturating_sub(y_mono_ns()) };
    if d <= 0 {
        return;
    }
    y_flush();
    if fds.is_empty() {
        std::thread::sleep(Duration::from_nanos(d as u64));
    } else {
        let ms = if t == i64::MAX { -1 } else { (d / 1_000_000 + 1).min(i32::MAX as i64) as i32 };
        // Hata ya da sinyal kesmesi zararsızdır: görevler yeniden yoklanır.
        unsafe { poll(fds.as_mut_ptr(), fds.len(), ms) };
    }
}
/// Bağlı iki uç açar; bir ucun kapanması ötekini okunabilir yapar.
#[no_mangle]
pub unsafe extern "C" fn y_pipe(a: *mut i64, b: *mut i64) -> i64 {
    match std::os::unix::net::UnixStream::pair().and_then(|(x, y)| x.set_nonblocking(true).map(|_| (x, y))) {
        Ok((x, y)) => {
            *a = x.into_raw_fd() as i64;
            *b = y.into_raw_fd() as i64;
            0
        }
        Err(e) => io(e),
    }
}

// ---------------------------------------------------------------- ağ

unsafe fn with_stream<R>(fd: i64, f: impl FnOnce(&mut TcpStream) -> R) -> R {
    let mut s = std::mem::ManuallyDrop::new(TcpStream::from_raw_fd(fd as i32));
    f(&mut s)
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_connect(p: *const u8, n: i64, port: i64) -> i64 {
    match TcpStream::connect((text(p, n).as_str(), port as u16)) {
        Ok(s) => s.into_raw_fd() as i64,
        Err(e) => io(e),
    }
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_listen(p: *const u8, n: i64, port: i64) -> i64 {
    match TcpListener::bind((text(p, n).as_str(), port as u16)) {
        Ok(s) => s.into_raw_fd() as i64,
        Err(e) => io(e),
    }
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_accept(fd: i64) -> i64 {
    y_flush();
    let l = std::mem::ManuallyDrop::new(TcpListener::from_raw_fd(fd as i32));
    match l.accept() {
        Ok((s, _)) => s.into_raw_fd() as i64,
        Err(e) => io(e),
    }
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_port(fd: i64) -> i64 {
    let l = std::mem::ManuallyDrop::new(TcpListener::from_raw_fd(fd as i32));
    l.local_addr().map_or_else(io, |a| a.port() as i64)
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_peer(fd: i64, out: *mut YStr) -> i64 {
    match with_stream(fd, |s| s.peer_addr()) {
        Ok(a) => {
            give(out, a.to_string().as_bytes());
            0
        }
        Err(e) => io(e),
    }
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_read(fd: i64, buf: *mut u8, n: i64) -> i64 {
    y_flush();
    if n <= 0 {
        return 0;
    }
    let b = std::slice::from_raw_parts_mut(buf, n as usize);
    with_stream(fd, |s| s.read(b)).map_or_else(io, |n| n as i64)
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_write(fd: i64, p: *const u8, n: i64) -> i64 {
    unit(with_stream(fd, |s| s.write_all(bytes(p, n))))
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_timeout(fd: i64, ms: i64) -> i64 {
    let d = (ms > 0).then(|| Duration::from_millis(ms as u64));
    unit(with_stream(fd, |s| s.set_read_timeout(d).and_then(|_| s.set_write_timeout(d))))
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_close(fd: i64) {
    drop(TcpStream::from_raw_fd(fd as i32));
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_shutdown_write(fd: i64) -> i64 {
    unit(with_stream(fd, |s| s.shutdown(std::net::Shutdown::Write)))
}

/// Engellemeyen işlemler: hazır değilse -2.
fn try_io(r: std::io::Result<i64>) -> i64 {
    match r {
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => -2,
        r => r.unwrap_or_else(io),
    }
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_nonblock(fd: i64) -> i64 {
    unit(with_stream(fd, |s| s.set_nonblocking(true)))
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_try_read(fd: i64, buf: *mut u8, n: i64) -> i64 {
    if n <= 0 {
        return 0;
    }
    let b = std::slice::from_raw_parts_mut(buf, n as usize);
    try_io(with_stream(fd, |s| retry(|| s.read(b))).map(|n| n as i64))
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_try_write(fd: i64, p: *const u8, n: i64) -> i64 {
    try_io(with_stream(fd, |s| retry(|| s.write(bytes(p, n)))).map(|n| n as i64))
}
#[no_mangle]
pub unsafe extern "C" fn y_tcp_try_accept(fd: i64) -> i64 {
    let l = std::mem::ManuallyDrop::new(TcpListener::from_raw_fd(fd as i32));
    try_io(retry(|| l.accept()).and_then(|(s, _)| s.set_nonblocking(true).map(|_| s.into_raw_fd() as i64)))
}
fn retry<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    loop {
        match f() {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            r => return r,
        }
    }
}
