//! Tanım toplama: modülleri yükler, isimleri çözer, imzaları tiplere çevirir.
use crate::ast::{self, *};
use crate::diag::{Diag, Span};
use crate::lexer::{lex, Name};
use crate::parser::parse_file;
use crate::types::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub const STD: &[(&str, &str)] = &[
    ("prelude", include_str!("../../../std/prelude.nt")),
    ("mem", include_str!("../../../std/mem.nt")),
    ("fs", include_str!("../../../std/fs.nt")),
    ("math", include_str!("../../../std/math.nt")),
    ("time", include_str!("../../../std/time.nt")),
    ("net", include_str!("../../../std/net.nt")),
    ("json", include_str!("../../../std/json.nt")),
    ("thread", include_str!("../../../std/thread.nt")),
    ("task", include_str!("../../../std/task.nt")),
    ("os", include_str!("../../../std/os.nt")),
    ("random", include_str!("../../../std/random.nt")),
    ("regex", include_str!("../../../std/regex.nt")),
];

/// Bir paketin kaynak kökü ve bağımlılıkları.
#[derive(Clone, Debug, Default)]
pub struct Package {
    pub name: String,
    pub src: PathBuf,
    /// takma ad -> paket sırası
    pub deps: HashMap<String, usize>,
}

pub struct Loader<'a> {
    pub p: Program,
    pub packages: Vec<Package>,
    /// Editörde açık, henüz kaydedilmemiş dosyalar.
    pub overlay: HashMap<PathBuf, String>,
    by_path: HashMap<String, ModId>,
    mod_pkg: Vec<Option<usize>>,
    _m: std::marker::PhantomData<&'a ()>,
}

const RESERVED: &[&str] = &[
    "Int", "I8", "I16", "I32", "I64", "Byte", "U8", "U16", "U32", "U64", "Float", "F32", "F64", "Bool", "Char", "Never", "Copy", "Owned",
    "Send",
];

impl Loader<'_> {
    pub fn new(packages: Vec<Package>, overlay: HashMap<PathBuf, String>) -> Self {
        Loader { p: Program::default(), packages, overlay, by_path: HashMap::new(), mod_pkg: vec![], _m: Default::default() }
    }

    fn add_module(&mut self, key: String, file_path: String, text: String, pkg: Option<usize>) -> ModId {
        let file = self.p.sm.add(file_path, text);
        let lexed = lex(file, &self.p.sm.files[file as usize].text);
        let (items, errs) = parse_file(&lexed);
        if lexed.errors.is_empty() {
            self.p.diags.extend(errs);
        }
        self.p.diags.extend(lexed.errors);
        let id = self.p.modules.len();
        self.p.modules.push(Module { path: key.clone(), file, scope: HashMap::new(), items, is_std: pkg.is_none() });
        self.mod_pkg.push(pkg);
        self.by_path.insert(key, id);
        id
    }

    fn load_std(&mut self, name: &str) -> Option<ModId> {
        let key = format!("std.{name}");
        if let Some(i) = self.by_path.get(&key) {
            return Some(*i);
        }
        let (_, text) = STD.iter().find(|s| s.0 == name)?;
        let id = self.add_module(key, format!("<std>/{name}.nt"), text.to_string(), None);
        self.load_uses(id);
        Some(id)
    }

    fn load_file(&mut self, pkg: usize, rel: &[Name]) -> Option<ModId> {
        let key = format!("{}#{}", pkg, rel.join("."));
        if let Some(i) = self.by_path.get(&key) {
            return Some(*i);
        }
        let mut path = self.packages[pkg].src.clone();
        for r in rel {
            path.push(&**r);
        }
        path.set_extension("nt");
        let text = self.read(&path)?;
        let id = self.add_module(key, path.display().to_string(), text, Some(pkg));
        self.load_uses(id);
        Some(id)
    }

    fn read(&self, path: &Path) -> Option<String> {
        if let Some(t) = self.overlay.get(path) {
            return Some(t.clone());
        }
        std::fs::read_to_string(path).ok()
    }

    /// `use` yolunu en uzun modül önekine çözer; kalan parça öğe adıdır.
    fn find_module(&mut self, from: ModId, path: &[Ident]) -> Option<(ModId, usize)> {
        let names: Vec<Name> = path.iter().map(|i| i.name.clone()).collect();
        if &*names[0] == "std" {
            return names.get(1).and_then(|n| self.load_std(n)).map(|m| (m, 2));
        }
        let pkg = self.mod_pkg[from]?;
        let (pkg, off) = match self.packages[pkg].deps.get(&*names[0]) {
            Some(d) => (*d, 1),
            None => (pkg, 0),
        };
        for n in (off + 1..=names.len()).rev() {
            if let Some(m) = self.load_file(pkg, &names[off..n]) {
                return Some((m, n));
            }
        }
        if off == 1 {
            return self.load_file(pkg, &["lib".into()]).map(|m| (m, 1));
        }
        None
    }

    fn load_uses(&mut self, id: ModId) {
        for it in self.p.modules[id].items.clone() {
            if let Item::Use(u) = it {
                if self.find_module(id, &u.path).is_none() {
                    for v in split_use(&u) {
                        self.find_module(id, &v.path);
                    }
                }
            }
        }
    }

    pub fn load(mut self, root: &Path) -> Program {
        self.load_std("prelude");
        for (n, _) in STD {
            self.load_std(n);
        }
        let abs = root.to_path_buf();
        match self.read(&abs) {
            Some(text) => {
                let key = format!("0#{}", abs.file_stem().unwrap_or_default().to_string_lossy());
                let id = self.add_module(key, abs.display().to_string(), text, Some(0));
                self.load_uses(id);
            }
            None => {
                self.p.sm.add(abs.display().to_string(), String::new());
                let file = self.p.sm.files.len() as u32 - 1;
                self.p.err(Diag::error("E0004", Span { file, lo: 0, hi: 0 }, format!("dosya okunamadı: {}", abs.display())));
            }
        }
        self.declare();
        self.uses();
        self.p.collect();
        self.p
    }

    fn define(&mut self, m: ModId, id: &Ident, d: Def, is_pub: bool) {
        if RESERVED.contains(&&*id.name) {
            self.p.err(Diag::error("E0102", id.span, format!("'{}' yerleşik bir isimdir, yeniden tanımlanamaz", id.name)));
            return;
        }
        if self.p.modules[m].scope.insert(id.name.clone(), (d, is_pub)).is_some() {
            self.p.err(Diag::error("E0102", id.span, format!("'{}' bu modülde zaten tanımlı", id.name)));
        }
    }

    /// İlk geçiş: tüm öğelere kimlik verilir (imzalar sonra doldurulur).
    fn declare(&mut self) {
        for m in 0..self.p.modules.len() {
            for it in self.p.modules[m].items.clone() {
                match it {
                    Item::Fn(f) => {
                        if f.script && self.p.modules[..m].iter().any(|x| !x.is_std) {
                            self.p.err(Diag::error("E0105", f.span, "fonksiyon dışında kod yalnızca ana dosyada olabilir").help("kodu bir fonksiyonun içine alın"));
                        }
                        let id = self.p.push_fn(m, f.clone(), Container::None);
                        self.define(m, &f.name, Def::Fn(id), f.is_pub);
                    }
                    Item::Test(t) => {
                        let id = self.p.push_fn(m, t.decl.clone(), Container::None);
                        if self.mod_pkg[m] == Some(0) {
                            self.p.tests.push((t.name.clone(), id));
                        }
                    }
                    Item::Type(t) => {
                        let id = self.p.adts.len();
                        self.p.adts.push(AdtInfo {
                            name: t.name.name.clone(), module: m, generics: Generics::default(), is_enum: t.is_enum, variants: vec![],
                            hidden: false, drop_impl: None, is_copy: t.derives.iter().any(|d| &*d.name == "Copy"), span: t.name.span,
                            doc: t.doc.clone(),
                        });
                        self.define(m, &t.name, Def::Adt(id), t.is_pub);
                    }
                    Item::Alias(t) => {
                        let id = self.p.aliases.len();
                        let names = t.generics.iter().map(|g| g.name.name.clone()).collect();
                        self.p.aliases.push(AliasInfo { module: m, decl: t.clone(), names, open: false, ty: None });
                        self.define(m, &t.name, Def::Alias(id), t.is_pub);
                    }
                    Item::Trait(t) => {
                        let id = self.p.traits.len();
                        self.p.traits.push(TraitInfo {
                            name: t.name.name.clone(), module: m, generics: Generics::default(), supers: vec![], methods: vec![],
                            assoc: t.assoc.iter().map(|a| a.name.name.clone()).collect(), defaults: vec![], assoc_bounds: vec![],
                            span: t.name.span,
                        });
                        self.define(m, &t.name, Def::Trait(id), t.is_pub);
                    }
                    Item::Const(c) => {
                        let id = self.p.consts.len();
                        self.p.consts.push(ConstInfo { module: m, decl: c.clone(), ty: None });
                        self.define(m, &c.name, Def::Const(id), c.is_pub);
                    }
                    Item::Macro(c) => {
                        let id = self.p.macros.len();
                        self.p.macros.push((m, c.clone()));
                        self.define(m, &c.name, Def::Macro(id), c.is_pub);
                    }
                    Item::Impl(_) | Item::Use(_) => {}
                }
            }
        }
        let scope: Vec<(Name, Def)> = self.p.modules[0].scope.iter().map(|(n, d)| (n.clone(), d.0)).collect();
        for (n, d) in scope {
            // Dil tablosu &'static str anahtar ister; prelude isimleri süreç boyunca yaşar.
            let s: &'static str = intern(&n);
            match d {
                Def::Adt(i) => drop(self.p.lang.adts.insert(s, i)),
                Def::Trait(i) => drop(self.p.lang.traits.insert(s, i)),
                Def::Fn(i) => drop(self.p.lang.fns.insert(s, i)),
                _ => {}
            }
        }
    }

    fn uses(&mut self) {
        // `pub use` zincirleri için sabit noktaya kadar yinele.
        let mut pending: Vec<(ModId, Rc<UseDecl>)> = vec![];
        for (m, md) in self.p.modules.iter().enumerate() {
            pending.extend(md.items.iter().filter_map(|i| if let Item::Use(u) = i { Some((m, u.clone())) } else { None }));
        }
        loop {
            let n = pending.len();
            let mut rest = vec![];
            for (m, u) in pending {
                if !self.one_use(m, &u, false) {
                    rest.push((m, u));
                }
            }
            pending = rest;
            if pending.is_empty() || pending.len() == n {
                break;
            }
        }
        for (m, u) in pending {
            self.one_use(m, &u, true);
        }
    }

    fn one_use(&mut self, m: ModId, u: &UseDecl, report: bool) -> bool {
        let Some((target, used)) = self.find_module(m, &u.path) else {
            // `use std.{fs, json}`: süslü parantezdekiler modül olabilir.
            let parts = split_use(u);
            if !parts.is_empty() && (&*u.path[0].name == "std" || parts.iter().any(|v| self.find_module(m, &v.path).is_some())) {
                return parts.iter().fold(true, |ok, v| self.one_use(m, v, report) && ok);
            }
            if report {
                let p: Vec<&str> = u.path.iter().map(|i| &*i.name).collect();
                let mut d = Diag::error("E0101", u.span, format!("modül bulunamadı: {}", p.join(".")));
                if p[0] == "std" {
                    let l: Vec<&str> = STD.iter().map(|s| s.0).collect();
                    d = d.help(format!("std modülleri: {}", l.join(", ")));
                }
                self.p.err(d);
            }
            return false;
        };
        let rest = &u.path[used..];
        let lookup = |p: &Program, n: &Ident| -> Result<Def, Diag> {
            match p.modules[target].scope.get(&n.name) {
                Some((d, true)) => Ok(*d),
                Some(_) => Err(Diag::error("E0103", n.span, format!("'{}' özel; dışarıdan erişmek için 'pub' olmalı", n.name))),
                None => Err(Diag::error("E0101", n.span, format!("modülde '{}' adlı bir tanım yok", n.name))),
            }
        };
        let mut adds = vec![];
        match (&u.kind, rest) {
            (UseKind::Single(al), []) => {
                let n = al.clone().unwrap_or_else(|| u.path.last().unwrap().clone());
                adds.push((n, Def::Mod(target)));
            }
            (UseKind::Single(al), [item]) => match lookup(&self.p, item) {
                Ok(d) => adds.push((al.clone().unwrap_or_else(|| item.clone()), d)),
                Err(e) => {
                    if report {
                        self.p.err(e);
                    }
                    return false;
                }
            },
            (UseKind::Items(v), []) => {
                for i in v {
                    match lookup(&self.p, i) {
                        Ok(d) => adds.push((i.clone(), d)),
                        Err(e) => {
                            if report {
                                self.p.err(e);
                                continue;
                            }
                            return false;
                        }
                    }
                }
            }
            (UseKind::Glob, []) => {
                let v: Vec<_> = self.p.modules[target].scope.iter().filter(|x| x.1 .1).map(|(n, d)| (n.clone(), d.0)).collect();
                for (name, d) in v {
                    self.p.modules[m].scope.entry(name).or_insert((d, u.is_pub));
                }
            }
            _ => {
                if report {
                    self.p.err(Diag::error("E0101", rest[0].span, format!("modül bulunamadı: {}", rest[0].name)));
                }
                return false;
            }
        }
        for (n, d) in adds {
            match self.p.modules[m].scope.get(&n.name) {
                Some((old, _)) if *old == d => {}
                _ => self.define(m, &n, d, u.is_pub),
            }
        }
        true
    }
}

