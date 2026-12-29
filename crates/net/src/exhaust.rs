//! Desen eşleştirmede eksiksizlik ve erişilemez dal denetimi (Maranget'in "useful" algoritması).
use crate::diag::{Diag, Span};
use crate::hir::*;
use crate::types::*;

pub fn check(p: &mut Program, root: &Expr) {
    let mut ds = vec![];
    crate::walk::each(root, &mut |e| match &e.k {
        EK::Match(s, arms) => {
            let mut rows: Vec<Vec<Pat>> = vec![];
            for a in arms {
                let row = vec![a.pat.clone()];
                if a.span != e.span && !has_err(&a.pat) && useful(p, &rows, &row).is_none() {
                    ds.push(Diag::warning("U0004", a.span, "bu dala hiçbir zaman ulaşılamaz; önceki dallar tüm durumları kapsıyor"));
                }
                if a.guard.is_none() {
                    rows.push(row);
                }
            }
            if arms.iter().all(|a| !has_err(&a.pat)) && s.ty != Ty::Error {
                if let Some(w) = useful(p, &rows, &[wild(&s.ty, s.span)]) {
                    ds.push(
                        Diag::error("E0301", s.span, format!("match tüm durumları kapsamıyor: '{}' ele alınmamış", w[0]))
                            .help("eksik dalı ya da `_ => ...` dalını ekleyin"),
                    );
                }
            }
        }
        EK::Block(ss, _) => {
            for s in ss {
                if let Stmt::Let(pt, _, None) = s {
                    if !has_err(pt) && !matches!(pt.k, PK::Bind(..)) {
                        if let Some(w) = useful(p, &[vec![pt.clone()]], &[wild(&pt.ty, pt.span)]) {
                            ds.push(
                                Diag::error("E0301", pt.span, format!("let deseni her değere uymaz: '{}' ele alınmamış", w[0]))
                                    .help("`let desen = değer else { return }` ya da `match` kullanın"),
                            );
                        }
                    }
                }
            }
        }
        _ => {}
    });
    p.diags.extend(ds);
}

fn has_err(p: &Pat) -> bool {
    p.ty == Ty::Error
        || match &p.k {
            PK::Deref(q) => has_err(q),
            PK::Variant(_, v) | PK::Tuple(v) | PK::Or(v) => v.iter().any(has_err),
            _ => false,
        }
}

fn wild(t: &Ty, s: Span) -> Pat {
    Pat { k: PK::Wild, ty: t.clone(), span: s }
}

#[derive(Clone, PartialEq, Debug)]
enum Ctor {
    Variant(usize),
    Tuple,
    Bool(bool),
    Range(i128, i128),
    Str(String),
    Float(u64),
    /// Sonsuz tiplerde "geri kalan her şey".
    Other,
}

fn is_wild(p: &Pat) -> bool {
    matches!(p.k, PK::Wild | PK::Bind(..))
}

/// Satırdaki ilk desen `c` kurucusuna uyuyorsa alt desenleri açar.
fn specialize(row: &[Pat], c: &Ctor, ftys: &[Ty], out: &mut Vec<Vec<Pat>>) {
    let h = &row[0];
    let with = |mut v: Vec<Pat>| {
        v.extend_from_slice(&row[1..]);
        v
    };
    match (&h.k, c) {
        (PK::Wild | PK::Bind(..), _) => out.push(with(ftys.iter().map(|t| wild(t, h.span)).collect())),
        (PK::Or(v), _) => {
            for q in v {
                let mut r = vec![q.clone()];
                r.extend_from_slice(&row[1..]);
                specialize(&r, c, ftys, out);
            }
        }
        (PK::Variant(i, v), Ctor::Variant(j)) if i == j => out.push(with(v.clone())),
        (PK::Tuple(v), Ctor::Tuple) => out.push(with(v.clone())),
        (PK::Deref(q), Ctor::Tuple) => out.push(with(vec![(**q).clone()])),
        (PK::Bool(a), Ctor::Bool(b)) if a == b => out.push(with(vec![])),
        (PK::Int(n), Ctor::Range(a, b)) if n <= a && b <= n => out.push(with(vec![])),
        (PK::Char(n), Ctor::Range(a, b)) if *n as i128 <= *a && *b <= *n as i128 => out.push(with(vec![])),
        (PK::Range(x, y), Ctor::Range(a, b)) if x <= a && b <= y => out.push(with(vec![])),
        (PK::Str(s), Ctor::Str(t)) if **s == **t => out.push(with(vec![])),
        (PK::Float(f), Ctor::Float(g)) if f.to_bits() == *g => out.push(with(vec![])),
        _ => {}
    }
}

