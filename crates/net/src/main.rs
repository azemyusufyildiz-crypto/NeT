//! `net` komut satırı aracı.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use net::codegen::{Mirs, Mode};
use net::dil::{english, tr};
use net::driver::{analyze, build, Options};
use net::pkg::{self, Manifest, Source};
use net::types::Program;

const HELP: &str = "\
NeT programlama dili

Kullanım: net <komut> [seçenekler]

  new <ad> [--lib]          yeni paket oluşturur
  run [dosya] [-- args]     derler ve çalıştırır
  build [dosya] [-o çıktı]  çalıştırılabilir dosya üretir (--wasm: WebAssembly)
  check [--kopyalar] [dosya] yalnızca denetler; derleyicinin eklediği kopyaları listeler
  analyze [--json] [dosya]   kopyaları, döngüdeki bellek ayırmalarını ve sanal çağrıları gösterir
  test [dosya] [süzgeç]     test bloklarını çalıştırır
  fmt [--check] [yollar]    kodu biçimlendirir
  add <ad> --path <yol> | --git <adres> [--rev <sürüm>]
  remove <ad>               bağımlılığı kaldırır
  update                    git bağımlılıklarını yeniler
  doc [dosya] | --std       /// açıklamalarından Markdown belge üretir
  ir [dosya]                üretilen LLVM IR'yi yazar
  lsp                       dil sunucusunu başlatır
  version                   sürümü yazar

Seçenekler: --release (en iyileştirilmiş derleme)
Dil: NET_LANG=tr ya da NET_LANG=en (verilmezse sistem dili)
Dosya verilmezse net.toml bulunan paketin src/main.nt dosyası kullanılır.";

const HELP_EN: &str = "\
The NeT programming language

Usage: net <command> [options]

  new <name> [--lib]        creates a new package
  run [file] [-- args]      compiles and runs
  build [file] [-o output]  produces an executable (--wasm: WebAssembly)
  check [--copies] [file]   only checks; lists the copies the compiler inserted
  analyze [--json] [file]   shows copies, allocations in loops and virtual calls
  test [file] [filter]      runs test blocks
  fmt [--check] [paths]     formats code
  add <name> --path <path> | --git <url> [--rev <version>]
  remove <name>             removes a dependency
  update                    refreshes git dependencies
  doc [file] | --std        generates Markdown docs from /// comments
  ir [file]                 prints the generated LLVM IR
  lsp                       starts the language server
  version                   prints the version

Options: --release (optimized build)
Language: NET_LANG=tr or NET_LANG=en (defaults to the system language)
Without a file, src/main.nt of the package containing net.toml is used.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Derin ifadelerde yığın taşmasın diye geniş yığınlı iş parçacığı.
    let r = std::thread::Builder::new().stack_size(256 << 20).spawn(move || run(args)).unwrap().join();
    match r {
        Ok(Ok(c)) => ExitCode::from(c),
        Ok(Err(e)) => {
            eprintln!("{}: {}", tr("hata"), tr(&e));
            ExitCode::from(1)
        }
        Err(_) => {
            eprintln!("{}", tr("derleyici iç hatası; lütfen bu programı bildirin"));
            ExitCode::from(70)
        }
    }
}

struct Args {
    pos: Vec<String>,
    release: bool,
    flags: HashMap<String, String>,
    rest: Vec<String>,
}

fn parse_args(a: &[String]) -> Result<Args, String> {
    let mut r = Args { pos: vec![], release: false, flags: HashMap::new(), rest: vec![] };
    let mut it = a.iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--" => {
                r.rest = it.cloned().collect();
                break;
            }
            "--release" => r.release = true,
            "--json" | "--lib" | "--check" | "--std" | "--wasm" | "--kopyalar" => drop(r.flags.insert(x.clone(), String::new())),
            "--copies" => drop(r.flags.insert("--kopyalar".into(), String::new())),
            "-o" | "--path" | "--git" | "--rev" => {
                let v = it.next().ok_or(format!("'{x}' bir değer bekliyor"))?;
                r.flags.insert(x.clone(), v.clone());
            }
            _ if x.starts_with('-') => return Err(format!("bilinmeyen seçenek: {x}")),
            _ => r.pos.push(x.clone()),
        }
    }
    Ok(r)
}

