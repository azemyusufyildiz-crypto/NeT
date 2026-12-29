//! Araç testleri: komut satırı, paket yöneticisi, biçimlendirici, dil sunucusu.
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}
fn dir(n: &str) -> PathBuf {
    let d = root().join("build/test/tools").join(n);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn yalin(d: &Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_yalin")).args(args).current_dir(d).env("YALIN_CACHE", d.join("cache")).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}
fn git(d: &Path, args: &[&str]) {
    let o = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).current_dir(d).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

/// Hata ayıklama bilgisi geçerli olmalı; gdb varsa gerçekten durup değişken okunabilmeli.
#[test]
fn debug_info() {
    let dir = dir("dwarf");
    let src = "fn topla(a: Int, b: Int) -> Int {\n    let x = a + b\n    let ad = \"iç\" + \"x\"\n    { let x = 1.5; print(x) }\n    print(\"{x} {ad}\")\n    x\n}\nfn main() { print(topla(40, 2)) }\n";
    std::fs::write(dir.join("d.yal"), src).unwrap();
    let run = |c: &mut Command| c.current_dir(&dir).output().ok().map(|o| (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)));
    let (ok, o) = run(Command::new(env!("CARGO_BIN_EXE_yalin")).args(["build", "d.yal", "-o", "d"])).unwrap();
    assert!(ok, "{o}");
    let (_, ir) = run(Command::new(env!("CARGO_BIN_EXE_yalin")).args(["ir", "d.yal", "-o", "i"])).unwrap();
    for want in ["DISubprogram(name: \"topla\"", "DILocalVariable(name: \"a\", arg: 1", "DILocalVariable(name: \"ad\"", "DICompositeType(tag: DW_TAG_structure_type, name: \"String\""] {
        assert!(ir.contains(want), "eksik: {want}");
    }
    let (_, rel) = run(Command::new(env!("CARGO_BIN_EXE_yalin")).args(["ir", "--release", "d.yal", "-o", "r"])).unwrap();
    assert!(!rel.contains("!dbg"), "release derlemesinde hata ayıklama bilgisi olmamalı");
    match run(Command::new("llvm-dwarfdump").args(["--verify", "d"])) {
        Some((ok, o)) => assert!(ok, "{o}"),
        None => eprintln!("llvm-dwarfdump yok, atlandı"),
    }
    let gdb = run(Command::new("gdb").args(["-nx", "-batch", "-ex", "break d.yal:5", "-ex", "run", "-ex", "info args", "-ex", "print x", "-ex", "bt", "./d"]));
    match gdb {
        Some((_, o)) => {
            for want in ["a = 40", "b = 2", "$1 = 42", "topla (a=40, b=2) at d.yal:5"] {
                assert!(o.contains(want), "gdb çıktısında '{want}' yok:\n{o}");
            }
        }
        None => eprintln!("gdb yok, atlandı"),
    }
}

#[test]
fn new_run_test() {
    let d = dir("new");
    assert_eq!(yalin(&d, &["new", "deneme"]).0, 0);
    let p = d.join("deneme");
    let (c, o) = yalin(&p, &["run"]);
    assert_eq!((c, o.as_str()), (0, "Merhaba, Dünya!\n"));
    assert_eq!(yalin(&d, &["new", "deneme"]).0, 1);
    assert_eq!(yalin(&d, &["new", "../kotu"]).0, 1);
    assert_eq!(yalin(&d, &["new", "kitap", "--lib"]).0, 0);
    let (c, o) = yalin(&d.join("kitap"), &["test"]);
    assert_eq!(c, 0, "{o}");
    assert!(o.contains("1 geçti, 0 kaldı"));
    // Bağımlılık ekle, kullan, kaldır.
    assert_eq!(yalin(&p, &["add", "kitap", "--path", "../kitap"]).0, 0);
    std::fs::write(p.join("src/main.yal"), "use kitap\nfn main() { print(kitap.add(2, 2)) }\n").unwrap();
    assert_eq!(yalin(&p, &["run", "--release"]), (0, "4\n".into()));
    assert_eq!(yalin(&p, &["add", "yok", "--path", "../yok"]).0, 1);
    assert!(!std::fs::read_to_string(p.join("yalin.toml")).unwrap().contains("yok"), "başarısız ekleme bildirimi değiştirmemeli");
    assert_eq!(yalin(&p, &["remove", "kitap"]).0, 0);
    assert_eq!(yalin(&p, &["check"]).0, 1);
}

#[test]
fn git_dependency_is_locked() {
    let d = dir("git");
    yalin(&d, &["new", "kutup", "--lib"]);
    let lib = d.join("kutup");
    git(&lib, &["init", "-q", "-b", "main"]);
    git(&lib, &["add", "."]);
    git(&lib, &["commit", "-q", "-m", "1"]);
    yalin(&d, &["new", "uyg"]);
    let app = d.join("uyg");
    let url = format!("file://{}", lib.display());
    let (c, o) = yalin(&app, &["add", "kutup", "--git", &url]);
    assert_eq!(c, 0, "{o}");
    std::fs::write(app.join("src/main.yal"), "use kutup\nfn main() { print(kutup.add(1, 1)) }\n").unwrap();
    assert_eq!(yalin(&app, &["run"]), (0, "2\n".into()));
    // Yukarı akış değişse de kilit eski sürümü korur; update yeniler.
    std::fs::write(lib.join("src/lib.yal"), "pub fn add(a: Int, b: Int) -> Int { a + b + 100 }\n").unwrap();
    git(&lib, &["commit", "-q", "-am", "2"]);
    assert_eq!(yalin(&app, &["run"]), (0, "2\n".into()));
    assert_eq!(yalin(&app, &["update"]).0, 0);
    assert_eq!(yalin(&app, &["run"]), (0, "102\n".into()));
    // Komut enjeksiyonu denemeleri.
    assert_eq!(yalin(&app, &["add", "x", "--git", "--upload-pack=touch x"]).0, 1);
    assert_eq!(yalin(&app, &["add", "x", "--git", "ext::sh -c touch% pwned"]).0, 1);
    assert!(!app.join("pwned").exists());
}

#[test]
fn package_example() {
    let r = root().join("examples/paket_ornegi");
    assert_eq!(yalin(&r.join("uygulama"), &["run"]), (0, "uzaklık   : 5.0\n".into()));
    assert_eq!(yalin(&r.join("geometri"), &["test"]).0, 0);
}

#[test]
fn std_unit_tests() {
    let (c, o) = yalin(&root(), &["test", "tests/std_test.yal"]);
    assert_eq!(c, 0, "{o}");
    let (c, o) = yalin(&root(), &["test", "examples/hesap_makinesi.yal"]);
    assert_eq!(c, 0, "{o}");
}

#[test]
fn failing_test_reports() {
    let d = dir("fail");
    std::fs::write(d.join("a.yal"), "test \"iyi\" {}\ntest \"kötü\" { assert_eq(1, 2) }\n").unwrap();
    let (c, o) = yalin(&d, &["test", "a.yal"]);
    assert_eq!(c, 1);
    assert!(o.contains("KALDI   kötü") && o.contains("sol: 1") && o.contains("1 geçti, 1 kaldı"), "{o}");
}

#[test]
fn fmt_is_idempotent_and_safe() {
    let ugly = "fn   main( ){\nlet x=1+2*-3 // yorum\n\n\n\nif x>1{print( x )}else{\nprint(\"a{x+1}b\")\n}\nlet f=|(a,b),c|a+b&c\n[1,2]\n.iter()\n.map(|x|x*2)\n}\n";
    let a = yalin::fmt::format(ugly).unwrap();
    assert_eq!(yalin::fmt::format(&a).unwrap(), a, "ikinci biçimleme bir şey değiştirmemeli");
    assert_eq!(
        a,
        "fn main() {\n    let x = 1 + 2 * -3  // yorum\n\n    if x > 1 { print(x) } else {\n        print(\"a{x+1}b\")\n    }\n    let f = |(a, b), c| a + b & c\n    [1, 2]\n        .iter()\n        .map(|x| x * 2)\n}\n"
    );
    for d in ["std", "examples", "tests/pass", "bench"] {
        for e in std::fs::read_dir(root().join(d)).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "yal")) {
            let t = std::fs::read_to_string(e.path()).unwrap();
            let a = yalin::fmt::format(&t).unwrap_or_else(|m| panic!("{}: {m}", e.path().display()));
            assert_eq!(yalin::fmt::format(&a).unwrap(), a, "{}", e.path().display());
        }
    }
}

