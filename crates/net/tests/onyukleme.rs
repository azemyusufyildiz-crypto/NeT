//! Kendi kendine derleme: `derleyici/` (NeT ile yazılmış derleyici) kendini derler ve her aşama
//! Rust derleyicisiyle bayt bayt aynı LLVM IR'yi ve aynı hata iletilerini üretir.
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// Komutu çalıştırır; (başarılı mı, stdout, stderr).
fn run(exe: &Path, home: &Path, args: &[&str]) -> (bool, Vec<u8>, String) {
    let o = Command::new(exe).args(args).current_dir(root()).env("NET_HOME", home).env("NO_COLOR", "1").output().unwrap();
    (o.status.success(), o.stdout, String::from_utf8_lossy(&o.stderr).into_owned())
}

fn ok(exe: &Path, home: &Path, args: &[&str]) -> Vec<u8> {
    let (s, out, err) = run(exe, home, args);
    assert!(s, "{} {args:?} başarısız:\n{err}", exe.display());
    out
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "nt")) {
        std::fs::copy(&e, to.join(e.file_name().unwrap())).unwrap();
    }
}

#[test]
fn kendini_derler() {
    let net = Path::new(env!("CARGO_BIN_EXE_net"));
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("onyukleme");
    let _ = std::fs::remove_dir_all(&d);
    // Paket dosyası olmayan kopya: iki derleyici de aynı yolları görür.
    copy(&root().join("derleyici/src"), &d.join("src"));
    copy(&root().join("std"), &d.join("ev/std"));
    std::fs::create_dir_all(d.join("ev/lib")).unwrap();
    std::fs::copy(net.with_file_name("libnet_rt.a"), d.join("ev/lib/libnet_rt.a")).unwrap();
    let home = d.join("ev");
    let main = d.join("src/main.nt").to_string_lossy().into_owned();
    let (a1, a2) = (d.join("asama1"), d.join("asama2"));
    let (s1, s2) = (a1.to_string_lossy().into_owned(), a2.to_string_lossy().into_owned());

    let want = std::thread::scope(|s| {
        let ir = s.spawn(|| ok(net, &home, &["ir", &main]));
        ok(net, &home, &["build", "--release", &main, "-o", &s1]);
        ir.join().unwrap()
    });
    assert!(ok(&a1, &home, &["ir", &main]) == want, "1. aşamanın IR'si farklı");
    ok(&a1, &home, &["build", &main, "-o", &s2]);
    // 2. aşama taşma denetimleri açık derlenmiştir ve yavaştır: kendi kaynağıyla sınanır.
    // Program karşılaştırmasını, aynı IR'den gelen iyileştirilmiş 1. aşama yapar.
    std::thread::scope(|s| {
        s.spawn(|| assert!(ok(&a2, &home, &["ir", &main]) == want, "2. aşamanın IR'si farklı"));
        s.spawn(|| programs(net, &a1, &home));
        diagnostics(net, &a1, &home, &d);
    });
}

/// Çalışan programlarda aynı IR.
fn programs(net: &Path, a1: &Path, home: &Path) {
    let mut n = 0;
    for dir in ["tests/pass", "examples"] {
        for e in std::fs::read_dir(root().join(dir)).unwrap().map(|e| e.unwrap().path()) {
            if e.extension().is_some_and(|x| x == "nt") {
                let f = format!("{dir}/{}", e.file_name().unwrap().to_string_lossy());
                for args in [&["ir", &f][..], &["ir", &f, "--release"]] {
                    assert!(ok(net, home, args) == ok(a1, home, args), "{f}: IR farklı");
                }
                n += 1;
            }
        }
    }
    assert!(n > 15, "program bulunamadı");
}

/// Hatalı programlarda aynı iletiler.
fn diagnostics(net: &Path, a1: &Path, home: &Path, d: &Path) {
    let text = ["tip.nt", "odunc.nt"].map(|f| std::fs::read_to_string(root().join("tests/fail").join(f)).unwrap()).concat();
    let cases: Vec<(usize, &str)> = text.split("//# ").skip(1).enumerate().collect();
    assert!(cases.len() > 100, "durum bulunamadı");
    std::thread::scope(|s| {
        for part in cases.chunks(cases.len().div_ceil(4)) {
            s.spawn(move || {
                for (i, case) in part {
                    let f = d.join(format!("hata{i}.nt"));
                    std::fs::write(&f, format!("// {case}")).unwrap();
                    let f = f.to_string_lossy();
                    // Katı kipte denetleyicinin iletileri, normal kipte kopyayla çözme karşılaştırılır.
                    for (strict, lang) in [(true, "tr"), (false, "en")] {
                        let go = |exe: &Path| {
                            let mut c = Command::new(exe);
                            c.args(["check", &f]).current_dir(root()).env("NET_HOME", home).env("NET_LANG", lang).env_remove("NET_KATI");
                            if strict {
                                c.env("NET_KATI", "1");
                            }
                            let o = c.output().unwrap();
                            (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
                        };
                        let (x, y) = (go(net), go(a1));
                        assert!(!(strict && x.0) && x == y, "{case}\n--- beklenen\n{}\n--- bulunan\n{}", x.1, y.1);
                    }
                }
            });
        }
    });
}
