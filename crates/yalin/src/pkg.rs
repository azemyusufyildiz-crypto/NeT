//! Paket yöneticisi: `yalin.toml` bildirimi, yol ve git bağımlılıkları, `yalin.lock`.
use crate::resolve::Package;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MANIFEST: &str = "yalin.toml";
pub const LOCK: &str = "yalin.lock";

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Path(String),
    /// adres, istenen sürüm (etiket/dal/commit)
    Git(String, Option<String>),
}

#[derive(Clone, Debug, Default)]
pub struct Manifest {
    pub dir: PathBuf,
    pub name: String,
    pub version: String,
    pub deps: BTreeMap<String, Source>,
    /// `[link] libs = ["z"]`: C kütüphaneleri
    pub link: Vec<String>,
}

/// TOML'un bu bildirim için gereken alt kümesi: tablolar, metin, metin listesi, satır içi tablo.
#[derive(Clone, Debug)]
enum V {
    S(String),
    L(Vec<String>),
    T(BTreeMap<String, String>),
}

fn parse_toml(t: &str) -> Result<BTreeMap<String, BTreeMap<String, V>>, String> {
    let mut out: BTreeMap<String, BTreeMap<String, V>> = BTreeMap::new();
    let mut cur = String::new();
    for (i, line) in t.lines().enumerate() {
        let e = |m: &str| format!("{MANIFEST}:{}: {m}", i + 1);
        let l = strip_comment(line).trim();
        if l.is_empty() {
            continue;
        }
        if let Some(n) = l.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            cur = n.trim().into();
            out.entry(cur.clone()).or_default();
            continue;
        }
        let (k, v) = l.split_once('=').ok_or_else(|| e("'anahtar = değer' bekleniyordu"))?;
        let (k, v) = (k.trim().trim_matches('"').to_string(), v.trim());
        let st = |x: &str| -> Result<String, String> {
            let x = x.trim();
            x.strip_prefix('"').and_then(|x| x.strip_suffix('"')).filter(|x| !x.contains(['"', '\\'])).map(String::from).ok_or_else(|| e("tırnaklı metin bekleniyordu"))
        };
        let val = if let Some(x) = v.strip_prefix('{').and_then(|x| x.strip_suffix('}')) {
            let mut m = BTreeMap::new();
            for p in x.split(',').filter(|p| !p.trim().is_empty()) {
                let (a, b) = p.split_once('=').ok_or_else(|| e("satır içi tablo hatalı"))?;
                m.insert(a.trim().to_string(), st(b)?);
            }
            V::T(m)
        } else if let Some(x) = v.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            V::L(x.split(',').filter(|p| !p.trim().is_empty()).map(st).collect::<Result<_, _>>()?)
        } else {
            V::S(st(v)?)
        };
        if out.entry(cur.clone()).or_default().insert(k.clone(), val).is_some() {
            return Err(e(&format!("'{k}' iki kez yazılmış")));
        }
    }
    Ok(out)
}
fn strip_comment(l: &str) -> &str {
    let mut q = false;
    for (i, c) in l.char_indices() {
        match c {
            '"' => q = !q,
            '#' if !q => return &l[..i],
            _ => {}
        }
    }
    l
}

pub fn valid_name(n: &str) -> bool {
    n.chars().next().is_some_and(|c| c.is_alphabetic())
        && n.chars().all(|c| c.is_alphanumeric() || c == '_')
        && n != "std"
        && !crate::lexer::KEYWORDS.contains(&n)
}