fn run(args: Vec<String>) -> Result<u8, String> {
    let Some(cmd) = args.first() else {
        println!("{}", if english() { HELP_EN } else { HELP });
        return Ok(0);
    };
    let a = parse_args(&args[1..])?;
    match cmd.as_str() {
        "help" | "--help" | "-h" => println!("{}", if english() { HELP_EN } else { HELP }),
        "version" | "--version" | "-V" => println!("net {}", env!("CARGO_PKG_VERSION")),
        "lsp" => net::lsp::run(),
        "new" => return new(&a),
        "fmt" => return fmt(&a),
        "add" | "remove" | "update" => return deps(cmd, &a),
        "check" => {
            let Some((p, _)) = target(a.pos.first())?.check() else { return Ok(1) };
            if a.flags.contains_key("--kopyalar") {
                for (s, t) in &p.copies {
                    println!("{}", tr(&format!("{}: {t} kopyalanıyor", p.sm.loc(*s))));
                }
                println!("{} {}", p.copies.len(), if english() { "copies" } else { "kopya" });
            }
        }
        "analyze" => return insight(&a),
        "ir" | "build" | "run" => {
            let t = target(a.pos.first())?;
            let Some((mut p, m)) = t.check() else { return Ok(1) };
            let mut o = t.options(&a);
            if cmd == "ir" {
                o.emit_ir = true;
                build(&mut p, &m, &o)?;
                print!("{}", std::fs::read_to_string(o.out.with_extension("ll")).map_err(|e| e.to_string())?);
                return Ok(0);
            }
            build(&mut p, &m, &o)?;
            if cmd == "run" {
                let extra = a.pos.iter().skip(1).chain(&a.rest);
                let s = Command::new(std::path::absolute(&o.out).map_err(|e| e.to_string())?).args(extra).status().map_err(|e| e.to_string())?;
                return Ok(match s.code() {
                    Some(c) => c as u8,
                    None => {
                        eprintln!("{}", tr(&format!("program beklenmedik şekilde sonlandı ({s}); sonsuz özyineleme yığını taşırmış olabilir")));
                        134
                    }
                });
            }
            eprintln!("{}", tr(&format!("üretildi: {}", o.out.display())));
        }
        "doc" => {
            if a.flags.contains_key("--std") {
                let f = PathBuf::from("std.nt");
                let (p, _) = analyze(&f, vec![Default::default()], HashMap::from([(f.clone(), "main() = ()\n".into())]), false);
                for (i, m) in p.modules.iter().enumerate().filter(|m| m.1.is_std) {
                    let t = if i == 0 { "Prelude (her zaman görünür)".into() } else { format!("Modül `{}`", m.path) };
                    println!("{}", net::doc::module(&p, i, &t));
                }
                return Ok(0);
            }
            let t = target(a.pos.first())?;
            let Some((p, _)) = t.check() else { return Ok(1) };
            for (i, m) in p.modules.iter().enumerate().filter(|m| !m.1.is_std) {
                println!("{}", net::doc::module(&p, i, &tr(&format!("Modül `{}`", m.path.rsplit('#').next().unwrap()))));
            }
        }
        "test" => return test(&a),
        c if c.ends_with(".nt") => return run([vec!["run".to_string()], args].concat()),
        c => return Err(format!("bilinmeyen komut: '{c}' (yardım için: net help)")),
    }
    Ok(0)
}

struct Target {
    file: PathBuf,
    packages: Vec<net::resolve::Package>,
    out_dir: PathBuf,
    link: Vec<String>,
}

