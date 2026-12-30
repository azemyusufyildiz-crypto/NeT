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
fn net(d: &Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_net")).args(args).current_dir(d).env("NET_CACHE", d.join("cache")).output().unwrap();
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
    let src = "topla(a, b: Int) -> Int\n    x := a + b\n    ad := \"iç\" + \"x\"\n    for x in [1.5]: print(x)\n    print(\"{x} {ad}\")\n    x\nmain() = print(topla(40, 2))\n";
    std::fs::write(dir.join("d.nt"), src).unwrap();
    let run = |c: &mut Command| c.current_dir(&dir).output().ok().map(|o| (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)));
    let (ok, o) = run(Command::new(env!("CARGO_BIN_EXE_net")).args(["build", "d.nt", "-o", "d"])).unwrap();
    assert!(ok, "{o}");
    let (_, ir) = run(Command::new(env!("CARGO_BIN_EXE_net")).args(["ir", "d.nt", "-o", "i"])).unwrap();
    for want in ["DISubprogram(name: \"topla\"", "DILocalVariable(name: \"a\", arg: 1", "DILocalVariable(name: \"ad\"", "DICompositeType(tag: DW_TAG_structure_type, name: \"String\""] {
        assert!(ir.contains(want), "eksik: {want}");
    }
    let (_, rel) = run(Command::new(env!("CARGO_BIN_EXE_net")).args(["ir", "--release", "d.nt", "-o", "r"])).unwrap();
    assert!(!rel.contains("!dbg"), "release derlemesinde hata ayıklama bilgisi olmamalı");
    match run(Command::new("llvm-dwarfdump").args(["--verify", "d"])) {
        Some((ok, o)) => assert!(ok, "{o}"),
        None => eprintln!("llvm-dwarfdump yok, atlandı"),
    }
    let gdb = run(Command::new("gdb").args(["-nx", "-batch", "-ex", "break d.nt:5", "-ex", "run", "-ex", "info args", "-ex", "print x", "-ex", "bt", "./d"]));
    match gdb {
        Some((_, o)) => {
            for want in ["a = 40", "b = 2", "$1 = 42", "topla (a=40, b=2) at d.nt:5"] {
                assert!(o.contains(want), "gdb çıktısında '{want}' yok:\n{o}");
            }
        }
        None => eprintln!("gdb yok, atlandı"),
    }
}

#[test]
fn new_run_test() {
    let d = dir("new");
    assert_eq!(net(&d, &["new", "deneme"]).0, 0);
    let p = d.join("deneme");
    let (c, o) = net(&p, &["run"]);
    assert_eq!((c, o.as_str()), (0, "Merhaba, Dünya!\n"));
    assert_eq!(net(&d, &["new", "deneme"]).0, 1);
    assert_eq!(net(&d, &["new", "../kotu"]).0, 1);
    assert_eq!(net(&d, &["new", "kitap", "--lib"]).0, 0);
    let (c, o) = net(&d.join("kitap"), &["test"]);
    assert_eq!(c, 0, "{o}");
    assert!(o.contains("1 geçti, 0 kaldı"));
    // Bağımlılık ekle, kullan, kaldır.
    assert_eq!(net(&p, &["add", "kitap", "--path", "../kitap"]).0, 0);
    std::fs::write(p.join("src/main.nt"), "use kitap\nmain() = print(kitap.add(2, 2))\n").unwrap();
    assert_eq!(net(&p, &["run", "--release"]), (0, "4\n".into()));
    assert_eq!(net(&p, &["add", "yok", "--path", "../yok"]).0, 1);
    assert!(!std::fs::read_to_string(p.join("net.toml")).unwrap().contains("yok"), "başarısız ekleme bildirimi değiştirmemeli");
    assert_eq!(net(&p, &["remove", "kitap"]).0, 0);
    assert_eq!(net(&p, &["check"]).0, 1);
}

