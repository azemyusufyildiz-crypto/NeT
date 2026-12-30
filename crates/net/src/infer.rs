//! Tip çıkarımının çekirdeği: birleştirme (unification) ve sınır (bound) çözümü.
use crate::diag::{Diag, Span};
use crate::resolve::subst_bound;
use crate::types::*;

#[derive(Clone, Debug)]
pub enum Slot {
    Free,
    /// Tamsayı sabiti: varsayılanı Int, gerekirse Float olabilir.
    IntLit,
    Bound(Ty),
}

#[derive(Clone)]
pub struct Obligation {
    pub ty: Ty,
    pub bound: Bound,
    pub span: Span,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Proof {
    Yes,
    No,
    Maybe,
}

#[derive(Default)]
pub struct Infer {
    pub slots: Vec<Slot>,
    pub trail: Vec<(u32, Slot)>,
    pub obls: Vec<Obligation>,
    /// Yakalama analizinden sonra denetlenecek Copy/Owned/Send sınırları.
    pub late: Vec<Obligation>,
    pub env: Vec<(Ty, Bound)>,
}

impl Infer {
    pub fn fresh(&mut self) -> Ty {
        self.slots.push(Slot::Free);
        Ty::Infer(self.slots.len() as u32 - 1)
    }
    pub fn fresh_int(&mut self) -> Ty {
        self.slots.push(Slot::IntLit);
        Ty::Infer(self.slots.len() as u32 - 1)
    }
    pub fn fresh_n(&mut self, n: usize) -> Vec<Ty> {
        (0..n).map(|_| self.fresh()).collect()
    }
    /// Baştaki değişken zincirini izler.
    pub fn sh(&self, t: &Ty) -> Ty {
        let mut t = t;
        while let Ty::Infer(i) = t {
            match &self.slots[*i as usize] {
                Slot::Bound(x) => t = x,
                _ => break,
            }
        }
        t.clone()
    }
    pub fn full(&self, t: &Ty) -> Ty {
        t.map(&mut |t| match t {
            Ty::Infer(i) => Some(match &self.slots[*i as usize] {
                Slot::Bound(x) => self.full(x),
                _ => t.clone(),
            }),
            _ => None,
        })
    }
    pub fn is_int_lit(&self, t: &Ty) -> bool {
        matches!(t, Ty::Infer(i) if matches!(self.slots[*i as usize], Slot::IntLit))
    }
    fn set(&mut self, i: u32, s: Slot) {
        let old = std::mem::replace(&mut self.slots[i as usize], s);
        self.trail.push((i, old));
    }
    pub fn mark(&self) -> usize {
        self.trail.len()
    }
    pub fn rollback(&mut self, m: usize) {
        while self.trail.len() > m {
            let (i, s) = self.trail.pop().unwrap();
            self.slots[i as usize] = s;
        }
    }
    fn occurs(&self, i: u32, t: &Ty) -> bool {
        self.full(t).any(&mut |t| *t == Ty::Infer(i))
    }

