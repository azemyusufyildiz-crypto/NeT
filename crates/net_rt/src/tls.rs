//! TLS istemcisi: şifreleme işini sistemdeki OpenSSL yapar. Kütüphane ilk `https` bağlantısında
//! yüklenir; TLS kullanmayan programlar ona bağımlı olmaz.
//!
//! OpenSSL sokete dokunmaz: şifreli veri bellekteki iki BIO üzerinden taşınır. Böylece zaman aşımı,
//! SIGPIPE ve yarıda kesilen bağlantı düz TCP ile aynı yoldan ele alınır.
use super::{bytes, dil, fail, io, text, with_stream, y_flush};
use std::ffi::{c_char, c_int, c_long, c_ulong, c_void, CStr, CString};
use std::io::{Read, Write};
use std::sync::OnceLock;

type P = *mut c_void;

extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> P;
    fn dlsym(lib: P, name: *const c_char) -> P;
}

macro_rules! api {
    ($($n:ident: fn($($a:ty),*) $(-> $r:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Api { ctx: P, $($n: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        unsafe fn load(lib: P) -> Option<Api> {
            Some(Api { ctx: std::ptr::null_mut(), $($n: {
                let p = dlsym(lib, concat!(stringify!($n), "\0").as_ptr() as *const c_char);
                if p.is_null() { return None; }
                std::mem::transmute::<P, unsafe extern "C" fn($($a),*) $(-> $r)?>(p)
            },)* })
        }
    };
}
api! {
    TLS_client_method: fn() -> P;
    SSL_CTX_new: fn(P) -> P;
    SSL_CTX_set_default_verify_paths: fn(P) -> c_int;
    SSL_CTX_set_verify: fn(P, c_int, P);
    SSL_CTX_ctrl: fn(P, c_int, c_long, P) -> c_long;
    SSL_new: fn(P) -> P;
    SSL_free: fn(P);
    SSL_ctrl: fn(P, c_int, c_long, P) -> c_long;
    SSL_set1_host: fn(P, *const c_char) -> c_int;
    SSL_get0_param: fn(P) -> P;
    X509_VERIFY_PARAM_set1_ip_asc: fn(P, *const c_char) -> c_int;
    BIO_new: fn(P) -> P;
    BIO_s_mem: fn() -> P;
    BIO_free: fn(P) -> c_int;
    BIO_read: fn(P, *mut u8, c_int) -> c_int;
    BIO_write: fn(P, *const u8, c_int) -> c_int;
    SSL_set_bio: fn(P, P, P);
    SSL_connect: fn(P) -> c_int;
    SSL_read: fn(P, *mut u8, c_int) -> c_int;
    SSL_write: fn(P, *const u8, c_int) -> c_int;
    SSL_shutdown: fn(P) -> c_int;
    SSL_get_error: fn(P, c_int) -> c_int;
    SSL_get_verify_result: fn(P) -> c_long;
    X509_verify_cert_error_string: fn(c_long) -> *const c_char;
    ERR_get_error: fn() -> c_ulong;
    ERR_clear_error: fn();
    ERR_error_string_n: fn(c_ulong, *mut c_char, usize);
}
// Ortak `ctx` kurulduktan sonra değişmez; OpenSSL onu iş parçacıkları arasında paylaşabilir.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

const VERIFY_PEER: c_int = 1;
const SET_MIN_PROTO: c_int = 123;
const TLS1_2: c_long = 0x0303;
const SET_HOSTNAME: c_int = 55;
const WANT_READ: c_int = 2;
const ZERO_RETURN: c_int = 6;

fn api() -> Option<&'static Api> {
    static A: OnceLock<Option<Api>> = OnceLock::new();
    A.get_or_init(|| unsafe {
        for n in [c"libssl.so.3", c"libssl.so.4", c"libssl.so"] {
            let lib = dlopen(n.as_ptr(), 2);
            if lib.is_null() {
                continue;
            }
            let Some(mut a) = load(lib) else { continue };
            a.ctx = (a.SSL_CTX_new)((a.TLS_client_method)());
            if a.ctx.is_null() || (a.SSL_CTX_ctrl)(a.ctx, SET_MIN_PROTO, TLS1_2, std::ptr::null_mut()) != 1 {
                continue;
            }
            (a.SSL_CTX_set_default_verify_paths)(a.ctx);
            (a.SSL_CTX_set_verify)(a.ctx, VERIFY_PEER, std::ptr::null_mut());
            return Some(a);
        }
        None
    })
    .as_ref()
}

struct Tls {
    a: &'static Api,
    ssl: P,
    /// Karşıdan gelen ve karşıya gidecek şifreli veri; sahibi `ssl`dir.
    rx: P,
    tx: P,
    fd: i64,
}

impl Drop for Tls {
    fn drop(&mut self) {
        unsafe { (self.a.SSL_free)(self.ssl) }
    }
}

impl Tls {
    /// OpenSSL'in ürettiği şifreli veriyi sokete yazar.
    unsafe fn flush(&self) -> std::io::Result<()> {
        let mut b = [0u8; 16384];
        loop {
            let n = (self.a.BIO_read)(self.tx, b.as_mut_ptr(), b.len() as c_int);
            if n <= 0 {
                return Ok(());
            }
            with_stream(self.fd, |s| s.write_all(&b[..n as usize]))?;
        }
    }

    /// `f`i bitene dek sürdürür. Sonuç: işlenen bayt, 0 düzgün kapanış, -1 hata.
    unsafe fn run(&self, f: impl Fn() -> c_int) -> i64 {
        loop {
            (self.a.ERR_clear_error)();
            let r = f();
            let e = if r > 0 { 0 } else { (self.a.SSL_get_error)(self.ssl, r) };
            let why = if e > 0 && e != WANT_READ && e != ZERO_RETURN { self.reason() } else { String::new() };
            let sent = self.flush();
            if !why.is_empty() {
                return fail(why);
            }
            if let Err(e) = sent {
                return io(e);
            }
            match e {
                0 => return r as i64,
                ZERO_RETURN => return 0,
                _ => {}
            }
            let mut b = [0u8; 16384];
            match with_stream(self.fd, |s| super::retry(|| s.read(&mut b))) {
                Ok(0) => return fail(dil::rt("güvenli bağlantı yarıda kesildi", false)),
                Ok(n) => {
                    if (self.a.BIO_write)(self.rx, b.as_ptr(), n as c_int) != n as c_int {
                        return fail(dil::rt("bellek yetersiz", false));
                    }
                }
                Err(e) => return io(e),
            }
        }
    }

    unsafe fn reason(&self) -> String {
        let v = (self.a.SSL_get_verify_result)(self.ssl);
        if v != 0 {
            let m = CStr::from_ptr((self.a.X509_verify_cert_error_string)(v)).to_string_lossy();
            return dil::rt(&format!("sertifika doğrulanamadı: {m}"), false).into();
        }
        let mut b = [0 as c_char; 256];
        (self.a.ERR_error_string_n)((self.a.ERR_get_error)(), b.as_mut_ptr(), b.len());
        dil::rt(&format!("TLS hatası: {}", CStr::from_ptr(b.as_ptr()).to_string_lossy()), false).into()
    }
}

/// Bağlı soket üzerinde el sıkışır; sertifika zinciri ve sunucu adı her zaman doğrulanır.
/// Hatada 0 döner; -1 olamaz, çünkü Android işaretçilerin üst baytını etiketler.
#[no_mangle]
pub unsafe extern "C" fn y_tls_open(fd: i64, p: *const u8, n: i64) -> i64 {
    connect(fd, &text(p, n)).map_or(0, |t| Box::into_raw(Box::new(t)) as i64)
}
unsafe fn connect(fd: i64, host: &str) -> Option<Tls> {
    let no = |m| {
        fail(dil::rt(m, false));
        None
    };
    let Some(a) = api() else {
        return no("HTTPS için OpenSSL (libssl) kurulu olmalı");
    };
    let Ok(name) = CString::new(host) else {
        return no("geçersiz sunucu adı");
    };
    let ssl = (a.SSL_new)(a.ctx);
    if ssl.is_null() {
        return no("bellek yetersiz");
    }
    let (rx, tx) = ((a.BIO_new)((a.BIO_s_mem)()), (a.BIO_new)((a.BIO_s_mem)()));
    if rx.is_null() || tx.is_null() {
        for b in [rx, tx] {
            if !b.is_null() {
                (a.BIO_free)(b);
            }
        }
        (a.SSL_free)(ssl);
        return no("bellek yetersiz");
    }
    (a.SSL_set_bio)(ssl, rx, tx);
    let t = Tls { a, ssl, rx, tx, fd };
    // Sertifikadaki ad denetimi kurulamazsa bağlanılmaz.
    let named = if host.parse::<std::net::IpAddr>().is_ok() {
        (a.X509_VERIFY_PARAM_set1_ip_asc)((a.SSL_get0_param)(ssl), name.as_ptr())
    } else {
        (a.SSL_ctrl)(ssl, SET_HOSTNAME, 0, name.as_ptr() as P);
        (a.SSL_set1_host)(ssl, name.as_ptr())
    };
    if host.is_empty() || named != 1 {
        return no("geçersiz sunucu adı");
    }
    match t.run(|| (a.SSL_connect)(ssl)) {
        1 => Some(t),
        0 => no("güvenli bağlantı yarıda kesildi"),
        _ => None,
    }
}
#[no_mangle]
pub unsafe extern "C" fn y_tls_read(h: i64, buf: *mut u8, n: i64) -> i64 {
    y_flush();
    let t = &*(h as *const Tls);
    if n <= 0 {
        return 0;
    }
    t.run(|| (t.a.SSL_read)(t.ssl, buf, n.min(1 << 30) as c_int))
}
#[no_mangle]
pub unsafe extern "C" fn y_tls_write(h: i64, p: *const u8, n: i64) -> i64 {
    let t = &*(h as *const Tls);
    // Parçalar, şifreli kopyanın bellekte büyümemesi için küçük tutulur.
    for c in bytes(p, n).chunks(1 << 16) {
        let r = t.run(|| (t.a.SSL_write)(t.ssl, c.as_ptr(), c.len() as c_int));
        if r <= 0 {
            return if r == 0 { fail(dil::rt("güvenli bağlantı yarıda kesildi", false)) } else { r };
        }
    }
    0
}
/// Karşı tarafa yazmanın bittiğini bildirir.
#[no_mangle]
pub unsafe extern "C" fn y_tls_finish(h: i64) -> i64 {
    let t = &*(h as *const Tls);
    (t.a.ERR_clear_error)();
    (t.a.SSL_shutdown)(t.ssl);
    t.flush().map_or_else(io, |_| 0)
}
#[no_mangle]
pub unsafe extern "C" fn y_tls_free(h: i64) {
    drop(Box::from_raw(h as *mut Tls));
}