impl Manifest {
    pub fn load(dir: &Path) -> Result<Manifest, String> {
        let p = dir.join(MANIFEST);
        let t = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let mut m = parse_toml(&t).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut pk = m.remove("package").unwrap_or_default();
        let mut get = |k: &str| if let Some(V::S(s)) = pk.remove(k) { Some(s) } else { None };
        let name = get("name").ok_or(format!("{}: [package] name eksik", p.display()))?;
        if !valid_name(&name) {
            return Err(format!("{}: geçersiz paket adı '{name}' (harf, rakam ve _ kullanın)", p.display()));
        }
        let version = get("version").unwrap_or("0.1.0".into());
        let mut deps = BTreeMap::new();
        for (n, v) in m.remove("dependencies").unwrap_or_default() {
            if !valid_name(&n) {
                return Err(format!("{}: geçersiz bağımlılık adı '{n}'", p.display()));
            }
            let V::T(mut t) = v else {
                return Err(format!("{}: '{n}' için {{ path = \"...\" }} ya da {{ git = \"...\" }} yazın (merkezî kayıt henüz yok)", p.display()));
            };
            let s = match (t.remove("path"), t.remove("git")) {
                (Some(p), None) => Source::Path(p),
                (None, Some(g)) => Source::Git(g, t.remove("rev")),
                _ => return Err(format!("{}: '{n}' için path ya da git'ten biri gerekli", p.display())),
            };
            if let Some(k) = t.keys().next() {
                return Err(format!("{}: '{n}' içinde bilinmeyen alan '{k}'", p.display()));
            }
            deps.insert(n, s);
        }
        let link = match m.remove("link").unwrap_or_default().remove("libs") {
            Some(V::L(v)) => v,
            _ => vec![],
        };
        if link.iter().any(|l| !l.chars().all(|c| c.is_ascii_alphanumeric() || "_-+.".contains(c))) {
            return Err(format!("{}: geçersiz kütüphane adı", p.display()));
        }
        Ok(Manifest { dir: dir.to_path_buf(), name, version, deps, link })
    }

    /// Bu klasörden yukarı doğru en yakın bildirim.
    pub fn find(start: &Path) -> Option<PathBuf> {
        start.ancestors().find(|d| d.join(MANIFEST).is_file()).map(|d| d.to_path_buf())
    }

    pub fn save_deps(&self) -> Result<(), String> {
        let p = self.dir.join(MANIFEST);
        let t = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
        let mut out: Vec<String> = vec![];
        let mut skip = false;
        for l in t.lines() {
            if l.trim_start().starts_with('[') {
                skip = l.trim() == "[dependencies]";
            }
            if !skip {
                out.push(l.into());
            }
        }
        while out.last().is_some_and(|l| l.trim().is_empty()) {
            out.pop();
        }
        out.push(String::new());
        out.push("[dependencies]".into());
        for (n, s) in &self.deps {
            out.push(match s {
                Source::Path(p) => format!("{n} = {{ path = \"{p}\" }}"),
                Source::Git(u, None) => format!("{n} = {{ git = \"{u}\" }}"),
                Source::Git(u, Some(r)) => format!("{n} = {{ git = \"{u}\", rev = \"{r}\" }}"),
            });
        }
        std::fs::write(&p, out.join("\n") + "\n").map_err(|e| e.to_string())
    }
}

/// Git adresi -> sabitlenmiş commit.
type Lock = BTreeMap<String, String>;

