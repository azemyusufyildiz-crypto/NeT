//! Tip gösterimi ve programın tüm tanım tabloları.
use crate::ast::{self, SelfKind};
use crate::diag::{Diag, SourceMap, Span};
use crate::hir;
use crate::lexer::Name;
use std::collections::HashMap;
use std::rc::Rc;

pub type FnId = usize;
pub type AdtId = usize;
pub type TraitId = usize;
pub type ImplId = usize;
pub type ModId = usize;
pub type ClosureId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IntK {
    I8, I16, I32, I64, U8, U16, U32, U64,
}

impl IntK {
    pub fn bits(self) -> u32 {
        use IntK::*;
        match self {
            I8 | U8 => 8,
            I16 | U16 => 16,
            I32 | U32 => 32,
            I64 | U64 => 64,
        }
    }
    pub fn signed(self) -> bool {
        use IntK::*;
        matches!(self, I8 | I16 | I32 | I64)
    }
    pub fn name(self) -> &'static str {
        use IntK::*;
        match self {
            I8 => "I8", I16 => "I16", I32 => "I32", I64 => "Int", U8 => "Byte", U16 => "U16", U32 => "U32", U64 => "U64",
        }
    }
    pub fn range(self) -> (i128, i128) {
        let b = self.bits();
        if self.signed() { (-(1i128 << (b - 1)), (1i128 << (b - 1)) - 1) } else { (0, (1i128 << b) - 1) }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Int(IntK),
    /// 32 ya da 64 bit.
    Float(u8),
    Bool,
    Char,
    Never,
    /// Birim tip boş demettir.
    Tuple(Vec<Ty>),
    Adt(AdtId, Vec<Ty>),
    Ref(bool, Box<Ty>),
    Ptr(Box<Ty>),
    Array(Box<Ty>, u64),
    Param(usize, Name),
    Infer(u32),
    Closure(ClosureId, Vec<Ty>),
    /// Fonksiyonun kendisi (sıfır boyutlu değer).
    FnDef(FnId, Vec<Ty>),
    /// Heap'te tutulan, tipi silinmiş kapanış: `Fn(A) -> B`
    DynFn(Vec<Ty>, Box<Ty>),
    Dyn(TraitId, Vec<Ty>),
    Error,
}

pub const INT: Ty = Ty::Int(IntK::I64);
pub const FLOAT: Ty = Ty::Float(64);