fn bounds(p: &Pat, v: &mut Vec<(i128, i128)>) {
    match &p.k {
        PK::Int(n) => v.push((*n, *n)),
        PK::Char(c) => v.push((*c as i128, *c as i128)),
        PK::Range(a, b) => v.push((*a, *b)),
        PK::Or(q) => q.iter().for_each(|x| bounds(x, v)),
        _ => {}
    }
}
fn lits(p: &Pat, v: &mut Vec<Ctor>) {
    let c = match &p.k {
        PK::Str(s) => Ctor::Str(s.to_string()),
        PK::Float(f) => Ctor::Float(f.to_bits()),
        PK::Or(q) => return q.iter().for_each(|x| lits(x, v)),
        _ => return,
    };
    if !v.contains(&c) {
        v.push(c);
    }
}

fn ctors(p: &Program, t: &Ty, heads: &[&Pat]) -> Vec<(Ctor, Vec<Ty>)> {
    match t {
        Ty::Adt(i, a) if !p.is_lang(*i, "String") => p.adts[*i]
            .variants
            .iter()
            .enumerate()
            .map(|(k, v)| (Ctor::Variant(k), v.fields.iter().map(|f| f.ty.subst(a)).collect()))
            .collect(),
        Ty::Tuple(v) => vec![(Ctor::Tuple, v.clone())],
        Ty::Ref(_, t) => vec![(Ctor::Tuple, vec![(**t).clone()])],
        Ty::Bool => vec![(Ctor::Bool(false), vec![]), (Ctor::Bool(true), vec![])],
        Ty::Int(_) | Ty::Char => {
            let (lo, hi) = if let Ty::Int(k) = t { k.range() } else { (0, 0x10FFFF) };
            let mut bs = vec![];
            heads.iter().for_each(|h| bounds(h, &mut bs));
            let mut cuts = vec![lo];
            for (a, b) in bs {
                cuts.push(a);
                cuts.push(b + 1);
            }
            cuts.retain(|c| *c >= lo && *c <= hi);
            cuts.sort();
            cuts.dedup();
            (0..cuts.len()).map(|i| (Ctor::Range(cuts[i], cuts.get(i + 1).map_or(hi, |x| x - 1)), vec![])).collect()
        }
        _ => {
            let mut v = vec![];
            heads.iter().for_each(|h| lits(h, &mut v));
            v.push(Ctor::Other);
            v.into_iter().map(|c| (c, vec![])).collect()
        }
    }
}

fn describe(p: &Program, t: &Ty, c: &Ctor, sub: &[String]) -> String {
    match (c, t) {
        (Ctor::Variant(i), Ty::Adt(a, _)) => {
            let ad = &p.adts[*a];
            if !ad.is_enum {
                return format!("{} {{ .. }}", ad.name);
            }
            let n = &ad.variants[*i].name;
            if sub.is_empty() { n.to_string() } else { format!("{n}({})", sub.join(", ")) }
        }
        (Ctor::Tuple, Ty::Ref(..)) => sub[0].clone(),
        (Ctor::Tuple, _) => format!("({})", sub.join(", ")),
        (Ctor::Bool(b), _) => b.to_string(),
        (Ctor::Range(a, b), Ty::Char) if a == b => char::from_u32(*a as u32).map_or("_".into(), |c| format!("'{c}'")),
        (Ctor::Range(a, b), Ty::Int(k)) => {
            let (lo, hi) = k.range();
            if a == b {
                a.to_string()
            } else if *a == lo && *b == hi {
                "_".into()
            } else {
                format!("{a}..={b}")
            }
        }
        _ => "_".into(),
    }
}

/// `q`, önceki satırların kapsamadığı bir değere uyuyorsa örnek bir tanık döndürür.
fn useful(p: &Program, rows: &[Vec<Pat>], q: &[Pat]) -> Option<Vec<String>> {
    let Some(h) = q.first() else {
        return if rows.is_empty() { Some(vec![]) } else { None };
    };
    if is_wild(h) && rows.iter().all(|r| is_wild(&r[0])) {
        // Sütun hiç ayrım yapmıyor. (Varyantsız enum'un değeri yoktur.)
        if let Ty::Adt(i, _) = &h.ty {
            if p.adts[*i].is_enum && p.adts[*i].variants.is_empty() {
                return None;
            }
        }
        let rest: Vec<Vec<Pat>> = rows.iter().map(|r| r[1..].to_vec()).collect();
        let mut w = useful(p, &rest, &q[1..])?;
        w.insert(0, "_".into());
        return Some(w);
    }
    let mut heads: Vec<&Pat> = rows.iter().map(|r| &r[0]).collect();
    heads.push(h);
    for (c, ftys) in ctors(p, &h.ty, &heads) {
        let mut qs = vec![];
        specialize(q, &c, &ftys, &mut qs);
        if qs.is_empty() {
            continue;
        }
        let mut rs = vec![];
        rows.iter().for_each(|r| specialize(r, &c, &ftys, &mut rs));
        for qq in qs {
            if let Some(mut w) = useful(p, &rs, &qq) {
                let rest = w.split_off(ftys.len());
                let mut out = vec![describe(p, &h.ty, &c, &w)];
                out.extend(rest);
                return Some(out);
            }
        }
    }
    None
}
