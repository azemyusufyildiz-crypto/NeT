//! Kitapçıktaki kod blokları: `net` denetlenir (ardından `çıktı` varsa çalıştırılıp karşılaştırılır),
//! `net-hata KOD` o kodla reddedilmelidir, `net-parça` denetlenmez.
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Case {
    at: String,
    src: String,
    want: Result<Option<String>, String>,
}

fn collect(root: &std::path::Path) -> Vec<Case> {
    let mut v = vec![];
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("docs/kitapcik")).unwrap().map(|e| e.unwrap().path()).collect();
    files.push(root.join("README.md"));
    files.push(root.join("README.tr.md"));
    files.sort();
    for f in files {
        let Ok(t) = std::fs::read_to_string(&f) else { continue };
        let mut lines = t.lines().enumerate().peekable();
        while let Some((i, l)) = lines.next() {
            let Some(tag) = l.strip_prefix("```") else { continue };
            // README'de GitHub renklendirsin diye `rust net` yazılır.
            let tag = tag.strip_prefix("rust ").unwrap_or(tag);
            let mut src = String::new();
            for (_, l) in lines.by_ref() {
                if l == "```" {
                    break;
                }
                src += l;
                src.push('\n');
            }
            let at = format!("{}:{}", f.file_name().unwrap().to_string_lossy(), i + 1);
            if let Some(code) = tag.strip_prefix("net-hata ").or(tag.strip_prefix("net-error ")) {
                v.push(Case { at, src, want: Err(code.into()) });
            } else if tag == "net" {
                v.push(Case { at, src, want: Ok(None) });
            } else if tag == "çıktı" || tag == "output" {
                v.last_mut().unwrap().want = Ok(Some(src));
            }
        }
    }
    v
}

fn run(c: &Case, i: usize, root: &std::path::Path) -> Result<(), String> {
    let d = root.join("build/test/book").join(i.to_string());
    std::fs::create_dir_all(&d).unwrap();
    let mut src = c.src.clone();
    if !src.contains("main()") {
        src += "\n()\n";
    }
    std::fs::write(d.join("ornek.nt"), src).unwrap();
    let cmd = if matches!(c.want, Ok(Some(_))) { "run" } else { "check" };
    let o = Command::new(env!("CARGO_BIN_EXE_net")).args([cmd, "ornek.nt"]).current_dir(&d).output().unwrap();
    let (out, err) = (String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    match &c.want {
        Err(code) if err.starts_with(&format!("hata[{code}]")) => Ok(()),
        Err(code) => Err(format!("{code} bekleniyordu:\n{err}")),
        Ok(_) if !o.status.success() || !err.is_empty() => Err(format!("{out}{err}")),
        Ok(Some(w)) if out.trim_end_matches('\n') != w.trim_end_matches('\n') => Err(format!("beklenen:\n{w}\nbulunan:\n{out}")),
        _ => Ok(()),
    }
}

#[test]
fn examples_in_book_work() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let cases = collect(&root);
    assert!(cases.len() > 60, "yalnızca {} örnek bulundu", cases.len());
    let next = AtomicUsize::new(0);
    let bad = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(c) = cases.get(i) else { return };
                if let Err(e) = run(c, i, &root) {
                    bad.lock().unwrap().push(format!("== {}\n{e}", c.at));
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{}/{} örnek bozuk:\n{}", bad.len(), cases.len(), bad.join("\n"));
}

#[test]
fn api_reference_is_current() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let o = Command::new(env!("CARGO_BIN_EXE_net")).args(["doc", "--std"]).output().unwrap();
    let doc = std::fs::read_to_string(root.join("docs/kitapcik/22-api-referansi.md")).unwrap();
    assert!(doc.ends_with(&*String::from_utf8_lossy(&o.stdout)), "API referansı eski: sh docs/uret.sh çalıştırın");
}
