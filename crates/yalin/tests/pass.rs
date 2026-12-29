//! `tests/pass/*.yal` ve `examples/*.yal`: derlenir, çalıştırılır, çıktısı `.out` ile karşılaştırılır.
//! Beklenen çıktıyı yenilemek için: YALIN_BLESS=1 cargo test --test pass
use std::path::{Path, PathBuf};
use std::process::Command;

fn suite(dir: &str, mode: &str) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut files: Vec<PathBuf> =
        std::fs::read_dir(root.join(dir)).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "yal")).collect();
    files.sort();
    // Tarayıcıda ağ, süreç ve gerçek zamanlı iş parçacığı yoktur.
    files.retain(|f| mode != "wasm" || !["std", "web_sunucu", "async_ag", "async_gorev"].iter().any(|n| f.file_stem().is_some_and(|s| s == *n)));
    assert!(!files.is_empty());
    let bad = std::sync::Mutex::new(vec![]);
    // Telefonu boğmamak için kip başına iki iş parçacığı.
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..2 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(f) = files.get(i) else { return };
                if let Err(e) = one(&root, f, mode) {
                    bad.lock().unwrap().push(format!("== {} ({mode})\n{e}", f.display()));
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

fn one(root: &Path, f: &Path, mode: &str) -> Result<(), String> {
    let stem = f.file_stem().unwrap().to_string_lossy().into_owned();
    let exe = root.join("build/test").join(mode).join(&stem);
    let work = root.join("build/test").join(mode).join(format!("{stem}.d"));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(work.join("build")).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_yalin"));
    c.current_dir(root).arg("build").arg(f.strip_prefix(root).unwrap()).arg("-o").arg(&exe);
    match mode {
        "release" => drop(c.arg("--release")),
        "asan" => drop(c.env("YALIN_SANITIZE", "1")),
        "wasm" => drop(c.arg("--wasm")),
        _ => {}
    }
    let o = c.output().unwrap();
    if !o.status.success() {
        return Err(format!("derlenmedi:\n{}", String::from_utf8_lossy(&o.stderr)));
    }
    let mut run = Command::new(if mode == "wasm" { Path::new("node") } else { &exe });
    if mode == "wasm" {
        run.arg(root.join("web/dugum.js")).arg(&exe);
    }
    let o = run.current_dir(&work).env("ASAN_OPTIONS", "detect_leaks=0").output().unwrap();
    let mut got = String::from_utf8_lossy(&o.stdout).into_owned();
    let err = String::from_utf8_lossy(&o.stderr);
    if !err.is_empty() {
        got += &format!("--- stderr\n{err}");
    }
    got += &format!("--- çıkış {}\n", o.status.code().unwrap_or(-1));
    let out = f.with_extension("out");
    if std::env::var_os("YALIN_BLESS").is_some() && mode == "debug" {
        std::fs::write(&out, &got).unwrap();
        return Ok(());
    }
    let want = std::fs::read_to_string(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    if got == want {
        return Ok(());
    }
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    let i = g.iter().zip(&w).take_while(|x| x.0 == x.1).count();
    Err(format!("satır {}:\n  beklenen: {:?}\n  bulunan:  {:?}\n{}", i + 1, w.get(i), g.get(i), g[i.min(g.len())..].iter().take(30).copied().collect::<Vec<_>>().join("\n")))
}

#[test]
fn debug() {
    suite("tests/pass", "debug");
}
#[test]
fn release() {
    suite("tests/pass", "release");
}
#[test]
fn asan() {
    // Sanitizer çalışma zamanı her clang kurulumunda bulunmaz.
    let have = Command::new("clang").arg("--print-resource-dir").output().ok().and_then(|o| {
        let d = PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()).join("lib");
        std::fs::read_dir(d).ok()?.flatten().find(|e| std::fs::read_dir(e.path()).is_ok_and(|mut r| r.any(|f| f.is_ok_and(|f| f.file_name().to_string_lossy().contains("asan")))))
    });
    if have.is_none() {
        eprintln!("asan bulunamadı, atlandı");
        return;
    }
    suite("tests/pass", "asan");
}
#[test]
fn examples() {
    suite("examples", "debug");
}
/// Tarayıcı arka ucu: aynı programlar WebAssembly olarak aynı çıktıyı vermeli.
#[test]
fn wasm() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("node bulunamadı, atlandı");
        return;
    }
    suite("tests/pass", "wasm");
    suite("examples", "wasm");
}