impl Ty {
    pub fn unit() -> Ty {
        Ty::Tuple(vec![])
    }
    pub fn is_unit(&self) -> bool {
        matches!(self, Ty::Tuple(v) if v.is_empty())
    }
    pub fn rf(m: bool, t: Ty) -> Ty {
        Ty::Ref(m, Box::new(t))
    }
    /// Tüm alt tipleri dönüştürerek yeni tip kurar; `f` Some dönerse o kullanılır.
    pub fn map(&self, f: &mut dyn FnMut(&Ty) -> Option<Ty>) -> Ty {
        if let Some(t) = f(self) {
            return t;
        }
        let mut go = |v: &Vec<Ty>| v.iter().map(|t| t.map(f)).collect::<Vec<_>>();
        match self {
            Ty::Tuple(v) => Ty::Tuple(go(v)),
            Ty::Adt(i, v) => Ty::Adt(*i, go(v)),
            Ty::Ref(m, t) => Ty::Ref(*m, Box::new(t.map(f))),
            Ty::Ptr(t) => Ty::Ptr(Box::new(t.map(f))),
            Ty::Array(t, n) => Ty::Array(Box::new(t.map(f)), *n),
            Ty::Closure(i, v) => Ty::Closure(*i, go(v)),
            Ty::FnDef(i, v) => Ty::FnDef(*i, go(v)),
            Ty::DynFn(v, r) => {
                let v = go(v);
                Ty::DynFn(v, Box::new(r.map(f)))
            }
            Ty::Dyn(i, v) => Ty::Dyn(*i, go(v)),
            t => t.clone(),
        }
    }
    pub fn subst(&self, s: &[Ty]) -> Ty {
        self.map(&mut |t| match t {
            Ty::Param(i, _) => Some(s.get(*i).cloned().unwrap_or_else(|| t.clone())),
            _ => None,
        })
    }
    pub fn any(&self, f: &mut dyn FnMut(&Ty) -> bool) -> bool {
        if f(self) {
            return true;
        }
        match self {
            Ty::Tuple(v) | Ty::Adt(_, v) | Ty::Closure(_, v) | Ty::FnDef(_, v) | Ty::Dyn(_, v) => v.iter().any(|t| t.any(f)),
            Ty::Ref(_, t) | Ty::Ptr(t) | Ty::Array(t, _) => t.any(f),
            Ty::DynFn(v, r) => v.iter().any(|t| t.any(f)) || r.any(f),
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Bound {
    Trait(TraitId, Vec<Ty>),
    Fn { once: bool, params: Vec<Ty>, ret: Ty },
    Copy,
    /// Ödünç alınmış referans içermez.
    Owned,
    /// Başka iş parçacığına geçebilir (Owned'ı da kapsar).
    Send,
    /// Kapsamlı iş parçacığına geçebilir: Send gibidir ama ödünç referans içerebilir.
    SendRef,
}

#[derive(Clone, Debug, Default)]
pub struct Generics {
    pub names: Vec<Name>,
    pub bounds: Vec<(Ty, Bound)>,
}

impl Generics {
    pub fn identity(&self) -> Vec<Ty> {
        self.names.iter().enumerate().map(|(i, n)| Ty::Param(i, n.clone())).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    None,
    Impl(ImplId),
    Trait(TraitId),
}

/// `from` cümlesindeki bir kaynak: parametre sırası ya da `Self`in iç ödüncü.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FromSrc {
    Param(usize),
    SelfInner,
}

#[derive(Clone)]
pub struct FnInfo {
    pub name: Name,
    pub module: ModId,
    pub generics: Generics,
    /// Kapsayıcı impl/trait'ten gelen generic sayısı.
    pub nparent: usize,
    pub params: Vec<(Name, Ty)>,
    pub self_kind: Option<SelfKind>,
    /// Çağıranın gördüğü dönüş tipi (async için Future[T]).
    pub ret: Ty,
    /// Gövdenin ürettiği tip.
    pub body_ret: Ty,
    pub from: Option<Vec<FromSrc>>,
    pub is_async: bool,
    pub is_unsafe: bool,
    pub is_pub: bool,
    pub ext: Option<Name>,
    pub track: bool,
    /// İmzadaki ilişkili tiplerin karşılıkları.
    pub assoc: Vec<Assoc>,
    pub decl: Rc<ast::FnDecl>,
    pub container: Container,
    pub span: Span,
}

pub struct FieldInfo {
    pub name: Name,
    pub ty: Ty,
    pub is_pub: bool,
}

pub struct VariantInfo {
    pub name: Name,
    pub fields: Vec<FieldInfo>,
}

pub struct AdtInfo {
    pub name: Name,
    pub module: ModId,
    pub generics: Generics,
    pub is_enum: bool,
    pub variants: Vec<VariantInfo>,
    /// Alanlarında ödünç referans var mı (gizli yaşam süresi).
    pub hidden: bool,
    pub drop_impl: Option<ImplId>,
    pub is_copy: bool,
    pub span: Span,
    pub doc: String,
}

/// `sahip.ad` ilişkili tipinin bu kapsamdaki karşılığı.
#[derive(Clone, Debug)]
pub struct Assoc {
    pub owner: Name,
    pub tr: TraitId,
    pub name: Name,
    pub ty: Ty,
}

pub struct TraitInfo {
    pub name: Name,
    pub module: ModId,
    /// 0: Self, sonra trait parametreleri, sonra ilişkili tipler (`Self.Ad`).
    /// İlişkili tip, her uygulamada tek değeri olan bir trait parametresidir.
    pub generics: Generics,
    pub assoc: Vec<Name>,
    /// `generics.names[1..]` için varsayılanlar; yalnızca `Self`e (0) bağlı olabilir.
    pub defaults: Vec<Option<Ty>>,
    /// İlişkili tiplerin sınırları.
    pub assoc_bounds: Vec<(Ty, Bound)>,
    pub supers: Vec<(TraitId, Vec<Ty>)>,
    pub methods: Vec<FnId>,
    pub span: Span,
}

pub struct ImplInfo {
    pub generics: Generics,
    pub self_ty: Ty,
    pub trait_ref: Option<(TraitId, Vec<Ty>)>,
    pub methods: HashMap<Name, FnId>,
    pub module: ModId,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Def {
    Fn(FnId),
    Adt(AdtId),
    Alias(usize),
    Trait(TraitId),
    Const(usize),
    Macro(usize),
    Mod(ModId),
}

pub struct Module {
    pub path: String,
    pub file: u32,
    pub scope: HashMap<Name, (Def, bool)>,
    pub items: Vec<ast::Item>,
    pub is_std: bool,
}

/// Tip takma adı; `ty` ilk kullanımda çözülür.
pub struct AliasInfo {
    pub module: ModId,
    pub decl: Rc<ast::AliasDecl>,
    pub names: Vec<Name>,
    pub open: bool,
    pub ty: Option<Ty>,
}

pub struct ConstInfo {
    pub module: ModId,
    pub decl: Rc<ast::ConstDecl>,
    pub ty: Option<Ty>,
}

pub struct ClosureInfo {
    pub params: Vec<Ty>,
    pub ret: Ty,
    pub once: bool,
    pub mv: bool,
    /// `SendRef` beklenen yerde: Copy değerler ve referanslar kopyalanarak/taşınarak yakalanır.
    pub scoped: bool,
    pub captures: Vec<Capture>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Capture {
    pub local: usize,
    pub name: Name,
    /// Kapanış yapısındaki alanın tipi (referans olabilir).
    pub ty: Ty,
    /// None: değer; Some(mut): ödünç.
    pub by_ref: Option<bool>,
}

/// Derleyicinin ismen bildiği standart kütüphane tanımları.
#[derive(Default)]
pub struct Lang {
    pub adts: HashMap<&'static str, AdtId>,
    pub traits: HashMap<&'static str, TraitId>,
    pub fns: HashMap<&'static str, FnId>,
}

/// LSP için: konum -> açıklama ve tanım yeri.
pub struct Hover {
    pub span: Span,
    pub text: String,
    pub def: Option<Span>,
}

#[derive(Default)]
pub struct Program {
    pub sm: SourceMap,
    pub diags: Vec<Diag>,
    pub modules: Vec<Module>,
    pub fns: Vec<FnInfo>,
    pub adts: Vec<AdtInfo>,
    pub traits: Vec<TraitInfo>,
    pub impls: Vec<ImplInfo>,
    pub consts: Vec<ConstInfo>,
    pub aliases: Vec<AliasInfo>,
    pub macros: Vec<(ModId, Rc<ast::MacroDecl>)>,
    pub closures: Vec<ClosureInfo>,
    pub tests: Vec<(String, FnId)>,
    pub bodies: HashMap<FnId, hir::Body>,
    pub trait_impls: HashMap<TraitId, Vec<ImplId>>,
    pub inherent: HashMap<Name, Vec<(ImplId, FnId)>>,
    pub trait_methods: HashMap<Name, Vec<(TraitId, FnId)>>,
    pub lang: Lang,
    pub hovers: Vec<Hover>,
    pub want_hovers: bool,
    /// Derleyicinin eklediği kopyalar (`net check --kopyalar`).
    pub copies: Vec<(Span, String)>,
    /// `~` yazılmadan değiştirilebilir ödünç verilen argümanlar.
    pub auto_mut: Vec<Span>,
    /// `NET_KATI=1`: ödünç çakışmaları kopyayla çözülmez, denetleyicinin hatası gösterilir.
    pub strict: bool,
}

impl Program {
    pub fn err(&mut self, d: Diag) {
        self.diags.push(d);
    }
    pub fn has_errors(&self) -> bool {
        self.diags.iter().any(|d| d.level == crate::diag::Level::Error)
    }
    pub fn string(&self) -> Ty {
        Ty::Adt(self.lang.adts["String"], vec![])
    }
    pub fn adt(&self, name: &str, args: Vec<Ty>) -> Ty {
        Ty::Adt(self.lang.adts[name], args)
    }
    pub fn is_lang(&self, id: AdtId, name: &str) -> bool {
        self.lang.adts.get(name) == Some(&id)
    }

    /// `std.thread.Scope` mu?
    pub fn is_scope(&self, id: AdtId) -> bool {
        let a = &self.adts[id];
        &*a.name == "Scope" && &*self.modules[a.module].path == "std.thread"
    }
    /// `std.thread.scope` fonksiyonu mu?
    pub fn is_scope_fn(&self, id: FnId) -> bool {
        let f = &self.fns[id];
        &*f.name == "scope" && matches!(f.container, Container::None) && &*self.modules[f.module].path == "std.thread"
    }
    /// `Scope.spawn` mı?
    pub fn is_scope_spawn(&self, id: FnId) -> bool {
        let f = &self.fns[id];
        &*f.name == "spawn" && matches!(f.container, Container::Impl(i) if matches!(self.impls[i].self_ty, Ty::Adt(a, _) if self.is_scope(a)))
    }

    /// `Slice[T]` / `SliceMut[T]` ise (değiştirilebilir mi, T).
    pub fn slice_of<'t>(&self, t: &'t Ty) -> Option<(bool, &'t Ty)> {
        match t {
            Ty::Adt(i, v) if self.is_lang(*i, "Slice") => Some((false, &v[0])),
            Ty::Adt(i, v) if self.is_lang(*i, "SliceMut") => Some((true, &v[0])),
            _ => None,
        }
    }

    /// Trait argümanlarını yazar: `[A, Ad = B]`.
    fn show_targs(&self, t: TraitId, a: &[Ty], me: Option<&Ty>) -> String {
        let tr = &self.traits[t];
        // Varsayılana eşit olanlar yazılmaz.
        let def = |i: usize| self.default_ty(t, i, me).is_some_and(|d| d == a[i]);
        let k = a.len().saturating_sub(tr.assoc.len());
        let mut n = k;
        while n > 0 && def(n - 1) {
            n -= 1;
        }
        let mut v: Vec<String> = a[..n].iter().map(|t| self.show(t)).collect();
        for (i, (n, t)) in tr.assoc.iter().zip(&a[k..]).enumerate() {
            // Adı verilmemiş ilişkili tip (`I.Ad`, `_`) yazmaya değmez.
            if !matches!(t, Ty::Infer(_)) && !matches!(t, Ty::Param(_, p) if p.contains('.')) && !def(k + i) {
                v.push(format!("{n} = {}", self.show(t)));
            }
        }
        if v.is_empty() { String::new() } else { format!("[{}]", v.join(", ")) }
    }

    pub fn show(&self, t: &Ty) -> String {
        let list = |v: &[Ty]| v.iter().map(|t| self.show(t)).collect::<Vec<_>>().join(", ");
        match t {
            Ty::Int(k) => k.name().into(),
            Ty::Float(64) => "Float".into(),
            Ty::Float(_) => "F32".into(),
            Ty::Bool => "Bool".into(),
            Ty::Char => "Char".into(),
            Ty::Never => "Never".into(),
            Ty::Tuple(v) => format!("({})", list(v)),
            Ty::Adt(i, v) if self.is_lang(*i, "Option") => format!("{}?", self.show(&v[0])),
            Ty::Adt(..) if self.slice_of(t).is_some() => {
                let (m, x) = self.slice_of(t).unwrap();
                format!("{}[{}]", if m { "~" } else { "&" }, self.show(x))
            }
            Ty::Adt(i, v) if v.is_empty() => self.adts[*i].name.to_string(),
            Ty::Adt(i, v) => format!("{}[{}]", self.adts[*i].name, list(v)),
            Ty::Ref(m, t) => format!("{}{}", if *m { "~" } else { "&" }, self.show(t)),
            Ty::Ptr(t) => format!("*{}", self.show(t)),
            Ty::Array(t, n) => format!("[{}; {n}]", self.show(t)),
            Ty::Param(_, n) => n.to_string(),
            Ty::Infer(_) => "_".into(),
            Ty::Closure(i, _) => {
                let c = &self.closures[*i];
                format!("kapanış ({}) -> {}", list(&c.params), self.show(&c.ret))
            }
            Ty::FnDef(i, _) => format!("{}", self.fns[*i].name),
            Ty::DynFn(v, r) => format!("Fn({}) -> {}", list(v), self.show(r)),
            Ty::Dyn(i, v) => format!("dyn {}{}", self.traits[*i].name, self.show_targs(*i, v, None)),
            Ty::Error => "<hata>".into(),
        }
    }
    /// `me`: sınırı taşıyan tip.
    pub fn show_bound(&self, b: &Bound, me: &Ty) -> String {
        match b {
            Bound::Trait(t, a) => format!("{}{}", self.traits[*t].name, self.show_targs(*t, a, Some(me))),
            Bound::Fn { params, ret, once } => format!(
                "{}({}) -> {}",
                if *once { "FnOnce" } else { "Fn" },
                params.iter().map(|t| self.show(t)).collect::<Vec<_>>().join(", "),
                self.show(ret)
            ),
            Bound::Copy => "Copy".into(),
            Bound::Owned => "Owned".into(),
            Bound::Send => "Send".into(),
            Bound::SendRef => "SendRef".into(),
        }
    }
    pub fn show_sig(&self, id: FnId) -> String {
        let f = &self.fns[id];
        let mut s = String::new();
        if f.is_async {
            s += "async ";
        }
        if f.is_unsafe {
            s += "unsafe ";
        }
        s += &format!("{}", f.name);
        let own = &f.generics.names[f.nparent.min(f.generics.names.len())..];
        if own.iter().any(|n| !n.contains('.')) {
            let g: Vec<String> = own
                .iter()
                .filter(|n| !n.contains('.'))
                .map(|n| {
                    let bs: Vec<String> = f
                        .generics
                        .bounds
                        .iter()
                        .filter(|(t, _)| matches!(t, Ty::Param(_, m) if m == n))
                        .map(|(t, b)| self.show_bound(b, t))
                        .collect();
                    if bs.is_empty() { n.to_string() } else { format!("{n}: {}", bs.join(" + ")) }
                })
                .collect();
            s += &format!("[{}]", g.join(", "));
        }
        let ps: Vec<String> = f
            .params
            .iter()
            .enumerate()
            .map(|(i, (n, t))| match (i, f.self_kind) {
                (0, Some(SelfKind::Value)) => "move self".into(),
                (0, Some(SelfKind::Ref)) => "self".into(),
                (0, Some(SelfKind::Mut)) => "~self".into(),
                _ => format!("{n}: {}", self.show(t)),
            })
            .collect();
        s += &format!("({})", ps.join(", "));
        if !f.body_ret.is_unit() {
            s += &format!(" -> {}", self.show(&f.body_ret));
        }
        s
    }

    /// Tipte ödünç alınmış referans var mı? Param için `None` benzeri: `param` sonucu kullanılır.
    pub fn has_refs(&self, t: &Ty, param: &dyn Fn(&Ty) -> bool) -> bool {
        t.any(&mut |t| match t {
            Ty::Ref(..) => true,
            Ty::Adt(i, _) => self.adts[*i].hidden,
            Ty::Param(..) => param(t),
            Ty::Closure(i, s) => self.closures[*i].captures.iter().any(|c| self.has_refs(&c.ty.subst(s), param)),
            _ => false,
        }) && !matches!(t, Ty::DynFn(..) | Ty::Dyn(..) | Ty::FnDef(..))
    }

    /// Generic param sınırları `env` ile verilir.
    pub fn is_copy(&self, t: &Ty, env: &[(Ty, Bound)]) -> bool {
        match t {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Never | Ty::Ptr(_) | Ty::Ref(false, _) | Ty::FnDef(..) | Ty::Error => true,
            Ty::Tuple(v) => v.iter().all(|t| self.is_copy(t, env)),
            Ty::Array(t, _) => self.is_copy(t, env),
            Ty::Adt(i, v) => {
                let a = &self.adts[*i];
                a.is_copy && a.variants.iter().flat_map(|x| &x.fields).all(|f| self.is_copy(&f.ty.subst(v), env))
            }
            Ty::Param(..) => env.iter().any(|(p, b)| p == t && matches!(b, Bound::Copy)),
            Ty::Closure(i, s) => {
                let c = &self.closures[*i];
                !c.once && c.captures.iter().all(|c| self.is_copy(&c.ty.subst(s), env))
            }
            _ => false,
        }
    }

    /// `Clone` uygulaması var mı? `assume`: uyguladığı varsayılan tipler.
    pub fn cloneable(&self, t: &Ty, env: &[(Ty, Bound)], assume: &[AdtId]) -> bool {
        let Some(tr) = self.lang.traits.get("Clone").copied() else { return false };
        match t {
            Ty::Adt(i, v) if assume.contains(i) => return v.iter().all(|t| self.cloneable(t, env, assume)),
            Ty::Param(..) => return env.iter().any(|(p, b)| p == t && matches!(b, Bound::Trait(x, _) if *x == tr)),
            _ => {}
        }
        let Some((id, s)) = self.select_impl(tr, t, &[]) else { return false };
        self.impls[id].generics.bounds.iter().all(|(x, b)| {
            let x = x.subst(&s);
            match b {
                Bound::Trait(y, _) if *y == tr => self.cloneable(&x, env, assume),
                Bound::Trait(y, a) => {
                    let a: Vec<Ty> = a.iter().map(|a| a.subst(&s)).collect();
                    let k = self.sel(*y);
                    self.select_impl(*y, &x, &a).is_some()
                        || env.iter().any(|(p, b)| *p == x && matches!(b, Bound::Trait(z, c) if z == y && c[..k] == a[..k]))
                }
                Bound::Copy => self.is_copy(&x, env),
                _ => false,
            }
        })
    }

    /// Bu tipin yok edilmesi iş gerektirebilir mi? Param için evet varsayılır.
    pub fn needs_drop(&self, t: &Ty, env: &[(Ty, Bound)]) -> bool {
        match t {
            Ty::Tuple(v) => v.iter().any(|t| self.needs_drop(t, env)),
            Ty::Array(t, n) => *n > 0 && self.needs_drop(t, env),
            Ty::Adt(i, v) => {
                let a = &self.adts[*i];
                if a.drop_impl.is_some() {
                    return true;
                }
                a.variants.iter().flat_map(|x| &x.fields).any(|f| self.needs_drop(&f.ty.subst(v), env))
            }
            Ty::Param(..) => !self.is_copy(t, env),
            Ty::Closure(i, s) => self.closures[*i].captures.iter().any(|c| self.needs_drop(&c.ty.subst(s), env)),
            Ty::DynFn(..) | Ty::Dyn(..) => true,
            _ => false,
        }
    }

    // ------------------------------------------------ somut tipler için impl seçimi

    /// `pat` içindeki parametreleri `t` ile eşleyerek bağlar.
    pub fn match_ty(pat: &Ty, t: &Ty, s: &mut Vec<Option<Ty>>) -> bool {
        let all = |a: &[Ty], b: &[Ty], s: &mut Vec<Option<Ty>>| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| Self::match_ty(x, y, s));
        match (pat, t) {
            (Ty::Param(i, _), _) => match &s[*i] {
                Some(x) => x == t,
                None => {
                    s[*i] = Some(t.clone());
                    true
                }
            },
            (Ty::Tuple(a), Ty::Tuple(b)) => all(a, b, s),
            (Ty::Adt(i, a), Ty::Adt(j, b)) | (Ty::Dyn(i, a), Ty::Dyn(j, b)) => i == j && all(a, b, s),
            (Ty::Ref(m, a), Ty::Ref(n, b)) => m == n && Self::match_ty(a, b, s),
            (Ty::Ptr(a), Ty::Ptr(b)) => Self::match_ty(a, b, s),
            (Ty::Array(a, n), Ty::Array(b, m)) => n == m && Self::match_ty(a, b, s),
            (Ty::DynFn(a, r), Ty::DynFn(b, q)) => all(a, b, s) && Self::match_ty(r, q, s),
            _ => pat == t,
        }
    }

    /// Somut (ya da env ile sınırlı) `t` için trait uygulamasını ve impl generic'lerini bulur.
    /// `args`: trait argümanları; eksik ya da `Error` içeren argüman bilinmiyor sayılır ve
    /// birden çok uygulama uyuyorsa seçim yapılmaz.
    pub fn select_impl(&self, tr: TraitId, t: &Ty, args: &[Ty]) -> Option<(ImplId, Vec<Ty>)> {
        let k = self.sel(tr);
        let known = |i: usize| args.get(i).filter(|a| !a.any(&mut |t| *t == Ty::Error));
        let all = (0..k).all(|i| known(i).is_some());
        let mut found = None;
        for id in self.trait_impls.get(&tr)? {
            let im = &self.impls[*id];
            let mut s = vec![None; im.generics.names.len()];
            if !Self::match_ty(&im.self_ty, t, &mut s) {
                continue;
            }
            let ta = &im.trait_ref.as_ref().unwrap().1;
            if !(0..k).all(|i| known(i).is_none_or(|a| Self::match_ty(&ta[i], a, &mut s))) {
                continue;
            }
            if found.is_some() {
                return None;
            }
            found = Some((*id, s));
            if all {
                break;
            }
        }
        let (id, mut s) = found?;
        self.complete(&self.impls[id].generics, &mut s);
        Some((id, s.into_iter().map(|x| x.unwrap_or(Ty::Error)).collect()))
    }

    /// Uygulama seçimine katılan trait argümanı sayısı. Standart kütüphanenin varsayılansız
    /// trait'leri (`Iterator[T]`, `Deref[T]`) bir tipe bir kez uygulanır: argümanı tip belirler.
    pub fn sel(&self, tr: TraitId) -> usize {
        let t = &self.traits[tr];
        if self.modules[t.module].is_std && t.defaults.iter().all(|d| d.is_none()) {
            return 0;
        }
        t.generics.names.len() - 1 - t.assoc.len()
    }

    /// `i`. trait argümanının (ilişkili tipler dahil) `me` için varsayılanı.
    pub fn default_ty(&self, tr: TraitId, i: usize, me: Option<&Ty>) -> Option<Ty> {
        let d = self.traits[tr].defaults.get(i)?.as_ref()?;
        match me {
            Some(t) => Some(d.subst(std::slice::from_ref(t))),
            None if d.any(&mut |t| matches!(t, Ty::Param(..))) => None,
            None => Some(d.clone()),
        }
    }

    /// Yalnızca sınırlardan belirlenebilen generic'leri (ör. `I: Iterator[T]` içindeki T) doldurur.
    pub fn complete(&self, g: &Generics, s: &mut Vec<Option<Ty>>) {
        for _ in 0..g.names.len() {
            if s.iter().all(|x| x.is_some()) {
                return;
            }
            for (t, b) in &g.bounds {
                let Ty::Param(i, _) = t else { continue };
                let Some(st) = s[*i].clone() else { continue };
                match b {
                    Bound::Trait(tr, args) => {
                        let cur: Vec<Ty> = s.iter().map(|x| x.clone().unwrap_or(Ty::Error)).collect();
                        let ka: Vec<Ty> = args.iter().map(|a| a.subst(&cur)).collect();
                        if let Some((id, is)) = self.select_impl(*tr, &st, &ka) {
                            let ta = self.impls[id].trait_ref.as_ref().unwrap().1.clone();
                            for (p, a) in args.iter().zip(ta) {
                                Self::match_ty(p, &a.subst(&is), s);
                            }
                        }
                    }
                    Bound::Fn { params, ret, .. } => {
                        if let Some((ps, r)) = self.callable_sig(&st) {
                            for (p, a) in params.iter().zip(&ps) {
                                Self::match_ty(p, a, s);
                            }
                            Self::match_ty(ret, &r, s);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn callable_sig(&self, t: &Ty) -> Option<(Vec<Ty>, Ty)> {
        match t {
            Ty::Closure(i, s) => {
                let c = &self.closures[*i];
                Some((c.params.iter().map(|p| p.subst(s)).collect(), c.ret.subst(s)))
            }
            Ty::FnDef(i, s) => {
                let f = &self.fns[*i];
                Some((f.params.iter().map(|p| p.1.subst(s)).collect(), f.ret.subst(s)))
            }
            Ty::DynFn(p, r) => Some((p.clone(), (**r).clone())),
            _ => None,
        }
    }

    /// Trait metodu çağrısını somut fonksiyona çözer.
    pub fn resolve_fn(&self, id: FnId, substs: &[Ty]) -> Option<(FnId, Vec<Ty>)> {
        let f = &self.fns[id];
        let Container::Trait(tr) = f.container else { return Some((id, substs.to_vec())) };
        if matches!(substs[0], Ty::Dyn(t, _) if t == tr) {
            return Some((id, substs.to_vec()));
        }
        let (im, is) = self.select_impl(tr, &substs[0], &substs[1..f.nparent.min(substs.len())])?;
        let margs = &substs[f.nparent..];
        match self.impls[im].methods.get(&f.name) {
            Some(m) => Some((*m, is.into_iter().chain(margs.iter().cloned()).collect())),
            None => Some((id, substs.to_vec())),
        }
    }
}
