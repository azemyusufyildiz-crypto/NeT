//! HIR üzerinde gezinme yardımcıları ve kapanış yakalama kullanımı analizi.
use crate::check::is_place;
use crate::diag::Span;
use crate::hir::*;
use crate::types::*;

pub fn children<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    match &e.k {
        EK::Field(a, _) | EK::Deref(a) | EK::Ref(_, a) | EK::Unary(_, a) | EK::Cast(a) | EK::Repeat(a, _) | EK::Loop(a)
        | EK::ToDyn(a) | EK::ToDynFn(a) | EK::Await(a) => f(a),
        EK::ArrIndex(a, b) | EK::Binary(_, a, b) | EK::Assign(a, b) | EK::AssignOp(_, a, b) | EK::While(a, b) => {
            f(a);
            f(b);
        }
        EK::Call(_, _, v) | EK::Tuple(v) => v.iter().for_each(f),
        EK::CallValue { f: g, args, .. } => {
            f(g);
            args.iter().for_each(f);
        }
        EK::Adt(_, v, b) => {
            v.iter().for_each(|x| f(&x.1));
            if let Some(b) = b {
                f(b);
            }
        }
        EK::If(a, b, c) => {
            f(a);
            f(b);
            if let Some(c) = c {
                f(c);
            }
        }
        EK::Match(s, arms) => {
            f(s);
            for a in arms {
                if let Some(g) = &a.guard {
                    f(g);
                }
                f(&a.body);
            }
        }
        EK::Block(ss, t) => {
            for s in ss {
                match s {
                    Stmt::Let(_, e, els) => {
                        f(e);
                        if let Some(x) = els {
                            f(x);
                        }
                    }
                    Stmt::Expr(e) => f(e),
                }
            }
            if let Some(t) = t {
                f(t);
            }
        }
        EK::Return(Some(a)) | EK::Break(Some(a), _) => f(a),
        _ => {}
    }
}

pub fn each<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    f(e);
    children(e, &mut |c| each(c, f));
}

fn pat_types(p: &mut Pat, f: &mut dyn FnMut(&mut Ty, Span)) {
    f(&mut p.ty, p.span);
    match &mut p.k {
        PK::Deref(q) => pat_types(q, f),
        PK::Variant(_, v) | PK::Tuple(v) | PK::Or(v) => v.iter_mut().for_each(|q| pat_types(q, f)),
        _ => {}
    }
}