#[test]
fn git_dependency_is_locked() {
    let d = dir("git");
    net(&d, &["new", "kutup", "--lib"]);
    let lib = d.join("kutup");
    git(&lib, &["init", "-q", "-b", "main"]);
    git(&lib, &["add", "."]);
    git(&lib, &["commit", "-q", "-m", "1"]);
    net(&d, &["new", "uyg"]);
    let app = d.join("uyg");
    let url = format!("file://{}", lib.display());
    let (c, o) = net(&app, &["add", "kutup", "--git", &url]);
    assert_eq!(c, 0, "{o}");
    std::fs::write(app.join("src/main.nt"), "use kutup\nmain() = print(kutup.add(1, 1))\n").unwrap();
    assert_eq!(net(&app, &["run"]), (0, "2\n".into()));
    // Yukarı akış değişse de kilit eski sürümü korur; update yeniler.
    std::fs::write(lib.join("src/lib.nt"), "pub add(a, b: Int) -> Int = a + b + 100\n").unwrap();
    git(&lib, &["commit", "-q", "-am", "2"]);
    assert_eq!(net(&app, &["run"]), (0, "2\n".into()));
    assert_eq!(net(&app, &["update"]).0, 0);
    assert_eq!(net(&app, &["run"]), (0, "102\n".into()));
    // Komut enjeksiyonu denemeleri.
    assert_eq!(net(&app, &["add", "x", "--git", "--upload-pack=touch x"]).0, 1);
    assert_eq!(net(&app, &["add", "x", "--git", "ext::sh -c touch% pwned"]).0, 1);
    assert!(!app.join("pwned").exists());
}

#[test]
fn package_example() {
    let r = root().join("examples/paket_ornegi");
    assert_eq!(net(&r.join("uygulama"), &["run"]), (0, "uzaklık   : 5.0\n".into()));
    assert_eq!(net(&r.join("geometri"), &["test"]).0, 0);
}

#[test]
fn std_unit_tests() {
    let (c, o) = net(&root(), &["test", "tests/std_test.nt"]);
    assert_eq!(c, 0, "{o}");
    let (c, o) = net(&root(), &["test", "examples/hesap_makinesi.nt"]);
    assert_eq!(c, 0, "{o}");
}

/// Kütüphane gövdeleri normalde kullanıldıkça işlenir; burada hepsi denetlenir.
#[test]
fn whole_std_checks() {
    let r = root();
    std::fs::create_dir_all(r.join("build/test/tools")).unwrap();
    let f = r.join("build/test/tools/std_hepsi.nt");
    let uses: String = std::fs::read_dir(r.join("std")).unwrap().flatten().filter_map(|e| {
        let n = e.file_name().into_string().unwrap();
        n.strip_suffix(".nt").filter(|n| !n.starts_with("prelude")).map(|n| format!("use std.{n}\n"))
    }).collect();
    std::fs::write(&f, uses + "main() = ()\n").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_net")).arg("check").arg(&f).env("NET_STD", "1").output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn copies_are_listed_and_builds_are_cached() {
    let d = dir("kopya");
    std::fs::write(d.join("a.nt"), "oku(l: List[Int]) -> Int = l.len()\nmain()\n    a := [1]\n    print(oku(a))\n    b := a\n    print(a.len() + b.len())\n").unwrap();
    assert_eq!(net(&d, &["check", "--kopyalar", "a.nt"]), (0, "a.nt:5:10: List[Int] kopyalanıyor\n1 kopya\n".into()));
    assert_eq!(net(&d, &["run", "a.nt"]), (0, "1\n2\n".into()));
    let exe = d.join("build/debug/a");
    let first = std::fs::metadata(&exe).unwrap().modified().unwrap();
    assert_eq!(net(&d, &["run", "a.nt"]), (0, "1\n2\n".into()));
    assert_eq!(std::fs::metadata(&exe).unwrap().modified().unwrap(), first, "değişmeyen program yeniden derlenmemeli");
    std::fs::write(d.join("a.nt"), "main() = print(3)\n").unwrap();
    assert_eq!(net(&d, &["run", "a.nt"]), (0, "3\n".into()));
}

