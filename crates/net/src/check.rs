//! Tip denetleyicisi: AST -> tipli HIR.
use crate::ast::{self, BinOp, ExprK, InterpPart, PatK, SelfKind, TypeExpr, UnOp};
use crate::diag::{Diag, Span};
use crate::hir::{self, BindMode, Expr, LocalId, Pat, Stmt, EK, PK};
use crate::infer::*;
use crate::lexer::Name;
use crate::resolve::{subst_bound, Scope};
use crate::types::*;
use std::collections::{HashMap, HashSet};

struct LoopCtx {
    /// `loop` için değer tipi; while/for için None.
    ty: Option<Ty>,
    has_break: bool,
    label: Option<Name>,
}

/// Yolun gösterdiği şey (yerel değişkenler hariç).
enum Path {
    Mod(ModId),
    Ty(Ty),
    Trait(TraitId),
    Fn(FnId),
    Const(usize),
}

enum Arg<'a> {
    Ast(&'a ast::Expr),
    Hir(Expr),
}

pub struct Check<'a> {
    p: &'a mut Program,
    inf: Infer,
    sc: Scope,
    locals: Vec<hir::Local>,
    owner: Vec<Option<ClosureId>>,
    used: HashSet<LocalId>,
    scopes: Vec<HashMap<Name, LocalId>>,
    ret: Ty,
    is_async: bool,
    unsafe_depth: u32,
    loops: Vec<LoopCtx>,
    /// Az sonra girilecek döngünün adı.
    label: Option<Name>,
    closures: Vec<(ClosureId, Vec<LocalId>, Expr)>,
    cstack: Vec<ClosureId>,
    macro_depth: usize,
    macro_n: usize,
    const_depth: usize,
    /// Bu gövdeye ait ilk kapanış kimliği.
    cfirst: ClosureId,
    /// Bu gövdeden önceki tanılama sayısı.
    dfirst: usize,
    htypes: Vec<(usize, Name, Ty)>,
}

pub fn check_program(p: &mut Program) {
    for id in 0..p.fns.len() {
        if p.fns[id].decl.body.is_some() {
            let b = check_fn(p, id);
            p.bodies.insert(id, b);
        }
    }
    // İlişkili tipler trait'te yazılı sınırları sağlamalı.
    for i in 0..p.impls.len() {
        let im = &p.impls[i];
        let Some((tr, targs)) = &im.trait_ref else { continue };
        if p.traits[*tr].assoc_bounds.is_empty() {
            continue;
        }
        let (env, span, module) = (im.generics.bounds.clone(), im.span, im.module);
        let s: Vec<Ty> = std::iter::once(im.self_ty.clone()).chain(targs.iter().cloned()).collect();
        let want: Vec<_> = p.traits[*tr].assoc_bounds.iter().map(|(t, b)| (t.subst(&s), subst_bound(b, &s))).collect();
        let mut c = Check::new(p, Scope { module, generics: vec![], self_ty: None, assoc: vec![] }, env, Ty::unit());
        c.inf.obls.extend(want.into_iter().map(|(ty, bound)| Obligation { ty, bound, span }));
        c.finish(&mut []);
        c.late_bounds();
    }
    // Kullanılmayan sabitler de denetlenmeli.
    for i in 0..p.consts.len() {
        let mut c = Check::new(p, Scope { module: p_mod(p, i), generics: vec![], self_ty: None, assoc: vec![] }, vec![], Ty::unit());
        let sp = c.p.consts[i].decl.name.span;
        let mut e = c.constant(i, sp);
        c.finish(&mut [&mut e]);
    }
}
fn p_mod(p: &Program, i: usize) -> ModId {
    p.consts[i].module
}

fn check_fn(p: &mut Program, id: FnId) -> hir::Body {
    let f = &p.fns[id];
    let self_ty = match f.container {
        Container::None => None,
        Container::Impl(i) => Some(p.impls[i].self_ty.clone()),
        Container::Trait(_) => Some(Ty::Param(0, "Self".into())),
    };
    let sc = Scope { module: f.module, generics: f.generics.names.clone(), self_ty, assoc: f.assoc.clone() };
    let (env, decl, params, ret) = (f.generics.bounds.clone(), f.decl.clone(), f.params.clone(), f.body_ret.clone());
    let is_unsafe = f.is_unsafe;
    let mut c = Check::new(p, sc, env, ret.clone());
    c.is_async = decl.is_async;
    c.unsafe_depth = is_unsafe as u32;
    let mut pl = vec![];
    let off = decl.self_kind.is_some() as usize;
    for (i, (n, t)) in params.iter().enumerate() {
        let (m, s) = if i < off { (decl.self_mutable, decl.span) } else { (decl.params[i - off].mutable, decl.params[i - off].name.span) };
        let l = c.local(n.clone(), t.clone(), m, s);
        c.used.insert(l);
        c.scopes.last_mut().unwrap().insert(n.clone(), l);
        pl.push(l);
    }
    let b = decl.body.as_ref().unwrap();
    let mut value = c.block(b, Some(&ret));
    value = c.discard_to(value, &ret);
    let mut cl = std::mem::take(&mut c.closures);
    {
        let mut roots: Vec<&mut Expr> = vec![&mut value];
        roots.extend(cl.iter_mut().map(|x| &mut x.2));
        c.finish(&mut roots);
    }
    c.captures(&cl);
    c.late_bounds();
    for (i, l) in c.locals.iter().enumerate() {
        if !c.used.contains(&i) && !l.name.starts_with('_') && !l.name.contains(['$', '#']) {
            c.p.diags.push(
                Diag::warning("U0001", l.span, format!("'{}' değişkeni hiç kullanılmıyor", l.name)).help(format!("bilerek ise adını `_{}` yapın", l.name)),
            );
        }
    }
    hir::Body { locals: c.locals, params: pl, value, closures: cl, span: decl.span }
}

fn ex(k: EK, ty: Ty, span: Span) -> Expr {
    Expr { k, ty, span }
}

pub fn is_place(e: &Expr) -> bool {
    match &e.k {
        EK::Local(_) | EK::Deref(_) => true,
        EK::Field(b, _) | EK::ArrIndex(b, _) => is_place(b),
        _ => false,
    }
}

/// Yan etkisiz, iki kez değerlendirilebilen yer.
pub fn pure_place(e: &Expr) -> bool {
    match &e.k {
        EK::Local(_) => true,
        EK::Field(b, _) | EK::Deref(b) => pure_place(b),
        _ => false,
    }
}

/// Yan etkisiz bir yerin dayandığı yerel.
fn place_root(e: &Expr) -> Option<LocalId> {
    match &e.k {
        EK::Local(l) => Some(*l),
        EK::Field(b, _) | EK::Deref(b) => place_root(b),
        _ => None,
    }
}
/// Yerelin kendi içindeki yer: referans üzerinden gidilmez.
fn owned_root(e: &Expr) -> Option<LocalId> {
    match &e.k {
        EK::Local(l) => Some(*l),
        EK::Field(b, _) => owned_root(b),
        _ => None,
    }
}
/// Başka değerleri değiştiremeyen ifade.
fn no_effect(e: &Expr) -> bool {
    match &e.k {
        EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Char(_) | EK::Local(_) => true,
        EK::Field(a, _) | EK::Deref(a) | EK::Unary(_, a) | EK::Cast(a) => no_effect(a),
        EK::Binary(_, a, b) => no_effect(a) && no_effect(b),
        _ => false,
    }
}