/// Ağaçtaki tüm tiplere `f` uygular (çıkarım sonuçlarını yerleştirmek için).
pub fn types_mut(e: &mut Expr, f: &mut dyn FnMut(&mut Ty, Span)) {
    let s = e.span;
    f(&mut e.ty, s);
    match &mut e.k {
        EK::Field(a, _) | EK::Deref(a) | EK::Ref(_, a) | EK::Unary(_, a) | EK::Cast(a) | EK::Repeat(a, _) | EK::Loop(a)
        | EK::ToDyn(a) | EK::ToDynFn(a) | EK::Await(a) => types_mut(a, f),
        EK::ArrIndex(a, b) | EK::Binary(_, a, b) | EK::Assign(a, b) | EK::AssignOp(_, a, b) | EK::While(a, b) => {
            types_mut(a, f);
            types_mut(b, f);
        }
        EK::Call(_, sub, v) => {
            sub.iter_mut().for_each(|t| f(t, s));
            v.iter_mut().for_each(|x| types_mut(x, f));
        }
        EK::Tuple(v) => v.iter_mut().for_each(|x| types_mut(x, f)),
        EK::CallValue { f: g, args, .. } => {
            types_mut(g, f);
            args.iter_mut().for_each(|x| types_mut(x, f));
        }
        EK::Adt(_, v, b) => {
            v.iter_mut().for_each(|x| types_mut(&mut x.1, f));
            if let Some(b) = b {
                types_mut(b, f);
            }
        }
        EK::If(a, b, c) => {
            types_mut(a, f);
            types_mut(b, f);
            if let Some(c) = c {
                types_mut(c, f);
            }
        }
        EK::Match(sc, arms) => {
            types_mut(sc, f);
            for a in arms {
                pat_types(&mut a.pat, f);
                if let Some(g) = &mut a.guard {
                    types_mut(g, f);
                }
                types_mut(&mut a.body, f);
            }
        }
        EK::Block(ss, t) => {
            for st in ss {
                match st {
                    Stmt::Let(p, e, els) => {
                        pat_types(p, f);
                        types_mut(e, f);
                        if let Some(x) = els {
                            types_mut(x, f);
                        }
                    }
                    Stmt::Expr(e) => types_mut(e, f),
                }
            }
            if let Some(t) = t {
                types_mut(t, f);
            }
        }
        EK::Return(Some(a)) | EK::Break(Some(a), _) => types_mut(a, f),
        _ => {}
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Use {
    Read,
    Mut,
    Move,
}

type Env<'a> = &'a [(Ty, Bound)];

/// Yerel değişkenlerin nasıl kullanıldığını (okuma, değiştirme, taşıma) bildirir.
pub fn uses(p: &Program, env: Env, e: &Expr, f: &mut dyn FnMut(LocalId, Use, Span)) {
    if is_place(e) {
        let u = if p.is_copy(&e.ty, env) { Use::Read } else { Use::Move };
        return place(p, env, e, u, f);
    }
    match &e.k {
        EK::Ref(m, a) => sub(p, env, a, if *m { Use::Mut } else { Use::Read }, f),
        EK::Assign(a, b) => {
            uses(p, env, b, f);
            sub(p, env, a, Use::Mut, f);
        }
        EK::AssignOp(_, a, b) => {
            uses(p, env, b, f);
            sub(p, env, a, Use::Mut, f);
        }
        EK::CallValue { f: g, args, once } => {
            args.iter().for_each(|x| uses(p, env, x, f));
            sub(p, env, g, if *once { Use::Move } else { Use::Mut }, f);
        }
        EK::Match(s, arms) => {
            let u = arms.iter().map(|a| pat_use(p, env, &a.pat)).max().unwrap_or(Use::Read);
            sub(p, env, s, u, f);
            for a in arms {
                if let Some(g) = &a.guard {
                    uses(p, env, g, f);
                }
                uses(p, env, &a.body, f);
            }
        }
        EK::Block(ss, t) => {
            for s in ss {
                match s {
                    Stmt::Let(q, e, els) => {
                        sub(p, env, e, pat_use(p, env, q), f);
                        if let Some(x) = els {
                            uses(p, env, x, f);
                        }
                    }
                    Stmt::Expr(e) => {
                        if is_place(e) {
                            place(p, env, e, Use::Read, f)
                        } else {
                            uses(p, env, e, f)
                        }
                    }
                }
            }
            if let Some(t) = t {
                uses(p, env, t, f);
            }
        }
        EK::Closure(id) => {
            for c in &p.closures[*id].captures {
                let u = match c.by_ref {
                    Some(true) => Use::Mut,
                    Some(false) => Use::Read,
                    None if p.is_copy(&c.ty, env) => Use::Read,
                    None => Use::Move,
                };
                f(c.local, u, e.span);
            }
        }
        // Yer olmayan taban üzerinde alan erişimi (geçici değer).
        EK::Field(a, _) => uses(p, env, a, f),
        _ => children(e, &mut |c| uses(p, env, c, f)),
    }
}

fn sub(p: &Program, env: Env, e: &Expr, u: Use, f: &mut dyn FnMut(LocalId, Use, Span)) {
    if is_place(e) { place(p, env, e, u, f) } else { uses(p, env, e, f) }
}

fn place(p: &Program, env: Env, e: &Expr, u: Use, f: &mut dyn FnMut(LocalId, Use, Span)) {
    match &e.k {
        EK::Local(l) => f(*l, u, e.span),
        EK::Field(b, _) => sub(p, env, b, u, f),
        EK::ArrIndex(b, i) => {
            sub(p, env, b, u, f);
            uses(p, env, i, f);
        }
        EK::Deref(b) => {
            let u2 = if matches!(b.ty, Ty::Ref(true, _)) && u == Use::Mut { Use::Mut } else { Use::Read };
            sub(p, env, b, u2, f)
        }
        _ => uses(p, env, e, f),
    }
}

pub fn pat_use(p: &Program, env: Env, q: &Pat) -> Use {
    match &q.k {
        PK::Bind(_, BindMode::Value) => if p.is_copy(&q.ty, env) { Use::Read } else { Use::Move },
        PK::Bind(_, BindMode::Ref(m)) => if *m { Use::Mut } else { Use::Read },
        PK::Deref(x) => pat_use(p, env, x),
        PK::Variant(_, v) | PK::Tuple(v) | PK::Or(v) => v.iter().map(|x| pat_use(p, env, x)).max().unwrap_or(Use::Read),
        _ => Use::Read,
    }
}