fn target(file: Option<&String>) -> Result<Target, String> {
    if let Some(f) = file {
        let file = PathBuf::from(f);
        if !file.is_file() {
            return Err(format!("dosya bulunamadı: {f}"));
        }
        // Yolların özgün yazımı korunur ki hata iletileri kısa olsun.
        return Ok(Target { packages: pkg::packages_for(&file)?, file, out_dir: "build".into(), link: vec![] });
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let dir = Manifest::find(&cwd).ok_or(format!("{} bulunamadı; bir dosya verin ya da `net new` ile paket oluşturun", pkg::MANIFEST))?;
    let dir = if dir == cwd { PathBuf::from(".") } else { dir };
    let m = Manifest::load(&dir)?;
    let src = |n: &str| if dir == Path::new(".") { Path::new("src").join(n) } else { dir.join("src").join(n) };
    let file = [src("main.nt"), src("lib.nt")].into_iter().find(|f| f.is_file()).ok_or("src/main.nt ya da src/lib.nt bulunamadı")?;
    let mut packages = pkg::resolve(&m, false)?;
    packages[0].src = src("");
    Ok(Target { file, packages, out_dir: dir.join("build"), link: m.link })
}

fn report(p: &Program) {
    use std::io::IsTerminal;
    let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    for d in &p.diags {
        eprintln!("{}", p.sm.render(d, color));
    }
    let n = p.diags.iter().filter(|d| d.level == net::diag::Level::Error).count();
    if n > 0 {
        eprintln!("{}", tr(&format!("{n} hata bulundu")));
    }
}

impl Target {
    fn check(&self) -> Option<(Program, Mirs)> {
        let (p, m) = analyze(&self.file, self.packages.clone(), HashMap::new(), false);
        report(&p);
        m.map(|m| (p, m))
    }
    fn options(&self, a: &Args) -> Options {
        let stem = self.file.file_stem().unwrap_or_default().to_string_lossy();
        let name = if stem == "main" { self.packages[0].name.clone() } else { stem.into_owned() };
        let out = match a.flags.get("-o") {
            Some(o) => o.into(),
            None => self.out_dir.join(if a.release { "release" } else { "debug" }).join(if a.flags.contains_key("--wasm") { format!("{name}.wasm") } else { name }),
        };
        Options { release: a.release, wasm: a.flags.contains_key("--wasm"), out, emit_ir: false, mode: Mode::Program, link: self.link.clone(), cache: !a.flags.contains_key("-o") }
    }
}

fn insight(a: &Args) -> Result<u8, String> {
    use std::io::IsTerminal;
    let t = target(a.pos.first())?;
    let (mut p, m) = analyze(&t.file, t.packages.clone(), HashMap::new(), false);
    let json = a.flags.contains_key("--json");
    let Some(m) = m else {
        if json {
            let r = net::insight::Report { findings: std::mem::take(&mut p.diags), fns: vec![] };
            println!("{}", net::insight::json(&p, &r));
        } else {
            report(&p);
        }
        return Ok(1);
    };
    let r = net::insight::analyze(&p, &m);
    if json {
        println!("{}", net::insight::json(&p, &r));
        return Ok(0);
    }
    let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    r.findings.iter().for_each(|d| println!("{}", p.sm.render(d, color)));
    let w = r.findings.iter().filter(|d| d.level == net::diag::Level::Warning).count();
    println!("{}", tr(&format!("{w} uyarı, {} bilgi", r.findings.len() - w)));
    let free: Vec<&str> = r.fns.iter().filter(|f| f.alloc == Some(net::insight::Alloc::No)).map(|f| f.name.as_str()).collect();
    if !free.is_empty() {
        let more = if free.len() > 20 { ", ..." } else { "" };
        println!("{}", tr(&format!("bellek ayırmayan fonksiyonlar ({}/{}): {}{more}", free.len(), r.fns.len(), free[..free.len().min(20)].join(", "))));
    }
    Ok(0)
}

fn test(a: &Args) -> Result<u8, String> {
    let (file, filter) = match a.pos.as_slice() {
        [f, r @ ..] if f.ends_with(".nt") => (Some(f), r.first()),
        r => (None, r.first()),
    };
    let t = target(file)?;
    let Some((mut p, m)) = t.check() else { return Ok(1) };
    let tests: Vec<(usize, String)> =
        p.tests.iter().enumerate().filter(|(_, t)| filter.is_none_or(|f| t.0.contains(f.as_str()))).map(|(i, t)| (i, t.0.clone())).collect();
    if tests.is_empty() {
        println!("{}", tr(&format!("çalıştırılacak test yok")));
        return Ok(0);
    }
    let mut o = t.options(a);
    o.out.set_extension("test");
    o.mode = Mode::Tests;
    build(&mut p, &m, &o)?;
    let exe = std::path::absolute(&o.out).map_err(|e| e.to_string())?;
    // Her test ayrı süreçte: birinin paniklemesi diğerlerini etkilemez.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(vec![]);
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((i, name)) = tests.get(k) else { return };
                let r = Command::new(&exe).arg(i.to_string()).output();
                results.lock().unwrap().push((k, name, r));
            });
        }
    });
    let mut v = results.into_inner().unwrap();
    v.sort_by_key(|x| x.0);
    let mut failed = 0;
    for (_, name, r) in v {
        let r = r.map_err(|e| e.to_string())?;
        if r.status.success() {
            println!("{}", tr(&format!("  geçti   {name}")));
        } else {
            failed += 1;
            println!("  {:<8}{name}", tr("KALDI"));
            for l in String::from_utf8_lossy(&r.stdout).lines().chain(String::from_utf8_lossy(&r.stderr).lines()) {
                println!("          {l}");
            }
        }
    }
    println!("{}", tr(&format!("\n{} geçti, {failed} kaldı", tests.len() - failed)));
    Ok((failed > 0) as u8)
}