#[test]
fn analyze_finds_loop_costs() {
    let f = root().join("tests/analiz.nt");
    let src = std::fs::read_to_string(&f).unwrap();
    let want: Vec<String> = src
        .lines()
        .enumerate()
        .flat_map(|(i, l)| {
            let w: Vec<&str> = l.split_once("  //! ").map_or(vec![], |x| x.1.split(' ').collect());
            w.chunks(2).map(|c| format!("{} {} {}", i + 1, c[0], if c[1] == "uyarı" { "warning" } else { "note" })).collect::<Vec<_>>()
        })
        .collect();
    let (c, o) = net(&root(), &["analyze", "--json", f.to_str().unwrap()]);
    assert_eq!(c, 0, "{o}");
    let j = net::json::parse(&o).unwrap();
    let arr = |k: &str| if let net::json::J::Arr(v) = j.get(k) { v.clone() } else { panic!("{k}") };
    let mut got: Vec<String> = arr("findings").iter().map(|x| format!("{} {} {}", x.get("line").num(), x.get("code").str(), x.get("level").str())).collect();
    got.sort_by_key(|x| (x.split(' ').next().unwrap().parse::<usize>().unwrap(), x.clone()));
    assert_eq!(got, want);
    let fns: Vec<String> = arr("functions").iter().map(|x| format!("{} {}", x.get("name").str(), x.get("allocates").str())).collect();
    for x in ["Kedi.ses no", "topla no", "okuma no", "harfler no", "panikler no", "al no", "sessiz may", "deger unknown", "genel generic", "isimler may"] {
        assert!(fns.iter().any(|f| f == x), "{x}: {fns:?}");
    }
    // Hatalı program: bulgular yerine hatalar, çıkış kodu 1.
    let d = dir("analiz");
    std::fs::write(d.join("h.nt"), "x: Int = \"a\"\n").unwrap();
    let (c, o) = net(&d, &["analyze", "--json", "h.nt"]);
    assert!(c == 1 && o.contains("\"level\":\"error\""), "{o}");
}

#[test]
fn small_allocator_does_not_grow() {
    // Biten iş parçacıklarının belleği yeniden kullanılır; bir yerde üretilip başka yerde bırakılan da.
    let d = dir("ayirici");
    std::fs::write(
        d.join("a.nt"),
        r#"use std.fs
use std.thread
use std.thread.ParIterator

tepe() -> Int
    for l in fs.read("/proc/self/status").unwrap().lines()
        if l.starts_with("VmHWM:"): return l.slice(6, l.len() - 2).trim().to_int().unwrap()
    0
is(n: Int) -> Int
    l := (0..n).map(i => "parça {i}").collect()
    l.iter().map(s => s.len()).sum()
main()
    for _ in 0..20: _ = thread.spawn(() => is(2000)).join()
    a := tepe()
    for _ in 0..400: _ = thread.spawn(() => is(2000)).join()
    b := tepe()
    (tx, rx) := thread.channel()
    h := thread.spawn(move () =>
        for i in 0..1000000
            if i % 1000 == 0: thread.sleep(1)
            tx.send("ileti numarası {i}"))
    var n = 0
    for _ in 0..1000000: n += rx.receive().unwrap().len()
    h.join()
    print("{b - a} {tepe() - b} {n}")
"#,
    )
    .unwrap();
    let (c, o) = net(&d, &["run", "--release", "a.nt"]);
    let v: Vec<i64> = o.lines().last().unwrap_or("").split(' ').filter_map(|x| x.parse().ok()).collect();
    assert!(c == 0 && v.len() == 3 && v[0] < 3000 && v[1] < 40000, "{o}");
}

#[test]
fn saved_copies_do_not_escape_closures() {
    // Normal kip: çakışma için saklanan kopya kapanışın içindedir, referansı dışarı çıkamaz.
    let d = dir("kacak");
    for (i, body) in [
        "f := (i: Int) =>\n        k := i\n        &k\n    print(f(1))",
        "f := (i: Int) =>\n        k := i\n        r: &Int = &k\n        r\n    print(f(1))",
        "l: List[&Int] = (0..3).map(i =>\n        k := i\n        r: &Int = &k\n        r).collect()\n    print(l)",
        "f := (i: Int) =>\n        k := (i, 2.5)\n        r: &(Int, Float) = &k\n        r\n    print(f(1))",
        "f := (i: Int) =>\n        s := \"m{i}\"\n        r: &String = &s\n        r\n    print(f(1))",
    ]
    .iter()
    .enumerate()
    {
        std::fs::write(d.join("a.nt"), format!("main()\n    {body}\n")).unwrap();
        let (c, o) = net(&d, &["check", "a.nt"]);
        assert!(c == 1 && o.contains("E0404"), "{i}: {o}");
    }
}