    pub fn unify(&mut self, a: &Ty, b: &Ty) -> bool {
        let (a, b) = (self.sh(a), self.sh(b));
        if a == b {
            return true;
        }
        match (&a, &b) {
            (Ty::Error, _) | (_, Ty::Error) => true,
            (Ty::Infer(i), Ty::Infer(_)) if !self.is_int_lit(&a) => {
                self.set(*i, Slot::Bound(b));
                true
            }
            (Ty::Infer(_), Ty::Infer(j)) => {
                self.set(*j, Slot::Bound(a));
                true
            }
            (Ty::Infer(i), t) | (t, Ty::Infer(i)) => {
                if matches!(self.slots[*i as usize], Slot::IntLit) && !matches!(t, Ty::Int(_) | Ty::Float(_)) {
                    return false;
                }
                if self.occurs(*i, t) {
                    return false;
                }
                self.set(*i, Slot::Bound(t.clone()));
                true
            }
            (Ty::Tuple(x), Ty::Tuple(y)) => self.all(x, y),
            (Ty::Adt(i, x), Ty::Adt(j, y)) | (Ty::Dyn(i, x), Ty::Dyn(j, y)) | (Ty::FnDef(i, x), Ty::FnDef(j, y)) => {
                i == j && self.all(x, y)
            }
            (Ty::Closure(i, _), Ty::Closure(j, _)) => i == j,
            (Ty::Ref(m, x), Ty::Ref(n, y)) => m == n && self.unify(x, y),
            (Ty::Ptr(x), Ty::Ptr(y)) => self.unify(x, y),
            (Ty::Array(x, n), Ty::Array(y, m)) => n == m && self.unify(x, y),
            (Ty::DynFn(x, r), Ty::DynFn(y, q)) => self.all(x, y) && self.unify(r, q),
            _ => false,
        }
    }
    fn all(&mut self, x: &[Ty], y: &[Ty]) -> bool {
        x.len() == y.len() && x.iter().zip(y).all(|(a, b)| self.unify(a, b))
    }
    /// Başarısız olursa hiçbir iz bırakmadan birleştirmeyi dener.
    pub fn try_unify(&mut self, a: &Ty, b: &Ty) -> bool {
        let m = self.mark();
        let r = self.unify(a, b);
        if !r {
            self.rollback(m);
        }
        r
    }
    pub fn can_unify(&mut self, a: &Ty, b: &Ty) -> bool {
        let m = self.mark();
        let r = self.unify(a, b);
        self.rollback(m);
        r
    }

    /// Sınırı kanıtlamaya çalışır; yeni alt yükümlülükler `self.obls`e eklenir.
    pub fn prove(&mut self, p: &Program, t: &Ty, b: &Bound, span: Span) -> Proof {
        let t = self.sh(t);
        if t == Ty::Error || t == Ty::Never {
            return Proof::Yes;
        }
        match b {
            Bound::Copy | Bound::Owned | Bound::Send | Bound::SendRef => {
                self.late.push(Obligation { ty: t, bound: b.clone(), span });
                Proof::Yes
            }
            Bound::Fn { once, params, ret } => {
                let (ps, r) = match &t {
                    Ty::Infer(_) => return Proof::Maybe,
                    Ty::Param(..) => {
                        let hit = self.env.iter().find_map(|(x, b)| match b {
                            Bound::Fn { once: o, params, ret } if *x == t && (*once || !o) => Some((params.clone(), ret.clone())),
                            _ => None,
                        });
                        match hit {
                            Some(h) => h,
                            None => return Proof::No,
                        }
                    }
                    Ty::Closure(i, _) => {
                        let c = &p.closures[*i];
                        if c.once && !once {
                            return Proof::No;
                        }
                        (c.params.clone(), c.ret.clone())
                    }
                    Ty::FnDef(i, _) if p.fns[*i].is_unsafe || p.fns[*i].ext.is_some() => return Proof::No,
                    t => match p.callable_sig(t) {
                        Some(s) => s,
                        None => return Proof::No,
                    },
                };
                if self.all(params, &ps) && self.unify(ret, &r) { Proof::Yes } else { Proof::No }
            }
            Bound::Trait(tr, args) => {
                let k = p.sel(*tr);
                if let Ty::Dyn(i, a) = &t {
                    if i == tr {
                        return if self.all(args, a) { Proof::Yes } else { Proof::No };
                    }
                }
                if matches!(t, Ty::Infer(_)) {
                    return Proof::Maybe;
                }
                if matches!(t, Ty::Param(..)) {
                    let hits = self.env_args(&t, *tr);
                    if let (0, Some(a)) = (k, hits.first()) {
                        return if self.all(args, a) { Proof::Yes } else { Proof::No };
                    }
                    let mut fit: Vec<Vec<Ty>> = vec![];
                    for a in hits {
                        if self.can_all(&args[..k], &a[..k]) && !fit.iter().any(|f| f[..k] == a[..k]) {
                            fit.push(a);
                        }
                    }
                    if fit.len() > 1 {
                        return Proof::Maybe;
                    }
                    if let Some(a) = fit.first() {
                        return if self.all(args, a) { Proof::Yes } else { Proof::No };
                    }
                }
                let mut found = None;
                for id in p.trait_impls.get(tr).map_or(&[][..], |v| v) {
                    let im = &p.impls[*id];
                    if !self.blanket_ok(p, im, &t) {
                        continue;
                    }
                    let m = self.mark();
                    let n = self.slots.len();
                    let s = self.fresh_n(im.generics.names.len());
                    let ok = self.unify(&im.self_ty.subst(&s), &t) && self.fits(im, &s, &args[..k]);
                    self.rollback(m);
                    self.slots.truncate(n);
                    if ok {
                        if found.is_some() {
                            return Proof::Maybe;
                        }
                        found = Some(*id);
                    }
                }
                let Some(id) = found else { return Proof::No };
                let im = &p.impls[id];
                let s = self.fresh_n(im.generics.names.len());
                self.unify(&im.self_ty.subst(&s), &t);
                let targs: Vec<Ty> = im.trait_ref.as_ref().unwrap().1.iter().map(|x| x.subst(&s)).collect();
                if !self.all(args, &targs) {
                    return Proof::No;
                }
                for (bt, bb) in &im.generics.bounds {
                    self.obls.push(Obligation { ty: bt.subst(&s), bound: subst_bound(bb, &s), span });
                }
                Proof::Yes
            }
        }
    }

