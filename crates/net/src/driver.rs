//! Derleme hattı: kaynak dosyadan yerel çalıştırılabilir dosyaya.
use crate::codegen::{self, Mirs, Mode};
use crate::diag::{Diag, Level};
use crate::resolve::{Loader, Package};
use crate::types::*;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

/// Ön yüz: ayrıştırma, tip denetimi, ödünç denetimi.
pub fn analyze(root: &Path, packages: Vec<Package>, overlay: HashMap<PathBuf, String>, hovers: bool) -> (Program, Option<Mirs>) {
    let mut l = Loader::new(packages, overlay);
    l.p.want_hovers = hovers;
    l.p.strict = std::env::var_os("NET_KATI").is_some();
    let mut p = l.load(root);
    if p.has_errors() && !hovers {
        finish_diags(&mut p);
        return (p, None);
    }
    crate::check::check_program(&mut p);
    if p.has_errors() {
        finish_diags(&mut p);
        return (p, None);
    }
    let mirs = Mirs::default();
    let mut reqs = HashMap::new();
    // Standart kütüphane gövdeleri kod üretiminde, kullanıldıkça işlenir. NET_STD=1 hepsini denetler.
    let all = std::env::var_os("NET_STD").is_some();
    let mut ids: Vec<FnId> = p.bodies.keys().copied().filter(|f| all || !p.modules[p.fns[*f].module].is_std).collect();
    ids.sort();
    let mut ds: Vec<Diag> = vec![];
    let mut fns = vec![];
    let mut inner = vec![];
    for id in ids {
        let (b, cl, d) = crate::lower::lower_fn(&p, id, &p.bodies[&id]);
        ds.extend(d);
        fns.push((id, b));
        inner.push(cl);
    }
    // Sahiplik geçişi. Standart kütüphane kopyalarını açıkça yazar, ona uygulanmaz.
    let ro = crate::own::read_only(&p, &fns);
    let mut graph: HashMap<FnId, Vec<FnId>> = HashMap::new();
    for ((id, b), cl) in fns.iter().zip(&inner) {
        graph.insert(*id, cl.iter().map(|c| &c.1).chain([b]).flat_map(crate::own::calls).collect());
    }
    let mut lends = crate::own::Lends::new(&p);
    for ((id, b), cl) in fns.iter_mut().zip(&mut inner) {
        let f = &p.fns[*id];
        if !p.modules[f.module].is_std {
            for b in cl.iter_mut().map(|c| &mut c.1).chain([b]) {
                crate::own::resolve(&p, &f.generics.bounds, b, &ro, &mut lends);
            }
        }
    }
    lends.declare(&mut p);
    let mut copies = vec![];
    let mut heavy = vec![];
    for ((id, mut b), cl) in fns.into_iter().zip(inner) {
        let env = &p.fns[id].generics.bounds;
        // Kapanışlar içten dışa denetlenir; gerekleri kurucuya aktarılır.
        for (cid, mut cb) in cl {
            ds.extend(crate::borrowck::check_or_snapshot(&p, id, env, &mut cb, &mut reqs));
            copies.extend(cb.notes.iter().cloned());
            heavy.extend(cb.heavy.iter().map(|h| (id, h.clone())));
            mirs.closures.borrow_mut().insert(cid, Rc::new(cb));
        }
        ds.extend(crate::borrowck::check_or_snapshot(&p, id, env, &mut b, &mut reqs));
        copies.extend(b.notes.iter().cloned());
        heavy.extend(b.heavy.iter().map(|h| (id, h.clone())));
        mirs.fns.borrow_mut().insert(id, Rc::new(b));
    }
    for (id, (s, t, looped)) in heavy {
        if looped {
            let d = Diag::warning("U0005", s, format!("döngünün her turunda '{t}' kopyalanıyor"));
            ds.push(d.help("`&` ile ödünç alın ya da kopyayı döngüden önce yapın; bilerek ise `.clone()` yazın"));
        } else if crate::own::recursive(&graph, id) {
            let n = &p.fns[id].name;
            let d = Diag::warning("U0005", s, format!("kendini çağıran '{n}' her çağrıda '{t}' kopyalıyor"));
            ds.push(d.help("`&` ile ödünç alın ya da `Shared` kullanın; bilerek ise `.clone()` yazın"));
        }
    }
    p.diags.extend(ds);
    finish_diags(&mut p);
    let ok = !p.has_errors();
    if ok {
        lends.build(&mut p, &mut mirs.fns.borrow_mut(), &ro);
    }
    copies.append(&mut p.copies);
    copies.sort_by_key(|c| (c.0.file, c.0.lo));
    copies.dedup();
    p.copies = copies;
    (p, ok.then_some(mirs))
}