/// `a.{x, y}` -> `a.x`, `a.y`
fn split_use(u: &UseDecl) -> Vec<UseDecl> {
    let UseKind::Items(v) = &u.kind else { return vec![] };
    v.iter()
        .map(|i| {
            let mut path = u.path.clone();
            path.push(i.clone());
            UseDecl { path, kind: UseKind::Single(None), is_pub: u.is_pub, span: i.span }
        })
        .collect()
}

fn intern(s: &str) -> &'static str {
    thread_local!(static T: std::cell::RefCell<HashMap<String, &'static str>> = Default::default());
    T.with(|t| *t.borrow_mut().entry(s.to_string()).or_insert_with(|| Box::leak(s.to_string().into_boxed_str())))
}

/// Tip çözümleme bağlamı.
#[derive(Clone)]
pub struct Scope {
    pub module: ModId,
    pub generics: Vec<Name>,
    pub self_ty: Option<Ty>,
    pub assoc: Vec<Assoc>,
}

impl Program {
    fn push_fn(&mut self, module: ModId, decl: Rc<ast::FnDecl>, container: Container) -> FnId {
        self.fns.push(FnInfo {
            name: decl.name.name.clone(), module, generics: Generics::default(), nparent: 0, params: vec![], self_kind: decl.self_kind,
            ret: Ty::unit(), body_ret: Ty::unit(), from: None, is_async: decl.is_async, is_unsafe: decl.is_unsafe, is_pub: decl.is_pub,
            ext: decl.ext.clone(), track: decl.attrs.iter().any(|a| &**a == "track"), container, span: decl.span, decl, assoc: vec![],
        });
        self.fns.len() - 1
    }

    pub fn lookup(&self, m: ModId, n: &str) -> Option<Def> {
        self.modules[m].scope.get(n).map(|d| d.0).or_else(|| self.modules[0].scope.get(n).filter(|d| d.1).map(|d| d.0))
    }

    /// `a.b.C` yolunu çözer.
    pub fn lookup_path(&mut self, m: ModId, path: &[Name], span: Span) -> Option<Def> {
        let mut cur = match self.lookup(m, &path[0]) {
            Some(d) => d,
            None => {
                self.err(Diag::error("E0101", span, format!("tanımsız isim: '{}'", path[0])));
                return None;
            }
        };
        for n in &path[1..] {
            let Def::Mod(t) = cur else {
                self.err(Diag::error("E0101", span, format!("'{n}' öncesindeki isim bir modül değil")));
                return None;
            };
            match self.modules[t].scope.get(n).copied() {
                Some((d, vis)) => {
                    if !vis {
                        self.err(Diag::error("E0103", span, format!("'{n}' özel; dışarıdan erişmek için 'pub' olmalı")));
                    }
                    cur = d;
                }
                None => {
                    self.err(Diag::error("E0101", span, format!("modülde '{n}' adlı bir tanım yok")));
                    return None;
                }
            }
        }
        Some(cur)
    }

    /// Takma adın karşılığı olan tip.
    pub fn alias(&mut self, id: usize, args: &[Ty]) -> Ty {
        if let Some(t) = &self.aliases[id].ty {
            return t.subst(args);
        }
        let d = self.aliases[id].decl.clone();
        if self.aliases[id].open {
            self.err(Diag::error("E0104", d.name.span, format!("'{}' takma adı kendine başvuruyor", d.name.name)));
            return Ty::Error;
        }
        self.aliases[id].open = true;
        let sc = Scope { module: self.aliases[id].module, generics: self.aliases[id].names.clone(), self_ty: None, assoc: vec![] };
        let t = self.ty(&sc, &d.ty, &mut || None);
        self.aliases[id].ty = Some(t.clone());
        t.subst(args)
    }