impl<'a> Check<'a> {
    fn new(p: &'a mut Program, sc: Scope, env: Vec<(Ty, Bound)>, ret: Ty) -> Check<'a> {
        let (cfirst, dfirst) = (p.closures.len(), p.diags.len());
        Check {
            cfirst, dfirst, htypes: vec![], p, inf: Infer { env, ..Default::default() }, sc, locals: vec![], owner: vec![], used: HashSet::new(),
            scopes: vec![HashMap::new()], ret, is_async: false, unsafe_depth: 0, loops: vec![], label: None, closures: vec![], cstack: vec![],
            macro_depth: 0, macro_n: 0, const_depth: 0,
        }
    }

    // ------------------------------------------------------------ yardımcılar

    fn err(&mut self, code: &'static str, s: Span, m: impl Into<String>) {
        self.p.err(Diag::error(code, s, m));
    }
    fn bad(&self, s: Span) -> Expr {
        ex(EK::Error, Ty::Error, s)
    }
    fn local(&mut self, name: Name, ty: Ty, mutable: bool, span: Span) -> LocalId {
        self.locals.push(hir::Local { name, ty, mutable, span });
        self.owner.push(self.cstack.last().copied());
        self.locals.len() - 1
    }
    fn temp(&mut self, ty: Ty, span: Span) -> LocalId {
        self.local("$t".into(), ty, true, span)
    }
    fn lref(&self, l: LocalId, span: Span) -> Expr {
        ex(EK::Local(l), self.locals[l].ty.clone(), span)
    }
    fn solve(&mut self) {
        let e = self.inf.solve(self.p, false);
        self.p.diags.extend(e);
    }
    /// Tip hâlâ bilinmiyorsa bekleyen sınırlardan çıkarmaya çalışır.
    fn settle(&mut self, t: &Ty) -> Ty {
        let unknown = |c: &Self| matches!(c.inf.sh(t), Ty::Infer(_)) && !c.inf.is_int_lit(&c.inf.sh(t));
        if unknown(self) {
            self.solve();
        }
        if unknown(self) {
            self.inf.default_pending_ints();
            self.solve();
        }
        self.inf.sh(t)
    }
    fn show(&self, t: &Ty) -> String {
        self.p.show(&self.inf.full(t))
    }
    fn mismatch(&mut self, s: Span, want: &Ty, got: &Ty) {
        let (w, g) = (self.show(want), self.show(got));
        let mut d = Diag::error("E0201", s, format!("tip uyuşmazlığı: '{w}' bekleniyordu, '{g}' bulundu"));
        let (w, g) = (self.inf.full(want), self.inf.full(got));
        if matches!(&w, Ty::Ref(true, _)) || matches!(self.p.slice_of(&w), Some((true, _))) {
            if !matches!(g, Ty::Ref(..)) {
                d = d.help("değiştirilebilir ödünç açık yazılır: `~değer`");
            }
        } else if let (Ty::Ref(..), false) = (&g, matches!(w, Ty::Ref(..))) {
            d = d.help("elinizde bir referans var; sahipli kopya için `.clone()` kullanın");
        } else if matches!((&w, &g), (Ty::Int(_) | Ty::Float(_), Ty::Int(_) | Ty::Float(_))) {
            d = d.help(format!("açık dönüşüm yapın: `değer as {}`", self.p.show(&w)));
        } else if matches!(&g, Ty::Adt(i, a) if (self.p.is_lang(*i, "Option") || self.p.is_lang(*i, "Result")) && a[0] == w) {
            d = d.help("içteki değer için `?`, `when` ya da `.unwrap()` kullanın");
        }
        self.p.err(d);
    }
    fn is_lang_adt(&self, t: &Ty, n: &str) -> Option<Vec<Ty>> {
        match self.inf.sh(t) {
            Ty::Adt(i, a) if self.p.is_lang(i, n) => Some(a),
            _ => None,
        }
    }
    fn rf(&self, m: bool, e: Expr) -> Expr {
        // `&*r` ile `&mut *r` yeniden ödünç almadır; olduğu gibi kalır.
        let (t, s) = (Ty::rf(m, e.ty.clone()), e.span);
        ex(EK::Ref(m, Box::new(e)), t, s)
    }
    fn deref(&self, e: Expr) -> Expr {
        // `*&x` == `x`
        if let EK::Ref(_, x) = e.k {
            return *x;
        }
        let t = match self.inf.sh(&e.ty) {
            Ty::Ref(_, t) | Ty::Ptr(t) => *t,
            _ => Ty::Error,
        };
        let s = e.span;
        ex(EK::Deref(Box::new(e)), t, s)
    }
    /// Tüm referans katmanlarını soyar.
    fn strip(&self, mut e: Expr) -> Expr {
        while let Ty::Ref(..) = self.inf.sh(&e.ty) {
            e = self.deref(e);
        }
        e
    }
    fn hover(&mut self, span: Span, text: impl FnOnce(&Self) -> String, def: Option<Span>) {
        if self.p.want_hovers && !self.p.modules[self.sc.module].is_std {
            let text = text(self);
            self.p.hovers.push(Hover { span, text, def });
        }
    }
    /// Son eklenen hover kaydının tipi, çıkarım bitince yeniden yazılır.
    fn hover_ty(&mut self, n: &Name, t: Ty) {
        if self.p.want_hovers && !self.p.modules[self.sc.module].is_std {
            self.htypes.push((self.p.hovers.len() - 1, n.clone(), t));
        }
    }
    fn lang_fn(&self, n: &str) -> FnId {
        *self.p.lang.fns.get(n).unwrap_or_else(|| panic!("prelude'da '{n}' yok"))
    }
    fn trait_fn(&self, tr: &str, i: usize) -> FnId {
        self.p.traits[self.p.lang.traits[tr]].methods[i]
    }

    // ------------------------------------------------------------ dönüşümler

    /// Kullanıcı tanımlı Deref (Box, Shared, Guard...) adımı.
    fn user_deref(&mut self, e: Expr) -> Option<Expr> {
        let tr = self.p.lang.traits["Deref"];
        let t = self.inf.sh(&e.ty);
        if !matches!(t, Ty::Adt(..)) || !self.inf.implements(self.p, &t, tr) {
            return None;
        }
        let s = e.span;
        let x = self.inf.fresh();
        let f = self.trait_fn("Deref", 0);
        self.inf.obls.push(Obligation { ty: t.clone(), bound: Bound::Trait(tr, vec![x.clone()]), span: s });
        self.solve();
        let r = self.rf(false, e);
        let c = ex(EK::Call(f, vec![t, x.clone()], vec![r]), Ty::rf(false, x), s);
        Some(self.deref(c))
    }

    /// Değeri dilime çevirir (`List`, dizi ya da dilim ise). `m`: değiştirilebilir dilim.
    fn to_slice(&mut self, mut e: Expr, m: bool) -> Option<Expr> {
        let (t, s) = (self.inf.sh(&e.ty), e.span);
        let mk = |c: &Self, m: bool, x: &Ty| c.p.adt(if m { "SliceMut" } else { "Slice" }, vec![x.clone()]);
        if let Some((sm, x)) = self.p.slice_of(&t).map(|(m, x)| (m, x.clone())) {
            let ty = mk(self, m, &x);
            if !sm {
                return if m { None } else { Some(e) };
            }
            if pure_place(&e) {
                // Yeniden ödünç: `first`in gösterdiği yer ödünç alınır, dilim değişkeni taşınmaz.
                if m {
                    self.make_path_mut(&mut e);
                }
                let f = ex(EK::Field(Box::new(e.clone()), 0), Ty::rf(true, x.clone()), s);
                let n = ex(EK::Field(Box::new(e), 1), INT, s);
                let f = ex(EK::Deref(Box::new(f)), x, s);
                return Some(ex(EK::Adt(0, vec![(0, self.rf(m, f)), (1, n)], None), ty, s));
            }
            let (f, a) = match (is_place(&e), m) {
                (false, true) => return Some(e),
                (false, false) => ("slice_freeze", e),
                (true, true) => {
                    self.make_mut(&mut e);
                    ("slice_reborrow", self.rf(true, e))
                }
                (true, false) => ("slice_shorten", self.rf(false, e)),
            };
            return Some(ex(EK::Call(self.lang_fn(f), vec![x], vec![a]), ty, s));
        }
        if let Some(a) = self.is_lang_adt(&t, "List") {
            if m {
                self.make_mut(&mut e);
            }
            let f = self.lang_fn(if m { "slice_of_list_mut" } else { "slice_of_list" });
            let ty = mk(self, m, &a[0]);
            let r = self.rf(m, e);
            return Some(ex(EK::Call(f, a, vec![r]), ty, s));
        }
        let Ty::Array(x, n) = t else { return None };
        if n == 0 {
            return None;
        }
        if m {
            self.make_mut(&mut e);
        }
        let ty = mk(self, m, &x);
        let first = ex(EK::ArrIndex(Box::new(e), Box::new(ex(EK::Int(0), INT, s))), (*x).clone(), s);
        let args = vec![self.rf(m, first), ex(EK::Int(n as i128), INT, s)];
        Some(ex(EK::Call(self.lang_fn(if m { "slice_new_mut" } else { "slice_new" }), vec![*x], args), ty, s))
    }

    /// Dilim beklenen yerde: `List`, dizi, kutu ve referanslardan dilim alır.
    fn coerce_slice(&mut self, e: Expr, w: &Ty, m: bool) -> Option<Expr> {
        let mut cur = e;
        if m && self.p.slice_of(&self.inf.sh(&cur.ty)).is_none() {
            match self.inf.sh(&cur.ty) {
                Ty::Ref(true, _) => cur = self.deref(cur),
                Ty::Ref(..) => return None,
                _ if is_place(&cur) => self.note_auto_mut(cur.span),
                _ => return None,
            }
        }
        loop {
            let t = self.inf.sh(&cur.ty);
            let elem = match &t {
                Ty::Array(x, n) if *n > 0 => Some((**x).clone()),
                t => self.is_lang_adt(t, "List").map(|a| a[0].clone()).or_else(|| self.p.slice_of(t).map(|x| x.1.clone())),
            };
            if let (Some(x), Some((_, wx))) = (elem, self.p.slice_of(w)) {
                return if self.inf.try_unify(&x, wx) { self.to_slice(cur, m) } else { None };
            }
            cur = self.auto_step(cur)?;
        }
    }

    /// Metot araması için: dilim metotları listelerde ve dizilerde de çağrılabilir.
    fn slice_step(&mut self, e: &Expr, n: &Name) -> Option<Expr> {
        let t = self.inf.sh(&e.ty);
        let x = match &t {
            Ty::Array(x, k) if *k > 0 => (**x).clone(),
            t => match self.is_lang_adt(t, "List").or_else(|| self.is_lang_adt(t, "SliceMut")) {
                Some(a) => a[0].clone(),
                None => return None,
            },
        };
        for m in [false, true] {
            let st = self.p.adt(if m { "SliceMut" } else { "Slice" }, vec![x.clone()]);
            if self.find_method(&st, n).is_some() {
                return self.to_slice(e.clone(), m);
            }
        }
        None
    }

    /// `b[a..c]` ya da `&mut b[a..c]`.
    fn slicing(&mut self, b: &ast::Expr, range: (&ast::Expr, &ast::Expr, bool), m: bool, s: Span) -> Expr {
        let mut cur = self.expr(b, None);
        let orig = cur.ty.clone();
        self.settle(&orig);
        loop {
            let t = self.inf.sh(&cur.ty);
            if t == Ty::Error {
                return self.bad(s);
            }
            if self.is_lang_adt(&t, "String").is_some() || self.is_lang_adt(&t, "StringView").is_some() {
                if m {
                    self.p.err(Diag::error("E0217", s, "metnin parçası değiştirilemez").help("`~` olmadan `s[a..b]` salt okunur görünüm verir"));
                    return self.bad(s);
                }
                let view = self.is_lang_adt(&t, "StringView").is_some();
                let sl = if view { cur } else { self.rf(false, cur) };
                let lo = self.expect(range.0, &INT);
                if matches!(range.1.kind, ExprK::End) {
                    let f = self.lang_fn(if view { "string_view_part_from" } else { "string_view_from" });
                    return ex(EK::Call(f, vec![], vec![sl, lo]), self.p.adt("StringView", vec![]), s);
                }
                let mut hi = self.expect(range.1, &INT);
                if range.2 {
                    let hs = hi.span;
                    hi = ex(EK::Binary(BinOp::Add, Box::new(hi), Box::new(ex(EK::Int(1), INT, hs))), INT, hs);
                }
                let f = self.lang_fn(if view { "string_view_part" } else { "string_view" });
                return ex(EK::Call(f, vec![], vec![sl, lo, hi]), self.p.adt("StringView", vec![]), s);
            }
            if matches!(t, Ty::Array(_, n) if n > 0) || self.is_lang_adt(&t, "List").is_some() || self.p.slice_of(&t).is_some() {
                break;
            }
            match self.auto_step(cur) {
                Some(n) => cur = n,
                None => {
                    let ts = self.show(&orig);
                    self.p.err(Diag::error("E0217", s, format!("'{ts}' tipinden dilim alınamaz")));
                    return self.bad(s);
                }
            }
        }
        let Some(sl) = self.to_slice(cur, m) else {
            self.p.err(Diag::error("E0207", s, "salt okunur dilimden değiştirilebilir dilim alınamaz").help("`~[T]` gerekiyor"));
            return self.bad(s);
        };
        let lo = self.expect(range.0, &INT);
        if matches!(range.1.kind, ExprK::End) {
            let (ty, x) = (sl.ty.clone(), self.p.slice_of(&sl.ty).unwrap().1.clone());
            return ex(EK::Call(self.lang_fn(if m { "slice_view_mut_from" } else { "slice_view_from" }), vec![x], vec![sl, lo]), ty, s);
        }
        let mut hi = self.expect(range.1, &INT);
        if range.2 {
            let hs = hi.span;
            hi = ex(EK::Binary(BinOp::Add, Box::new(hi), Box::new(ex(EK::Int(1), INT, hs))), INT, hs);
        }
        let (ty, x) = (sl.ty.clone(), self.p.slice_of(&sl.ty).unwrap().1.clone());
        ex(EK::Call(self.lang_fn(if m { "slice_view_mut" } else { "slice_view" }), vec![x], vec![sl, lo, hi]), ty, s)
    }

    fn note_auto_mut(&mut self, s: Span) {
        if !self.p.modules[self.sc.module].is_std && !self.p.auto_mut.contains(&s) {
            self.p.auto_mut.push(s);
        }
    }

    fn auto_step(&mut self, e: Expr) -> Option<Expr> {
        match self.inf.sh(&e.ty) {
            Ty::Ref(..) => Some(self.deref(e)),
            _ => self.user_deref(e),
        }
    }

    /// `StringView` ya da ona referans mı?
    fn is_view(&self, t: &Ty) -> bool {
        match self.inf.sh(t) {
            Ty::Ref(_, x) => self.is_view(&x),
            t => self.is_lang_adt(&t, "StringView").is_some(),
        }
    }

    /// `x = f() else return`
    fn or_else(&mut self, e: &ast::Expr, els: &ast::Expr, s: Span) -> Expr {
        let h = self.expr(e, None);
        self.solve();
        let t = self.inf.sh(&h.ty);
        let b = self.expr(els, Some(&Ty::Never));
        if !matches!(self.inf.sh(&b.ty), Ty::Never | Ty::Error) {
            self.p.err(
                Diag::error("E0208", els.span, "'else' gövdesi return, break, continue ya da panic ile bitmeli")
                    .help("varsayılan değer vermek için `.unwrap_or(değer)` kullanın"),
            );
            return self.bad(s);
        }
        let (v, x) = match (self.is_lang_adt(&t, "Option"), self.is_lang_adt(&t, "Result")) {
            (Some(a), _) => (1, a[0].clone()),
            (_, Some(a)) => (0, a[0].clone()),
            _ => {
                if t != Ty::Error {
                    let n = self.show(&t);
                    self.err("E0201", e.span, format!("'else' bir `T?` ya da `T!` değerinden sonra gelmeli, '{n}' bulundu"));
                }
                return self.bad(s);
            }
        };
        let l = self.temp(x.clone(), e.span);
        let some = Pat { k: PK::Variant(v, vec![Pat { k: PK::Bind(l, BindMode::Value), ty: x.clone(), span: e.span }]), ty: t, span: e.span };
        let r = self.lref(l, e.span);
        ex(EK::Block(vec![Stmt::Let(some, h, Some(b))], Some(Box::new(r))), x, s)
    }

    fn coerce(&mut self, e: Expr, want: &Ty) -> Expr {
        let w = self.inf.sh(want);
        // `&T` beklenirken tipi belirsiz bir değer: referans mı değer mi olduğu önce netleşmeli.
        let g = if matches!(w, Ty::Ref(..)) || self.p.slice_of(&w).is_some() { self.settle(&e.ty) } else { self.inf.sh(&e.ty) };
        let s = e.span;
        if g == Ty::Never || g == Ty::Error || w == Ty::Error {
            return Expr { ty: if g == Ty::Never { w } else { g }, ..e };
        }
        if let (Some((m, _)), false) = (self.p.slice_of(&w), matches!(g, Ty::Infer(_))) {
            return match self.coerce_slice(e, &w, m) {
                Some(r) => r,
                None => {
                    self.mismatch(s, &w, &g);
                    self.bad(s)
                }
            };
        }
        // Metin parçası (`s[1..5]`) `String` beklenen yerde kopyalanır.
        if self.is_lang_adt(&w, "String").is_some() && self.is_view(&g) {
            let v = self.strip(e);
            return ex(EK::Call(self.lang_fn("view_copied"), vec![], vec![v]), w, s);
        }
        // `T?` ve `T!` beklenirken düz değer: `Some(..)` / `Ok(..)` kendiliğinden eklenir.
        for (n, v) in [("Option", 1), ("Result", 0)] {
            let Some(a) = self.is_lang_adt(&w, n) else { continue };
            let mut x = g.clone();
            while let Ty::Ref(_, t) = &x {
                x = self.inf.sh(t);
            }
            let same = matches!((&x, &w), (Ty::Adt(i, _), Ty::Adt(j, _)) if i == j);
            let other = self.is_lang_adt(&x, "Result").is_some() || self.is_lang_adt(&x, "Future").is_some();
            let unit = self.inf.sh(&a[0]).is_unit() || self.is_view(&x) && self.inf.sh(&a[0]) == self.p.adt("String", vec![]);
            if same || other || matches!(x, Ty::Infer(_)) && !self.inf.is_int_lit(&x) || !unit && !self.inf.can_unify(&a[0], &x) && !self.inf.can_unify(&a[0], &g) {
                continue;
            }
            let e = self.discard_to(e, &a[0]);
            return ex(EK::Adt(v, vec![(0, e)], None), w, s);
        }
        match (&w, &g) {
            (Ty::Infer(_), _) | (_, Ty::Infer(_)) if !matches!((&w, &g), (Ty::Ref(..), Ty::Infer(_)) if self.inf.is_int_lit(&g)) => {
                if self.inf.unify(&w, &g) {
                    return e;
                }
            }
            (Ty::Dyn(tr, args), g) if !matches!(g, Ty::Dyn(..)) => {
                let src = if matches!(g, Ty::Ref(..)) { None } else { Some(e.clone()) };
                if let Some(src) = src {
                    self.inf.obls.push(Obligation { ty: g.clone(), bound: Bound::Trait(*tr, args.clone()), span: s });
                    self.inf.late.push(Obligation { ty: g.clone(), bound: Bound::Send, span: s });
                    self.dyn_safe(*tr, s);
                    self.solve();
                    return ex(EK::ToDyn(Box::new(src)), w.clone(), s);
                }
            }
            (Ty::DynFn(ps, r), Ty::Closure(..) | Ty::FnDef(..) | Ty::Param(..)) => {
                let b = Bound::Fn { once: false, params: ps.clone(), ret: (**r).clone() };
                self.inf.obls.push(Obligation { ty: g.clone(), bound: b, span: s });
                self.inf.late.push(Obligation { ty: g.clone(), bound: Bound::Send, span: s });
                self.solve();
                return ex(EK::ToDynFn(Box::new(e)), w.clone(), s);
            }
            (Ty::Ref(wm, wt), Ty::Ref(gm, _)) => {
                if !wm && matches!(self.inf.sh(wt), Ty::Ref(..)) && self.inf.try_unify(wt, &g) {
                    return self.rf(false, e);
                }
                if wm == gm || !wm {
                    // Yeniden ödünç; gerekirse otomatik deref (&Box[T] -> &T).
                    let mut cur = self.deref(e);
                    loop {
                        if self.inf.try_unify(&cur.ty, wt) {
                            if *wm {
                                self.make_mut(&mut cur);
                            }
                            return self.rf(*wm, cur);
                        }
                        match self.auto_step(cur) {
                            Some(n) => cur = n,
                            None => break,
                        }
                    }
                }
            }
            // `~` yazılmasa da değiştirilebilir ödünç alınır.
            (Ty::Ref(true, wt), g) if !matches!(g, Ty::Ref(..)) => {
                let place = is_place(&e);
                let mut cur = e;
                loop {
                    if self.inf.try_unify(&cur.ty, wt) {
                        self.make_mut(&mut cur);
                        if place {
                            self.note_auto_mut(s);
                        }
                        return self.rf(true, cur);
                    }
                    match self.auto_step(cur) {
                        Some(n) => cur = n,
                        None => break,
                    }
                }
            }
            (Ty::Ref(false, wt), _) => {
                // Otomatik paylaşımlı ödünç alma.
                let mut cur = e;
                loop {
                    if self.inf.try_unify(&cur.ty, wt) {
                        return self.rf(false, cur);
                    }
                    if let (Ty::Dyn(..) | Ty::DynFn(..), false) = (self.inf.sh(wt), matches!(self.inf.sh(&cur.ty), Ty::Ref(..) | Ty::Dyn(..) | Ty::DynFn(..))) {
                        break;
                    }
                    match self.auto_step(cur) {
                        Some(n) => cur = n,
                        None => break,
                    }
                }
            }
            (_, Ty::Ref(..)) => {
                // Copy tipler referanstan otomatik okunur.
                let mut cur = self.strip(e);
                // `&Box[T]` -> `T`: kutunun içi de okunabilir.
                while matches!(w, Ty::Adt(..)) && !self.inf.can_unify(&cur.ty, &w) {
                    match self.auto_step(cur.clone()) {
                        Some(n) => cur = n,
                        None => break,
                    }
                }
                let t = self.inf.full(&cur.ty);
                if self.inf.can_unify(&cur.ty, &w) {
                    // Kopyalanabilen değer: ödünç mü kopya mı gerektiğine sahiplik geçişi karar verir.
                    if self.p.is_copy(&t, &self.inf.env) || self.inf.is_int_lit(&t) || self.p.cloneable(&t, &self.inf.env, &[]) {
                        self.inf.unify(&cur.ty, &w);
                        return cur;
                    }
                    self.p.err(
                        Diag::error("E0202", s, format!("'{}' değeri ödünç alınmış; sahipliği buradan alınamaz", self.p.show(&t)))
                            .help("kopya gerekiyorsa `.clone()` kullanın ya da `&` ile ödünç alın"),
                    );
                    return self.bad(s);
                }
            }
            _ => {
                if self.inf.try_unify(&w, &g) {
                    return e;
                }
                // `List[&T]` -> `List[T]`, `Option[&T]` -> `T?`: elemanlar kopyalanır.
                for (n, f) in [("List", "list_copied"), ("Option", "option_copied")] {
                    let (Some(a), Some(b)) = (self.is_lang_adt(&w, n), self.is_lang_adt(&g, n)) else { continue };
                    if let (Ty::Ref(false, x), false) = (self.inf.sh(&b[0]), matches!(self.inf.sh(&a[0]), Ty::Ref(..))) {
                        let t = self.inf.full(&x);
                        if self.inf.can_unify(&a[0], &x) && self.p.cloneable(&t, &self.inf.env, &[]) {
                            self.inf.unify(&a[0], &x);
                            return ex(EK::Call(self.lang_fn(f), vec![*x], vec![e]), w, s);
                        }
                    }
                }
                // `Result[&T, E]` -> `Result[T, E]`
                if let (Some(a), Some(b)) = (self.is_lang_adt(&w, "Result"), self.is_lang_adt(&g, "Result")) {
                    if let (Ty::Ref(false, x), false) = (self.inf.sh(&b[0]), matches!(self.inf.sh(&a[0]), Ty::Ref(..))) {
                        let t = self.inf.full(&x);
                        if self.inf.can_unify(&a[0], &x) && self.inf.can_unify(&a[1], &b[1]) && self.p.cloneable(&t, &self.inf.env, &[]) {
                            self.inf.unify(&a[0], &x);
                            self.inf.unify(&a[1], &b[1]);
                            return ex(EK::Call(self.lang_fn("result_copied"), vec![*x, b[1].clone()], vec![e]), w, s);
                        }
                    }
                }
                if matches!((&w, &g), (Ty::Adt(..), Ty::Adt(..))) && is_place(&e) {
                    let mut cur = e;
                    while let Some(n) = self.auto_step(cur) {
                        cur = n;
                        let t = self.inf.full(&cur.ty);
                        if self.inf.can_unify(&cur.ty, &w) && self.p.cloneable(&t, &self.inf.env, &[]) {
                            self.inf.unify(&cur.ty, &w);
                            return cur;
                        }
                    }
                }
            }
        }
        self.mismatch(s, &w, &g);
        self.bad(s)
    }

    fn dyn_safe(&mut self, tr: TraitId, s: Span) {
        let mut bad = None;
        for m in &self.p.traits[tr].methods {
            let f = &self.p.fns[*m];
            let selfish = |t: &Ty| t.any(&mut |t| matches!(t, Ty::Param(0, _)));
            if !matches!(f.self_kind, Some(SelfKind::Ref | SelfKind::Mut))
                || f.generics.names.len() > f.nparent
                || f.params[1..].iter().any(|p| selfish(&p.1))
                || selfish(&f.ret)
            {
                bad = Some(f.name.clone());
            }
        }
        if let Some(n) = bad {
            let m = format!("'{}' trait'i dyn olarak kullanılamaz: '{n}' metodu self/~self almalı, generic olmamalı ve Self içermemeli", self.p.traits[tr].name);
            self.err("E0206", s, m);
        }
    }

    /// Birim beklenirken değer üreten ifadeyi deyime çevirir.
    fn discard_to(&mut self, e: Expr, want: &Ty) -> Expr {
        let g = self.inf.sh(&e.ty);
        if self.inf.sh(want).is_unit() && !g.is_unit() && !matches!(g, Ty::Never | Ty::Error | Ty::Infer(_)) {
            self.warn_unused(&e);
            let s = e.span;
            return ex(EK::Block(vec![Stmt::Expr(e)], None), Ty::unit(), s);
        }
        self.coerce(e, want)
    }
    fn warn_unused(&mut self, e: &Expr) {
        if self.is_lang_adt(&e.ty, "Result").is_some() {
            self.p.err(
                Diag::warning("U0002", e.span, "Result değeri kullanılmadı; olası hata sessizce yutuluyor")
                    .help("`?` ile iletin, `when` ile ele alın ya da `_ := ...` ile bilerek yok sayın"),
            );
        }
        if self.is_lang_adt(&e.ty, "Future").is_some() {
            self.p.err(Diag::warning("U0002", e.span, "async çağrı hiç çalışmayacak; `await` ekleyin"));
        }
    }

    /// Yer ifadesini değiştirilebilir bağlama uyarlar ve izinleri denetler.
    fn make_mut(&mut self, e: &mut Expr) {
        let s = e.span;
        match &mut e.k {
            EK::Local(l) => {
                let l = &self.locals[*l];
                if !l.mutable {
                    let (n, sp) = (l.name.clone(), l.span);
                    if &*n == "self" {
                        self.p.err(Diag::error("E0207", s, "'self' değiştirilemez").help("metodu `~self` ile tanımlayın"));
                    } else {
                        self.p.err(
                            Diag::error("E0207", s, format!("'{n}' değiştirilemez"))
                                .label(sp, "burada değişmez olarak tanımlandı")
                                .help(format!("değiştirilebilir yapmak için `:=` yerine `=` kullanın ya da `var {n}` yazın")),
                        );
                    }
                }
            }
            EK::Field(b, _) | EK::ArrIndex(b, _) => self.make_mut(b),
            EK::Deref(b) => match self.inf.sh(&b.ty) {
                Ty::Ptr(_) => {}
                // `&mut`e giden yol da tekil olmalı: `& &mut T` üzerinden yazılamaz.
                Ty::Ref(true, _) => self.make_path_mut(b),
                Ty::Ref(false, inner) => {
                    if let EK::Call(f, sub, args) = &mut b.k {
                        // `s[i]`: s bir `~[T]` ise değiştirilebilir erişime çevrilir.
                        if *f == self.lang_fn("slice_at") {
                            let src = match &args[0].k {
                                EK::Adt(_, fs, _) => match &fs[0].1.k {
                                    EK::Ref(_, d) => match &d.k {
                                        EK::Deref(d) => match &d.k {
                                            EK::Field(p, 0) => Some((**p).clone()),
                                            _ => None,
                                        },
                                        _ => None,
                                    },
                                    _ => None,
                                },
                                EK::Call(g, _, a) if *g == self.lang_fn("slice_freeze") => Some(a[0].clone()),
                                EK::Call(g, _, a) if *g == self.lang_fn("slice_shorten") => match &a[0].k {
                                    EK::Ref(_, p) => Some((**p).clone()),
                                    _ => None,
                                },
                                _ => None,
                            };
                            let Some(r) = src.and_then(|p| self.to_slice(p, true)) else {
                                self.p.err(
                                    Diag::error("E0207", s, "salt okunur dilim (&[T]) üzerinden değiştirilemez").help("`~[T]` gerekiyor"),
                                );
                                return;
                            };
                            args[0] = r;
                            *f = self.lang_fn("slice_at_mut");
                            b.ty = Ty::Ref(true, inner);
                            return;
                        }
                        let swap = [("Deref", "DerefMut"), ("Index", "IndexMut")]
                            .into_iter()
                            .find(|(a, _)| self.trait_fn(a, 0) == *f)
                            .map(|(_, m)| m);
                        if let Some(m) = swap {
                            let tr = self.p.lang.traits[m];
                            if !self.inf.implements(self.p, &sub[0], tr) {
                                let t = self.show(&sub[0]);
                                self.err("E0207", s, format!("'{t}' içeriği yalnızca okunabilir"));
                                return;
                            }
                            *f = self.trait_fn(m, 0);
                            if let EK::Ref(mm, inner) = &mut args[0].k {
                                *mm = true;
                                let mut x = std::mem::replace(&mut **inner, ex(EK::Error, Ty::Error, s));
                                self.make_mut(&mut x);
                                args[0].ty = Ty::rf(true, x.ty.clone());
                                if let EK::Ref(_, inner) = &mut args[0].k {
                                    **inner = x;
                                }
                            }
                            b.ty = Ty::Ref(true, inner);
                            return;
                        }
                    }
                    self.p.err(
                        Diag::error("E0207", s, "paylaşımlı referans (&) üzerinden değiştirilemez").help("`~` referans gerekiyor"),
                    );
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// `&mut` tutan yere giden yolu denetler. Yerelin kendisi `var` olmak zorunda değildir.
    fn make_path_mut(&mut self, e: &mut Expr) {
        match &mut e.k {
            EK::Field(b, _) | EK::ArrIndex(b, _) => self.make_path_mut(b),
            EK::Deref(_) => self.make_mut(e),
            _ => {}
        }
    }

    // ------------------------------------------------------------ bloklar

    /// Tanımlanmamış bir ada (ya da adlardan oluşan demete) ilk atama.
    fn fresh_assign<'e>(&self, e: &'e ast::Expr) -> Option<(ast::Pat, &'e ast::Expr)> {
        let ExprK::Assign(None, l, r) = &e.kind else { return None };
        let bind = |e: &ast::Expr| match &e.kind {
            ExprK::Name(n) if &**n == "_" => Some((false, ast::Pat { kind: ast::PatK::Wild, span: e.span })),
            ExprK::Name(n) if self.find_local(n).is_none() && !matches!(self.p.lookup(self.sc.module, n), Some(Def::Const(_))) => {
                Some((true, ast::Pat { kind: ast::PatK::Bind(n.clone(), false), span: e.span }))
            }
            _ => None,
        };
        match &l.kind {
            ExprK::Tuple(v) => {
                let ps: Vec<_> = v.iter().map(bind).collect::<Option<_>>()?;
                ps.iter().any(|p| p.0).then(|| (ast::Pat { kind: ast::PatK::Tuple(ps.into_iter().map(|p| p.1).collect()), span: l.span }, &**r))
            }
            _ => bind(l).filter(|p| p.0).map(|p| (p.1, &**r)),
        }
    }

    fn block(&mut self, b: &ast::Block, want: Option<&Ty>) -> Expr {
        self.scopes.push(HashMap::new());
        let mut out = vec![];
        let mut diverges = false;
        let mut warned = false;
        // Son satırdaki ilk atama da tanımdır.
        let last = b.tail.as_ref().filter(|t| self.fresh_assign(t).is_some()).map(|t| ast::Stmt::Expr((**t).clone()));
        for s in b.stmts.iter().chain(&last) {
            if diverges && !warned {
                warned = true;
                let sp = match s {
                    ast::Stmt::Let { span, .. } => *span,
                    ast::Stmt::Expr(e) => e.span,
                };
                self.p.err(Diag::warning("U0003", sp, "bu koda hiçbir zaman ulaşılamaz"));
            }
            match s {
                ast::Stmt::Let { pat, mutable, ty, init, els, .. } => {
                    let e = match ty {
                        Some(t) => {
                            let t = self.ty(t);
                            self.expect(init, &t)
                        }
                        None => self.expr(init, None),
                    };
                    let mut e = e;
                    if self.inf.sh(&e.ty) == Ty::Never {
                        diverges = true;
                        e.ty = Ty::Error;
                    }
                    let els = els.as_ref().map(|x| {
                        let h = self.expr(x, Some(&Ty::Never));
                        if !matches!(self.inf.sh(&h.ty), Ty::Never | Ty::Error) {
                            self.err("E0208", x.span, "'else' gövdesi return, break, continue ya da panic ile bitmeli");
                        }
                        h
                    });
                    let p = self.pat(pat, &e.ty.clone(), BindMode::Value, *mutable);
                    out.push(Stmt::Let(p, e, els));
                }
                // `x = 5`: `x` henüz yoksa değiştirilebilir bir değişken tanımlar.
                ast::Stmt::Expr(e) if self.fresh_assign(e).is_some() => {
                    let (pat, init) = self.fresh_assign(e).unwrap();
                    let mut h = self.expr(init, None);
                    if self.inf.sh(&h.ty) == Ty::Never {
                        diverges = true;
                        h.ty = Ty::Error;
                    }
                    let p = self.pat(&pat, &h.ty.clone(), BindMode::Value, true);
                    out.push(Stmt::Let(p, h, None));
                }
                ast::Stmt::Expr(e) => {
                    let unit = Ty::unit();
                    let blocky = matches!(e.kind, ExprK::If(..) | ExprK::IfLet(..) | ExprK::Match(..) | ExprK::Block(_) | ExprK::Unsafe(_));
                    let h = self.expr(e, if blocky { Some(&unit) } else { None });
                    if self.inf.sh(&h.ty) == Ty::Never {
                        diverges = true;
                    }
                    self.warn_unused(&h);
                    out.push(Stmt::Expr(h));
                }
            }
        }
        let tail = b.tail.as_ref().filter(|_| last.is_none()).map(|t| {
            let h = self.expr(t, want);
            Box::new(match want {
                Some(w) if self.inf.sh(w).is_unit() => self.discard_to(h, w),
                // Yer ifadesi burada ödünç alınmalı; bloktan taşınarak çıkmamalı.
                // Sözlük değerinin (`["a": 1]`) kendisi verilir, bloktaki yeri değil.
                Some(_) if matches!(&t.kind, ExprK::Name(n) if &**n == "#m") => h,
                Some(w) if is_place(&h) && (matches!(self.inf.sh(w), Ty::Ref(..)) || self.p.slice_of(&self.inf.sh(w)).is_some()) => self.coerce(h, w),
                _ => h,
            })
        });
        self.scopes.pop();
        let ty = match &tail {
            _ if diverges => Ty::Never,
            Some(t) => t.ty.clone(),
            None => Ty::unit(),
        };
        ex(EK::Block(out, tail), ty, b.span)
    }

    fn ty(&mut self, t: &TypeExpr) -> Ty {
        let sc = self.sc.clone();
        let inf = &mut self.inf;
        self.p.ty(&sc, t, &mut || Some(inf.fresh()))
    }

    pub fn expect(&mut self, e: &ast::Expr, want: &Ty) -> Expr {
        let h = self.expr(e, Some(want));
        self.coerce(h, want)
    }

    /// if/match dalları: ortak tipe getirir.
    fn arm(&mut self, e: &ast::Expr, res: &mut Option<Ty>, want: Option<&Ty>) -> Expr {
        let hint = res.clone().or_else(|| want.cloned());
        let h = self.expr(e, hint.as_ref());
        let t = self.inf.sh(&h.ty);
        match res {
            Some(r) => {
                let r = r.clone();
                self.discard_to(h, &r)
            }
            None if t == Ty::Never => h,
            None => match want {
                // `&T` beklenirken geçici değer üreten dal: ödünç, dalların dışında alınır.
                Some(w)
                    if (matches!(self.inf.sh(w), Ty::Ref(false, _)) || self.p.slice_of(&self.inf.sh(w)).is_some_and(|x| !x.0))
                        && (self.inf.is_int_lit(&t) || !matches!(t, Ty::Ref(..) | Ty::Infer(_)))
                        && self.p.slice_of(&t).is_none()
                        && !is_place(&h) =>
                {
                    *res = Some(t);
                    h
                }
                Some(w) if !matches!(self.inf.sh(w), Ty::Infer(_)) => {
                    *res = Some(w.clone());
                    self.discard_to(h, w)
                }
                _ => {
                    *res = Some(t);
                    h
                }
            },
        }
    }

    // ------------------------------------------------------------ ifadeler

    pub fn expr(&mut self, e: &ast::Expr, want: Option<&Ty>) -> Expr {
        let s = e.span;
        let w = want.map(|t| self.inf.sh(t));
        if let Some(Ty::DynFn(..)) = &w {
            if let Some(c) = self.ctor_fn(e) {
                return self.expr(&c, want);
            }
        }
        match &e.kind {
            ExprK::Int(n) => {
                let t = match &w {
                    Some(t @ (Ty::Int(_) | Ty::Float(_))) => t.clone(),
                    _ => self.inf.fresh_int(),
                };
                ex(EK::Int(*n), t, s)
            }
            ExprK::Float(n) => ex(EK::Float(*n), if w == Some(Ty::Float(32)) { Ty::Float(32) } else { FLOAT }, s),
            ExprK::Str(x) => ex(EK::Str(x.clone()), self.p.string(), s),
            ExprK::Char(c) => ex(EK::Char(*c), Ty::Char, s),
            ExprK::Bool(b) => ex(EK::Bool(*b), Ty::Bool, s),
            ExprK::Interp(parts) => self.interp(parts, s),
            ExprK::Error => self.bad(s),
            ExprK::SelfVal => self.name(&"self".into(), s),
            ExprK::Name(n) => self.name(n, s),
            ExprK::Type(_) => {
                self.err("E0204", s, "tip adı değer olarak kullanılamaz");
                self.bad(s)
            }
            ExprK::Field(b, f) => {
                if let Some(p) = self.path(b) {
                    return self.path_member(p, f, s);
                }
                let h = self.expr(b, None);
                self.field(h, f, s)
            }
            ExprK::Index(b, i) => match &i.kind {
                ExprK::Range(lo, hi, inc) => self.slicing(b, (lo, hi, *inc), false, s),
                _ => self.index(b, i, s),
            },
            ExprK::Call(f, args) => self.call(f, args, want, s),
            ExprK::Macro(n, args) => self.macro_call(n, args, want, s),
            ExprK::Unary(op, x) => self.unary(*op, x, w.as_ref(), s),
            ExprK::Binary(op, a, b) => self.binary(*op, a, b, w.as_ref(), s),
            ExprK::Assign(op, a, b) => self.assign(*op, a, b, s),
            ExprK::Ref(m, x) => {
                if let ExprK::Index(b, i) = &x.kind {
                    if let ExprK::Range(lo, hi, inc) = &i.kind {
                        return self.slicing(b, (lo, hi, *inc), *m, s);
                    }
                }
                let hint = match &w {
                    Some(Ty::Ref(_, t)) => Some((**t).clone()),
                    _ => None,
                };
                let mut h = self.expr(x, hint.as_ref());
                if *m {
                    self.make_mut(&mut h);
                }
                let mut r = self.rf(*m, h);
                r.span = s;
                r
            }
            ExprK::Deref(x) => {
                let h = self.expr(x, None);
                match self.inf.sh(&h.ty) {
                    Ty::Ref(..) => {}
                    Ty::Ptr(_) => self.need_unsafe(s, "ham işaretçi okuma/yazma"),
                    Ty::Error => return self.bad(s),
                    t => {
                        if let Some(mut d) = self.user_deref(h) {
                            d.span = s;
                            return d;
                        }
                        let t = self.show(&t);
                        self.err("E0204", s, format!("'{t}' tipi '*' ile çözülemez"));
                        return self.bad(s);
                    }
                }
                let mut d = self.deref(h);
                d.span = s;
                d
            }
            ExprK::Cast(x, t) => self.cast(x, t, s),
            ExprK::End => {
                self.p.err(Diag::error("E0002", s, "ucu açık aralık yalnızca dilim alırken yazılabilir: `l[1..]`"));
                self.bad(s)
            }
            ExprK::OrElse(e, els) => self.or_else(e, els, s),
            ExprK::Range(a, b, inc) => {
                let a = self.expect(a, &INT);
                let b = self.expect(b, &INT);
                let t = self.p.adt(if *inc { "RangeInclusive" } else { "Range" }, vec![]);
                let mut fs = vec![(0, a), (1, b)];
                if *inc {
                    fs.push((2, ex(EK::Bool(false), Ty::Bool, s)));
                }
                ex(EK::Adt(0, fs, None), t, s)
            }
            ExprK::Try(x) => self.try_(x, s),
            ExprK::Await(x) => {
                let h = self.expr(x, None);
                if !self.is_async || !self.cstack.is_empty() {
                    self.p.err(
                        Diag::error("E0209", s, "'await' yalnızca async fonksiyon içinde kullanılabilir")
                            .help("senkron koddan çalıştırmak için `task.run(...)` kullanın"),
                    );
                    return self.bad(s);
                }
                match self.is_lang_adt(&h.ty, "Future") {
                    Some(a) => ex(EK::Await(Box::new(h)), a[0].clone(), s),
                    None => {
                        let t = self.show(&h.ty);
                        if self.inf.sh(&h.ty) != Ty::Error {
                            self.err("E0209", s, format!("'await' bir Future bekler, '{t}' bulundu"));
                        }
                        self.bad(s)
                    }
                }
            }
            ExprK::Tuple(v) => {
                let hints = match &w {
                    Some(Ty::Tuple(ts)) if ts.len() == v.len() => ts.iter().cloned().map(Some).collect(),
                    _ => vec![None; v.len()],
                };
                if v.is_empty() {
                    return ex(EK::Zst, Ty::unit(), s);
                }
                let v: Vec<Expr> = v
                    .iter()
                    .zip(hints)
                    .map(|(x, h)| match h {
                        Some(h) => self.expect(x, &h),
                        None => self.expr(x, None),
                    })
                    .collect();
                let t = Ty::Tuple(v.iter().map(|x| x.ty.clone()).collect());
                ex(EK::Tuple(v), t, s)
            }
            ExprK::List(v) => self.list(v, w.as_ref(), s),
            ExprK::Repeat(x, n) => {
                let h = match &w {
                    Some(Ty::Array(t, _)) => self.expect(x, t),
                    _ => self.expr(x, None),
                };
                self.inf.late.push(Obligation { ty: h.ty.clone(), bound: Bound::Copy, span: s });
                let t = Ty::Array(Box::new(h.ty.clone()), *n);
                ex(EK::Repeat(Box::new(h), *n), t, s)
            }
            ExprK::Struct(t, fs, base) => self.struct_lit(t, fs, base.as_deref(), w.as_ref(), s),
            ExprK::If(c, a, b) => {
                let c = self.expect(c, &Ty::Bool);
                let mut res = if b.is_none() { Some(Ty::unit()) } else { None };
                let a = self.arm(a, &mut res, want);
                let b = b.as_ref().map(|b| Box::new(self.arm(b, &mut res, want)));
                ex(EK::If(Box::new(c), Box::new(a), b), res.unwrap_or(Ty::Never), s)
            }
            ExprK::IfLet(p, c, a, b) => {
                let sc = self.expr(c, None);
                let mut res = if b.is_none() { Some(Ty::unit()) } else { None };
                self.match_(sc, s, want, &mut res, &[(p, None, a)], Some(b.as_deref()))
            }
            ExprK::Match(c, arms) => {
                let sc = self.expr(c, None);
                let v: Vec<_> = arms.iter().map(|a| (&a.pat, a.guard.as_ref(), &a.body)).collect();
                self.match_(sc, s, want, &mut None, &v, None)
            }
            ExprK::While(c, b) => {
                let label = self.label.take();
                let c = self.expect(c, &Ty::Bool);
                self.label = label;
                let b = self.loop_body(b, None).0;
                ex(EK::While(Box::new(c), Box::new(b)), Ty::unit(), s)
            }
            ExprK::WhileLet(p, c, b) => {
                self.loops.push(LoopCtx { ty: None, has_break: false, label: self.label.take() });
                let sc = self.expr(c, None);
                let brk = ast::Expr { kind: ExprK::Break(None), span: s };
                let m = self.match_(sc, s, Some(&Ty::unit()), &mut Some(Ty::unit()), &[(p, None, b)], Some(Some(&brk)));
                self.loops.pop();
                ex(EK::Loop(Box::new(m)), Ty::unit(), s)
            }
            ExprK::Loop(b) => {
                let t = match &w {
                    Some(t) if !matches!(t, Ty::Infer(_)) => t.clone(),
                    _ => self.inf.fresh(),
                };
                let (b, brk) = self.loop_body(b, Some(t.clone()));
                ex(EK::Loop(Box::new(b)), if brk { t } else { Ty::Never }, s)
            }
            ExprK::For(p, it, b) => self.for_(p, it, b, s),
            ExprK::Block(b) => self.block(b, want),
            ExprK::Unsafe(b) => {
                self.unsafe_depth += 1;
                let r = self.block(b, want);
                self.unsafe_depth -= 1;
                r
            }
            ExprK::Closure { mv, params, ret, body } => self.closure(*mv, params, ret.as_ref(), body, w.as_ref(), None, s),
            ExprK::Return(v) => {
                let r = self.ret.clone();
                let v = match v {
                    Some(v) => Some(Box::new(self.expect(v, &r))),
                    None if self.is_lang_adt(&r, "Result").is_some_and(|a| self.inf.sh(&a[0]).is_unit()) => {
                        Some(Box::new(self.coerce(ex(EK::Zst, Ty::unit(), s), &r)))
                    }
                    None => {
                        if !self.inf.unify(&r, &Ty::unit()) {
                            let t = self.show(&r);
                            self.err("E0201", s, format!("'return' bir '{t}' değeri döndürmeli"));
                        }
                        None
                    }
                };
                ex(EK::Return(v), Ty::Never, s)
            }
            ExprK::Label(n, e) => {
                self.label = Some(n.clone());
                self.expr(e, want)
            }
            ExprK::Break(v) => {
                // `break ad`: adı verilen dıştaki döngüden çıkar.
                let named = v.as_ref().and_then(|v| if let ExprK::Name(n) = &v.kind { self.loop_named(n) } else { None });
                let v = if named.is_some() { &None } else { v };
                let k = named.unwrap_or(0);
                let at = self.loops.len().wrapping_sub(k + 1);
                let Some(l) = self.loops.get_mut(at) else {
                    self.err("E0210", s, "'break' yalnızca döngü içinde kullanılabilir");
                    return self.bad(s);
                };
                l.has_break = true;
                let lt = l.ty.clone();
                let v = match (v, lt) {
                    (None, None) => None,
                    (None, Some(t)) => {
                        if !self.inf.unify(&t, &Ty::unit()) {
                            self.err("E0201", s, "bu döngüden değerle çıkılmalı: `break değer`");
                        }
                        None
                    }
                    (Some(v), Some(t)) => Some(Box::new(self.expect(v, &t))),
                    (Some(_), None) => {
                        self.err("E0210", s, "yalnızca 'loop' değer döndürebilir");
                        None
                    }
                };
                ex(EK::Break(v, k), Ty::Never, s)
            }
            ExprK::Continue(n) => {
                if self.loops.is_empty() {
                    self.err("E0210", s, "'continue' yalnızca döngü içinde kullanılabilir");
                }
                let k = match n {
                    None => 0,
                    Some(n) => match self.loop_named(&n.name) {
                        Some(k) => k,
                        None => {
                            self.err("E0210", n.span, format!("'{}' adlı bir döngü yok", n.name));
                            return self.bad(s);
                        }
                    },
                };
                ex(EK::Continue(k), Ty::Never, s)
            }
        }
    }

    fn need_unsafe(&mut self, s: Span, what: &str) {
        if self.unsafe_depth == 0 {
            self.p.err(Diag::error("E0211", s, format!("{what} güvensizdir")).help("güvenliğinden eminseniz `unsafe` bloğuna alın"));
        }
    }

    fn loop_body(&mut self, b: &ast::Expr, ty: Option<Ty>) -> (Expr, bool) {
        self.loops.push(LoopCtx { ty, has_break: false, label: self.label.take() });
        let u = Ty::unit();
        let h = self.expr(b, Some(&u));
        let h = self.discard_to(h, &u);
        (h, self.loops.pop().unwrap().has_break)
    }

    /// Adı verilen döngü kaç döngü dışarıda?
    fn loop_named(&self, n: &Name) -> Option<usize> {
        self.loops.iter().rev().position(|l| l.label.as_ref() == Some(n))
    }

    fn find_local(&self, n: &Name) -> Option<LocalId> {
        self.scopes.iter().rev().find_map(|s| s.get(n).copied())
    }

    fn name(&mut self, n: &Name, s: Span) -> Expr {
        if let Some(l) = self.find_local(n) {
            self.used.insert(l);
            let def = self.locals[l].span;
            let ty = self.locals[l].ty.clone();
            if !n.starts_with('#') {
                self.hover(s, |c| format!("{n}: {}", c.show(&ty)), Some(def));
                self.hover_ty(n, ty);
            }
            return self.lref(l, s);
        }
        if &**n == "self" {
            self.err("E0101", s, "'self' burada yok; metot ilk parametre olarak self almalı");
            return self.bad(s);
        }
        if &**n == "None" {
            let t = self.inf.fresh();
            let t = self.p.adt("Option", vec![t]);
            return ex(EK::Adt(0, vec![], None), t, s);
        }
        match self.path(&ast::Expr { kind: ExprK::Name(n.clone()), span: s }) {
            Some(Path::Fn(f)) => self.fn_value(f, s),
            Some(Path::Const(c)) => self.constant(c, s),
            Some(Path::Mod(_)) => {
                self.err("E0204", s, format!("'{n}' bir modül, değer değil"));
                self.bad(s)
            }
            Some(_) => {
                self.err("E0204", s, format!("'{n}' bir tip, değer değil"));
                self.bad(s)
            }
            None => {
                if ["Some", "Ok", "Err"].contains(&&**n) {
                    self.err("E0204", s, format!("'{n}' bir değerle çağrılmalı: {n}(...)"));
                    return self.bad(s);
                }
                let mut d = Diag::error("E0101", s, format!("tanımsız isim: '{n}'"));
                if let Some(x) = self.similar(n) {
                    d = d.help(format!("bunu mu demek istediniz: '{x}'?"));
                }
                self.p.err(d);
                self.bad(s)
            }
        }
    }

    fn similar(&self, n: &str) -> Option<Name> {
        let mut all: Vec<Name> = self.scopes.iter().flat_map(|s| s.keys().cloned()).collect();
        all.extend(self.p.modules[self.sc.module].scope.keys().cloned());
        all.extend(self.p.modules[0].scope.iter().filter(|x| x.1 .1).map(|x| x.0.clone()));
        closest(n, all)
    }

    fn fn_value(&mut self, f: FnId, s: Span) -> Expr {
        if self.p.fns[f].is_unsafe {
            self.err("E0211", s, "unsafe fonksiyon değer olarak kullanılamaz");
        }
        let sub = self.instantiate(f, vec![], s);
        ex(EK::Zst, Ty::FnDef(f, sub), s)
    }

    fn constant(&mut self, c: usize, s: Span) -> Expr {
        if self.const_depth > 20 {
            self.err("E0212", s, "sabit kendine başvuruyor");
            return self.bad(s);
        }
        let d = self.p.consts[c].decl.clone();
        let sc = std::mem::replace(&mut self.sc, Scope { module: self.p.consts[c].module, generics: vec![], self_ty: None, assoc: vec![] });
        let scopes = std::mem::replace(&mut self.scopes, vec![HashMap::new()]);
        self.const_depth += 1;
        let mut h = match &d.ty {
            Some(t) => {
                let t = self.ty(t);
                self.expect(&d.value, &t)
            }
            None => self.expr(&d.value, None),
        };
        self.const_depth -= 1;
        self.sc = sc;
        self.scopes = scopes;
        h.span = s;
        let t = h.ty.clone();
        self.hover(s, |c| format!("const {}: {}", d.name.name, c.show(&t)), Some(d.name.span));
        h
    }

    // ------------------------------------------------------------ yollar

    fn path(&mut self, e: &ast::Expr) -> Option<Path> {
        match &e.kind {
            ExprK::Name(n) => {
                if self.find_local(n).is_some() {
                    return None;
                }
                let te = TypeExpr { kind: ast::TyK::Path(vec![n.clone()], vec![]), span: e.span };
                if self.sc.generics.contains(n) || (n.chars().next().is_some_and(|c| c.is_uppercase()) && is_prim(n)) {
                    return Some(Path::Ty(self.ty(&te)));
                }
                Some(match self.p.lookup(self.sc.module, n)? {
                    Def::Mod(m) => Path::Mod(m),
                    Def::Adt(_) | Def::Alias(_) => Path::Ty(self.ty(&te)),
                    Def::Trait(t) => Path::Trait(t),
                    Def::Fn(f) => Path::Fn(f),
                    Def::Const(c) => Path::Const(c),
                    Def::Macro(_) => {
                        self.err("E0204", e.span, format!("'{n}' bir makro; `{n}!(...)` ile çağırın"));
                        return None;
                    }
                })
            }
            ExprK::Type(t) => Some(Path::Ty(self.ty(t))),
            ExprK::Field(b, f) => {
                let owner: Option<Name> = match &b.kind {
                    ExprK::Name(n) if self.find_local(n).is_none() => Some(n.clone()),
                    ExprK::Type(TypeExpr { kind: ast::TyK::SelfTy, .. }) => Some("Self".into()),
                    _ => None,
                };
                if let Some(a) = owner.and_then(|o| self.sc.assoc.iter().find(|a| a.owner == o && a.name == f.name)) {
                    return Some(Path::Ty(a.ty.clone()));
                }
                if !matches!(b.kind, ExprK::Name(_) | ExprK::Field(..)) {
                    return None;
                }
                let Some(Path::Mod(m)) = self.path_quiet(b) else { return None };
                let (d, vis) = *self.p.modules[m].scope.get(&f.name)?;
                if !vis {
                    self.err("E0103", f.span, format!("'{}' özel; dışarıdan erişmek için 'pub' olmalı", f.name));
                }
                Some(match d {
                    Def::Mod(m) => Path::Mod(m),
                    Def::Adt(i) => {
                        let n = self.p.adts[i].generics.names.len();
                        Path::Ty(Ty::Adt(i, self.inf.fresh_n(n)))
                    }
                    Def::Alias(i) => {
                        let a = self.inf.fresh_n(self.p.aliases[i].names.len());
                        Path::Ty(self.p.alias(i, &a))
                    }
                    Def::Trait(t) => Path::Trait(t),
                    Def::Fn(f) => Path::Fn(f),
                    Def::Const(c) => Path::Const(c),
                    Def::Macro(_) => return None,
                })
            }
            _ => None,
        }
    }
    fn path_quiet(&mut self, e: &ast::Expr) -> Option<Path> {
        if let ExprK::Name(n) = &e.kind {
            if self.find_local(n).is_some() {
                return None;
            }
            return match self.p.lookup(self.sc.module, n) {
                Some(Def::Mod(m)) => Some(Path::Mod(m)),
                _ => None,
            };
        }
        self.path(e)
    }

    /// Değer konumunda `taban.isim` (çağrı değil).
    fn path_member(&mut self, p: Path, f: &ast::Ident, s: Span) -> Expr {
        match p {
            Path::Mod(m) => match self.p.modules[m].scope.get(&f.name).copied() {
                Some((d, vis)) => {
                    if !vis {
                        self.err("E0103", f.span, format!("'{}' özel; dışarıdan erişmek için 'pub' olmalı", f.name));
                    }
                    match d {
                        Def::Fn(x) => self.fn_value(x, s),
                        Def::Const(c) => self.constant(c, s),
                        _ => {
                            self.err("E0204", s, format!("'{}' bir değer değil", f.name));
                            self.bad(s)
                        }
                    }
                }
                None => {
                    self.err("E0101", f.span, format!("modülde '{}' adlı bir tanım yok", f.name));
                    self.bad(s)
                }
            },
            Path::Ty(t) => {
                if let Ty::Adt(i, _) = &t {
                    if let Some(v) = self.variant(*i, &f.name) {
                        let n = self.p.adts[*i].variants[v].fields.len();
                        if n > 0 {
                            self.err("E0204", s, format!("'{}' varyantı {n} değer bekliyor", f.name));
                        }
                        return ex(EK::Adt(v, vec![], None), t, s);
                    }
                }
                match self.static_fn(&t, f) {
                    Some((id, sub)) => ex(EK::Zst, Ty::FnDef(id, sub), s),
                    None => self.bad(s),
                }
            }
            Path::Const(c) => {
                let h = self.constant(c, s);
                self.field(h, f, s)
            }
            _ => {
                self.err("E0204", s, format!("'{}' burada kullanılamaz", f.name));
                self.bad(s)
            }
        }
    }

    fn variant(&self, i: AdtId, n: &Name) -> Option<usize> {
        let a = &self.p.adts[i];
        if !a.is_enum {
            return None;
        }
        a.variants.iter().position(|v| v.name == *n)
    }

    /// `Tip.fonksiyon` araması.
    fn static_fn(&mut self, t: &Ty, f: &ast::Ident) -> Option<(FnId, Vec<Ty>)> {
        for (im, id) in self.p.inherent.get(&f.name).cloned().unwrap_or_default() {
            let n = self.p.impls[im].generics.names.len();
            let s = self.inf.fresh_n(n);
            let st = self.p.impls[im].self_ty.subst(&s);
            if self.inf.try_unify(&st, t) {
                self.check_vis(id, f.span);
                let sub = self.instantiate(id, s, f.span);
                return Some((id, sub));
            }
        }
        for (tr, id) in self.p.trait_methods.get(&f.name).cloned().unwrap_or_default() {
            if self.inf.implements(self.p, t, tr) {
                let sub = self.instantiate(id, vec![t.clone()], f.span);
                return Some((id, sub));
            }
        }
        if *t != Ty::Error {
            let m = format!("'{}' tipinde '{}' adlı bir fonksiyon ya da varyant yok", self.show(t), f.name);
            self.err("E0213", f.span, m);
        }
        None
    }

    fn check_vis(&mut self, id: FnId, s: Span) {
        let f = &self.p.fns[id];
        if !f.is_pub && f.module != self.sc.module {
            let m = format!("'{}' özel; dışarıdan erişmek için 'pub' olmalı", f.name);
            self.err("E0103", s, m);
        }
    }

    /// Generic'leri taze değişkenlerle doldurur ve sınırlarını yükümlülük yapar.
    fn instantiate(&mut self, id: FnId, mut pre: Vec<Ty>, s: Span) -> Vec<Ty> {
        let n = self.p.fns[id].generics.names.len();
        while pre.len() < n {
            let f = self.inf.fresh();
            pre.push(f);
        }
        let bs: Vec<_> = self.p.fns[id].generics.bounds.iter().map(|(t, b)| (t.subst(&pre), subst_bound(b, &pre))).collect();
        for (ty, bound) in bs {
            self.inf.obls.push(Obligation { ty, bound, span: s });
        }
        let def = self.p.fns[id].span;
        self.hover(
            s,
            |c| {
                let d = &c.p.fns[id].decl.doc;
                format!("{}{}{}", c.p.show_sig(id), if d.is_empty() { "" } else { "\n\n" }, d)
            },
            Some(def),
        );
        pre
    }

    // ------------------------------------------------------------ çağrılar

    fn call(&mut self, f: &ast::Expr, args: &[ast::Expr], want: Option<&Ty>, s: Span) -> Expr {
        let hargs: Vec<Arg> = args.iter().map(Arg::Ast).collect();
        if let ExprK::Name(n) = &f.kind {
            if self.find_local(n).is_none() {
                if let Some((adt, v, i)) = match &**n {
                    "Some" => Some(("Option", 1, 0)),
                    "Ok" => Some(("Result", 0, 0)),
                    "Err" => Some(("Result", 1, 1)),
                    _ => None,
                } {
                    let k = if adt == "Option" { 1 } else { 2 };
                    let targs = match want.and_then(|w| self.is_lang_adt(w, adt)) {
                        Some(a) => a,
                        None => self.inf.fresh_n(k),
                    };
                    if args.len() != 1 {
                        self.err("E0214", s, format!("'{n}' tek bir değer bekler"));
                        return self.bad(s);
                    }
                    let a = self.expect(&args[0], &targs[i].clone());
                    return ex(EK::Adt(v, vec![(0, a)], None), self.p.adt(adt, targs), s);
                }
            }
        }
        // Tip.f(...), modül.f(...), Trait.f(...)
        if let ExprK::Field(b, name) = &f.kind {
            match self.path(b) {
                Some(Path::Ty(t)) => {
                    if let Ty::Adt(i, targs) = &t {
                        if let Some(v) = self.variant(*i, &name.name) {
                            return self.variant_call(*i, v, targs, args, want, s);
                        }
                    }
                    let Some((id, sub)) = self.static_fn(&t, name) else {
                        for a in args {
                            self.expr(a, None);
                        }
                        return self.bad(s);
                    };
                    return self.call_fn(id, sub, hargs, want, s);
                }
                Some(Path::Trait(tr)) => {
                    let m = self.p.traits[tr].methods.iter().copied().find(|m| self.p.fns[*m].name == name.name);
                    let Some(id) = m else {
                        let m = format!("'{}' trait'inde '{}' metodu yok", self.p.traits[tr].name, name.name);
                        self.err("E0213", name.span, m);
                        return self.bad(s);
                    };
                    let sub = self.instantiate(id, vec![], name.span);
                    return self.call_fn(id, sub, hargs, want, s);
                }
                Some(Path::Mod(_)) => {}
                Some(Path::Fn(_)) => {}
                Some(Path::Const(c)) => {
                    let h = self.constant(c, b.span);
                    return self.method(h, name, args, want, s);
                }
                None => {
                    let h = self.expr(b, None);
                    return self.method(h, name, args, want, s);
                }
            }
        }
        let to = self.path(f);
        // `Kisi("Ada", 36)`: alanlar sırayla.
        if let Some(Path::Ty(t)) = &to {
            if let Ty::Adt(i, _) = t {
                let a = &self.p.adts[*i];
                if !a.is_enum && !a.variants.is_empty() {
                    let names: Vec<Name> = a.variants[0].fields.iter().map(|f| f.name.clone()).collect();
                    if names.len() != args.len() {
                        let m = format!("'{}' {} alan bekliyor, {} verildi", a.name, names.len(), args.len());
                        self.p.err(Diag::error("E0214", s, m).help(format!("alanlar: {}", names.join(", "))));
                        return self.bad(s);
                    }
                    let fs: Vec<_> = names.into_iter().zip(args).map(|(name, a)| (ast::Ident { name, span: a.span }, a.clone())).collect();
                    return self.struct_of(t.clone(), &fs, None, want, s);
                }
            }
        }
        if let Some(Path::Fn(id)) = to {
            // `print(a, b)`: değerler boşlukla ayrılır.
            let printer = ["print", "eprint"].iter().any(|n| self.p.lang.fns.get(n) == Some(&id));
            if printer && args.len() != 1 {
                let mut v = vec![];
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        v.push(ast::InterpPart::Lit(" ".into()));
                    }
                    v.push(ast::InterpPart::Expr(a.clone(), String::new()));
                }
                let kind = if v.is_empty() { ExprK::Str("".into()) } else { ExprK::Interp(v) };
                return self.call(f, &[ast::Expr { kind, span: s }], want, s);
            }
            let sp = if let ExprK::Field(_, n) = &f.kind { n.span } else { f.span };
            let sub = self.instantiate(id, vec![], sp);
            return self.call_fn(id, sub, hargs, want, s);
        }
        // Kapanış değeri çağrısı. `|x| ...` hemen çağrılabilir.
        let h = self.expr(f, None);
        self.call_value(h, args, s)
    }

    fn variant_call(&mut self, i: AdtId, v: usize, targs: &[Ty], args: &[ast::Expr], want: Option<&Ty>, s: Span) -> Expr {
        let t = Ty::Adt(i, targs.to_vec());
        if let Some(w) = want {
            self.inf.try_unify(&t, w);
        }
        let ftys: Vec<Ty> = self.p.adts[i].variants[v].fields.iter().map(|f| f.ty.subst(targs)).collect();
        if ftys.len() != args.len() {
            let m = format!("'{}' varyantı {} değer bekliyor, {} verildi", self.p.adts[i].variants[v].name, ftys.len(), args.len());
            self.err("E0214", s, m);
            return self.bad(s);
        }
        let fs = args.iter().zip(&ftys).enumerate().map(|(k, (a, t))| (k, self.expect(a, t))).collect();
        ex(EK::Adt(v, fs, None), t, s)
    }

    /// Hata üretmeden `a.b` yolunun gösterdiği tanım.
    fn def_quiet(&self, e: &ast::Expr) -> Option<Def> {
        match &e.kind {
            ExprK::Name(n) if self.find_local(n).is_none() => self.p.lookup(self.sc.module, n),
            ExprK::Field(b, f) => match self.def_quiet(b)? {
                Def::Mod(m) => self.p.modules[m].scope.get(&f.name).map(|d| d.0),
                _ => None,
            },
            _ => None,
        }
    }

    /// Değer alan yapıcı adı (`Some`, `Sekil.Daire`, `Nokta`) ise onu çağıran kapanış.
    fn ctor_fn(&self, e: &ast::Expr) -> Option<ast::Expr> {
        let adt = |e: &ast::Expr| self.def_quiet(e).and_then(|d| self.p.adt_of(d));
        let k = match &e.kind {
            ExprK::Name(n) if ["Some", "Ok", "Err"].contains(&&**n) => self.find_local(n).is_none() as usize,
            ExprK::Name(_) | ExprK::Field(..) => match adt(e) {
                Some(i) if !self.p.adts[i].is_enum => self.p.adts[i].variants.first()?.fields.len(),
                Some(_) => 0,
                None => {
                    let ExprK::Field(b, f) = &e.kind else { return None };
                    let i = adt(b)?;
                    self.p.adts[i].variants[self.variant(i, &f.name)?].fields.len()
                }
            },
            _ => 0,
        };
        if k == 0 {
            return None;
        }
        let names: Vec<Name> = (0..k).map(|i| format!("#{i}").into()).collect();
        let params = names.iter().map(|n| (ast::Pat { kind: PatK::Bind(n.clone(), false), span: e.span }, None)).collect();
        let args = names.iter().map(|n| ast::Expr { kind: ExprK::Name(n.clone()), span: e.span }).collect();
        let body = ast::Expr { kind: ExprK::Call(Box::new(e.clone()), args), span: e.span };
        Some(ast::Expr { kind: ExprK::Closure { mv: false, params, ret: None, body: Box::new(body) }, span: e.span })
    }

    fn call_fn(&mut self, id: FnId, sub: Vec<Ty>, args: Vec<Arg>, want: Option<&Ty>, s: Span) -> Expr {
        let f = &self.p.fns[id];
        let ptys: Vec<Ty> = f.params.iter().map(|p| p.1.subst(&sub)).collect();
        let ret = f.ret.subst(&sub);
        let (uns, name) = (f.is_unsafe, f.name.clone());
        if uns {
            self.need_unsafe(s, &format!("'{name}' çağrısı"));
        }
        if ptys.len() != args.len() {
            let off = matches!(args.first(), Some(Arg::Hir(_))) as usize;
            let def = self.p.fns[id].span;
            self.p.err(
                Diag::error("E0214", s, format!("'{name}' {} argüman bekliyor, {} verildi", ptys.len() - off, args.len() - off))
                    .label(def, "burada tanımlı"),
            );
            for a in args {
                if let Arg::Ast(a) = a {
                    self.expr(a, None);
                }
            }
            return self.bad(s);
        }
        if let Some(w) = want {
            // Alıcının belirlediği eleman tipi, beklenen tipten önce gelir: `List[&T]` -> `List[T]`.
            if matches!(args.first(), Some(Arg::Hir(_))) {
                self.solve();
            }
            if !matches!(self.inf.sh(&ret), Ty::Infer(_)) && !matches!(self.inf.sh(w), Ty::Infer(_)) {
                self.inf.try_unify(&ret, w);
            }
        }
        self.solve();
        let n = args.len();
        let mut out: Vec<Option<Expr>> = (0..n).map(|_| None).collect();
        // `map(Some)`: fonksiyon beklenen yerde yapıcı adı.
        let ctors: Vec<Option<ast::Expr>> = args
            .iter()
            .zip(&ptys)
            .map(|(a, t)| {
                let Arg::Ast(a) = a else { return None };
                let t = self.inf.sh(t);
                let f = self.inf.obls.iter().any(|o| matches!(o.bound, Bound::Fn { .. }) && self.inf.sh(&o.ty) == t);
                if f { self.ctor_fn(a) } else { None }
            })
            .collect();
        let args: Vec<Arg> = args.into_iter().zip(&ctors).map(|(a, c)| c.as_ref().map_or(a, Arg::Ast)).collect();
        // `|x| ..` ve `&mut |x| ..`: parametre tipleri sınırdan gelir, bu yüzden en sona kalırlar.
        let is_closure = |a: &Arg| match a {
            Arg::Ast(ast::Expr { kind: ExprK::Ref(_, x), .. }) => matches!(x.kind, ExprK::Closure { .. }),
            Arg::Ast(a) => matches!(a.kind, ExprK::Closure { .. }),
            _ => false,
        };
        for pass in 0..2 {
            for (i, a) in args.iter().enumerate() {
                if is_closure(a) != (pass == 1) {
                    continue;
                }
                let h = match a {
                    Arg::Hir(h) => self.coerce(h.clone(), &ptys[i]),
                    Arg::Ast(a) => {
                        let (by, x, t) = match (&a.kind, self.inf.sh(&ptys[i])) {
                            (ExprK::Ref(m, x), Ty::Ref(n, t)) if *m || !n => (Some(*m), &**x, self.inf.sh(&t)),
                            (_, t) => (None, *a, t),
                        };
                        if let ExprK::Closure { mv, params, ret, body } = &x.kind {
                            let b = self.inf.obls.iter().find_map(|o| match &o.bound {
                                b @ Bound::Fn { .. } if self.inf.sh(&o.ty) == t => Some(b.clone()),
                                _ => None,
                            });
                            let scoped = self.inf.obls.iter().chain(&self.inf.late).any(|o| matches!(o.bound, Bound::SendRef) && self.inf.sh(&o.ty) == t);
                            let c = self.closure(*mv, params, ret.as_ref(), body, Some(&t), b, x.span);
                            if let Ty::Closure(id, _) = c.ty {
                                self.p.closures[id].scoped = scoped;
                            }
                            let c = match by {
                                Some(m) => {
                                    let ty = Ty::rf(m, c.ty.clone());
                                    ex(EK::Ref(m, Box::new(c)), ty, a.span)
                                }
                                None => c,
                            };
                            self.coerce(c, &ptys[i])
                        } else {
                            self.expect(a, &ptys[i])
                        }
                    }
                };
                out[i] = Some(h);
                if pass == 1 {
                    self.solve();
                }
            }
            self.solve();
        }
        ex(EK::Call(id, sub, out.into_iter().map(|x| x.unwrap()).collect()), ret, s)
    }

    fn call_value(&mut self, h: Expr, args: &[ast::Expr], s: Span) -> Expr {
        let mut h = self.strip(h);
        let t = self.inf.sh(&h.ty);
        let mut once = false;
        let sig = match &t {
            Ty::Param(..) => self.inf.env.iter().find_map(|(x, b)| match b {
                Bound::Fn { once: o, params, ret } if *x == t => {
                    once = *o;
                    Some((params.clone(), ret.clone()))
                }
                _ => None,
            }),
            t => self.p.callable_sig(t),
        };
        let Some((ps, r)) = sig else {
            if t != Ty::Error {
                let t = self.show(&t);
                self.err("E0215", h.span, format!("'{t}' tipi çağrılamaz"));
            }
            for a in args {
                self.expr(a, None);
            }
            return self.bad(s);
        };
        if ps.len() != args.len() {
            self.err("E0214", s, format!("{} argüman bekleniyordu, {} verildi", ps.len(), args.len()));
            return self.bad(s);
        }
        let args: Vec<Expr> = args.iter().zip(&ps).map(|(a, t)| self.expect(a, t)).collect();
        if let Ty::FnDef(id, sub) = &t {
            return ex(EK::Call(*id, sub.clone(), args), r, s);
        }
        // Çağrı, kapanışa tekil erişim ister; bağlamanın `var` olması gerekmez.
        if !once {
            if let EK::Deref(b) = &h.k {
                if let Ty::Ref(false, _) = self.inf.sh(&b.ty) {
                    let is_index = matches!(&b.k, EK::Call(..));
                    if is_index {
                        self.make_mut(&mut h);
                    } else {
                        self.p.err(
                            Diag::error("E0207", h.span, "kapanış paylaşımlı referans üzerinden çağrılamaz")
                                .help("çağrı kapanışın durumunu değiştirebilir; `~` ile alın"),
                        );
                    }
                }
            } else if !matches!(h.k, EK::Local(_)) && is_place(&h) && !self.reads_shared(&h) {
                // alan üzerinden çağrı: taban değiştirilebilir olmalı
            } else if is_place(&h) && !matches!(h.k, EK::Local(_)) {
                self.p.err(
                    Diag::error("E0207", h.span, "kapanış paylaşımlı referans üzerinden çağrılamaz")
                        .help("metodu `~self` ile tanımlayın"),
                );
            }
        }
        ex(EK::CallValue { f: Box::new(h), args, once }, r, s)
    }
    /// Yer, paylaşımlı bir referansın arkasından mı geçiyor?
    fn reads_shared(&self, e: &Expr) -> bool {
        match &e.k {
            EK::Field(b, _) | EK::ArrIndex(b, _) => self.reads_shared(b),
            EK::Deref(b) => matches!(self.inf.sh(&b.ty), Ty::Ref(false, _)) || (is_place(b) && self.reads_shared(b)),
            _ => false,
        }
    }

    /// `alıcı.metot(args)`: otomatik deref ve otomatik ödünç ile.
    fn method(&mut self, recv: Expr, name: &ast::Ident, args: &[ast::Expr], want: Option<&Ty>, s: Span) -> Expr {
        if self.inf.sh(&recv.ty) == Ty::Error {
            for a in args {
                self.expr(a, None);
            }
            return self.bad(s);
        }
        let orig = recv.clone();
        let mut cur = recv;
        loop {
            if let Ty::Infer(_) = self.inf.sh(&cur.ty) {
                let t = self.settle(&cur.ty);
                if self.inf.is_int_lit(&t) {
                    self.inf.unify(&t, &INT);
                } else if matches!(t, Ty::Infer(_)) {
                    self.err("E0205", cur.span, format!("'{}' çağrısı için tip henüz bilinmiyor; tip belirtin", name.name));
                    for a in args {
                        self.expr(a, None);
                    }
                    return self.bad(s);
                }
            }
            let t = self.inf.sh(&cur.ty);
            if let (Ty::Array(_, n), "len", true) = (&t, &*name.name, args.is_empty()) {
                return ex(EK::Int(*n as i128), INT, s);
            }
            // `&T` alıcısında T'nin `&self` metodu, `&T` için yazılmış metottan önce gelir.
            if let Ty::Ref(m, x) = &t {
                let x = self.inf.sh(x);
                let hit = !matches!(x, Ty::Infer(_))
                    && self.find_method(&x, &name.name).is_some_and(|(f, _)| match self.p.fns[f].self_kind {
                        Some(SelfKind::Ref) => true,
                        Some(SelfKind::Mut) => *m,
                        _ => false,
                    });
                if hit {
                    cur = self.deref(cur);
                    continue;
                }
            }
            if let Some((id, pre)) = self.find_method(&t, &name.name) {
                self.check_vis(id, name.span);
                let sub = self.instantiate(id, pre, name.span);
                let r = match self.p.fns[id].self_kind.unwrap() {
                    SelfKind::Value if is_place(&cur) && matches!(self.p.slice_of(&t), Some((true, _))) => match self.to_slice(cur, true) {
                        Some(r) => r,
                        None => return self.bad(s),
                    },
                    SelfKind::Value => {
                        if let EK::Deref(b) = &cur.k {
                            let ft = self.inf.full(&t);
                            if matches!(self.inf.sh(&b.ty), Ty::Ref(..)) && !self.p.is_copy(&ft, &self.inf.env) {
                                let m = format!("'{}' metodu sahiplik ister ama '{}' değeri ödünç alınmış", name.name, self.show(&t));
                                self.p.err(Diag::error("E0202", s, m).help("önce `.clone()` ile kopyalayın ya da ödünç alan bir metot kullanın"));
                                return self.bad(s);
                            }
                        }
                        cur
                    }
                    SelfKind::Ref => self.rf(false, cur),
                    SelfKind::Mut => {
                        self.make_mut(&mut cur);
                        self.rf(true, cur)
                    }
                };
                let mut v = vec![Arg::Hir(r)];
                v.extend(args.iter().map(Arg::Ast));
                let e = self.call_fn(id, sub, v, want, s);
                return if &*name.name == "push" && args.len() == 1 { self.push_direct(e) } else { e };
            }
            let next = self.slice_step(&cur, &name.name);
            if let Some(n) = next {
                cur = n;
                continue;
            }
            match self.auto_step(cur) {
                Some(n) => cur = n,
                None => break,
            }
        }
        // Alan kapanış tutuyor olabilir.
        if self.has_field(&orig, &name.name) {
            let h = self.field(orig, name, s);
            return self.call_value(h, args, s);
        }
        let t = self.show(&self.strip(orig.clone()).ty);
        let mut d = Diag::error("E0213", name.span, format!("'{t}' tipinde '{}' metodu yok", name.name));
        let base = self.inf.sh(&self.strip(orig).ty);
        let mut cands: Vec<Name> = vec![];
        for (n, v) in &self.p.inherent {
            if v.iter().any(|(im, _)| same_head(&self.p.impls[*im].self_ty, &base)) {
                cands.push(n.clone());
            }
        }
        let alt: Option<Name> = cands.iter().find(|x| &*name.name == "copied" && &***x == "cloned").cloned();
        if let Some(x) = alt.or_else(|| closest(&name.name, cands)) {
            d = d.help(format!("bunu mu demek istediniz: '{x}'?"));
        }
        self.p.err(d);
        for a in args {
            self.expr(a, None);
        }
        self.bad(s)
    }

    /// Dönüş: metot ve kapsayıcı generic'lerin değerleri.
    fn find_method(&mut self, t: &Ty, n: &Name) -> Option<(FnId, Vec<Ty>)> {
        for (im, id) in self.p.inherent.get(n).cloned().unwrap_or_default() {
            if self.p.fns[id].self_kind.is_none() {
                continue;
            }
            let k = self.p.impls[im].generics.names.len();
            let s = self.inf.fresh_n(k);
            let st = self.p.impls[im].self_ty.subst(&s);
            if self.inf.try_unify(&st, t) {
                return Some((id, s));
            }
        }
        for (tr, id) in self.p.trait_methods.get(n).cloned().unwrap_or_default() {
            if self.p.fns[id].self_kind.is_some() && self.inf.implements(self.p, t, tr) {
                return Some((id, vec![t.clone()]));
            }
        }
        None
    }

    fn has_field(&mut self, e: &Expr, n: &Name) -> bool {
        let mut cur = e.clone();
        loop {
            if let Ty::Adt(i, _) = self.inf.sh(&cur.ty) {
                let a = &self.p.adts[i];
                if !a.is_enum && a.variants.first().is_some_and(|v| v.fields.iter().any(|f| f.name == *n)) {
                    return true;
                }
            }
            match self.auto_step(cur) {
                Some(x) => cur = x,
                None => return false,
            }
        }
    }

    fn field(&mut self, h: Expr, f: &ast::Ident, s: Span) -> Expr {
        let mut cur = h;
        let orig = cur.ty.clone();
        loop {
            match self.inf.sh(&cur.ty) {
                Ty::Error => return self.bad(s),
                Ty::Infer(_) => {
                    if let Ty::Infer(_) = self.settle(&cur.ty) {
                        self.err("E0205", cur.span, "alan erişimi için tip henüz bilinmiyor; tip belirtin");
                        return self.bad(s);
                    }
                    continue;
                }
                Ty::Tuple(v) => {
                    if let Some(t) = f.name.parse::<usize>().ok().and_then(|i| v.get(i)) {
                        return ex(EK::Field(Box::new(cur), f.name.parse().unwrap()), t.clone(), s);
                    }
                }
                Ty::Adt(i, args) if !self.p.adts[i].is_enum && !self.p.adts[i].variants.is_empty() => {
                    let a = &self.p.adts[i];
                    if let Some(k) = a.variants[0].fields.iter().position(|x| x.name == f.name) {
                        let fi = &a.variants[0].fields[k];
                        let t = fi.ty.subst(&args);
                        if !fi.is_pub && a.module != self.sc.module {
                            // Özel alan: Deref arkasında aynı adlı erişilebilir alan olabilir.
                            let m = format!("'{}' alanı özel", f.name);
                            if let Some(n) = self.user_deref(cur) {
                                cur = n;
                                continue;
                            }
                            self.err("E0103", f.span, m);
                            return self.bad(s);
                        }
                        let tt = t.clone();
                        self.hover(f.span, |c| format!("{}: {}", f.name, c.show(&tt)), None);
                        return ex(EK::Field(Box::new(cur), k), t, s);
                    }
                }
                _ => {}
            }
            match self.auto_step(cur) {
                Some(n) => cur = n,
                None => break,
            }
        }
        let t = self.show(&orig);
        let mut d = Diag::error("E0216", f.span, format!("'{t}' tipinde '{}' alanı yok", f.name));
        if self.p.inherent.contains_key(&f.name) {
            d = d.help(format!("metot çağrısı için parantez ekleyin: `.{}()`", f.name));
        }
        self.p.err(d);
        self.bad(s)
    }

    fn index(&mut self, b: &ast::Expr, i: &ast::Expr, s: Span) -> Expr {
        let h = self.expr(b, None);
        self.index_of(h, i, s)
    }
    fn index_of(&mut self, mut cur: Expr, i: &ast::Expr, s: Span) -> Expr {
        let orig = cur.ty.clone();
        if self.inf.sh(&orig) == Ty::Error {
            return self.bad(s);
        }
        let tr = self.p.lang.traits["Index"];
        loop {
            let t = self.inf.sh(&cur.ty);
            if let Ty::Array(x, _) = t {
                let i = self.expect(i, &INT);
                return ex(EK::ArrIndex(Box::new(cur), Box::new(i)), *x, s);
            }
            if let Some(x) = self.p.slice_of(&t).map(|x| x.1.clone()) {
                let Some(sl) = self.to_slice(cur, false) else { return self.bad(s) };
                let i = self.expect(i, &INT);
                let c = ex(EK::Call(self.lang_fn("slice_at"), vec![x.clone()], vec![sl, i]), Ty::rf(false, x), s);
                return self.deref(c);
            }
            if self.inf.implements(self.p, &t, tr) {
                let id = self.trait_fn("Index", 0);
                let sub = self.instantiate(id, vec![t], s);
                let r = self.rf(false, cur);
                let c = self.call_fn(id, sub, vec![Arg::Hir(r), Arg::Ast(i)], None, s);
                if c.ty == Ty::Error {
                    return c;
                }
                return self.deref(c);
            }
            match self.auto_step(cur) {
                Some(n) => cur = n,
                None => break,
            }
        }
        let t = self.show(&orig);
        self.err("E0217", s, format!("'{t}' tipi indekslenemez"));
        self.bad(s)
    }

    fn macro_call(&mut self, n: &ast::Ident, args: &[Vec<crate::lexer::Token>], want: Option<&Ty>, s: Span) -> Expr {
        let Some(Def::Macro(m)) = self.p.lookup(self.sc.module, &n.name) else {
            self.err("E0101", n.span, format!("'{}!' adlı bir makro yok", n.name));
            return self.bad(s);
        };
        if self.macro_depth > 64 {
            self.err("E0003", s, "makro açılımı çok derin (sonsuz özyineleme?)");
            return self.bad(s);
        }
        self.macro_n += 1;
        let (_, d) = self.p.macros[m].clone();
        match crate::parser::expand_macro(&d, args, self.macro_n, s) {
            Ok(e) => {
                self.macro_depth += 1;
                let r = self.expr(&e, want);
                self.macro_depth -= 1;
                r
            }
            Err(v) => {
                self.p.diags.extend(v);
                self.bad(s)
            }
        }
    }

    // ------------------------------------------------------------ operatörler

    fn unary(&mut self, op: UnOp, x: &ast::Expr, w: Option<&Ty>, s: Span) -> Expr {
        let h = self.expr(x, w);
        let h = self.strip(h);
        let t = self.inf.sh(&h.ty);
        let ok = match op {
            UnOp::Neg => matches!(t, Ty::Int(k) if k.signed()) || matches!(t, Ty::Float(_)) || self.inf.is_int_lit(&t),
            UnOp::Not => t == Ty::Bool,
            UnOp::BitNot => matches!(t, Ty::Int(_)) || self.inf.is_int_lit(&t),
        };
        if t == Ty::Error || t == Ty::Never {
            return self.bad(s);
        }
        if !ok {
            if op == UnOp::Neg && self.inf.implements(self.p, &t, self.p.lang.traits["Neg"]) {
                let id = self.trait_fn("Neg", 0);
                let r = self.rf(false, h);
                return ex(EK::Call(id, vec![t.clone()], vec![r]), t, s);
            }
            let ts = self.show(&t);
            let o = match op {
                UnOp::Neg => "-",
                UnOp::Not => "not",
                UnOp::BitNot => "~",
            };
            self.err("E0218", s, format!("'{o}' operatörü '{ts}' tipine uygulanamaz"));
            return self.bad(s);
        }
        ex(EK::Unary(op, Box::new(h)), t, s)
    }

    fn binary(&mut self, op: BinOp, a: &ast::Expr, b: &ast::Expr, w: Option<&Ty>, s: Span) -> Expr {
        if matches!(op, BinOp::And | BinOp::Or) {
            let a = self.expect(a, &Ty::Bool);
            let b = self.expect(b, &Ty::Bool);
            return ex(EK::Binary(op, Box::new(a), Box::new(b)), Ty::Bool, s);
        }
        let hint = w.filter(|t| !op.is_cmp() && matches!(t, Ty::Int(_) | Ty::Float(_)));
        let l = self.expr(a, hint);
        let l = self.strip(l);
        let lt = self.inf.sh(&l.ty);
        let shift = matches!(op, BinOp::Shl | BinOp::Shr);
        let hint = if shift || (matches!(lt, Ty::Infer(_)) && !self.inf.is_int_lit(&lt)) { None } else { Some(&lt) };
        let r = self.expr(b, hint);
        let r = self.strip(r);
        self.bin_h(op, l, r, s)
    }

    fn bin_h(&mut self, op: BinOp, mut l: Expr, mut r: Expr, s: Span) -> Expr {
        // Metin görünümü, metinle karşılaştırılırken ya da eklenirken metin gibi davranır.
        let view = |c: &Self, e: &Expr| c.is_lang_adt(&c.inf.sh(&e.ty), "StringView").is_some();
        let (lv, rv) = (view(self, &l), view(self, &r));
        if (lv || rv) && (lv != rv || op == BinOp::Add) {
            for (e, v) in [(&mut l, lv), (&mut r, rv)] {
                if v {
                    if let Some(d) = self.user_deref(e.clone()) {
                        *e = self.strip(d);
                    }
                }
            }
        }
        let (mut lt, mut rt) = (self.inf.sh(&l.ty), self.inf.sh(&r.ty));
        if matches!(lt, Ty::Infer(_)) || matches!(rt, Ty::Infer(_)) {
            self.solve();
            lt = self.inf.sh(&lt);
            rt = self.inf.sh(&rt);
        }
        if [&lt, &rt].iter().any(|t| matches!(t, Ty::Error | Ty::Never)) {
            return self.bad(s);
        }
        let shift = matches!(op, BinOp::Shl | BinOp::Shr);
        // `Float / Int`: tamsayı kendiliğinden Float olur.
        if op.is_cmp() || matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem) {
            let (lo, ro) = (rt.clone(), lt.clone());
            for (e, t, o) in [(&mut l, &mut lt, lo), (&mut r, &mut rt, ro)] {
                if *t == INT && matches!(o, Ty::Float(_)) {
                    let sp = e.span;
                    *e = ex(EK::Cast(Box::new(e.clone())), o.clone(), sp);
                    *t = o;
                }
            }
        }
        let num = |c: &Self, t: &Ty| matches!(t, Ty::Int(_) | Ty::Float(_)) || c.inf.is_int_lit(t);
        if shift && num(self, &lt) && num(self, &rt) {
            self.inf.try_unify(&lt, &INT);
            self.inf.try_unify(&rt, &INT);
        } else if !self.inf.try_unify(&lt, &rt) {
            if let Some(e) = self.mixed(op, &l, &r, &lt, &rt, s) {
                return e;
            }
            let (x, y) = (self.show(&lt), self.show(&rt));
            let mut d = Diag::error("E0201", s, format!("'{}' operatörünün iki yanı farklı tipte: '{x}' ve '{y}'", op.text()));
            if num(self, &lt) && num(self, &rt) {
                d = d.help(format!("birini dönüştürün: `değer as {x}`"));
            } else if x == "String" && op == BinOp::Add {
                d = d.help("metin içine değer gömmek için: \"... {değer}\"");
            } else if let (Some(tr), true) = (op_trait(op), [&lt, &rt].iter().any(|t| matches!(t, Ty::Adt(..)))) {
                d = d.help(format!("bu ikili için `{x}: {tr}[{y}]` uygulayın"));
            }
            self.p.err(d);
            return self.bad(s);
        }
        let t = self.inf.sh(&lt);
        let is_int = matches!(t, Ty::Int(_)) || self.inf.is_int_lit(&t);
        let is_num = is_int || matches!(t, Ty::Float(_));
        use BinOp::*;
        let prim = match op {
            Add | Sub | Mul | Div | Rem => is_num,
            BitAnd | BitOr | BitXor => is_int || t == Ty::Bool,
            Shl | Shr => is_int,
            Eq | Ne => is_num || matches!(t, Ty::Bool | Ty::Char | Ty::Ptr(_)),
            Lt | Le | Gt | Ge => is_num || t == Ty::Char,
            And | Or => true,
        };
        if prim {
            return ex(EK::Binary(op, Box::new(l), Box::new(r)), if op.is_cmp() { Ty::Bool } else { t }, s);
        }
        if let Ty::Infer(_) = t {
            self.err("E0205", s, format!("'{}' için işlenen tipleri bilinmiyor; tip belirtin", op.text()));
            return self.bad(s);
        }
        let tr = match op {
            Eq | Ne => "Eq",
            Lt | Le | Gt | Ge => "Ord",
            _ => op_trait(op).unwrap_or(""),
        };
        let arith = op_trait(op).is_some();
        let own: &[Ty] = if arith { std::slice::from_ref(&t) } else { &[] };
        let ok = !tr.is_empty() && self.inf.implements_with(self.p, &t, self.p.lang.traits[tr], own);
        if !ok {
            let ts = self.show(&t);
            let mut d = Diag::error("E0218", s, format!("'{}' operatörü '{ts}' tipine uygulanamaz", op.text()));
            if !tr.is_empty() {
                d = d.help(format!("tip için `{tr}` trait'ini uygulayın"));
            }
            self.p.err(d);
            return self.bad(s);
        }
        if arith {
            return self.op_call(tr, l, r, &t, &t, s);
        }
        let id = self.trait_fn(tr, 0);
        let bound = Bound::Trait(self.p.lang.traits[tr], vec![]);
        self.inf.obls.push(Obligation { ty: t.clone(), bound, span: s });
        let args = vec![self.rf(false, l), self.rf(false, r)];
        let rty = match tr {
            "Eq" => Ty::Bool,
            _ => INT,
        };
        let c = ex(EK::Call(id, vec![t], args), rty, s);
        match tr {
            "Eq" if op == Ne => ex(EK::Unary(UnOp::Not, Box::new(c)), Ty::Bool, s),
            "Ord" => ex(EK::Binary(op, Box::new(c), Box::new(ex(EK::Int(0), INT, s))), Ty::Bool, s),
            _ => c,
        }
    }

    /// İki yanı farklı tipte aritmetik: `Vek * Float`, `2 * Vek`.
    fn mixed(&mut self, op: BinOp, l: &Expr, r: &Expr, lt: &Ty, rt: &Ty, s: Span) -> Option<Expr> {
        let tr = op_trait(op)?;
        let id = self.p.lang.traits[tr];
        // Sayı sabiti önce Int, olmazsa Float sayılır.
        let alts = |c: &Self, t: &Ty| if c.inf.is_int_lit(t) { vec![INT, FLOAT] } else { vec![t.clone()] };
        for a in alts(self, lt) {
            for b in alts(self, rt) {
                if self.inf.implements_with(self.p, &a, id, &[b.clone()]) {
                    self.inf.unify(lt, &a);
                    self.inf.unify(rt, &b);
                    return Some(self.op_call(tr, l.clone(), r.clone(), &a, &b, s));
                }
            }
        }
        // Int değişken, Float bekleyen uygulamada kendiliğinden dönüşür.
        let cast = |e: &Expr| ex(EK::Cast(Box::new(e.clone())), FLOAT, e.span);
        if *rt == INT && self.inf.implements_with(self.p, lt, id, &[FLOAT]) {
            return Some(self.op_call(tr, l.clone(), cast(r), lt, &FLOAT, s));
        }
        if *lt == INT && self.inf.implements_with(self.p, &FLOAT, id, &[rt.clone()]) {
            return Some(self.op_call(tr, cast(l), r.clone(), &FLOAT, rt, s));
        }
        if self.inf.implements_with(self.p, lt, id, &[rt.clone()]) {
            return Some(self.op_call(tr, l.clone(), r.clone(), lt, rt, s));
        }
        None
    }

    /// `a: Add[b]` uygulamasının çağrısı; sonucun tipi uygulamanın `Out`u.
    fn op_call(&mut self, tr: &str, l: Expr, r: Expr, a: &Ty, b: &Ty, s: Span) -> Expr {
        let id = self.trait_fn(tr, 0);
        let out = self.inf.fresh();
        let bound = Bound::Trait(self.p.lang.traits[tr], vec![b.clone(), out.clone()]);
        self.inf.obls.push(Obligation { ty: a.clone(), bound, span: s });
        let args = vec![self.rf(false, l), self.rf(false, r)];
        self.solve();
        let t = self.inf.sh(&out);
        ex(EK::Call(id, vec![a.clone(), b.clone(), out], args), t, s)
    }

    fn assign(&mut self, op: Option<BinOp>, a: &ast::Expr, b: &ast::Expr, s: Span) -> Expr {
        let u = Ty::unit();
        if let (ExprK::Name(n), None) = (&a.kind, op) {
            if &**n == "_" {
                let h = self.expr(b, None);
                return ex(EK::Block(vec![Stmt::Expr(h)], None), u, s);
            }
        }
        let mut l = match &a.kind {
            ExprK::Index(m, k) if op.is_none() && !matches!(k.kind, ExprK::Range(..)) => {
                let h = self.expr(m, None);
                let mut t = self.inf.sh(&h.ty);
                while let Ty::Ref(_, x) = &t {
                    t = self.inf.sh(x);
                }
                // `m[k] = v`: anahtar yoksa eklenir.
                if let Some(kv) = self.is_lang_adt(&t, "Map") {
                    // Tipi henüz bilinmeyen haritaya ödünç değer yazılırsa harita sahipli tip tutar.
                    if kv.iter().any(|x| matches!(self.inf.sh(x), Ty::Infer(_))) {
                        let mut m = h;
                        while matches!(self.inf.sh(&m.ty), Ty::Ref(..)) {
                            m = self.deref(m);
                        }
                        let mut args = vec![];
                        for (x, a) in kv.iter().zip([&**k, b]) {
                            let v = self.expr(a, Some(x));
                            let mut vt = self.settle(&v.ty);
                            while let Ty::Ref(false, y) = &vt {
                                vt = self.inf.sh(y);
                            }
                            let vt = self.inf.full(&vt);
                            if self.p.cloneable(&vt, &self.inf.env, &[]) {
                                self.inf.try_unify(x, &vt);
                            }
                            args.push(Arg::Hir(v));
                        }
                        let (id, pre) = self.find_method(&t, &"insert".into()).unwrap();
                        let sub = self.instantiate(id, pre, a.span);
                        self.make_mut(&mut m);
                        args.insert(0, Arg::Hir(self.rf(true, m)));
                        let h = self.call_fn(id, sub, args, None, s);
                        return ex(EK::Block(vec![Stmt::Expr(h)], None), u, s);
                    }
                    let n = ast::Ident { name: "insert".into(), span: a.span };
                    let h = self.method(h, &n, &[(**k).clone(), b.clone()], None, s);
                    return ex(EK::Block(vec![Stmt::Expr(h)], None), u, s);
                }
                self.index_of(h, k, a.span)
            }
            _ => self.expr(a, None),
        };
        if self.inf.sh(&l.ty) == Ty::Error {
            self.expr(b, None);
            return self.bad(s);
        }
        if !is_place(&l) {
            self.err("E0219", a.span, "bu ifadeye atama yapılamaz");
            return self.bad(s);
        }
        let Some(op) = op else {
            // `r = değer`: r bir &mut T ise ve değer T ise hedefin kendisi yazılır.
            let lt = self.inf.sh(&l.ty);
            let r = self.expr(b, Some(&lt));
            let rt = self.inf.sh(&r.ty);
            if let (Ty::Ref(true, inner), false) = (&lt, matches!(rt, Ty::Ref(..) | Ty::Infer(_))) {
                if self.inf.can_unify(inner, &rt) {
                    l = self.deref(l);
                }
            }
            let t = l.ty.clone();
            let r = self.coerce(r, &t);
            self.make_mut(&mut l);
            return ex(EK::Assign(Box::new(l), Box::new(r)), u, s);
        };
        l = self.strip(l);
        self.make_mut(&mut l);
        let lt = self.inf.sh(&l.ty);
        let r = self.expr(b, Some(&lt));
        let r = self.strip(r);
        if op == BinOp::Add && self.is_lang_adt(&lt, "String").is_some() {
            let r = self.coerce(r, &Ty::rf(false, lt));
            let l = self.rf(true, l);
            let e = ex(EK::Call(self.lang_fn("str_push"), vec![], vec![l, r]), u, s);
            return self.push_direct(e);
        }
        let v = self.bin_h(op, l.clone(), r.clone(), s);
        match v.k.clone() {
            EK::Error => v,
            EK::Binary(_, _, r) => {
                let vt = self.inf.sh(&v.ty);
                if lt == INT && vt != INT && !self.inf.is_int_lit(&vt) {
                    self.mismatch(s, &lt, &vt);
                    return self.bad(s);
                }
                ex(EK::AssignOp(op, Box::new(l), r), u, s)
            }
            _ => {
                if !self.inf.try_unify(&v.ty, &lt) {
                    self.mismatch(s, &lt, &v.ty);
                    return self.bad(s);
                }
                ex(EK::Assign(Box::new(l), Box::new(v)), u, s)
            }
        }
    }

    fn cast(&mut self, x: &ast::Expr, t: &TypeExpr, s: Span) -> Expr {
        let t = self.ty(t);
        let hint = if matches!(t, Ty::Int(_)) && matches!(x.kind, ExprK::Int(_)) { Some(&t) } else { None };
        let h = self.expr(x, hint);
        let h = self.strip(h);
        self.solve();
        let mut g = self.inf.sh(&h.ty);
        if self.inf.is_int_lit(&g) {
            self.inf.unify(&g, &INT);
            g = INT;
        }
        let ok = match (&g, &t) {
            (Ty::Error, _) | (_, Ty::Error) => return self.bad(s),
            (Ty::Int(_) | Ty::Float(_), Ty::Int(_) | Ty::Float(_)) => true,
            (Ty::Bool | Ty::Char, Ty::Int(_)) => true,
            (Ty::Int(IntK::U8), Ty::Char) => true,
            _ => false,
        };
        if !ok {
            let (a, b) = (self.show(&g), self.show(&t));
            let mut d = Diag::error("E0220", s, format!("'{a}' tipi '{b}' tipine dönüştürülemez"));
            if t == Ty::Char {
                d = d.help("tamsayıdan karakter için `Char.from(n)` kullanın (Option döner)");
            }
            self.p.err(d);
            return self.bad(s);
        }
        ex(EK::Cast(Box::new(h)), t, s)
    }

    // ------------------------------------------------------------ bileşik ifadeler

    fn interp(&mut self, parts: &[InterpPart], s: Span) -> Expr {
        let st = self.p.string();
        let l = self.temp(st.clone(), s);
        let new = ex(EK::Call(self.lang_fn("str_new"), vec![], vec![]), st.clone(), s);
        let bind = Pat { k: PK::Bind(l, BindMode::Value), ty: st.clone(), span: s };
        let mut out = vec![Stmt::Let(bind, new, None)];
        for p in parts {
            let target = self.rf(true, self.lref(l, s));
            let c = match p {
                InterpPart::Lit(x) => {
                    let lit = self.rf(false, ex(EK::Str(x.as_str().into()), st.clone(), s));
                    ex(EK::Call(self.lang_fn("str_push"), vec![], vec![target, lit]), Ty::unit(), s)
                }
                InterpPart::Expr(e, spec) => {
                    let h = self.expr(e, None);
                    let h = self.strip(h);
                    let sp = h.span;
                    let (name, extra) = match parse_spec(spec) {
                        Some(None) => ("show_to", vec![]),
                        Some(Some((fill, align, width, prec))) => {
                            ("show_spec", vec![(fill as i128, Ty::Char), (align, INT), (width, INT), (prec, INT)])
                        }
                        None => {
                            self.p.err(
                                Diag::error("E0221", sp, format!("geçersiz biçim: ':{spec}'"))
                                    .help("örnekler: {x:>8} sağa, {x:<8} sola, {x:^8} ortaya, {x:.2} ondalık, {x:0>4} dolgu"),
                            );
                            ("show_to", vec![])
                        }
                    };
                    let id = self.lang_fn(name);
                    let sub = self.instantiate(id, vec![h.ty.clone()], sp);
                    let mut args = vec![self.rf(false, h), target];
                    args.extend(extra.into_iter().map(|(n, t)| {
                        ex(if t == Ty::Char { EK::Char(char::from_u32(n as u32).unwrap()) } else { EK::Int(n) }, t, sp)
                    }));
                    ex(EK::Call(id, sub, args), Ty::unit(), sp)
                }
            };
            out.push(Stmt::Expr(c));
        }
        self.solve();
        let tail = self.lref(l, s);
        ex(EK::Block(out, Some(Box::new(tail))), st, s)
    }

    /// Kopyalanması serbest olduğu kesin bilinen tip.
    fn surely_copy(&self, t: &Ty) -> bool {
        let t = self.inf.full(t);
        match &t {
            Ty::Tuple(v) => v.iter().all(|t| self.surely_copy(t)),
            _ => self.inf.is_int_lit(&t) || self.p.is_copy(&t, &self.inf.env),
        }
    }

    /// `s.push("{n},")`: geçici metin kurmadan doğrudan `s`ye yazar. Yalnızca gömülen değerler
    /// `s` ile bellek paylaşamıyorsa: sayı, Bool, Char ya da başka bir yereldeki metin.
    fn push_direct(&mut self, e: Expr) -> Expr {
        let st = self.p.string();
        let EK::Call(f, _, args) = &e.k else { return e };
        let [Expr { k: EK::Ref(true, to), .. }, Expr { k: EK::Ref(false, b), .. }] = &args[..] else { return e };
        let EK::Block(v, Some(_)) = &b.k else { return e };
        let (Some(root), Some(Stmt::Let(_, Expr { k: EK::Call(new, ..), .. }, None))) = (place_root(to), v.first()) else { return e };
        if *new != self.lang_fn("str_new") || self.inf.sh(&to.ty) != st || !self.p.modules[self.p.fns[*f].module].is_std {
            return e;
        }
        let (mut texts, mut simple) = (false, true);
        for x in &v[1..] {
            let Stmt::Expr(Expr { k: EK::Call(_, _, a), .. }) = x else { return e };
            let Some(Expr { k: EK::Ref(false, h), .. }) = a.first() else { continue };
            match self.inf.full(&h.ty) {
                Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char => simple &= no_effect(h),
                t if self.inf.is_int_lit(&t) => simple &= no_effect(h),
                t if t == st && owned_root(h).is_some_and(|r| r != root) => texts = true,
                _ => return e,
            }
        }
        if texts && !simple {
            return e;
        }
        let (to, v) = (to.clone(), v.clone());
        let (mut lets, mut out) = (vec![], vec![]);
        for x in v.into_iter().skip(1) {
            let Stmt::Expr(Expr { k: EK::Call(f, sub, mut a), ty, span }) = x else { unreachable!() };
            let target = self.rf(true, (*to).clone());
            if let EK::Ref(false, h) = &a[0].k {
                let h = (**h).clone();
                if self.inf.sh(&h.ty) != st {
                    // Değer yazmadan önce hesaplanır; `s`yi okuyabilir.
                    let l = self.temp(h.ty.clone(), h.span);
                    a[0] = self.rf(false, self.lref(l, h.span));
                    lets.push(Stmt::Let(Pat { k: PK::Bind(l, BindMode::Value), ty: h.ty.clone(), span: h.span }, h, None));
                }
                a[1] = target;
            } else {
                a[0] = target;
            }
            out.push(Stmt::Expr(ex(EK::Call(f, sub, a), ty, span)));
        }
        lets.extend(out);
        ex(EK::Block(lets, None), Ty::unit(), e.span)
    }

    /// `for x in [a, b]`: kopyalanabilen az sayıda eleman için bellek ayrılmaz, dizi yığında durur.
    fn list_to_array(&mut self, e: Expr) -> Expr {
        let EK::Block(v, Some(_)) = &e.k else { return e };
        let Some(Stmt::Let(_, Expr { k: EK::Call(new, sub, _), .. }, None)) = v.first() else { return e };
        if *new != self.lang_fn("list_with_capacity") || !(2..=65).contains(&v.len()) || !self.surely_copy(&sub[0]) {
            return e;
        }
        let (elem, n, s) = (sub[0].clone(), v.len() as u64 - 1, e.span);
        let items: Vec<Expr> = v[1..]
            .iter()
            .filter_map(|x| match x {
                Stmt::Expr(Expr { k: EK::Call(_, _, a), .. }) => a.get(1).cloned(),
                _ => None,
            })
            .collect();
        let at = Ty::Array(Box::new(elem.clone()), n);
        let l = self.temp(at.clone(), s);
        let mut out = vec![];
        for (i, x) in items.into_iter().enumerate() {
            let sp = x.span;
            if i == 0 {
                let r = ex(EK::Repeat(Box::new(x), n), at.clone(), sp);
                out.push(Stmt::Let(Pat { k: PK::Bind(l, BindMode::Value), ty: at.clone(), span: s }, r, None));
                continue;
            }
            let i = ex(EK::Int(i as i128), INT, sp);
            let to = ex(EK::ArrIndex(Box::new(self.lref(l, s)), Box::new(i)), elem.clone(), sp);
            out.push(Stmt::Expr(ex(EK::Assign(Box::new(to), Box::new(x)), Ty::unit(), sp)));
        }
        let tail = self.lref(l, s);
        ex(EK::Block(out, Some(Box::new(tail))), at, s)
    }

    /// `[a, b, c]` -> List kurulumu (ya da beklenen tip sabit diziyse dizi değil, hata).
    fn list(&mut self, v: &[ast::Expr], w: Option<&Ty>, s: Span) -> Expr {
        let elem = match w.and_then(|w| self.is_lang_adt(w, "List").or_else(|| self.is_lang_adt(w, "Slice"))) {
            Some(a) => a[0].clone(),
            None => self.inf.fresh(),
        };
        let lt = self.p.adt("List", vec![elem.clone()]);
        let l = self.temp(lt.clone(), s);
        let n = ex(EK::Int(v.len() as i128), INT, s);
        let new = ex(EK::Call(self.lang_fn("list_with_capacity"), vec![elem.clone()], vec![n]), lt.clone(), s);
        let mut out = vec![Stmt::Let(Pat { k: PK::Bind(l, BindMode::Value), ty: lt.clone(), span: s }, new, None)];
        for x in v {
            let h = self.expect(x, &elem);
            let sp = h.span;
            let r = self.rf(true, self.lref(l, s));
            out.push(Stmt::Expr(ex(EK::Call(self.lang_fn("list_push"), vec![elem.clone()], vec![r, h]), Ty::unit(), sp)));
        }
        let tail = self.lref(l, s);
        ex(EK::Block(out, Some(Box::new(tail))), lt, s)
    }

    fn struct_lit(&mut self, t: &TypeExpr, fs: &[(ast::Ident, ast::Expr)], base: Option<&ast::Expr>, w: Option<&Ty>, s: Span) -> Expr {
        let t = self.ty(t);
        self.struct_of(t, fs, base, w, s)
    }

    fn struct_of(&mut self, t: Ty, fs: &[(ast::Ident, ast::Expr)], base: Option<&ast::Expr>, w: Option<&Ty>, s: Span) -> Expr {
        let Ty::Adt(i, args) = &t else {
            if t != Ty::Error {
                self.err("E0222", s, "yalnızca alanlı tipler bu biçimde kurulabilir");
            }
            return self.bad(s);
        };
        let i = *i;
        if self.p.adts[i].is_enum || self.p.adts[i].variants.is_empty() {
            self.err("E0222", s, format!("'{}' alanlı bir tip değil", self.p.adts[i].name));
            return self.bad(s);
        }
        if let Some(w) = w {
            self.inf.try_unify(&t, w);
        }
        let mut out: Vec<(usize, Expr)> = vec![];
        for (n, e) in fs {
            let a = &self.p.adts[i];
            let Some(k) = a.variants[0].fields.iter().position(|f| f.name == n.name) else {
                let m = format!("'{}' tipinde '{}' alanı yok", a.name, n.name);
                self.err("E0216", n.span, m);
                self.expr(e, None);
                continue;
            };
            let f = &a.variants[0].fields[k];
            let (ft, private) = (f.ty.subst(args), !f.is_pub && a.module != self.sc.module);
            if private {
                self.err("E0103", n.span, format!("'{}' alanı özel; bu tip dışarıdan kurulamaz", n.name));
            }
            if out.iter().any(|x| x.0 == k) {
                self.err("E0222", n.span, format!("'{}' alanı iki kez verilmiş", n.name));
            }
            let h = self.expect(e, &ft);
            out.push((k, h));
        }
        let base = base.map(|b| Box::new(self.expect(b, &t)));
        if base.is_none() {
            let miss: Vec<String> = self.p.adts[i].variants[0]
                .fields
                .iter()
                .enumerate()
                .filter(|(k, _)| !out.iter().any(|x| x.0 == *k))
                .map(|(_, f)| f.name.to_string())
                .collect();
            if !miss.is_empty() {
                self.err("E0222", s, format!("eksik alanlar: {}", miss.join(", ")));
            }
        }
        ex(EK::Adt(0, out, base), t, s)
    }

    fn try_(&mut self, x: &ast::Expr, s: Span) -> Expr {
        let h = self.expr(x, None);
        let ret = self.ret.clone();
        let bind = |c: &mut Self, t: &Ty| {
            let l = c.temp(t.clone(), s);
            (Pat { k: PK::Bind(l, BindMode::Value), ty: t.clone(), span: s }, c.lref(l, s))
        };
        if let Some(a) = self.is_lang_adt(&h.ty, "Option") {
            let r = self.inf.fresh();
            let rt = self.p.adt("Option", vec![r]);
            if !self.inf.unify(&ret, &rt) {
                self.p.err(
                    Diag::error("E0223", s, "Option üzerinde '?' yalnızca Option döndüren fonksiyonda kullanılabilir")
                        .help("hataya çevirmek için: `.ok_or(\"mesaj\")?`"),
                );
                return self.bad(s);
            }
            let (p, v) = bind(self, &a[0]);
            let ht = h.ty.clone();
            let some = Pat { k: PK::Variant(1, vec![p]), ty: ht.clone(), span: s };
            let none = Pat { k: PK::Variant(0, vec![]), ty: ht, span: s };
            let rv = ex(EK::Adt(0, vec![], None), rt, s);
            let arms = vec![
                hir::Arm { pat: some, guard: None, body: v, span: s },
                hir::Arm { pat: none, guard: None, body: ex(EK::Return(Some(Box::new(rv))), Ty::Never, s), span: s },
            ];
            return ex(EK::Match(Box::new(h), arms), a[0].clone(), s);
        }
        if let Some(a) = self.is_lang_adt(&h.ty, "Result") {
            let (r, e2) = (self.inf.fresh(), self.inf.fresh());
            let rt = self.p.adt("Result", vec![r, e2.clone()]);
            if !self.inf.unify(&ret, &rt) {
                self.p.err(
                    Diag::error("E0223", s, "'?' yalnızca Result döndüren fonksiyonda kullanılabilir")
                        .help("fonksiyonun dönüş tipini `T!` yapın (main için `-> ()!`)"),
                );
                return self.bad(s);
            }
            let (p, v) = bind(self, &a[0]);
            let (pe, mut ev) = bind(self, &a[1]);
            let (et, e2t) = (self.inf.sh(&a[1]), self.inf.sh(&e2));
            let is_err = |c: &Self, t: &Ty| matches!(t, Ty::Adt(i, _) if c.p.is_lang(*i, "Error"));
            if is_err(self, &e2t) && !is_err(self, &et) && !matches!(et, Ty::Infer(_)) {
                // Show uygulayan her hata, Error'a otomatik çevrilir.
                let id = self.lang_fn("to_error");
                let sub = self.instantiate(id, vec![et], s);
                ev = ex(EK::Call(id, sub, vec![ev]), e2t, s);
            } else if !self.inf.unify(&et, &e2t) {
                let (x, y) = (self.show(&et), self.show(&e2t));
                self.p.err(
                    Diag::error("E0223", s, format!("hata tipleri farklı: '{x}' döndü, fonksiyon '{y}' döndürüyor"))
                        .help("`.map_err(|e| ...)` ile dönüştürün"),
                );
                return self.bad(s);
            }
            let ht = h.ty.clone();
            let ok = Pat { k: PK::Variant(0, vec![p]), ty: ht.clone(), span: s };
            let er = Pat { k: PK::Variant(1, vec![pe]), ty: ht, span: s };
            let rv = ex(EK::Adt(1, vec![(0, ev)], None), rt, s);
            let arms = vec![
                hir::Arm { pat: ok, guard: None, body: v, span: s },
                hir::Arm { pat: er, guard: None, body: ex(EK::Return(Some(Box::new(rv))), Ty::Never, s), span: s },
            ];
            return ex(EK::Match(Box::new(h), arms), a[0].clone(), s);
        }
        if self.inf.sh(&h.ty) != Ty::Error {
            let t = self.show(&h.ty);
            self.err("E0223", s, format!("'?' yalnızca Option ve Result üzerinde çalışır, '{t}' bulundu"));
        }
        self.bad(s)
    }

    #[allow(clippy::type_complexity)]
    fn match_(
        &mut self, sc: Expr, s: Span, want: Option<&Ty>, res: &mut Option<Ty>,
        arms: &[(&ast::Pat, Option<&ast::Expr>, &ast::Expr)], els: Option<Option<&ast::Expr>>,
    ) -> Expr {
        let mut sc = sc;
        // Kutular (Box vb.) içindeki değer desenle eşleşecekse otomatik açılır.
        let structural = arms.iter().any(|a| !matches!(a.0.kind, PatK::Wild | PatK::Bind(..)));
        if structural {
            loop {
                let inner = self.strip(sc.clone());
                let Ty::Adt(i, _) = self.inf.sh(&inner.ty) else { break };
                let fits = arms.iter().any(|a| self.pat_fits(a.0, i));
                if fits {
                    break;
                }
                match self.user_deref(inner) {
                    Some(d) => sc = d,
                    None => break,
                }
            }
        }
        // Referans arkasındaki (Copy olmayan) yer: kopyalamak yerine ödünç al.
        if is_place(&sc) && !matches!(sc.k, EK::Local(_)) {
            let t = self.inf.full(&sc.ty);
            if self.through_ref(&sc) && !self.p.is_copy(&t, &self.inf.env) && t != Ty::Error {
                sc = self.rf(false, sc);
            }
        }
        if self.inf.sh(&sc.ty) == Ty::Never {
            sc.ty = Ty::Error;
        }
        let st = sc.ty.clone();
        let mut out = vec![];
        for (p, g, b) in arms {
            self.scopes.push(HashMap::new());
            let pat = self.pat(p, &st, BindMode::Value, false);
            let guard = g.map(|g| self.expect(g, &Ty::Bool));
            let body = self.arm(b, res, want);
            self.scopes.pop();
            out.push(hir::Arm { span: p.span, pat, guard, body });
        }
        if let Some(e) = els {
            let body = match e {
                Some(e) => self.arm(e, res, want),
                None => ex(EK::Zst, Ty::unit(), s),
            };
            out.push(hir::Arm { pat: Pat { k: PK::Wild, ty: st, span: s }, guard: None, body, span: s });
        }
        ex(EK::Match(Box::new(sc), out), res.clone().unwrap_or(Ty::Never), s)
    }
    fn pat_fits(&self, p: &ast::Pat, i: AdtId) -> bool {
        match &p.kind {
            PatK::Variant(path, _) => self.variant(i, path.last().unwrap()).is_some(),
            PatK::Struct(path, ..) => {
                let n = path.last().unwrap();
                self.p.adts[i].name == *n || self.p.lookup(self.sc.module, n).and_then(|d| self.p.adt_of(d)) == Some(i)
            }
            PatK::Or(v) => v.iter().any(|p| self.pat_fits(p, i)),
            PatK::Str(_) => self.p.is_lang(i, "String"),
            _ => false,
        }
    }
    fn through_ref(&self, e: &Expr) -> bool {
        match &e.k {
            EK::Field(b, _) | EK::ArrIndex(b, _) => self.through_ref(b),
            EK::Deref(b) => matches!(self.inf.sh(&b.ty), Ty::Ref(..)),
            _ => false,
        }
    }

    fn for_(&mut self, p: &ast::Pat, it: &ast::Expr, b: &ast::Expr, s: Span) -> Expr {
        let label = self.label.take();
        let mut h = self.expr(it, None);
        self.label = label;
        let tr = self.p.lang.traits["Iterator"];
        self.solve();
        h = self.list_to_array(h);
        let t = self.inf.sh(&h.ty);
        if t == Ty::Error {
            self.scopes.push(HashMap::new());
            self.pat(p, &Ty::Error, BindMode::Value, false);
            self.loop_body(b, None);
            self.scopes.pop();
            return self.bad(s);
        }
        if !self.inf.implements(self.p, &t, tr) {
            let m = if matches!(t, Ty::Ref(true, _)) || matches!(self.p.slice_of(&t), Some((true, _))) { "iter_mut" } else { "iter" };
            let base = self.strip(h.clone());
            let bt = self.inf.sh(&base.ty);
            if self.find_method_deep(&base, &m.into()).is_none() {
                let t = self.show(&bt);
                self.p.err(
                    Diag::error("E0224", it.span, format!("'{t}' üzerinde döngü kurulamaz"))
                        .help("tip `Iterator` uygulamalı ya da `iter()` metodu olmalı; sayı aralığı için `0..n` yazın"),
                );
                h = self.bad(s);
            } else {
                let id = ast::Ident { name: m.into(), span: it.span };
                h = self.method(h, &id, &[], None, it.span);
            }
        }
        let item = self.inf.fresh();
        let itt = h.ty.clone();
        if itt != Ty::Error {
            self.inf.obls.push(Obligation { ty: itt.clone(), bound: Bound::Trait(tr, vec![item.clone()]), span: it.span });
            self.solve();
        }
        let l = self.temp(itt.clone(), it.span);
        let next = self.trait_fn("Iterator", 0);
        let recv = self.rf(true, self.lref(l, it.span));
        let opt = self.p.adt("Option", vec![item.clone()]);
        let call = ex(EK::Call(next, vec![itt.clone(), item.clone()], vec![recv]), opt.clone(), it.span);
        self.scopes.push(HashMap::new());
        let pat = self.pat(p, &item, BindMode::Value, false);
        let body = self.loop_body(b, None).0;
        self.scopes.pop();
        let some = Pat { k: PK::Variant(1, vec![pat]), ty: opt.clone(), span: p.span };
        let none = Pat { k: PK::Variant(0, vec![]), ty: opt, span: s };
        let arms = vec![
            hir::Arm { pat: some, guard: None, body, span: p.span },
            hir::Arm { pat: none, guard: None, body: ex(EK::Break(None, 0), Ty::Never, s), span: s },
        ];
        let lp = ex(EK::Loop(Box::new(ex(EK::Match(Box::new(call), arms), Ty::unit(), s))), Ty::unit(), s);
        // Geçici değerler döngü boyunca yaşasın diye match ile bağlanır.
        let bindp = Pat { k: PK::Bind(l, BindMode::Value), ty: itt, span: it.span };
        ex(EK::Match(Box::new(h), vec![hir::Arm { pat: bindp, guard: None, body: lp, span: s }]), Ty::unit(), s)
    }
    fn find_method_deep(&mut self, e: &Expr, n: &Name) -> Option<FnId> {
        let mut cur = e.clone();
        loop {
            let t = self.inf.sh(&cur.ty);
            if matches!(t, Ty::Infer(_)) {
                return None;
            }
            if let Some((f, _)) = self.find_method(&t, n) {
                return Some(f);
            }
            cur = match self.slice_step(&cur, n) {
                Some(c) => c,
                None => self.auto_step(cur)?,
            };
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn closure(
        &mut self, mv: bool, params: &[(ast::Pat, Option<TypeExpr>)], ret: Option<&TypeExpr>, body: &ast::Expr, want: Option<&Ty>,
        bound: Option<Bound>, s: Span,
    ) -> Expr {
        let (mut eps, mut er, mut once) = (None, None, false);
        if let Some(Bound::Fn { once: o, params, ret }) = bound {
            eps = Some(params);
            er = Some(ret);
            once = o;
        } else if let Some(Ty::DynFn(ps, r)) = want.map(|w| self.inf.sh(w)) {
            eps = Some(ps);
            er = Some(*r);
        }
        if let Some(e) = &eps {
            if e.len() != params.len() {
                self.err("E0214", s, format!("kapanış {} parametre almalı, {} yazılmış", e.len(), params.len()));
                return self.bad(s);
            }
        }
        let id = self.p.closures.len();
        let ptys: Vec<Ty> = params
            .iter()
            .enumerate()
            .map(|(i, (_, t))| {
                let e = eps.as_ref().map(|e| e[i].clone());
                match (t, e) {
                    (Some(t), e) => {
                        let ty = self.ty(t);
                        if let Some(e) = e {
                            if !self.inf.unify(&e, &ty) {
                                self.mismatch(t.span, &e, &ty);
                            }
                        }
                        ty
                    }
                    (None, Some(e)) => e,
                    (None, None) => self.inf.fresh(),
                }
            })
            .collect();
        let rt = match (ret, er) {
            (Some(r), e) => {
                let ty = self.ty(r);
                if let Some(e) = e {
                    if !self.inf.unify(&e, &ty) {
                        self.mismatch(r.span, &e, &ty);
                    }
                }
                ty
            }
            (None, Some(e)) => e,
            (None, None) => self.inf.fresh(),
        };
        self.p.closures.push(ClosureInfo { params: ptys.clone(), ret: rt.clone(), once, mv, scoped: false, captures: vec![], span: s });
        self.cstack.push(id);
        self.scopes.push(HashMap::new());
        let old_ret = std::mem::replace(&mut self.ret, rt.clone());
        let old_loops = std::mem::take(&mut self.loops);
        let mut pls = vec![];
        let mut lets = vec![];
        for ((p, _), t) in params.iter().zip(&ptys) {
            if let PatK::Bind(n, m) = &p.kind {
                let l = self.local(n.clone(), t.clone(), *m, p.span);
                self.scopes.last_mut().unwrap().insert(n.clone(), l);
                pls.push(l);
            } else {
                let l = self.temp(t.clone(), p.span);
                pls.push(l);
                let pat = self.pat(p, t, BindMode::Value, false);
                let e = self.lref(l, p.span);
                lets.push(Stmt::Let(pat, e, None));
            }
        }
        let h = self.expr(body, Some(&rt));
        let mut h = self.discard_to(h, &rt);
        if !lets.is_empty() {
            let (t, sp) = (h.ty.clone(), h.span);
            h = ex(EK::Block(lets, Some(Box::new(h))), t, sp);
        }
        self.ret = old_ret;
        self.loops = old_loops;
        self.scopes.pop();
        self.cstack.pop();
        self.closures.push((id, pls, h));
        let gs = self.sc.generics.iter().enumerate().map(|(i, n)| Ty::Param(i, n.clone())).collect();
        ex(EK::Closure(id), Ty::Closure(id, gs), s)
    }

    // ------------------------------------------------------------ desenler

    fn pat(&mut self, p: &ast::Pat, t: &Ty, mode: BindMode, mutable: bool) -> Pat {
        let s = p.span;
        let mut ty = self.inf.sh(t);
        if matches!(ty, Ty::Infer(_)) && !matches!(p.kind, PatK::Wild | PatK::Bind(..)) {
            self.solve();
            ty = self.inf.sh(t);
        }
        // Referansın içine desenle bakma: bağlamalar otomatik olarak referans olur.
        if let (Ty::Ref(m, inner), false) = (&ty, matches!(p.kind, PatK::Wild | PatK::Bind(..) | PatK::Or(_))) {
            let nm = match mode {
                BindMode::Ref(false) => BindMode::Ref(false),
                _ => BindMode::Ref(*m),
            };
            let q = self.pat(p, inner, nm, mutable);
            return Pat { k: PK::Deref(Box::new(q)), ty, span: s };
        }
        let mk = |k: PK, ty: Ty| Pat { k, ty, span: s };
        let lit = |c: &mut Self, k: PK, lt: Ty| {
            if !c.inf.unify(&ty, &lt) {
                c.mismatch(s, &ty, &lt);
            }
            mk(k, lt)
        };
        match &p.kind {
            PatK::Wild | PatK::Rest => mk(PK::Wild, ty),
            PatK::Bind(n, m) => {
                let lt = match mode {
                    BindMode::Value => ty.clone(),
                    BindMode::Ref(m) => Ty::rf(m, ty.clone()),
                };
                let l = self.local(n.clone(), lt.clone(), *m || mutable, s);
                self.hover(s, |c| format!("{n}: {}", c.show(&lt)), Some(s));
                self.hover_ty(n, lt);
                self.scopes.last_mut().unwrap().insert(n.clone(), l);
                mk(PK::Bind(l, mode), ty)
            }
            PatK::Int(n) => {
                if let Ty::Float(_) = ty {
                    return mk(PK::Float(*n as f64), ty);
                }
                let lt = self.inf.fresh_int();
                lit(self, PK::Int(*n), lt)
            }
            PatK::Float(f) => lit(self, PK::Float(*f), FLOAT),
            PatK::Bool(b) => lit(self, PK::Bool(*b), Ty::Bool),
            PatK::Char(c) => lit(self, PK::Char(*c), Ty::Char),
            PatK::Str(x) => {
                let st = self.p.string();
                lit(self, PK::Str(x.clone()), st)
            }
            PatK::Range(a, b, ch, _) => {
                if a > b {
                    self.err("E0225", s, "boş aralık deseni");
                }
                let lt = if *ch { Ty::Char } else { self.inf.fresh_int() };
                lit(self, PK::Range(*a, *b), lt)
            }
            PatK::Tuple(v) => {
                let ts = match &ty {
                    Ty::Tuple(ts) if ts.len() == v.len() => ts.clone(),
                    Ty::Error => vec![Ty::Error; v.len()],
                    _ => {
                        let ts = self.inf.fresh_n(v.len());
                        if !self.inf.unify(&ty, &Ty::Tuple(ts.clone())) {
                            let t = self.show(&ty);
                            self.err("E0201", s, format!("{} öğeli demet deseni '{t}' tipine uymuyor", v.len()));
                            vec![Ty::Error; v.len()]
                        } else {
                            ts
                        }
                    }
                };
                let v = v.iter().zip(&ts).map(|(p, t)| self.pat(p, t, mode, mutable)).collect();
                mk(PK::Tuple(v), ty)
            }
            PatK::Or(v) => {
                // Her dal aynı isimleri bağlar; sonraki dalların değişkenleri ilk dalınkilere eşlenir.
                let base = self.locals.len();
                let mut out = vec![self.pat(&v[0], &ty, mode, mutable)];
                let n = self.locals.len();
                for alt in &v[1..] {
                    let mut q = self.pat(alt, &ty, mode, mutable);
                    let new: Vec<_> = self.locals.drain(n..).collect();
                    self.owner.truncate(n);
                    let mut map = vec![];
                    for l in &new {
                        let Some(i) = (base..n).find(|i| self.locals[*i].name == l.name) else { break };
                        let t = self.locals[i].ty.clone();
                        if !self.inf.unify(&t, &l.ty) {
                            self.mismatch(l.span, &t, &l.ty);
                        }
                        self.scopes.last_mut().unwrap().insert(l.name.clone(), i);
                        map.push(i);
                    }
                    if map.len() != new.len() || new.len() != n - base {
                        self.p.err(
                            Diag::error("E0225", alt.span, "'|' ile birleştirilen desenler aynı değişkenleri bağlamalı")
                                .help("eksik değişkeni ekleyin ya da dalları ayrı ayrı yazın"),
                        );
                        q = mk(PK::Wild, Ty::Error);
                        for l in &new {
                            self.scopes.last_mut().unwrap().remove(&l.name);
                        }
                        for i in base..n {
                            let name = self.locals[i].name.clone();
                            self.scopes.last_mut().unwrap().insert(name, i);
                        }
                    }
                    remap(&mut q, n, &map);
                    out.push(q);
                }
                mk(PK::Or(out), ty)
            }
            PatK::Variant(path, sub) => {
                let name = path.last().unwrap();
                if let Ty::Infer(_) = ty {
                    let guess = match (&**name, path.len()) {
                        ("Some" | "None", 1) => Some(self.p.lang.adts["Option"]),
                        ("Ok" | "Err", 1) => Some(self.p.lang.adts["Result"]),
                        (_, 1) => None,
                        _ => match self.p.pat_path(self.sc.module, &path[..path.len() - 1], s) {
                            Some(Def::Adt(i)) => Some(i),
                            _ => None,
                        },
                    };
                    if let Some(i) = guess {
                        let a = self.inf.fresh_n(self.p.adts[i].generics.names.len());
                        self.inf.unify(&ty, &Ty::Adt(i, a));
                        ty = self.inf.sh(&ty);
                    }
                }
                if let Ty::Adt(i, args) = &ty {
                    if path.len() > 1 {
                        match self.p.pat_path(self.sc.module, &path[..path.len() - 1], s) {
                            Some(Def::Adt(j)) if j == *i => {}
                            Some(_) => {
                                let t = self.show(&ty);
                                self.err("E0201", s, format!("desen '{t}' tipiyle uyuşmuyor"));
                                return mk(PK::Wild, Ty::Error);
                            }
                            None => return mk(PK::Wild, Ty::Error),
                        }
                    }
                    if let Some(v) = self.variant(*i, name) {
                        let ftys: Vec<Ty> = self.p.adts[*i].variants[v].fields.iter().map(|f| f.ty.subst(args)).collect();
                        let mut sub: Vec<ast::Pat> = sub.clone().unwrap_or_default();
                        if let Some(k) = sub.iter().position(|q| matches!(q.kind, PatK::Rest)) {
                            // `..` eksik alanlar kadar `_` yerine geçer.
                            let wild = ast::Pat { kind: PatK::Wild, span: sub[k].span };
                            let n = (ftys.len() + 1).saturating_sub(sub.len());
                            sub.splice(k..k + 1, vec![wild; n]);
                        }
                        if sub.len() != ftys.len() {
                            self.err("E0225", s, format!("'{name}' varyantı {} alan içeriyor, desende {} var", ftys.len(), sub.len()));
                            for q in &sub {
                                self.pat(q, &Ty::Error, mode, mutable);
                            }
                            return mk(PK::Variant(v, ftys.iter().map(|t| Pat { k: PK::Wild, ty: t.clone(), span: s }).collect()), ty.clone());
                        }
                        let ps = sub.iter().zip(&ftys).map(|(p, t)| self.pat(p, t, mode, mutable)).collect();
                        return mk(PK::Variant(v, ps), ty.clone());
                    }
                }
                // Sabit adı olabilir.
                if sub.is_none() && path.len() == 1 {
                    if let Some(Def::Const(c)) = self.p.lookup(self.sc.module, name) {
                        let k = match &self.p.consts[c].decl.value.kind {
                            ExprK::Int(n) => Some(PatK::Int(*n)),
                            ExprK::Float(n) => Some(PatK::Float(*n)),
                            ExprK::Str(n) => Some(PatK::Str(n.clone())),
                            ExprK::Char(n) => Some(PatK::Char(*n)),
                            ExprK::Bool(n) => Some(PatK::Bool(*n)),
                            _ => None,
                        };
                        if let Some(kind) = k {
                            return self.pat(&ast::Pat { kind, span: s }, &ty, mode, mutable);
                        }
                    }
                }
                if ty != Ty::Error {
                    let t = self.show(&ty);
                    self.err("E0213", s, format!("'{t}' tipinde '{name}' varyantı yok"));
                }
                for q in sub.iter().flatten() {
                    self.pat(q, &Ty::Error, mode, mutable);
                }
                mk(PK::Wild, Ty::Error)
            }
            PatK::Struct(path, fs, rest) => {
                let Some(Def::Adt(i)) = self.p.pat_path(self.sc.module, path, s) else { return mk(PK::Wild, Ty::Error) };
                let a = self.inf.fresh_n(self.p.adts[i].generics.names.len());
                let st = Ty::Adt(i, a.clone());
                if !self.inf.unify(&ty, &st) {
                    self.mismatch(s, &ty, &st);
                    return mk(PK::Wild, Ty::Error);
                }
                if self.p.adts[i].is_enum || self.p.adts[i].variants.is_empty() {
                    self.err("E0225", s, "alan deseni alanlı bir tip ister");
                    return mk(PK::Wild, Ty::Error);
                }
                let info: Vec<(Name, Ty, bool)> = self.p.adts[i].variants[0]
                    .fields
                    .iter()
                    .map(|f| (f.name.clone(), f.ty.subst(&a), f.is_pub || self.p.adts[i].module == self.sc.module))
                    .collect();
                let mut ps: Vec<Option<Pat>> = info.iter().map(|_| None).collect();
                for (n, q) in fs {
                    match info.iter().position(|f| f.0 == n.name) {
                        Some(k) => {
                            if !info[k].2 {
                                self.err("E0103", n.span, format!("'{}' alanı özel", n.name));
                            }
                            ps[k] = Some(self.pat(q, &info[k].1, mode, mutable));
                        }
                        None => self.err("E0216", n.span, format!("'{}' alanı yok", n.name)),
                    }
                }
                let miss: Vec<&str> = info.iter().zip(&ps).filter(|x| x.1.is_none()).map(|x| &*x.0 .0).collect();
                if !rest && !miss.is_empty() {
                    let m = format!("desende eksik alanlar: {} (yok saymak için `..` ekleyin)", miss.join(", "));
                    self.err("E0225", s, m);
                }
                let ps = ps.into_iter().zip(&info).map(|(p, f)| p.unwrap_or(Pat { k: PK::Wild, ty: f.1.clone(), span: s })).collect();
                mk(PK::Variant(0, ps), st)
            }
        }
    }

    // ------------------------------------------------------------ bitiriş

    fn finish(&mut self, roots: &mut [&mut Expr]) {
        self.solve();
        self.inf.default_ints();
        let mut e = self.inf.solve(self.p, true);
        // Başka hata varsa "tip çıkarılamadı" yalnızca onun yankısıdır.
        if self.p.diags[self.dfirst..].iter().any(|d| d.level == crate::diag::Level::Error) {
            e.retain(|d| d.code != "E0205");
        }
        self.p.diags.extend(e);
        let clean = |inf: &Infer, t: &Ty| inf.full(t).map(&mut |t| if matches!(t, Ty::Infer(_)) { Some(Ty::Error) } else { None });
        for id in self.cfirst..self.p.closures.len() {
            let c = &self.p.closures[id];
            let (ps, r) = (c.params.iter().map(|t| clean(&self.inf, t)).collect(), clean(&self.inf, &c.ret));
            self.p.closures[id].params = ps;
            self.p.closures[id].ret = r;
        }
        let had = self.p.has_errors();
        let mut unknown: Option<Span> = None;
        {
            let inf = &self.inf;
            let mut fix = |t: &mut Ty, s: Span| {
                *t = inf.full(t);
                if t.any(&mut |t| matches!(t, Ty::Infer(_))) {
                    *t = t.map(&mut |t| if matches!(t, Ty::Infer(_)) { Some(Ty::Error) } else { None });
                    if unknown.is_none() {
                        unknown = Some(s);
                    }
                }
            };
            for l in &mut self.locals {
                let s = l.span;
                fix(&mut l.ty, s);
            }
            for r in roots.iter_mut() {
                crate::walk::types_mut(r, &mut fix);
            }
        }
        if let (Some(s), false) = (unknown, had) {
            self.err("E0205", s, "tip çıkarılamadı; bir tip belirtin (ör. `x: List[Int] = ...`)");
        }
        for (i, n, t) in std::mem::take(&mut self.htypes) {
            self.p.hovers[i].text = format!("{n}: {}", self.show(&t));
        }
        for r in roots.iter() {
            crate::exhaust::check(self.p, r);
        }
    }

    fn captures(&mut self, cl: &[(ClosureId, Vec<LocalId>, Expr)]) {
        // İç kapanışlar listede önce gelir; dış kapanış onların yakaladıklarını görür.
        for (id, _, body) in cl {
            let mut found: Vec<(LocalId, crate::walk::Use, Span)> = vec![];
            {
                let (p, env, owner) = (&*self.p, &self.inf.env, &self.owner);
                let inner: HashSet<ClosureId> = nested(*id, body, cl);
                crate::walk::uses(p, env, body, &mut |l, u, s| {
                    let inside = owner[l].is_some_and(|o| o == *id || inner.contains(&o));
                    if !inside {
                        match found.iter_mut().find(|f| f.0 == l) {
                            Some(f) if f.1 < u => *f = (l, u, s),
                            Some(_) => {}
                            None => found.push((l, u, s)),
                        }
                    }
                });
            }
            let mv = self.p.closures[*id].mv;
            let once = self.p.closures[*id].once;
            let scoped = self.p.closures[*id].scoped;
            let caps = found
                .into_iter()
                .map(|(l, u, sp)| {
                    let lt = self.locals[l].ty.clone();
                    use crate::walk::Use;
                    let shared = matches!(lt, Ty::Ref(false, _));
                    // Birden çok kez çağrılan kapanış, taşıyacağı değeri her çağrıda kopyalar.
                    let copied = u == Use::Move && !once && !self.p.is_copy(&lt, &self.inf.env) && self.p.cloneable(&lt, &self.inf.env, &[]);
                    let by_ref = match u {
                        _ if mv => None,
                        // Kapsam gövdesindeki yerel `i` ya da `&mut` değişkeni kapsamdan önce ölür;
                        // referansın kendisi yakalanır.
                        _ if scoped && (matches!(lt, Ty::Ref(..)) || self.p.slice_of(&lt).is_some()) => None,
                        Use::Read if scoped && !matches!(lt, Ty::Array(..)) && self.p.is_copy(&lt, &self.inf.env) => None,
                        Use::Read if shared => None,
                        Use::Read => Some(false),
                        Use::Mut => Some(true),
                        Use::Move if copied => Some(false),
                        Use::Move => None,
                    };
                    if u == Use::Move && !once && !copied && !self.p.is_copy(&lt, &self.inf.env) {
                        self.p.err(
                            Diag::error("E0226", sp, format!("'{}' kapanışın dışına taşınıyor, ama kapanış birden çok kez çağrılabilir", self.locals[l].name))
                                .help("`.clone()` kullanın; tek seferlik kapanış için parametre sınırı `FnOnce` olmalı"),
                        );
                    }
                    let ty = match by_ref {
                        None => lt,
                        Some(m) => Ty::rf(m, lt),
                    };
                    Capture { local: l, name: self.locals[l].name.clone(), ty, by_ref }
                })
                .collect();
            self.p.closures[*id].captures = caps;
        }
    }

    fn late_bounds(&mut self) {
        let list = std::mem::take(&mut self.inf.late);
        for o in list {
            let t = self.inf.full(&o.ty);
            if t.any(&mut |t| matches!(t, Ty::Error | Ty::Infer(_))) {
                continue;
            }
            let ok = match o.bound {
                Bound::Copy => self.p.is_copy(&t, &self.inf.env),
                Bound::Owned => !self.p.has_refs(&t, &|x| {
                    !self.inf.env.iter().any(|(y, b)| x == y && matches!(b, Bound::Owned | Bound::Send | Bound::Copy) && !matches!(b, Bound::Copy))
                }),
                ref b => is_send(self.p, &t, &self.inf.env, 0, matches!(b, Bound::SendRef)),
            };
            if !ok {
                let d = self.inf.bound_error(self.p, &o);
                self.p.err(d);
            }
        }
    }
}

/// Başka iş parçacığına güvenle geçebilir mi: (std dışı) ham işaretçi içermez. `refs` yoksa
/// referans da içermez. `Shared[T: Send]` nedeniyle Send aynı zamanda "ortak okunabilir" demektir.
pub fn is_send(p: &Program, t: &Ty, env: &[(Ty, Bound)], depth: usize, refs: bool) -> bool {
    if depth > 24 {
        return true;
    }
    let go = |t: &Ty| is_send(p, t, env, depth + 1, refs);
    match t {
        Ty::Ref(_, t) if refs => go(t),
        Ty::Ref(..) | Ty::Ptr(_) => false,
        Ty::Param(..) => env.iter().any(|(x, b)| x == t && (matches!(b, Bound::Send) || refs && matches!(b, Bound::SendRef))),
        Ty::Tuple(v) => v.iter().all(go),
        Ty::Array(t, _) => go(t),
        Ty::Closure(i, s) => p.closures[*i].captures.iter().all(|c| go(&c.ty.subst(s))),
        Ty::Adt(i, a) => {
            // Ödünç taşıyan tip, elle Send ilan edilse de kapsamsız iş parçacığına geçemez.
            if p.adts[*i].hidden && !refs {
                return false;
            }
            if let Some(m) = p.lang.traits.get("SendMarker") {
                if let Some((id, s)) = p.select_impl(*m, t, &[]) {
                    return p.impls[id].generics.bounds.iter().all(|(t, b)| !matches!(b, Bound::Send) || go(&t.subst(&s)));
                }
            }
            p.adts[*i].variants.iter().flat_map(|v| &v.fields).all(|f| go(&f.ty.subst(a)))
        }
        _ => true,
    }
}

fn nested(id: ClosureId, body: &Expr, cl: &[(ClosureId, Vec<LocalId>, Expr)]) -> HashSet<ClosureId> {
    let mut out = HashSet::new();
    let mut work = vec![body];
    while let Some(b) = work.pop() {
        crate::walk::each(b, &mut |e| {
            if let EK::Closure(i) = e.k {
                if i != id && out.insert(i) {
                    if let Some(c) = cl.iter().find(|c| c.0 == i) {
                        work.push(&c.2);
                    }
                }
            }
        });
    }
    out
}

/// Aritmetik işlecin trait'i.
fn op_trait(op: BinOp) -> Option<&'static str> {
    Some(match op {
        BinOp::Add => "Add",
        BinOp::Sub => "Sub",
        BinOp::Mul => "Mul",
        BinOp::Div => "Div",
        BinOp::Rem => "Rem",
        _ => return None,
    })
}

fn is_prim(n: &str) -> bool {
    matches!(
        n,
        "Int" | "I8" | "I16" | "I32" | "I64" | "Byte" | "U8" | "U16" | "U32" | "U64" | "Float" | "F32" | "F64" | "Bool" | "Char"
    )
}

fn same_head(a: &Ty, b: &Ty) -> bool {
    match (a, b) {
        (Ty::Adt(i, _), Ty::Adt(j, _)) => i == j,
        _ => a == b,
    }
}

/// `[[dolgu]hizalama][genişlik][.ondalık]`; hizalama: 0 sol, 1 orta, 2 sağ.
#[allow(clippy::type_complexity)]
fn parse_spec(s: &str) -> Option<Option<(char, i128, i128, i128)>> {
    if s.is_empty() {
        return Some(None);
    }
    let c: Vec<char> = s.chars().collect();
    let al = |c: char| match c {
        '<' => Some(0),
        '^' => Some(1),
        '>' => Some(2),
        _ => None,
    };
    let (mut i, mut fill, mut align) = (0, ' ', 2);
    if let Some(a) = c.get(1).and_then(|x| al(*x)) {
        fill = c[0];
        align = a;
        i = 2;
    } else if let Some(a) = al(c[0]) {
        align = a;
        i = 1;
    }
    let rest: String = c[i..].iter().collect();
    let (w, p) = match rest.split_once('.') {
        Some((w, p)) => (w, Some(p)),
        None => (rest.as_str(), None),
    };
    let w = if w.is_empty() { 0 } else { w.parse::<u16>().ok()? as i128 };
    let p = match p {
        Some(p) => p.parse::<u8>().ok()? as i128,
        None => -1,
    };
    Some(Some((fill, align, w, p)))
}

fn closest(n: &str, all: Vec<Name>) -> Option<Name> {
    let dist = |a: &str, b: &str| {
        let b: Vec<char> = b.chars().collect();
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.chars().enumerate() {
            let mut prev = row[0];
            row[0] = i + 1;
            for j in 0..b.len() {
                let c = (prev + (x != b[j]) as usize).min(row[j] + 1).min(row[j + 1] + 1);
                prev = std::mem::replace(&mut row[j + 1], c);
            }
        }
        row[b.len()]
    };
    let max = (n.chars().count() / 3).max(1);
    all.into_iter()
        .filter(|x| !x.contains(['$', '#']))
        .map(|x| (dist(n, &x), x))
        .filter(|x| x.0 <= max && x.0 > 0)
        .min_by(|a, b| a.cmp(b))
        .map(|x| x.1)
}

/// `n` ve sonrasındaki değişkenleri `map`teki karşılıklarıyla değiştirir.
fn remap(p: &mut Pat, n: LocalId, map: &[LocalId]) {
    match &mut p.k {
        PK::Bind(l, _) if *l >= n => *l = map[*l - n],
        PK::Deref(q) => remap(q, n, map),
        PK::Variant(_, v) | PK::Tuple(v) | PK::Or(v) => v.iter_mut().for_each(|q| remap(q, n, map)),
        _ => {}
    }
}