/// Bir standart kütüphane fonksiyonunu ve kapanışlarını indirger, denetler, `m`ye ekler.
pub fn lower_std(p: &Program, id: FnId, m: &Mirs) -> Option<Vec<Diag>> {
    let (mut b, cl, mut ds) = crate::lower::lower_fn(p, id, p.bodies.get(&id)?);
    let env = &p.fns[id].generics.bounds;
    let mut reqs = HashMap::new();
    for (cid, mut cb) in cl {
        ds.extend(crate::borrowck::check_body(p, id, env, &mut cb, &mut reqs, &mut Default::default()));
        m.closures.borrow_mut().insert(cid, Rc::new(cb));
    }
    ds.extend(crate::borrowck::check_body(p, id, env, &mut b, &mut reqs, &mut Default::default()));
    m.fns.borrow_mut().insert(id, Rc::new(b));
    ds.retain(|d| d.level == Level::Error);
    Some(ds)
}

/// Tek dosyalık programı bellekte WebAssembly'ye derler (deneme sayfası). Hata yoksa ikinci
/// değer modüldür; ilki her durumda tanılamalardır.
pub fn compile_wasm(src: &str) -> (Program, Result<Vec<u8>, String>) {
    let f = PathBuf::from("program.nt");
    let (p, m) = analyze(&f, vec![Default::default()], HashMap::from([(f.clone(), src.to_string())]), false);
    let Some(m) = m else { return (p, Err(String::new())) };
    let r = main_fn(&p, Mode::Program).and_then(|main| crate::wasm::translate(&codegen::generate(&p, &m, main, Mode::Program, false, false)));
    (p, r)
}

fn finish_diags(p: &mut Program) {
    let is_std = |f: u32| p.sm.files.get(f as usize).is_some_and(|f| f.path.starts_with("<std>"));
    let mut v = std::mem::take(&mut p.diags);
    // Standart kütüphanedeki uyarılar kullanıcıyı ilgilendirmez.
    v.retain(|d| d.level == Level::Error || !is_std(d.span.file));
    v.sort_by_key(|d| (d.level == Level::Warning, d.span.file, d.span.lo));
    v.dedup_by(|a, b| a.span == b.span && a.msg == b.msg);
    p.diags = v;
}

pub struct Options {
    pub release: bool,
    pub out: PathBuf,
    pub emit_ir: bool,
    /// Yerel program yerine WebAssembly modülü üretir.
    pub wasm: bool,
    pub mode: Mode,
    pub link: Vec<String>,
    /// Değişmeyen programı yeniden derleme (yalnızca `build/` klasöründe).
    pub cache: bool,
}