fn read_lock(dir: &Path) -> Lock {
    let t = std::fs::read_to_string(dir.join(LOCK)).unwrap_or_default();
    t.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.rsplit_once(' ')).map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn git(args: &[&str], dir: Option<&Path>) -> Result<String, String> {
    let mut c = Command::new("git");
    if let Some(d) = dir {
        c.arg("-C").arg(d);
    }
    // Uzak depo, ext:: gibi komut çalıştıran taşıyıcılar kullanamaz.
    c.env("GIT_ALLOW_PROTOCOL", "https:http:ssh:git:file").env("GIT_TERMINAL_PROMPT", "0");
    let o = c.args(args).output().map_err(|e| format!("git çalıştırılamadı: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).trim().into())
    } else {
        Err(format!("git {}: {}", args[0], String::from_utf8_lossy(&o.stderr).trim()))
    }
}

fn cache_dir() -> PathBuf {
    std::env::var_os("YALIN_CACHE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".yalin/cache")))
        .unwrap_or_else(|| ".yalin-cache".into())
}

/// Depoyu önbelleğe alır, istenen commit'i ayrı klasöre çıkarır.
fn fetch(url: &str, rev: Option<&str>, locked: Option<&String>) -> Result<(PathBuf, String), String> {
    if url.starts_with('-') || rev.is_some_and(|r| r.starts_with('-') || r.contains(char::is_whitespace)) {
        return Err(format!("geçersiz git kaynağı: {url}"));
    }
    let h = url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let base = cache_dir().join("git").join(format!("{h:016x}"));
    let repo = base.join("depo");
    if let Some(c) = locked {
        let d = base.join(c);
        if d.join(MANIFEST).exists() {
            return Ok((d, c.clone()));
        }
    }
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let rs = repo.display().to_string();
    if repo.exists() {
        git(&["fetch", "--quiet", "--tags", "--force", "origin", "+refs/heads/*:refs/heads/*"], Some(&repo))?;
    } else {
        git(&["clone", "--quiet", "--bare", "--", url, &rs], None)?;
    }
    let want = locked.map(|s| s.as_str()).or(rev).unwrap_or("HEAD");
    let commit = git(&["rev-parse", "--verify", "--quiet", &format!("{want}^{{commit}}")], Some(&repo))
        .map_err(|_| format!("{url}: '{want}' sürümü bulunamadı"))?;
    let d = base.join(&commit);
    if !d.join(MANIFEST).exists() {
        let ds = d.display().to_string();
        git(&["clone", "--quiet", "--no-checkout", "--", &rs, &ds], None)?;
        git(&["checkout", "--quiet", "--detach", &commit], Some(&d))?;
    }
    Ok((d, commit))
}

/// Tüm bağımlılık ağacını çözer. İlk paket kök pakettir.
pub fn resolve(root: &Manifest, update: bool) -> Result<Vec<Package>, String> {
    let old = if update { Lock::new() } else { read_lock(&root.dir) };
    let mut lock = Lock::new();
    let mut packages: Vec<Package> = vec![];
    let mut by_dir: HashMap<PathBuf, usize> = HashMap::new();
    let mut by_name: HashMap<String, PathBuf> = HashMap::new();
    let mut queue = vec![(root.clone(), None::<(usize, String)>)];
    while let Some((m, parent)) = queue.pop() {
        let key = m.dir.canonicalize().unwrap_or(m.dir.clone());
        let id = match by_dir.get(&key) {
            Some(i) => *i,
            None => {
                if let Some(d) = by_name.insert(m.name.clone(), key.clone()) {
                    return Err(format!("'{}' paketi iki farklı kaynaktan isteniyor:\n  {}\n  {}", m.name, d.display(), key.display()));
                }
                let id = packages.len();
                packages.push(Package { name: m.name.clone(), src: m.dir.join("src"), deps: HashMap::new() });
                by_dir.insert(key, id);
                for (n, s) in &m.deps {
                    let dir = match s {
                        Source::Path(p) => m.dir.join(p),
                        Source::Git(u, r) => {
                            let k = format!("{u} {}", r.as_deref().unwrap_or("HEAD"));
                            let (d, c) = fetch(u, r.as_deref(), old.get(&k))?;
                            lock.insert(k, c);
                            d
                        }
                    };
                    let dm = Manifest::load(&dir).map_err(|e| format!("'{n}' bağımlılığı: {e}"))?;
                    queue.push((dm, Some((id, n.clone()))));
                }
                id
            }
        };
        if let Some((p, n)) = parent {
            packages[p].deps.insert(n, id);
        }
    }
    if !lock.is_empty() && lock != read_lock(&root.dir) {
        let t: String = lock.iter().map(|(k, v)| format!("{k} {v}\n")).collect();
        std::fs::write(root.dir.join(LOCK), format!("# Yalın tarafından üretildi; sürüm denetimine ekleyin.\n{t}")).map_err(|e| e.to_string())?;
    }
    Ok(packages)
}

/// Dosyanın ait olduğu paket ağacı; bildirim yoksa tek dosyalık paket.
pub fn packages_for(file: &Path) -> Result<Vec<Package>, String> {
    let abs = std::path::absolute(file).map_err(|e| e.to_string())?;
    let dir = abs.parent().unwrap_or(Path::new("."));
    if let Some(d) = Manifest::find(dir) {
        if abs.starts_with(d.join("src")) {
            return resolve(&Manifest::load(&d)?, false);
        }
    }
    Ok(vec![Package { name: "program".into(), src: file.parent().map(|p| p.to_path_buf()).unwrap_or_default(), deps: HashMap::new() }])
}