fn new(a: &Args) -> Result<u8, String> {
    let n = a.pos.first().ok_or("paket adı verin: net new <ad>")?;
    if !pkg::valid_name(n) {
        return Err(format!("geçersiz paket adı '{n}' (harfle başlamalı; harf, rakam ve _ içerebilir)"));
    }
    let d = PathBuf::from(n);
    if d.exists() {
        return Err(format!("'{n}' zaten var"));
    }
    let w = |p: &str, t: String| std::fs::write(d.join(p), t).map_err(|e| e.to_string());
    std::fs::create_dir_all(d.join("src")).map_err(|e| e.to_string())?;
    w(pkg::MANIFEST, format!("[package]\nname = \"{n}\"\nversion = \"0.1.0\"\n\n[dependencies]\n"))?;
    w(".gitignore", "build/\n".into())?;
    if a.flags.contains_key("--lib") {
        w("src/lib.nt", if english() { "/// Adds two numbers.\npub add(a, b: Int) -> Int = a + b\n\ntest \"addition\": assert_eq(add(2, 3), 5)\n" } else { "/// İki sayıyı toplar.\npub add(a, b: Int) -> Int = a + b\n\ntest \"toplama\": assert_eq(add(2, 3), 5)\n" }.into())?;
    } else {
        w("src/main.nt", if english() { "name = \"World\"\nprint(\"Hello, {name}!\")\n" } else { "name = \"Dünya\"\nprint(\"Merhaba, {name}!\")\n" }.into())?;
    }
    println!("{}", tr(&format!("'{n}' paketi oluşturuldu")));
    Ok(0)
}