    /// Desendeki tip yolu; takma ad asıl tipine çevrilir.
    pub fn pat_path(&mut self, m: ModId, path: &[Name], span: Span) -> Option<Def> {
        let d = self.lookup_path(m, path, span)?;
        Some(self.adt_of(d).map_or(d, Def::Adt))
    }

    pub fn adt_of(&self, d: Def) -> Option<AdtId> {
        match d {
            Def::Adt(i) => Some(i),
            Def::Alias(i) => match &self.aliases[i].ty {
                Some(Ty::Adt(a, _)) => Some(*a),
                _ => None,
            },
            _ => None,
        }
    }

    /// AST tipini çözer. `infer` verilirse `_` ve eksik argümanlar için kullanılır.
    pub fn ty(&mut self, sc: &Scope, t: &TypeExpr, infer: &mut dyn FnMut() -> Option<Ty>) -> Ty {
        match &t.kind {
            TyK::Path(path, args) => {
                if let [n] = path.as_slice() {
                    if let Some(i) = sc.generics.iter().rposition(|g| g == n) {
                        return Ty::Param(i, n.clone());
                    }
                    let prim = match &**n {
                        "Int" | "I64" => Some(INT),
                        "I8" => Some(Ty::Int(IntK::I8)),
                        "I16" => Some(Ty::Int(IntK::I16)),
                        "I32" => Some(Ty::Int(IntK::I32)),
                        "Byte" | "U8" => Some(Ty::Int(IntK::U8)),
                        "U16" => Some(Ty::Int(IntK::U16)),
                        "U32" => Some(Ty::Int(IntK::U32)),
                        "U64" => Some(Ty::Int(IntK::U64)),
                        "Float" | "F64" => Some(FLOAT),
                        "F32" => Some(Ty::Float(32)),
                        "Bool" => Some(Ty::Bool),
                        "Char" => Some(Ty::Char),
                        "Never" => Some(Ty::Never),
                        _ => None,
                    };
                    if let Some(p) = prim {
                        if !args.is_empty() {
                            self.err(Diag::error("E0104", t.span, format!("'{n}' tip argümanı almaz")));
                        }
                        return p;
                    }
                }
                if let [n, a] = path.as_slice() {
                    if sc.generics.contains(n) {
                        return self.assoc_ty(sc, n, a, t.span);
                    }
                }
                let args: Vec<Ty> = args.iter().map(|a| self.ty(sc, a, infer)).collect();
                match self.lookup_path(sc.module, path, t.span) {
                    Some(Def::Adt(id)) => {
                        let want = self.adt_arity(id);
                        if args.len() == want {
                            if let ("Box", [x @ (Ty::Dyn(..) | Ty::DynFn(..))]) = (&*self.adts[id].name, &args[..]) {
                                let d = if matches!(x, Ty::Dyn(..)) { "dyn" } else { "Fn" };
                                self.err(
                                    Diag::warning("U0006", t.span, format!("'{d}' değeri zaten kutuludur; `Box` ikinci bir bellek ayırır"))
                                        .help("`Box` yazmadan doğrudan kullanın"),
                                );
                            }
                            return Ty::Adt(id, args);
                        }
                        if args.is_empty() {
                            let v: Option<Vec<Ty>> = (0..want).map(|_| infer()).collect();
                            if let Some(v) = v {
                                return Ty::Adt(id, v);
                            }
                        }
                        let m = format!("'{}' {} tip argümanı bekliyor, {} verildi", self.adts[id].name, want, args.len());
                        self.err(Diag::error("E0104", t.span, m));
                        Ty::Error
                    }
                    Some(Def::Alias(id)) => {
                        let want = self.aliases[id].names.len();
                        if args.len() == want {
                            return self.alias(id, &args);
                        }
                        if args.is_empty() {
                            let v: Option<Vec<Ty>> = (0..want).map(|_| infer()).collect();
                            if let Some(v) = v {
                                return self.alias(id, &v);
                            }
                        }
                        let m = format!("'{}' {} tip argümanı bekliyor, {} verildi", self.aliases[id].decl.name.name, want, args.len());
                        self.err(Diag::error("E0104", t.span, m));
                        Ty::Error
                    }
                    Some(Def::Trait(i)) => {
                        let n = self.traits[i].name.clone();
                        self.err(
                            Diag::error("E0104", t.span, format!("'{n}' bir trait, tip değil"))
                                .help(format!("dinamik değer için `dyn {n}`, generic için `[T: {n}]` kullanın")),
                        );
                        Ty::Error
                    }
                    Some(_) => {
                        self.err(Diag::error("E0104", t.span, format!("'{}' bir tip değil", path.join("."))));
                        Ty::Error
                    }
                    None => Ty::Error,
                }
            }
            TyK::SelfTy => match &sc.self_ty {
                Some(t) => t.clone(),
                None => {
                    self.err(Diag::error("E0104", t.span, "'Self' yalnızca type, trait ve uygulama içinde kullanılabilir"));
                    Ty::Error
                }
            },
            TyK::SelfAssoc(a) => self.assoc_ty(sc, &"Self".into(), a, t.span),
            TyK::Bind(n, _) => {
                self.err(Diag::error("E0104", n.span, format!("'{} = ...' yalnızca trait argümanlarında yazılabilir", n.name)));
                Ty::Error
            }
            TyK::Slice(_) => {
                self.err(
                    Diag::error("E0104", t.span, "'[T]' tek başına bir tip değil; dilim bir ödünçtür")
                        .help("dilim için `&[T]` ya da `~[T]`, sahipli dizi için `List[T]` yazın"),
                );
                Ty::Error
            }
            TyK::Ref(m, x) if matches!(x.kind, TyK::Slice(_)) => {
                let TyK::Slice(e) = &x.kind else { unreachable!() };
                let e = self.ty(sc, e, infer);
                self.adt(if *m { "SliceMut" } else { "Slice" }, vec![e])
            }
            TyK::Ref(m, x) => Ty::Ref(*m, Box::new(self.ty(sc, x, infer))),
            TyK::Ptr(x) => Ty::Ptr(Box::new(self.ty(sc, x, infer))),
            TyK::Tuple(v) => Ty::Tuple(v.iter().map(|x| self.ty(sc, x, infer)).collect()),
            TyK::Array(x, n) => Ty::Array(Box::new(self.ty(sc, x, infer)), *n),
            TyK::Fn(p, r) => {
                let p = p.iter().map(|x| self.ty(sc, x, infer)).collect();
                Ty::DynFn(p, Box::new(self.ty(sc, r, infer)))
            }
            TyK::Dyn(x) => match self.trait_ref(sc, x, "", None, infer) {
                Some((id, a)) => Ty::Dyn(id, a),
                None => Ty::Error,
            },
            TyK::Infer => infer().unwrap_or_else(|| {
                self.err(Diag::error("E0104", t.span, "'_' burada kullanılamaz; tipi açıkça yazın"));
                Ty::Error
            }),
        }
    }

    fn adt_arity(&self, id: AdtId) -> usize {
        self.adts[id].generics.names.len()
    }

    /// `sahip.ad` ilişkili tipi.
    fn assoc_ty(&mut self, sc: &Scope, owner: &Name, a: &Name, span: Span) -> Ty {
        if let Some(x) = sc.assoc.iter().find(|x| x.owner == *owner && x.name == *a) {
            return x.ty.clone();
        }
        let mut d = Diag::error("E0104", span, format!("'{owner}' için '{a}' adlı bir ilişkili tip yok"));
        if &**owner != "Self" {
            d = d.help(format!("sınırdaki trait '{a}' tipini bildirmeli: `[{owner}: Trait]`; tip alanlarında ayrı bir tip parametresi kullanın"));
        }
        self.err(d);
        Ty::Error
    }

    /// Hata üretmeden trait adını çözer.
    fn trait_quiet(&self, m: ModId, t: &TypeExpr) -> Option<TraitId> {
        let TyK::Path(path, _) = &t.kind else { return None };
        let mut cur = self.lookup(m, &path[0])?;
        for n in &path[1..] {
            let Def::Mod(x) = cur else { return None };
            cur = self.modules[x].scope.get(n)?.0;
        }
        if let Def::Trait(i) = cur { Some(i) } else { None }
    }