    /// `impl[I: X] Y for I` gibi genel uygulamalar yalnızca X'i sağlayan tiplere uyar.
    fn blanket_ok(&mut self, p: &Program, im: &ImplInfo, t: &Ty) -> bool {
        let (mut pat, mut t) = (&im.self_ty, self.sh(t));
        while let (Ty::Ref(_, x), Ty::Ref(_, y)) = (pat, &t) {
            pat = x;
            t = self.sh(y);
        }
        !matches!(pat, Ty::Param(..))
            || matches!(t, Ty::Infer(_))
            || im.generics.bounds.iter().all(|(x, b)| match b {
                Bound::Trait(tr, _) if x == pat => self.implements(p, &t, *tr),
                _ => true,
            })
    }

    /// Çevredeki `t: tr[..]` sınırlarının argümanları.
    fn env_args(&self, t: &Ty, tr: TraitId) -> Vec<Vec<Ty>> {
        self.env.iter().filter_map(|(x, b)| match b {
            Bound::Trait(i, a) if *i == tr && x == t => Some(a.clone()),
            _ => None,
        }).collect()
    }
    fn can_all(&mut self, x: &[Ty], y: &[Ty]) -> bool {
        let m = self.mark();
        let r = self.all(x, y);
        self.rollback(m);
        r
    }
    /// Uygulamanın ilk trait argümanları `args` ile birleşiyor mu? (iz bırakır)
    fn fits(&mut self, im: &ImplInfo, s: &[Ty], args: &[Ty]) -> bool {
        args.is_empty() || im.trait_ref.as_ref().unwrap().1.iter().zip(args).all(|(x, a)| self.unify(&x.subst(s), a))
    }

    /// `t` bu trait'i uyguluyor görünüyor mu? (iç sınırlar denetlenmez)
    pub fn implements(&mut self, p: &Program, t: &Ty, tr: TraitId) -> bool {
        self.implements_with(p, t, tr, &[])
    }
    /// `args`: uygulamanın ilk trait argümanları.
    pub fn implements_with(&mut self, p: &Program, t: &Ty, tr: TraitId, args: &[Ty]) -> bool {
        let t = self.sh(t);
        match &t {
            Ty::Infer(_) | Ty::Error | Ty::Never => false,
            Ty::Dyn(i, a) if *i == tr => self.can_all(args, &a[..args.len()]),
            Ty::Param(..) if self.env_args(&t, tr).iter().any(|a| self.can_all(args, &a[..args.len()])) => true,
            _ => p.trait_impls.get(&tr).is_some_and(|v| {
                v.iter().any(|id| {
                    let im = &p.impls[*id];
                    if !self.blanket_ok(p, im, &t) {
                        return false;
                    }
                    let (m, n) = (self.mark(), self.slots.len());
                    let s = self.fresh_n(im.generics.names.len());
                    let ok = self.unify(&im.self_ty.subst(&s), &t) && self.fits(im, &s, args);
                    self.rollback(m);
                    self.slots.truncate(n);
                    ok
                })
            }),
        }
    }