#[test]
fn double_boxing_warns() {
    let d = dir("kutu");
    let src = "trait Ses\n    ses(self) -> Int\nKedi: Ses\n    ses(self) -> Int = 1\ntype Kedi\na(l: &List[Box[dyn Ses]]) -> Int = l.len()\nb(l: &List[dyn Ses]) -> Int = l.len()\nmain() = print(a(&[]) + b(&[]))\n";
    std::fs::write(d.join("a.nt"), src).unwrap();
    let (c, o) = net(&d, &["check", "a.nt"]);
    assert!(c == 0 && o.matches("U0006").count() == 1 && o.contains("a.nt:6:12"), "{o}");
}

#[test]
fn fmt_shows_mutation_and_loops_warn() {
    let d = dir("degisim");
    let src = "ekle(l: ~List[Int]) = l.push(1)\nmain()\n    var a = [1]\n    ekle(a)\n    for _ in 0..2\n        b := a\n        print(b.len() + a.len())\n";
    std::fs::write(d.join("a.nt"), src).unwrap();
    let (c, o) = net(&d, &["check", "a.nt"]);
    assert!(c == 0 && o.contains("U0005") && o.contains("a.nt:6:14"), "{o}");
    assert_eq!(net(&d, &["fmt", "a.nt"]).0, 0);
    assert_eq!(std::fs::read_to_string(d.join("a.nt")).unwrap(), src.replace("ekle(a)", "ekle(~a)"));
    assert_eq!(net(&d, &["fmt", "--check", "a.nt"]).0, 0);
}