    /// Sınırlardaki trait'lerin ilişkili tipleri için gizli generic parametreler ekler:
    /// `fn f[I: Kap](..) -> I.Oge`, içeride `fn f[I: Kap[$], $](..) -> $` olur.
    fn hidden_params(&mut self, sc: &mut Scope, gs: &[GenericParam]) {
        for g in gs {
            let owner = &g.name.name;
            for b in &g.bounds {
                let BoundExpr::Trait(te) = b else { continue };
                let Some(tr) = self.trait_quiet(sc.module, te) else { continue };
                let TyK::Path(_, targs) = &te.kind else { continue };
                let me = Ty::Param(sc.generics.iter().rposition(|n| n == owner).unwrap(), owner.clone());
                let k = self.traits[tr].generics.names.len() - 1 - self.traits[tr].assoc.len();
                for (i, a) in self.traits[tr].assoc.clone().into_iter().enumerate() {
                    let bound = targs.iter().find_map(|t| match &t.kind {
                        TyK::Bind(n, t) if n.name == a => Some(t.clone()),
                        _ => None,
                    });
                    let ty = match bound {
                        Some(t) => self.ty(sc, &t, &mut Self::no_infer),
                        None if self.traits[tr].defaults[k + i].is_some() => self.default_ty(tr, k + i, Some(&me)).unwrap(),
                        None => {
                            let mut n: Name = format!("{owner}.{a}").into();
                            if sc.generics.contains(&n) {
                                n = format!("{owner}.{}.{a}", self.traits[tr].name).into();
                            }
                            sc.generics.push(n.clone());
                            Ty::Param(sc.generics.len() - 1, n)
                        }
                    };
                    sc.assoc.push(Assoc { owner: owner.clone(), tr, name: a, ty });
                }
                // Üst trait'lerin ilişkili tiplerine de `I.Ad` ile ulaşılır.
                let own: Vec<Ty> = sc.assoc.iter().filter(|x| x.owner == *owner && x.tr == tr).map(|x| x.ty.clone()).collect();
                let plain = self.traits[tr].generics.names.len() - 1 - own.len();
                for (u, ua) in self.traits[tr].supers.clone() {
                    let names = self.traits[u].assoc.clone();
                    for (name, t) in names.iter().zip(&ua[ua.len() - names.len()..]) {
                        // Self ve açık argümanlara bağlı olanlar burada bilinemez.
                        if t.any(&mut |t| matches!(t, Ty::Param(i, _) if *i <= plain)) {
                            continue;
                        }
                        let s: Vec<Ty> = vec![Ty::Error; plain + 1].into_iter().chain(own.iter().cloned()).collect();
                        sc.assoc.push(Assoc { owner: owner.clone(), tr: u, name: name.clone(), ty: t.subst(&s) });
                    }
                }
            }
        }
    }

    /// Varsayılanı olmayan ilişkili tipi var mı?
    fn free_assoc(&self, tr: TraitId) -> bool {
        let t = &self.traits[tr];
        t.defaults.iter().rev().take(t.assoc.len()).any(|d| d.is_none())
    }

    /// `owner`: yazılmamış ilişkili tiplerin kapsamda aranacağı ad (`Self`, `I`); yoksa boş.
    /// `me`: trait'i uygulayan tip, varsayılanlar için.
    fn trait_ref(
        &mut self, sc: &Scope, t: &TypeExpr, owner: &str, me: Option<&Ty>, infer: &mut dyn FnMut() -> Option<Ty>,
    ) -> Option<(TraitId, Vec<Ty>)> {
        let TyK::Path(path, args) = &t.kind else {
            self.err(Diag::error("E0104", t.span, "trait adı bekleniyordu"));
            return None;
        };
        let (binds, args): (Vec<_>, Vec<_>) = args.iter().partition(|a| matches!(a.kind, TyK::Bind(..)));
        let mut args: Vec<Ty> = args.iter().map(|a| self.ty(sc, a, infer)).collect();
        match self.lookup_path(sc.module, path, t.span)? {
            Def::Trait(id) => {
                let want = self.traits[id].generics.names.len() - 1 - self.traits[id].assoc.len();
                while args.len() < want {
                    let Some(d) = self.default_ty(id, args.len(), me) else { break };
                    args.push(d);
                }
                if args.len() != want {
                    let m = format!("'{}' trait'i {} tip argümanı bekliyor, {} verildi", self.traits[id].name, want, args.len());
                    self.err(Diag::error("E0104", t.span, m));
                    return None;
                }
                let names = self.traits[id].assoc.clone();
                for b in &binds {
                    let TyK::Bind(n, _) = &b.kind else { continue };
                    if !names.contains(&n.name) {
                        let m = format!("'{}' trait'inde '{}' adlı bir ilişkili tip yok", self.traits[id].name, n.name);
                        self.err(Diag::error("E0104", n.span, m));
                        return None;
                    }
                }
                for (i, a) in names.into_iter().enumerate() {
                    let def = self.default_ty(id, want + i, me);
                    let known = sc.assoc.iter().find(|x| *x.owner == *owner && x.tr == id && x.name == a).map(|x| x.ty.clone());
                    let bound = binds.iter().find_map(|b| match &b.kind {
                        TyK::Bind(n, t) if n.name == a => Some(t),
                        _ => None,
                    });
                    let ty = match (known, bound) {
                        // Aynı trait'in iki sınırı olabilir (`T: Mul + Mul[Float, Out = V]`): yazılan geçerlidir.
                        (_, Some(t)) if def.is_some() && owner != "Self" => self.ty(sc, t, infer),
                        (_, None) if def.is_some() && owner != "Self" => def.unwrap(),
                        (Some(t), _) => t,
                        (None, Some(t)) => self.ty(sc, t, infer),
                        (None, None) => match infer() {
                            Some(t) => t,
                            None => {
                                let n = self.traits[id].name.clone();
                                self.err(
                                    Diag::error("E0104", t.span, format!("'{n}' trait'inin '{a}' ilişkili tipi belirtilmemiş"))
                                        .help(format!("`{n}[{a} = Tip]` yazın")),
                                );
                                return None;
                            }
                        },
                    };
                    args.push(ty);
                }
                Some((id, args))
            }
            _ => {
                self.err(Diag::error("E0104", t.span, format!("'{}' bir trait değil", path.join("."))));
                None
            }
        }
    }

    fn no_infer() -> Option<Ty> {
        None
    }

    fn bounds(&mut self, sc: &Scope, gs: &[GenericParam]) -> Vec<(Ty, Bound)> {
        let mut out = vec![];
        for g in gs {
            let i = sc.generics.iter().rposition(|n| *n == g.name.name).unwrap();
            let t = Ty::Param(i, g.name.name.clone());
            self.bounds_of(sc, &t, g, &g.name.name, &mut out);
        }
        out
    }

    fn bounds_of(&mut self, sc: &Scope, t: &Ty, g: &GenericParam, owner: &str, out: &mut Vec<(Ty, Bound)>) {
        {
            for b in &g.bounds {
                let b = match b {
                    BoundExpr::Fn { once, params, ret } => Bound::Fn {
                        once: *once,
                        params: params.iter().map(|p| self.ty(sc, p, &mut Self::no_infer)).collect(),
                        ret: self.ty(sc, ret, &mut Self::no_infer),
                    },
                    BoundExpr::Trait(te) => {
                        if let TyK::Path(p, a) = &te.kind {
                            if p.len() == 1 && a.is_empty() {
                                let k = match &*p[0] {
                                    "Copy" => Some(Bound::Copy),
                                    "Owned" => Some(Bound::Owned),
                                    "Send" => Some(Bound::Send),
                                    "SendRef" => Some(Bound::SendRef),
                                    _ => None,
                                };
                                if let Some(k) = k {
                                    out.push((t.clone(), k));
                                    continue;
                                }
                            }
                        }
                        match self.trait_ref(sc, te, owner, Some(t), &mut Self::no_infer) {
                            Some((id, a)) => Bound::Trait(id, a),
                            None => continue,
                        }
                    }
                };
                out.push((t.clone(), b));
            }
        }
    }