    /// Bekleyen yükümlülükleri ilerleme kalmayıncaya dek çözer.
    pub fn solve(&mut self, p: &Program, last: bool) -> Vec<Diag> {
        let mut errs = vec![];
        for _ in 0..200 {
            let list = std::mem::take(&mut self.obls);
            if list.is_empty() {
                return errs;
            }
            let mut progress = false;
            let mut keep = vec![];
            for o in list {
                match self.prove(p, &o.ty, &o.bound, o.span) {
                    Proof::Yes => progress = true,
                    Proof::Maybe => keep.push(o),
                    Proof::No => {
                        progress = true;
                        errs.push(self.bound_error(p, &o));
                    }
                }
            }
            keep.append(&mut self.obls);
            self.obls = keep;
            if !progress {
                break;
            }
        }
        if last {
            for o in std::mem::take(&mut self.obls) {
                errs.push(Diag::error("E0205", o.span, "tip çıkarılamadı; bir tip belirtin (ör. `x: Tip = ...`)"));
            }
        }
        errs
    }

    pub fn bound_error(&self, p: &Program, o: &Obligation) -> Diag {
        let t = self.full(&o.ty);
        let b = match &o.bound {
            Bound::Trait(i, a) => Bound::Trait(*i, a.iter().map(|x| self.full(x)).collect()),
            Bound::Fn { once, params, ret } => {
                Bound::Fn { once: *once, params: params.iter().map(|x| self.full(x)).collect(), ret: self.full(ret) }
            }
            b => b.clone(),
        };
        let (ts, bs) = (p.show(&t), p.show_bound(&b, &t));
        let d = Diag::error("E0203", o.span, format!("'{ts}' tipi '{bs}' sınırını sağlamıyor"));
        match (&o.bound, &t) {
            (Bound::Trait(i, _), Ty::Adt(..)) if ["Show", "Eq", "Ord", "Clone", "Hash", "Default"].contains(&&*p.traits[*i].name) => {
                d.help(format!("tanıma `: {}` ekleyin ya da trait'i elle uygulayın", p.traits[*i].name))
            }
            (Bound::Trait(..), Ty::Param(_, n)) => d.help(format!("generic parametreye sınır ekleyin: [{n}: {bs}]")),
            (Bound::Owned | Bound::Send, _) => d.help("değer ödünç alınmış referans içermemeli; `move` ile sahipliği geçirin veya `Shared[T]` kullanın"),
            (Bound::SendRef, _) => d.help("ham işaretçi ve `Future` iş parçacıkları arasında paylaşılamaz; generic parametreye `SendRef` sınırı ekleyin"),
            _ => d,
        }
    }

    /// Bekleyen trait sınırlarındaki tamsayı sabitlerini Int yapar (tip hemen gerektiğinde).
    pub fn default_pending_ints(&mut self) {
        let v: Vec<Ty> = self.obls.iter().filter(|o| matches!(o.bound, Bound::Trait(..))).map(|o| self.sh(&o.ty)).collect();
        for t in v {
            if self.is_int_lit(&t) {
                self.unify(&t, &INT);
            }
        }
    }

    /// Kalan tamsayı sabitlerini Int yapar.
    pub fn default_ints(&mut self) {
        for i in 0..self.slots.len() {
            if matches!(self.slots[i], Slot::IntLit) {
                self.set(i as u32, Slot::Bound(INT));
            }
        }
    }
}