/// `NET_LANG=en` ile derleyici, yardım ve çalışan program İngilizce konuşur; sözlükte eksik ileti kalmaz.
#[test]
fn english_messages() {
    let d = dir("ingilizce");
    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_net")).args(args).current_dir(&d).env("NET_LANG", "en").output().unwrap();
        format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
    };
    let has = |args: &[&str], want: &str| {
        let o = run(args);
        assert!(o.contains(want), "{want}\n{o}");
    };
    has(&["help"], "Usage: net <command>");
    std::fs::write(d.join("a.nt"), "main()\n    l := [1]\n    print(l[5])\n").unwrap();
    has(&["run", "a.nt"], "panic: index out of bounds: 5 (length 1)");
    std::fs::write(d.join("a.nt"), "main() = panic(\"bulunamadı\")\n").unwrap();
    has(&["run", "a.nt"], "panic: bulunamadı");
    // Bütün hatalı programların iletilerinde Türkçe harf yalnızca kaynak satırında olabilir.
    let mut bad = vec![];
    for f in ["tip.nt", "odunc.nt"] {
        let text = std::fs::read_to_string(root().join("tests/fail").join(f)).unwrap();
        for case in text.split("//# ").skip(1) {
            let src = format!("// {case}");
            std::fs::write(d.join("h.nt"), &src).unwrap();
            let o = Command::new(env!("CARGO_BIN_EXE_net")).args(["check", "h.nt"]).current_dir(&d).env("NET_LANG", "en").env("NET_KATI", "1").output().unwrap();
            for l in String::from_utf8_lossy(&o.stderr).lines() {
                let code = l.trim_start().starts_with(|c: char| c.is_ascii_digit());
                // İletideki `'ad'` kaynaktaki isimdir.
                let words: String = l.split('\'').step_by(2).collect();
                if !code && words.contains(['ç', 'ğ', 'ı', 'ö', 'ş', 'ü', 'İ']) {
                    bad.push(l.to_string());
                }
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn failing_test_reports() {
    let d = dir("fail");
    std::fs::write(d.join("a.nt"), "test \"iyi\": ()\ntest \"kötü\": assert_eq(1, 2)\n").unwrap();
    let (c, o) = net(&d, &["test", "a.nt"]);
    assert_eq!(c, 1);
    assert!(o.contains("KALDI   kötü") && o.contains("sol: 1") && o.contains("1 geçti, 1 kaldı"), "{o}");
}

#[test]
fn fmt_is_idempotent_and_safe() {
    let ugly = "[T:Show]List[T] :K\n   a( ~self,x:~T )=.b+=0.. .n\nmain( )\n  x:=1+2*-3 // yorum\n\n\n\n  if x>1:print( x )else\n     print(\"a{x+1}b\")\n     // son\n  f:=((a,b),c)=>a+b&^c\n  g(P(x :1,y:),y=>\n        y\n      )\n  [1,2]\n      .iter()\n      .map(x=>x*2)\n";
    let a = net::fmt::format(ugly).unwrap();
    assert_eq!(net::fmt::format(&a).unwrap(), a, "ikinci biçimleme bir şey değiştirmemeli");
    assert_eq!(
        a,
        "[T: Show] List[T]: K\n    a(~self, x: ~T) = .b += 0.. .n\nmain()\n    x := 1 + 2 * -3  // yorum\n\n    if x > 1: print(x) else\n        print(\"a{x + 1}b\")\n        // son\n    f := ((a, b), c) => a + b & ^c\n    g(P(x: 1, y:), y =>\n        y\n        )\n    [1, 2]\n        .iter()\n        .map(x => x * 2)\n"
    );
    for d in ["std", "examples", "tests/pass", "bench"] {
        for e in std::fs::read_dir(root().join(d)).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "nt")) {
            let t = std::fs::read_to_string(e.path()).unwrap();
            let a = net::fmt::format(&t).unwrap_or_else(|m| panic!("{}: {m}", e.path().display()));
            assert_eq!(net::fmt::format(&a).unwrap(), a, "{}", e.path().display());
        }
    }
}

/// Bozuk girdiler derleyiciyi çökertmemeli (basit bulandırma: gerçek kaynakları keser ve karıştırır).
#[test]
fn front_end_never_panics() {
    // Daha uzun arama için: NET_FUZZ=<durum sayısı> NET_SEED=<tohum>
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let mut seed = 0x1234_5678_9abc_def1u64 ^ env("NET_SEED", 0).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut rnd = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    let src: Vec<String> = ["tests/pass/genel.nt", "tests/pass/kabul.nt", "examples/hesap_makinesi.nt"]
        .iter()
        .map(|f| std::fs::read_to_string(root().join(f)).unwrap())
        .collect();
    let bits = ["{", "}", "(", ")", "[", "]", "|", "&", "~", "*", "?", ".", ":=", ":", "=", "when ", "if ", "else ", "self", "0", "\"", "=>", "->", " ", "\n", "\n    ", "\n        ", "do ", "move ", "None", "x", "-", "..", "as "];
    for k in 0..env("NET_FUZZ", 200) as usize {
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
        let f = PathBuf::from("/bulanik/main.nt");
        let pk = net::resolve::Package { name: "t".into(), src: "/bulanik".into(), deps: Default::default() };
        let r = std::panic::catch_unwind(|| {
            let _ = net::fmt::format(&text);
            let (p, _) = net::driver::analyze(&f, vec![pk], [(f.clone(), text.clone())].into(), k % 2 == 0);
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
    fn recv(&mut self) -> net::json::J {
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
        net::json::parse(std::str::from_utf8(&b).unwrap()).unwrap()
    }
    fn ask(&mut self, method: &str, params: &str) -> net::json::J {
        self.send(&format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#));
        self.recv().get("result").clone()
    }
}

#[test]
fn lsp() {
    let mut c = Command::new(env!("CARGO_BIN_EXE_net")).arg("lsp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let out = BufReader::new(c.stdout.take().unwrap());
    let mut s = Lsp { c, out };
    assert!(s.ask("initialize", "{}").get("capabilities").get("hoverProvider") == &net::json::J::Bool(true));
    let doc = |t: &str| {
        let mut o = String::new();
        net::json::s(t).write(&mut o);
        o
    };
    let uri = "file:///lsp%20deneme/a.nt";
    let src = "type P(pub ad: String)\nf(p: &P) -> Int = p.ad.len()\nmain()\n    çç := [1, 2]\n    print(f(P(ad: \"x\")) + çç.yok())\n";
    s.send(&format!(r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","text":{}}}}}}}"#, doc(src)));
    let d = s.recv();
    let ds = d.get("params").get("diagnostics");
    assert_eq!(ds.idx(0).get("code").str(), "E0213", "{ds:?}");
    assert_eq!(ds.idx(0).get("range").get("start").get("character").num(), 29, "UTF-16 sütunu");
    let at = |l: usize, c: usize| format!(r#"{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":{l},"character":{c}}}}}"#);
    assert!(s.ask("textDocument/hover", &at(4, 26)).get("contents").get("value").str().contains("çç: List[Int]"));
    assert_eq!(s.ask("textDocument/definition", &at(4, 10)).get("range").get("start").get("line").num(), 1);
    let fixed = src.replace("çç.yok()", "çç.");
    s.send(&format!(r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{uri}"}},"contentChanges":[{{"text":{}}}]}}}}"#, doc(&fixed)));
    s.recv();
    let l = s.ask("textDocument/completion", &at(4, 29));
    let net::json::J::Arr(v) = &l else { panic!() };
    assert!(v.iter().any(|x| x.get("label").str() == "push"), "{} öneri", v.len());
    assert!(!v.iter().any(|x| x.get("label").str() == "grow"), "özel metotlar önerilmemeli");
    let net::json::J::Arr(v) = s.ask("textDocument/documentSymbol", &at(0, 0)) else { panic!() };
    assert_eq!(v.len(), 3);
    s.ask("shutdown", "{}");
    s.send(r#"{"jsonrpc":"2.0","method":"exit"}"#);
    assert!(s.c.wait().unwrap().success());
}

/// HTTPS: güvenilen sertifika kabul edilir; güvenilmeyen, adı tutmayan ve yarıda kesilen yanıt reddedilir.
#[test]
fn https() {
    let d = dir("https");
    let ssl = |args: &[&str]| Command::new("openssl").args(args).current_dir(&d).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let gen = ssl(&["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-keyout", "k.pem", "-out", "c.pem", "-days", "2", "-subj", "/CN=localhost", "-addext", "subjectAltName=DNS:localhost"]);
    let Ok(mut gen) = gen else {
        assert!(std::env::var_os("CI").is_none(), "openssl yok");
        return;
    };
    assert!(gen.wait().unwrap().success());
    // `-HTTP`: dosyanın içeriği yanıtın tamamıdır.
    std::fs::write(d.join("tam"), "HTTP/1.0 200 OK\r\nContent-Length: 5\r\nX-A: b\r\n\r\nselam").unwrap();
    std::fs::write(d.join("eksik"), "HTTP/1.0 200 OK\r\nContent-Length: 50\r\n\r\nselam").unwrap();
    std::fs::write(d.join("t.nt"), r#"use std.(net, os, task)
u := "https://localhost:{os.args()[0]}"
r = net.http_get(u + "/tam")
when r
    Ok(r) -> print(r.status, r.body, r.headers.get("x-a"))
    Err(e) -> print(e)
print(task.run(net.http_get_async(u + "/tam")).is_ok())
print(net.http_get(u + "/eksik").is_err())
print(net.http_get(u.replace("localhost", "127.0.0.1") + "/tam").is_err())
"#).unwrap();
    let (c, o) = net(&d, &["build", "t.nt", "-o", "t"]);
    assert_eq!(c, 0, "{o}");
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let mut srv = ssl(&["s_server", "-accept", &port, "-cert", "c.pem", "-key", "k.pem", "-HTTP", "-quiet"]).unwrap();
    for _ in 0..100 {
        if std::net::TcpStream::connect(format!("127.0.0.1:{port}")).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let run = |ca: Option<&str>| {
        let mut c = Command::new(d.join("t"));
        c.arg(&port).current_dir(&d).env("NET_LANG", "tr");
        if let Some(f) = ca {
            c.env("SSL_CERT_FILE", d.join(f));
        }
        String::from_utf8(c.output().unwrap().stdout).unwrap()
    };
    let (good, bad) = (run(Some("c.pem")), run(None));
    let _ = srv.kill();
    let _ = srv.wait();
    assert_eq!(good, "200 selam Some(\"b\")\ntrue\ntrue\ntrue\n");
    assert!(bad.contains("sertifika doğrulanamadı") && bad.ends_with("false\ntrue\ntrue\n"), "{bad}");
}
