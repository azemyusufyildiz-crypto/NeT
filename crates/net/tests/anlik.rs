//! `tests/fail/odunc.nt` programları denetleyiciyi atlatmaya çalışır. Normal kipte derleyici
//! bunların bir kısmını kopyayla çözüp kabul eder; kabul edilenler bellek hatasız çalışmalıdır.
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

#[test]
fn accepted_programs_are_memory_safe() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let dir = root.join("build/test/anlik");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let text = std::fs::read_to_string(root.join("tests/fail/odunc.nt")).unwrap();
    let cases: Vec<&str> = text.split("//# ").skip(1).collect();
    let (next, ran, bad) = (AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(case) = cases.get(i) else { return };
                let (f, exe) = (dir.join(format!("d{i}.nt")), dir.join(format!("d{i}")));
                std::fs::write(&f, format!("// {case}")).unwrap();
                let o = Command::new(env!("CARGO_BIN_EXE_net")).arg("build").arg(&f).arg("-o").arg(&exe).env("NET_SANITIZE", "1").env_remove("NET_KATI").output().unwrap();
                let e = String::from_utf8_lossy(&o.stderr);
                if !o.status.success() {
                    if !e.contains("hata[E") || e.contains("E9999") {
                        bad.lock().unwrap().push(format!("{case}\n{e}"));
                    }
                    continue;
                }
                ran.fetch_add(1, Relaxed);
                let o = Command::new(&exe).env("ASAN_OPTIONS", "detect_leaks=0").stdin(std::process::Stdio::null()).output().unwrap();
                let e = String::from_utf8_lossy(&o.stderr);
                // 0: bitti, 101: panik.
                if e.contains("AddressSanitizer") || !matches!(o.status.code(), Some(0 | 1 | 101)) {
                    bad.lock().unwrap().push(format!("{case}\n{:?} {e}", o.status));
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{} program:\n{}", bad.len(), bad.join("\n"));
    assert!(ran.load(Relaxed) > 20, "yalnızca {} program çalıştı", ran.load(Relaxed));
    println!("{} program kabul edildi ve çalıştı, {} reddedildi", ran.load(Relaxed), cases.len() - ran.load(Relaxed));
}