    /// Üst trait'leri de sınır listesine ekler.
    fn elaborate(&self, mut b: Vec<(Ty, Bound)>) -> Vec<(Ty, Bound)> {
        let mut i = 0;
        while i < b.len() {
            if let (t, Bound::Trait(id, args)) = &b[i] {
                let s: Vec<Ty> = std::iter::once(t.clone()).chain(args.iter().cloned()).collect();
                let mut new: Vec<_> =
                    self.traits[*id].supers.iter().map(|(u, a)| (t.clone(), Bound::Trait(*u, a.iter().map(|x| x.subst(&s)).collect()))).collect();
                new.extend(self.traits[*id].assoc_bounds.iter().map(|(t, b)| (t.subst(&s), subst_bound(b, &s))));
                for n in new {
                    let dup = b.iter().any(|x| {
                        x.0 == n.0
                            && match (&x.1, &n.1) {
                                (Bound::Trait(p, a), Bound::Trait(q, b)) => p == q && a[..self.sel(*p)] == b[..self.sel(*p)],
                                (Bound::Copy, Bound::Copy) | (Bound::Owned, Bound::Owned) | (Bound::Send, Bound::Send) | (Bound::SendRef, Bound::SendRef) => true,
                                _ => false,
                            }
                    });
                    if !dup {
                        b.push(n);
                    }
                }
            }
            i += 1;
        }
        b
    }

    /// Bu adla tanımlanan öğe. Aynı ad iki kez tanımlandıysa (E0102) yalnızca geçerli olan döner.
    fn own_def(&self, m: ModId, n: &Ident) -> Option<Def> {
        let d = self.modules[m].scope.get(&n.name)?.0;
        let sp = match d {
            Def::Adt(i) => self.adts[i].span,
            Def::Trait(i) => self.traits[i].span,
            _ => return None,
        };
        (sp == n.span).then_some(d)
    }