fn deps(cmd: &str, a: &Args) -> Result<u8, String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let dir = Manifest::find(&cwd).ok_or(format!("{} bulunamadı", pkg::MANIFEST))?;
    let mut m = Manifest::load(&dir)?;
    let old = std::fs::read_to_string(dir.join(pkg::MANIFEST)).map_err(|e| e.to_string())?;
    if cmd != "update" {
        let n = a.pos.first().ok_or("paket adı verin")?;
        if cmd == "remove" {
            m.deps.remove(n).ok_or(format!("'{n}' bağımlılıklarda yok"))?;
        } else {
            if !pkg::valid_name(n) {
                return Err(format!("geçersiz paket adı '{n}'"));
            }
            let s = match (a.flags.get("--path"), a.flags.get("--git")) {
                (Some(p), None) => Source::Path(p.clone()),
                (None, Some(g)) => Source::Git(g.clone(), a.flags.get("--rev").cloned()),
                _ => return Err("--path ya da --git verin (merkezî paket kaydı henüz yok)".into()),
            };
            if format!("{s:?}").contains("\\\"") {
                return Err("kaynak tırnak içeremez".into());
            }
            m.deps.insert(n.clone(), s);
        }
        m.save_deps()?;
    }
    match pkg::resolve(&m, cmd == "update") {
        Ok(p) => println!("{}", tr(&format!("{} bağımlılık çözüldü", p.len() - 1))),
        Err(e) => {
            // Bozuk bildirim bırakma.
            let _ = std::fs::write(dir.join(pkg::MANIFEST), old);
            return Err(e);
        }
    }
    Ok(0)
}

/// `f(x)` çağrısı `x`i değiştiriyorsa `f(~x)` yapar. Sonuç derlenmiyorsa metne dokunmaz.
fn show_mut(f: &Path, t: &str) -> String {
    let Ok(pk) = pkg::packages_for(f) else { return t.into() };
    let run = |t: &str| analyze(f, pk.clone(), HashMap::from([(f.to_path_buf(), t.to_string())]), false);
    let (p, _) = run(t);
    if p.auto_mut.is_empty() || p.has_errors() {
        return t.into();
    }
    let name = f.display().to_string();
    let mut at: Vec<usize> = p.auto_mut.iter().filter(|s| p.sm.files[s.file as usize].path == name).map(|s| s.lo as usize).collect();
    at.sort();
    at.dedup();
    let mut o = t.to_string();
    at.iter().rev().for_each(|i| o.insert(*i, '~'));
    if run(&o).0.has_errors() { t.into() } else { o }
}

fn fmt(a: &Args) -> Result<u8, String> {
    let mut files = vec![];
    let roots: Vec<PathBuf> = if a.pos.is_empty() { vec![".".into()] } else { a.pos.iter().map(PathBuf::from).collect() };
    fn walk(p: &Path, v: &mut Vec<PathBuf>) {
        if p.is_dir() {
            let mut es: Vec<_> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
            es.sort();
            for e in es {
                let n = e.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if !n.starts_with('.') && n != "build" && n != "target" {
                    walk(&e, v);
                }
            }
        } else if p.extension().is_some_and(|e| e == "nt") {
            v.push(p.into());
        }
    }
    for r in &roots {
        if !r.exists() {
            return Err(format!("bulunamadı: {}", r.display()));
        }
        walk(r, &mut files);
    }
    let check = a.flags.contains_key("--check");
    let (mut changed, mut bad) = (0, 0);
    for f in files {
        let t = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        match net::fmt::format(&show_mut(&f, &t)) {
            Ok(o) if o != t => {
                changed += 1;
                println!("{}", tr(&format!("{} {}", tr(if check { "biçimsiz:" } else { "biçimlendi:" }), f.display())));
                if !check {
                    std::fs::write(&f, o).map_err(|e| format!("{}: {e}", f.display()))?;
                }
            }
            Ok(_) => {}
            Err(e) => {
                bad += 1;
                eprintln!("{}: {}", f.display(), tr(&e));
            }
        }
    }
    Ok((bad > 0 || (check && changed > 0)) as u8)
}
