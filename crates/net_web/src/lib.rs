//! Derleyicinin tarayıcı arayüzü. JS tarafı `web/derleyici.js` içindedir.
//!
//! Çağrı düzeni: `ayir(n)` ile girdi alanı alınır, UTF-8 kaynak yazılır, `derle` ya da
//! `bicimle` çağrılır; sonuç `sonuc()`/`sonuc_boyu()` ile okunur.
use std::cell::RefCell;

thread_local!(static SONUC: RefCell<Vec<u8>> = const { RefCell::new(vec![]) });

#[no_mangle]
pub extern "C" fn ayir(n: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; n].into_boxed_slice()) as *mut u8
}
/// # Safety
/// `p`, `ayir(n)`den gelmiş ve bir kez kullanılıyor olmalıdır.
unsafe fn al(p: *mut u8, n: usize) -> String {
    let b = Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, n));
    String::from_utf8_lossy(&b).into_owned()
}
fn ver(v: Vec<u8>) {
    SONUC.with(|s| *s.borrow_mut() = v);
}
#[no_mangle]
pub extern "C" fn sonuc() -> *const u8 {
    SONUC.with(|s| s.borrow().as_ptr())
}
#[no_mangle]
pub extern "C" fn sonuc_boyu() -> usize {
    SONUC.with(|s| s.borrow().len())
}

/// İletilerin dili: 1 İngilizce, 0 Türkçe.
#[no_mangle]
pub extern "C" fn dil(en: i32) {
    net::dil::set_english(en != 0);
}
/// Çalışan programın iletisini çevirir.
///
/// # Safety
/// `al` ile aynı.
#[no_mangle]
pub unsafe extern "C" fn cevir(p: *mut u8, n: usize) {
    ver(net::dil::rt(&al(p, n), true).into_bytes());
}

/// Sonuç: 4 bayt tanılama uzunluğu, tanılama metni, wasm modülü. Başarılıysa 1.
///
/// # Safety
/// `al` ile aynı.
#[no_mangle]
pub unsafe extern "C" fn derle(p: *mut u8, n: usize) -> i32 {
    let (prog, r) = net::driver::compile_wasm(&al(p, n));
    let mut d = String::new();
    for x in &prog.diags {
        d += &prog.sm.render(x, false);
        d.push('\n');
    }
    let (ok, w) = match r {
        Ok(w) => (1, w),
        Err(e) => {
            if !e.is_empty() {
                d += &format!("{}: {}\n", net::dil::tr("hata"), net::dil::tr(&e));
            }
            (0, vec![])
        }
    };
    let mut o = (d.len() as u32).to_le_bytes().to_vec();
    o.extend(d.as_bytes());
    o.extend(w);
    ver(o);
    ok
}

/// # Safety
/// `al` ile aynı.
#[no_mangle]
pub unsafe extern "C" fn bicimle(p: *mut u8, n: usize) -> i32 {
    match net::fmt::format(&al(p, n)) {
        Ok(s) => {
            ver(s.into_bytes());
            1
        }
        Err(_) => 0,
    }
}