/// Bozuk girdiler derleyiciyi çökertmemeli (basit bulandırma: gerçek kaynakları keser ve karıştırır).
#[test]
fn front_end_never_panics() {
    // Daha uzun arama için: YALIN_FUZZ=<durum sayısı> YALIN_SEED=<tohum>
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let mut seed = 0x1234_5678_9abc_def1u64 ^ env("YALIN_SEED", 0).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut rnd = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    let src: Vec<String> = ["tests/pass/genel.yal", "tests/pass/kabul.yal", "examples/hesap_makinesi.yal"]
        .iter()
        .map(|f| std::fs::read_to_string(root().join(f)).unwrap())
        .collect();
    let bits = ["{", "}", "(", ")", "[", "]", "|", "&", "&mut ", "*", "?", ".", "let ", "match ", "self", "0", "\"", "=>", " ", "\n", "fn ", "move ", "None", "x", "-", "..", "as "];
    for k in 0..env("YALIN_FUZZ", 200) as usize {
        let t: Vec<char> = src[k % src.len()].chars().collect();
        let mut t = t;
        for _ in 0..1 + rnd(3) {
            let i = rnd(t.len());
            match rnd(3) {
                0 => drop(t.drain(i..(i + 1 + rnd(12)).min(t.len()))),
                1 => drop(t.splice(i..i, bits[rnd(bits.len())].chars())),
                _ => {
                    let j = rnd(t.len());
                    t.swap(i, j)
                }
            }
        }
        let text: String = t.into_iter().collect();
        let f = PathBuf::from("/bulanik/main.yal");
        let pk = yalin::resolve::Package { name: "t".into(), src: "/bulanik".into(), deps: Default::default() };
        let r = std::panic::catch_unwind(|| {
            let (p, _) = yalin::driver::analyze(&f, vec![pk], [(f.clone(), text.clone())].into(), k % 2 == 0);
            p.diags.iter().map(|d| p.sm.render(d, false)).collect::<String>()
        });
        match r {
            Ok(o) => assert!(!o.contains("E9999"), "iç hata:\n{o}\n{text}"),
            Err(_) => panic!("ön yüz çöktü (durum {k}):\n{text}"),
        }
    }
}