pub fn build(p: &mut Program, m: &Mirs, o: &Options) -> Result<(), String> {
    let main = main_fn(p, o.mode)?;
    let ir = codegen::generate(p, m, main, o.mode, o.release, !o.release && !o.wasm);
    if let Some(d) = o.out.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("klasör oluşturulamadı: {e}"))?;
    }
    if o.wasm {
        let w = crate::wasm::translate(&ir)?;
        return std::fs::write(&o.out, w).map_err(|e| format!("{} yazılamadı: {e}", o.out.display()));
    }
    let rt = if o.emit_ir { PathBuf::new() } else { runtime_lib()? };
    let cc = std::env::var("NET_CC").unwrap_or_else(|_| "clang".into());
    let san = std::env::var_os("NET_SANITIZE").is_some();
    // Küçük parçaları `net_rt/src/ayir.rs` ayırır; NET_ALLOC=system bunu kapatır.
    let wrap = !san && std::env::var_os("NET_ALLOC").is_none_or(|v| v != "system");
    // Üretilen kod ve seçenekler son derlemeyle aynıysa dosya olduğu gibi kullanılır.
    let stamp = |f: &Path| std::fs::metadata(f).ok().map(|m| (m.len(), m.modified().ok()));
    let mark = o.out.with_extension("iz");
    let key = |out: &Path| {
        let mut h = std::hash::DefaultHasher::new();
        (env!("CARGO_PKG_VERSION"), &ir, o.release, &o.link, &cc, san, wrap, &rt, stamp(&rt), stamp(out)).hash(&mut h);
        format!("{:016x}", h.finish())
    };
    if o.cache && !o.emit_ir && o.out.exists() && std::fs::read_to_string(&mark).is_ok_and(|k| k == key(&o.out)) {
        return Ok(());
    }
    let ll = o.out.with_extension("ll");
    std::fs::write(&ll, &ir).map_err(|e| format!("{} yazılamadı: {e}", ll.display()))?;
    if o.emit_ir {
        return Ok(());
    }
    let mut c = Command::new(&cc);
    c.arg(if o.release { "-O2" } else { "-O0" }).arg("-Wno-override-module").arg(&ll).arg(&rt).arg("-o").arg(&o.out);
    c.args(["-lm", "-ldl", "-Wl,--gc-sections"]);
    if wrap {
        c.arg("-Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free");
    }
    if san {
        c.arg("-fsanitize=address");
    } else if o.release {
        c.arg("-Wl,-s");
    }
    if !cfg!(target_os = "android") {
        c.arg("-lpthread");
    }
    c.args(o.link.iter().map(|l| format!("-l{l}")));
    let r = c.output().map_err(|e| format!("'{cc}' çalıştırılamadı ({e}); clang kurulu olmalı ya da NET_CC ayarlanmalı"))?;
    if !r.status.success() {
        return Err(format!("bağlama/kod üretimi başarısız:\n{}", String::from_utf8_lossy(&r.stderr)));
    }
    let _ = std::fs::remove_file(&ll);
    if o.cache {
        let _ = std::fs::write(&mark, key(&o.out));
    }
    Ok(())
}

fn main_fn(p: &Program, mode: Mode) -> Result<Option<FnId>, String> {
    if mode == Mode::Tests {
        return Ok(None);
    }
    // Kök modül en son std'den sonra yüklenen ilk kullanıcı modülüdür.
    let root = p.modules.iter().position(|m| !m.is_std).ok_or("kök modül yok")?;
    let Some((Def::Fn(f), _)) = p.modules[root].scope.get("main") else {
        return Err("'main' fonksiyonu bulunamadı: `main() = ...` ekleyin".into());
    };
    let i = &p.fns[*f];
    let ok_ret = i.body_ret.is_unit() || i.body_ret == p.adt("Result", vec![Ty::unit(), p.adt("Error", vec![])]);
    if !i.params.is_empty() || !i.generics.names.is_empty() || !ok_ret {
        return Err("'main' parametresiz olmalı ve hiçbir şey ya da `()!` döndürmeli".into());
    }
    Ok(Some(*f))
}

/// `libnet_rt.a`: önce NET_HOME/lib, sonra derleyicinin yanı.
fn runtime_lib() -> Result<PathBuf, String> {
    let mut c = vec![];
    if let Ok(h) = std::env::var("NET_HOME") {
        c.push(PathBuf::from(h).join("lib/libnet_rt.a"));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.canonicalize().ok()).and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        c.push(d.join("libnet_rt.a"));
        c.push(d.join("../lib/libnet_rt.a"));
        c.push(d.join("../lib/net/libnet_rt.a"));
        c.push(d.join("../libnet_rt.a"));
    }
    c.into_iter().find(|p| p.exists()).ok_or_else(|| "çalışma zamanı kütüphanesi (libnet_rt.a) bulunamadı; NET_HOME ayarlayın".into())
}