    fn collect(&mut self) {
        let items: Vec<(ModId, Item)> =
            self.modules.iter().enumerate().flat_map(|(m, x)| x.items.iter().map(move |i| (m, i.clone()))).collect();
        // 1) generic isimleri (arity) — tipler birbirine ileri referans verebilir.
        for (m, it) in &items {
            match it {
                Item::Type(t) => {
                    if let Some(Def::Adt(id)) = self.own_def(*m, &t.name) {
                        self.adts[id].generics.names = t.generics.iter().map(|g| g.name.name.clone()).collect();
                    }
                }
                Item::Trait(t) => {
                    if let Some(Def::Trait(id)) = self.own_def(*m, &t.name) {
                        let mut n: Vec<Name> = vec!["Self".into()];
                        n.extend(t.generics.iter().map(|g| g.name.name.clone()));
                        for (i, a) in t.assoc.iter().enumerate() {
                            if t.assoc[..i].iter().any(|b| b.name.name == a.name.name) {
                                self.err(Diag::error("E0102", a.name.span, format!("'{}' ilişkili tipi iki kez tanımlanmış", a.name.name)));
                            }
                            n.push(format!("Self.{}", a.name.name).into());
                        }
                        self.traits[id].generics.names = n;
                    }
                }
                _ => {}
            }
        }
        // Trait parametrelerinin varsayılanları yalnızca Self'i görür.
        for (m, it) in &items {
            let Item::Trait(t) = it else { continue };
            let Some(Def::Trait(id)) = self.own_def(*m, &t.name) else { continue };
            let me: Name = "Self".into();
            let sc = Scope { module: *m, generics: vec![me.clone()], self_ty: Some(Ty::Param(0, me)), assoc: vec![] };
            self.traits[id].defaults = t.defaults.iter().map(|d| d.as_ref().map(|d| self.ty(&sc, d, &mut Self::no_infer))).collect();
        }
        for i in 0..self.aliases.len() {
            self.alias(i, &[]);
        }
        // 2) alanlar ve üst trait'ler
        for (m, it) in &items {
            match it {
                Item::Type(t) => {
                    let Some(Def::Adt(id)) = self.own_def(*m, &t.name) else { continue };
                    let names = self.adts[id].generics.names.clone();
                    let self_ty = Ty::Adt(id, self.adts[id].generics.identity());
                    let sc = Scope { module: *m, generics: names, self_ty: Some(self_ty), assoc: vec![] };
                    // Struct sınırlarında ilişkili tipler serbest kalır.
                    for g in &t.generics {
                        for b in &g.bounds {
                            if let BoundExpr::Trait(te) = b {
                                if self.trait_quiet(*m, te).is_some_and(|t| self.free_assoc(t)) {
                                    self.trait_ref(&sc, te, "", None, &mut || Some(Ty::Error));
                                    continue;
                                }
                            }
                            let one = GenericParam { name: g.name.clone(), bounds: vec![b.clone()] };
                            let v = self.bounds(&sc, &[one]);
                            self.adts[id].generics.bounds.extend(v);
                        }
                    }
                    let mut vs: Vec<VariantInfo> = vec![];
                    for (n, fs) in &t.variants {
                        if vs.iter().any(|v| v.name == n.name) {
                            self.err(Diag::error("E0102", n.span, format!("'{}' varyantı iki kez tanımlanmış", n.name)));
                        }
                        let mut fields: Vec<FieldInfo> = vec![];
                        for f in fs {
                            if fields.iter().any(|g| g.name == f.name.name) {
                                self.err(Diag::error("E0102", f.name.span, format!("'{}' alanı iki kez tanımlanmış", f.name.name)));
                            }
                            let ty = self.ty(&sc, &f.ty, &mut Self::no_infer);
                            fields.push(FieldInfo { name: f.name.name.clone(), ty, is_pub: f.is_pub });
                        }
                        vs.push(VariantInfo { name: n.name.clone(), fields });
                    }
                    self.adts[id].variants = vs;
                }
                Item::Trait(t) => {
                    let Some(Def::Trait(id)) = self.own_def(*m, &t.name) else { continue };
                    let names = self.traits[id].generics.names.clone();
                    let sc = self.trait_scope(*m, id);
                    let _ = names;
                    let sup: Vec<_> = t.supers.iter().filter_map(|s| self.trait_ref(&sc, s, "", Some(&Ty::Param(0, "Self".into())), &mut Self::no_infer)).collect();
                    self.traits[id].supers = sup;
                    let mut ab = vec![];
                    for g in &t.assoc {
                        let ty = self.assoc_ty(&sc, &"Self".into(), &g.name.name, g.name.span);
                        self.bounds_of(&sc, &ty, g, "", &mut ab);
                    }
                    self.traits[id].assoc_bounds = ab;
                }
                _ => {}
            }
        }
        self.hidden_fixpoint();
        self.check_infinite();
        // 3) trait metot imzaları
        for (m, it) in &items {
            let Item::Trait(t) = it else { continue };
            let Some(Def::Trait(id)) = self.own_def(*m, &t.name) else { continue };
            let names = self.traits[id].generics.names.clone();
            let sc = self.trait_scope(*m, id);
            let mut bounds = self.bounds(&sc, &t.generics);
            let own = names[1..].iter().enumerate().map(|(i, n)| Ty::Param(i + 1, n.clone())).collect();
            bounds.push((Ty::Param(0, "Self".into()), Bound::Trait(id, own)));
            let g = Generics { names, bounds: self.elaborate(bounds) };
            self.traits[id].generics.bounds = g.bounds.clone();
            for d in &t.methods {
                let f = self.push_fn(*m, d.clone(), Container::Trait(id));
                self.fns[f].is_pub = true;
                self.sig(f, &sc, &g);
                self.traits[id].methods.push(f);
                self.trait_methods.entry(d.name.name.clone()).or_default().push((id, f));
            }
        }
        // 4) fonksiyonlar, impl'ler, türetmeler
        for id in 0..self.fns.len() {
            if self.fns[id].container == Container::None {
                let sc = Scope { module: self.fns[id].module, generics: vec![], self_ty: None, assoc: vec![] };
                self.sig(id, &sc, &Generics::default());
            }
        }
        for (m, it) in &items {
            match it {
                Item::Impl(d) => self.collect_impl(*m, d),
                Item::Type(t) if self.own_def(*m, &t.name).is_some() => {
                    for d in &t.derives {
                        if &*d.name != "Copy" {
                            if let Some(im) = crate::derive::derive(self, t, d) {
                                self.collect_impl(*m, &im);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.auto_clone(&items);
        self.check_coherence();
        self.check_impls();
    }

    /// Drop uygulamayan ve bütün alanları kopyalanabilen kullanıcı tipleri kendiliğinden Clone olur.
    fn auto_clone(&mut self, items: &[(ModId, Item)]) {
        let Some(tr) = self.lang.traits.get("Clone").copied() else { return };
        let has: Vec<AdtId> = self.trait_impls.get(&tr).into_iter().flatten().filter_map(|i| match &self.impls[*i].self_ty {
            Ty::Adt(a, _) => Some(*a),
            _ => None,
        }).collect();
        let mut v: Vec<AdtId> = (0..self.adts.len())
            .filter(|i| !self.modules[self.adts[*i].module].is_std && self.adts[*i].drop_impl.is_none() && !has.contains(i))
            .collect();
        loop {
            let n = v.len();
            let keep: Vec<AdtId> = v.iter().copied().filter(|i| {
                let a = &self.adts[*i];
                let mut env = a.generics.bounds.clone();
                env.extend(a.generics.identity().into_iter().map(|t| (t, Bound::Trait(tr, vec![]))));
                a.variants.iter().flat_map(|x| &x.fields).all(|f| self.cloneable(&f.ty, &env, &v))
            }).collect();
            v = keep;
            if v.len() == n {
                break;
            }
        }
        for (m, it) in items {
            if let Item::Type(t) = it {
                if self.own_def(*m, &t.name).is_some() && v.iter().any(|i| self.adts[*i].module == *m && self.adts[*i].name == t.name.name) {
                    let d = Ident { name: "Clone".into(), span: t.name.span };
                    if let Some(im) = crate::derive::derive(self, t, &d) {
                        self.collect_impl(*m, &im);
                    }
                }
            }
        }
    }

    fn trait_scope(&self, m: ModId, id: TraitId) -> Scope {
        let t = &self.traits[id];
        let names = t.generics.names.clone();
        let off = names.len() - t.assoc.len();
        let own = t.assoc.iter().enumerate().map(|(i, a)| Assoc {
            owner: "Self".into(), tr: id, name: a.clone(), ty: Ty::Param(off + i, names[off + i].clone()),
        });
        Scope { module: m, self_ty: Some(Ty::Param(0, "Self".into())), assoc: own.collect(), generics: names }
    }

    fn sig(&mut self, id: FnId, sc: &Scope, parent: &Generics) {
        let d = self.fns[id].decl.clone();
        let mut sc = sc.clone();
        for g in &d.generics {
            if sc.generics.contains(&g.name.name) {
                self.err(Diag::error("E0102", g.name.span, format!("'{}' generic adı zaten kullanılıyor", g.name.name)));
            }
            sc.generics.push(g.name.name.clone());
        }
        self.hidden_params(&mut sc, &d.generics);
        let mut bounds = parent.bounds.clone();
        bounds.extend(self.bounds(&sc, &d.generics));
        let g = Generics { names: sc.generics.clone(), bounds: self.elaborate(bounds) };
        let mut params: Vec<(Name, Ty)> = vec![];
        if let Some(k) = d.self_kind {
            match &sc.self_ty {
                Some(t) => params.push((
                    "self".into(),
                    match k {
                        SelfKind::Value => t.clone(),
                        SelfKind::Ref => Ty::rf(false, t.clone()),
                        SelfKind::Mut => Ty::rf(true, t.clone()),
                    },
                )),
                None => self.err(Diag::error("E0105", d.span, "'self' parametresi yalnızca type, trait ve uygulama içindeki metotlarda olabilir")),
            }
        }
        for p in &d.params {
            if params.iter().any(|q| q.0 == p.name.name) && &*p.name.name != "_" {
                self.err(Diag::error("E0102", p.name.span, format!("'{}' parametresi iki kez tanımlanmış", p.name.name)));
            }
            let t = self.ty(&sc, &p.ty, &mut Self::no_infer);
            params.push((p.name.name.clone(), t));
        }
        let ret = d.ret.as_ref().map_or(Ty::unit(), |r| self.ty(&sc, r, &mut Self::no_infer));
        self.lend_params(id, &d, &g, &mut params, &ret);
        let mut from = None;
        if let Some(fs) = &d.from {
            let mut v = vec![];
            for f in fs {
                if &*f.name == "Self" && d.self_kind.is_some() {
                    v.push(FromSrc::SelfInner);
                } else if let Some(i) = params.iter().position(|p| p.0 == f.name) {
                    v.push(FromSrc::Param(i));
                } else {
                    self.err(Diag::error("E0105", f.span, format!("'from' cümlesindeki '{}' bir parametre değil", f.name)));
                }
            }
            from = Some(v);
        }
        if d.is_async {
            let bad = params.iter().any(|p| self.has_refs(&p.1, &|_| false)) || self.has_refs(&ret, &|_| false);
            if bad {
                self.err(
                    Diag::error("E0106", d.span, "async fonksiyonlar ödünç alınmış parametre alamaz veya döndüremez")
                        .help("değeri sahipliğiyle geçirin ya da `Shared[T]` ile paylaşın"),
                );
            }
        }
        let is_intrinsic_ok = self.modules[self.fns[id].module].is_std;
        if d.ext.as_deref() == Some("intrinsic") && !is_intrinsic_ok {
            self.err(Diag::error("E0105", d.span, "extern \"intrinsic\" yalnızca standart kütüphanede kullanılabilir"));
        }
        if d.ext.is_some() && d.body.is_some() {
            self.err(Diag::error("E0105", d.span, "extern fonksiyonun gövdesi olamaz"));
        }
        if d.body.is_none() && d.ext.is_none() && !matches!(self.fns[id].container, Container::Trait(_)) {
            self.err(Diag::error("E0105", d.span, "fonksiyon gövdesi eksik"));
        }
        let is_c = d.ext.as_deref() == Some("C");
        let outer = if d.is_async { self.adt("Future", vec![ret.clone()]) } else { ret.clone() };
        let f = &mut self.fns[id];
        f.nparent = parent.names.len();
        f.generics = g;
        if d.is_async {
            for (i, n) in f.generics.names.iter().enumerate() {
                f.generics.bounds.push((Ty::Param(i, n.clone()), Bound::Owned));
            }
        }
        f.params = params;
        f.assoc = sc.assoc;
        f.body_ret = ret;
        f.ret = outer;
        f.from = from;
        f.is_unsafe |= is_c;
    }

    /// Referans döndüren ama kaynağı yazılmamış fonksiyon: `ilk(l: List[T]) -> &T` parametresini
    /// `&` yazılmış gibi ödünç alır.
    fn lend_params(&self, id: FnId, d: &FnDecl, g: &Generics, params: &mut [(Name, Ty)], ret: &Ty) {
        let f = &self.fns[id];
        let own = match f.container {
            Container::None => true,
            Container::Impl(i) => self.impls[i].trait_ref.is_none(),
            Container::Trait(_) => false,
        };
        let refs = |t: &Ty| self.has_refs(t, &|_| false);
        if self.strict || d.is_async || !own || d.ext.is_some() || self.modules[f.module].is_std || !refs(ret) || params.iter().any(|p| refs(&p.1)) {
            return;
        }
        let first = params.len() - d.params.len();
        for (p, a) in params[first..].iter_mut().zip(&d.params) {
            if !a.mutable && !self.is_copy(&p.1, &g.bounds) {
                p.1 = Ty::rf(false, p.1.clone());
            }
        }
    }

    fn collect_impl(&mut self, m: ModId, d: &ImplDecl) {
        let mut sc0 = Scope { module: m, generics: d.generics.iter().map(|g| g.name.name.clone()).collect(), self_ty: None, assoc: vec![] };
        self.hidden_params(&mut sc0, &d.generics);
        let self_ty = self.ty(&sc0, &d.self_ty, &mut Self::no_infer);
        if self_ty == Ty::Error {
            return;
        }
        let mut sc = Scope { self_ty: Some(self_ty.clone()), ..sc0 };
        if !self.impl_assoc(&mut sc, d) {
            return;
        }
        let bounds = self.bounds(&sc, &d.generics);
        let g = Generics { names: sc.generics.clone(), bounds: self.elaborate(bounds) };
        // `unsafe impl Send for X {}`
        let mut trait_ref = None;
        if let Some(t) = &d.trait_ {
            if let TyK::Path(p, _) = &t.kind {
                if p.len() == 1 && &*p[0] == "Send" {
                    if !d.is_unsafe {
                        self.err(Diag::error("E0107", d.span, "Send'i elle uygulamak `unsafe Tip: Send` gerektirir"));
                    }
                    let Some(marker) = self.lang.traits.get("SendMarker").copied() else { return };
                    let id = self.impls.len();
                    self.impls.push(ImplInfo {
                        generics: g, self_ty, trait_ref: Some((marker, vec![])), methods: HashMap::new(), module: m, span: d.span,
                    });
                    self.trait_impls.entry(marker).or_default().push(id);
                    return;
                }
            }
            match self.trait_ref(&sc, t, "Self", Some(&self_ty), &mut Self::no_infer) {
                Some(r) => trait_ref = Some(r),
                None => return,
            }
        }
        let is_std = self.modules[m].is_std;
        let local = |p: &Program, om: ModId| is_std || p.modules[om].is_std == p.modules[m].is_std;
        match &trait_ref {
            None => {
                let ok = match &self_ty {
                    Ty::Adt(i, _) => local(self, self.adts[*i].module),
                    Ty::Param(..) => false,
                    _ => is_std,
                };
                if !ok {
                    let t = self.show(&self_ty);
                    self.err(
                        Diag::error("E0108", d.span, format!("'{t}' bu pakette tanımlı değil; ona doğrudan metot eklenemez"))
                            .help("bir trait tanımlayıp o tip için uygulayın"),
                    );
                    return;
                }
            }
            Some((tr, targs)) => {
                let mine = |t: &Ty| matches!(t, Ty::Adt(i, _) if local(self, self.adts[*i].module));
                // `Float: Mul[Vek]`: argüman bu pakettense başka paket aynı uygulamayı yazamaz.
                let own = is_std || mine(&self_ty) || !matches!(self_ty, Ty::Param(..)) && targs[..self.sel(*tr)].iter().any(mine);
                if !own && !local(self, self.traits[*tr].module) {
                    self.err(Diag::error("E0108", d.span, "ne trait ne de tip bu pakette tanımlı; bu uygulama başka paketlerle çakışabilir"));
                    return;
                }
            }
        }
        let id = self.impls.len();
        self.impls.push(ImplInfo {
            generics: g.clone(), self_ty: self_ty.clone(), trait_ref: trait_ref.clone(), methods: HashMap::new(), module: m, span: d.span,
        });
        if let Some((t, _)) = &trait_ref {
            self.trait_impls.entry(*t).or_default().push(id);
            if self.lang.traits.get("Drop") == Some(t) {
                match &self_ty {
                    Ty::Adt(a, args) => {
                        let generic = args.iter().enumerate().all(|(i, t)| matches!(t, Ty::Param(j, _) if *j == i));
                        if !generic || !g.bounds.is_empty() {
                            self.err(Diag::error("E0109", d.span, "Drop, tipin tüm örnekleri için sınırsız uygulanmalı"));
                        }
                        if self.adts[*a].is_copy {
                            self.err(Diag::error("E0109", d.span, "Copy olan bir tip Drop uygulayamaz"));
                        }
                        self.adts[*a].drop_impl = Some(id);
                    }
                    _ => self.err(Diag::error("E0109", d.span, "Drop yalnızca `type` ile tanımlanan tiplere uygulanabilir")),
                }
            }
        }
        for md in &d.methods {
            let f = self.push_fn(m, md.clone(), Container::Impl(id));
            if trait_ref.is_some() {
                self.fns[f].is_pub = true;
            }
            self.sig(f, &sc, &g);
            if self.impls[id].methods.insert(md.name.name.clone(), f).is_some() {
                self.err(Diag::error("E0102", md.span, format!("'{}' metodu iki kez tanımlanmış", md.name.name)));
            }
            if trait_ref.is_none() {
                self.inherent.entry(md.name.name.clone()).or_default().push((id, f));
            }
        }
    }

    /// `type Ad = T` tanımlarını kapsama ekler; trait'in istedikleriyle karşılaştırır.
    fn impl_assoc(&mut self, sc: &mut Scope, d: &ImplDecl) -> bool {
        let tr = d.trait_.as_ref().and_then(|t| self.trait_quiet(sc.module, t));
        let want = tr.map_or(vec![], |t| self.traits[t].assoc.clone());
        let mut ok = true;
        for (i, (n, t)) in d.assoc.iter().enumerate() {
            let msg = if d.assoc[..i].iter().any(|x| x.0.name == n.name) {
                format!("'{}' ilişkili tipi iki kez tanımlanmış", n.name)
            } else if tr.is_none() && d.trait_.is_none() {
                "ilişkili tip yalnızca trait uygulamasında tanımlanabilir".to_string()
            } else if tr.is_some() && !want.contains(&n.name) {
                format!("'{}' ilişkili tipi '{}' trait'inde yok", n.name, self.traits[tr.unwrap()].name)
            } else {
                let ty = self.ty(sc, t, &mut Self::no_infer);
                if let Some(tr) = tr {
                    sc.assoc.push(Assoc { owner: "Self".into(), tr, name: n.name.clone(), ty });
                }
                continue;
            };
            self.err(Diag::error("E0112", n.span, msg));
            ok = false;
        }
        // Yazılmayan ama varsayılanı olan ilişkili tipler.
        if let (Some(tr), Some(TyK::Path(_, targs)), Some(me)) = (tr, d.trait_.as_ref().map(|t| &t.kind), sc.self_ty.clone()) {
            let k = self.traits[tr].generics.names.len() - 1 - want.len();
            for (i, a) in want.iter().enumerate() {
                let Some(def) = self.default_ty(tr, k + i, Some(&me)) else { continue };
                if d.assoc.iter().any(|x| x.0.name == *a) {
                    continue;
                }
                let bound = targs.iter().find_map(|t| match &t.kind {
                    TyK::Bind(n, t) if n.name == *a => Some(t),
                    _ => None,
                });
                let ty = match bound {
                    Some(t) => self.ty(sc, t, &mut Self::no_infer),
                    None => def,
                };
                sc.assoc.push(Assoc { owner: "Self".into(), tr, name: a.clone(), ty });
            }
        }
        let want: Vec<Name> = want.into_iter().filter(|w| !sc.assoc.iter().any(|x| &*x.owner == "Self" && Some(x.tr) == tr && x.name == *w)).collect();
        let miss: Vec<&str> = want.iter().filter(|w| !d.assoc.iter().any(|x| x.0.name == **w)).map(|w| &**w).collect();
        if let (Some(tr), false) = (tr, miss.is_empty()) {
            let m = format!("'{}' trait'inin eksik ilişkili tipleri: {}", self.traits[tr].name, miss.join(", "));
            self.err(Diag::error("E0112", d.span, m).help(format!("`type {} = ...` ekleyin", miss[0])));
            ok = false;
        }
        ok
    }

    fn hidden_fixpoint(&mut self) {
        loop {
            let mut ch = false;
            for i in 0..self.adts.len() {
                if !self.adts[i].hidden
                    && self.adts[i].variants.iter().flat_map(|v| &v.fields).any(|f| self.has_refs(&f.ty, &|_| false))
                {
                    self.adts[i].hidden = true;
                    ch = true;
                }
            }
            if !ch {
                return;
            }
        }
    }

    /// Dolaylılık olmadan kendini içeren tipler sonsuz boyutludur.
    fn check_infinite(&mut self) {
        fn visit(p: &Program, t: &Ty, target: AdtId, seen: &mut Vec<AdtId>) -> bool {
            match t {
                Ty::Tuple(v) => v.iter().any(|t| visit(p, t, target, seen)),
                Ty::Array(t, _) => visit(p, t, target, seen),
                Ty::Adt(i, args) => {
                    if *i == target {
                        return true;
                    }
                    if seen.contains(i) {
                        return false;
                    }
                    seen.push(*i);
                    p.adts[*i].variants.iter().flat_map(|v| &v.fields).any(|f| visit(p, &f.ty.subst(args), target, seen))
                }
                _ => false,
            }
        }
        for i in 0..self.adts.len() {
            let bad = self.adts[i].variants.iter().flat_map(|v| &v.fields).any(|f| visit(self, &f.ty, i, &mut vec![]));
            if bad {
                let a = &self.adts[i];
                let d = Diag::error("E0110", a.span, format!("'{}' tipi kendini doğrudan içeriyor (sonsuz boyut)", a.name))
                    .help("araya dolaylılık koyun: `Box[T]` veya `List[T]`");
                self.err(d);
                self.adts[i].variants.clear();
            }
        }
    }

    fn check_coherence(&mut self) {
        let mut errs = vec![];
        for (tr, ids) in &self.trait_impls {
            for (k, a) in ids.iter().enumerate() {
                for b in &ids[k + 1..] {
                    let k = self.sel(*tr);
                    let args = |i: ImplId| &self.impls[i].trait_ref.as_ref().unwrap().1[..k];
                    if overlap(&self.impls[*a].self_ty, &self.impls[*b].self_ty) && args(*a).iter().zip(args(*b)).all(|(x, y)| overlap(x, y)) {
                        let t = self.show(&self.impls[*b].self_ty);
                        errs.push(
                            Diag::error("E0111", self.impls[*b].span, format!("'{}' trait'i '{t}' için birden çok kez uygulanmış", self.traits[*tr].name))
                                .label(self.impls[*a].span, "ilk uygulama burada"),
                        );
                    }
                }
            }
        }
        for (n, v) in &self.inherent {
            for (k, a) in v.iter().enumerate() {
                for b in &v[k + 1..] {
                    if overlap(&self.impls[a.0].self_ty, &self.impls[b.0].self_ty) {
                        errs.push(
                            Diag::error("E0111", self.fns[b.1].span, format!("'{n}' metodu bu tip için birden çok kez tanımlanmış"))
                                .label(self.fns[a.1].span, "ilk tanım burada"),
                        );
                    }
                }
            }
        }
        for im in &self.impls {
            if let Some((n, tr)) = self.loose_param(im) {
                errs.push(
                    Diag::error("E0111", im.span, format!("'{n}' parametresi belirlenemiyor: '{}' aynı tip için birden çok kez uygulanmış", self.traits[tr].name))
                        .help(format!("'{n}' uygulanan tipte ya da trait argümanlarında geçmeli")),
                );
            }
        }
        self.diags.extend(errs);
    }

    /// Kod üretimi impl parametrelerini uygulanan tipten ve sınırlardan bulur (`complete`).
    /// Birden çok kez uygulanan trait'in argümanı bunu sağlayamaz; öyle kalan parametre döner.
    fn loose_param(&self, im: &ImplInfo) -> Option<(Name, TraitId)> {
        let (tr, targs) = im.trait_ref.as_ref()?;
        let many = |t: TraitId| {
            let v = self.trait_impls.get(&t).map_or(&[][..], |v| v);
            self.sel(t) > 0 && v.iter().enumerate().any(|(k, a)| v[k + 1..].iter().any(|b| overlap(&self.impls[*a].self_ty, &self.impls[*b].self_ty)))
        };
        if !im.generics.bounds.iter().any(|(_, b)| matches!(b, Bound::Trait(t, _) if many(*t))) {
            return None;
        }
        let mut known = vec![false; im.generics.names.len()];
        let mark = |t: &Ty, k: &mut Vec<bool>| {
            t.any(&mut |t| {
                if let Ty::Param(i, _) = t {
                    k[*i] = true;
                }
                false
            });
        };
        let has = |t: &Ty, k: &[bool]| !t.any(&mut |t| matches!(t, Ty::Param(i, _) if !k[*i]));
        mark(&im.self_ty, &mut known);
        targs[..self.sel(*tr)].iter().for_each(|t| mark(t, &mut known));
        for _ in 0..known.len() {
            for (t, b) in &im.generics.bounds {
                if !has(t, &known) {
                    continue;
                }
                match b {
                    Bound::Trait(t, a) if !many(*t) || a[..self.sel(*t)].iter().all(|a| has(a, &known)) => a.iter().for_each(|a| mark(a, &mut known)),
                    Bound::Fn { params, ret, .. } => params.iter().chain([ret]).for_each(|a| mark(a, &mut known)),
                    _ => {}
                }
            }
        }
        im.generics.bounds.iter().find_map(|(_, b)| match b {
            Bound::Trait(t, a) if many(*t) => {
                let i = (0..known.len()).find(|i| !known[*i] && a.iter().any(|a| a.any(&mut |t| matches!(t, Ty::Param(j, _) if j == i))))?;
                Some((im.generics.names[i].clone(), *t))
            }
            _ => None,
        })
    }

    /// impl metotlarının trait imzalarıyla uyumu.
    fn check_impls(&mut self) {
        let mut errs = vec![];
        for im in &self.impls {
            let Some((tr, targs)) = &im.trait_ref else { continue };
            let t = &self.traits[*tr];
            for (n, f) in &im.methods {
                if !t.methods.iter().any(|m| self.fns[*m].name == *n) {
                    errs.push(Diag::error("E0112", self.fns[*f].span, format!("'{n}' metodu '{}' trait'inde yok", t.name)));
                }
            }
            let mut missing = vec![];
            for m in &t.methods {
                let tm = &self.fns[*m];
                let Some(f) = im.methods.get(&tm.name) else {
                    if tm.decl.body.is_none() {
                        missing.push(tm.name.to_string());
                    }
                    continue;
                };
                let f = &self.fns[*f];
                let n_impl = im.generics.names.len();
                let mut s = vec![im.self_ty.clone()];
                s.extend(targs.iter().cloned());
                let own = f.generics.names.len() - f.nparent;
                s.extend((0..tm.generics.names.len() - tm.nparent).map(|i| {
                    Ty::Param(n_impl + i, f.generics.names.get(n_impl + i).cloned().unwrap_or_else(|| "_".into()))
                }));
                let want: Vec<Ty> = tm.params.iter().map(|p| p.1.subst(&s)).collect();
                let got: Vec<Ty> = f.params.iter().map(|p| p.1.clone()).collect();
                let wr = tm.ret.subst(&s);
                if own != tm.generics.names.len() - tm.nparent
                    || want != got
                    || wr != f.ret
                    || f.self_kind != tm.self_kind
                    || (f.is_unsafe && !tm.is_unsafe)
                {
                    let l = |v: &[Ty]| v.iter().map(|t| self.show(t)).collect::<Vec<_>>().join(", ");
                    errs.push(
                        Diag::error("E0112", f.span, format!("'{}' imzası '{}' trait'indekiyle uyuşmuyor", tm.name, t.name))
                            .label(tm.span, format!("beklenen: ({}) -> {}", l(&want), self.show(&wr))),
                    );
                }
                // impl, trait'in istemediği bir sınır ekleyemez.
                let mb: Vec<_> = f.generics.bounds.iter().filter(|(t, _)| matches!(t, Ty::Param(i, _) if *i >= n_impl)).collect();
                let tb: Vec<String> = tm.generics.bounds.iter().map(|(t, b)| {
                    format!("{}:{}", self.show(&t.subst(&s)), self.show_bound(&subst_bound(b, &s), &t.subst(&s)))
                }).collect();
                for (t, b) in mb {
                    if !tb.contains(&format!("{}:{}", self.show(t), self.show_bound(b, t))) {
                        errs.push(Diag::error("E0112", f.span, format!("'{}' metodu trait'te olmayan bir sınır ekliyor: {}: {}", tm.name, self.show(t), self.show_bound(b, t))));
                    }
                }
            }
            if !missing.is_empty() {
                errs.push(Diag::error("E0112", im.span, format!("'{}' trait'inin eksik metotları: {}", t.name, missing.join(", "))));
            }
        }
        // Copy bildiren tiplerin alanları Copy olmalı.
        for a in &self.adts {
            if a.is_copy {
                let env: Vec<_> = a.generics.identity().into_iter().map(|t| (t, Bound::Copy)).collect();
                for f in a.variants.iter().flat_map(|v| &v.fields) {
                    if !self.is_copy(&f.ty, &env) {
                        errs.push(Diag::error("E0113", a.span, format!("'{}' Copy olamaz: '{}' alanının tipi ({}) Copy değil", a.name, f.name, self.show(&f.ty))));
                    }
                }
            }
        }
        self.diags.extend(errs);
    }
}

pub fn subst_bound(b: &Bound, s: &[Ty]) -> Bound {
    match b {
        Bound::Trait(t, a) => Bound::Trait(*t, a.iter().map(|x| x.subst(s)).collect()),
        Bound::Fn { once, params, ret } => {
            Bound::Fn { once: *once, params: params.iter().map(|x| x.subst(s)).collect(), ret: ret.subst(s) }
        }
        b => b.clone(),
    }
}

/// İki impl başlığı aynı tipe uyabilir mi? (parametreler joker sayılır)
fn overlap(a: &Ty, b: &Ty) -> bool {
    let all = |x: &[Ty], y: &[Ty]| x.len() == y.len() && x.iter().zip(y).all(|(a, b)| overlap(a, b));
    match (a, b) {
        (Ty::Param(..), _) | (_, Ty::Param(..)) => true,
        (Ty::Tuple(x), Ty::Tuple(y)) => all(x, y),
        (Ty::Adt(i, x), Ty::Adt(j, y)) | (Ty::Dyn(i, x), Ty::Dyn(j, y)) => i == j && all(x, y),
        (Ty::Ref(m, x), Ty::Ref(n, y)) => m == n && overlap(x, y),
        (Ty::Ptr(x), Ty::Ptr(y)) => overlap(x, y),
        (Ty::Array(x, n), Ty::Array(y, m)) => n == m && overlap(x, y),
        (Ty::DynFn(x, r), Ty::DynFn(y, q)) => all(x, y) && overlap(r, q),
        _ => a == b,
    }
}