struct Lsp {
    c: std::process::Child,
    out: BufReader<std::process::ChildStdout>,
}
impl Lsp {
    fn send(&mut self, m: &str) {
        write!(self.c.stdin.as_mut().unwrap(), "Content-Length: {}\r\n\r\n{m}", m.len()).unwrap();
    }
    fn recv(&mut self) -> yalin::json::J {
        let mut n = 0;
        loop {
            let mut l = String::new();
            assert!(self.out.read_line(&mut l).unwrap() > 0, "sunucu kapandı");
            if l.trim().is_empty() {
                break;
            }
            n = l.trim().rsplit(' ').next().unwrap().parse().unwrap();
        }
        let mut b = vec![0; n];
        self.out.read_exact(&mut b).unwrap();
        yalin::json::parse(std::str::from_utf8(&b).unwrap()).unwrap()
    }
    fn ask(&mut self, method: &str, params: &str) -> yalin::json::J {
        self.send(&format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#));
        self.recv().get("result").clone()
    }
}

#[test]
fn lsp() {
    let mut c = Command::new(env!("CARGO_BIN_EXE_yalin")).arg("lsp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let out = BufReader::new(c.stdout.take().unwrap());
    let mut s = Lsp { c, out };
    assert!(s.ask("initialize", "{}").get("capabilities").get("hoverProvider") == &yalin::json::J::Bool(true));
    let doc = |t: &str| {
        let mut o = String::new();
        yalin::json::s(t).write(&mut o);
        o
    };
    let uri = "file:///lsp%20deneme/a.yal";
    let src = "struct P { pub ad: String }\nfn f(p: &P) -> Int { p.ad.len() }\nfn main() {\n    let çç = [1, 2]\n    print(f(P { ad: \"x\" }) + çç.yok())\n}\n";
    s.send(&format!(r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","text":{}}}}}}}"#, doc(src)));
    let d = s.recv();
    let ds = d.get("params").get("diagnostics");
    assert_eq!(ds.idx(0).get("code").str(), "E0213", "{ds:?}");
    assert_eq!(ds.idx(0).get("range").get("start").get("character").num(), 32, "UTF-16 sütunu");
    let at = |l: usize, c: usize| format!(r#"{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":{l},"character":{c}}}}}"#);
    assert!(s.ask("textDocument/hover", &at(4, 30)).get("contents").get("value").str().contains("çç: List[Int]"));
    assert_eq!(s.ask("textDocument/definition", &at(4, 10)).get("range").get("start").get("line").num(), 1);
    let fixed = src.replace("çç.yok()", "çç.");
    s.send(&format!(r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{uri}"}},"contentChanges":[{{"text":{}}}]}}}}"#, doc(&fixed)));
    s.recv();
    let l = s.ask("textDocument/completion", &at(4, 32));
    let yalin::json::J::Arr(v) = &l else { panic!() };
    assert!(v.iter().any(|x| x.get("label").str() == "push"), "{} öneri", v.len());
    assert!(!v.iter().any(|x| x.get("label").str() == "grow"), "özel metotlar önerilmemeli");
    let yalin::json::J::Arr(v) = s.ask("textDocument/documentSymbol", &at(0, 0)) else { panic!() };
    assert_eq!(v.len(), 3);
    s.ask("shutdown", "{}");
    s.send(r#"{"jsonrpc":"2.0","method":"exit"}"#);
    assert!(s.c.wait().unwrap().success());
}
