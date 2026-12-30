//! `tests/fail/*.nt`: her `//# ad KOD` bölümü tam olarak o hata koduyla reddedilmeli.
use std::collections::HashMap;
use std::path::PathBuf;

fn run(file: &str) {
    // Kopyayla çözme kapalı: burada denetleyicinin kendisi sınanır.
    std::env::set_var("NET_KATI", "1");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fail").join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    let cases: Vec<&str> = text.split("//# ").skip(1).collect();
    let n = cases.len();
    let bad: Vec<String> = std::thread::scope(|s| {
        let hs: Vec<_> = cases.chunks(n.div_ceil(4)).map(|c| s.spawn(|| check(c))).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{}/{n} durum beklenmedik:\n{}", bad.len(), bad.join("\n"));
}

fn check(cases: &[&str]) -> Vec<String> {
    let mut bad = vec![];
    for case in cases {
        let (head, src) = case.split_once('\n').unwrap();
        let (name, code) = head.trim().rsplit_once(' ').unwrap();
        let f = PathBuf::from("/deneme/main.nt");
        let pk = net::resolve::Package { name: "t".into(), src: "/deneme".into(), deps: HashMap::new() };
        let (p, _) = net::driver::analyze(&f, vec![pk], HashMap::from([(f.clone(), src.to_string())]), false);
        let errs: Vec<_> = p.diags.iter().filter(|d| d.level == net::diag::Level::Error).collect();
        if errs.is_empty() || errs[0].code != code {
            let got: String = errs.iter().map(|d| p.sm.render(d, false)).collect();
            bad.push(format!("== {name}: {code} bekleniyordu\n{}", if got.is_empty() { "KABUL EDİLDİ\n".into() } else { got }));
        }
    }
    bad
}

#[test]
fn odunc() {
    run("odunc.nt");
}
#[test]
fn tip() {
    run("tip.nt");
}
