//! MIR: kontrol akış grafiği (CFG) üzerinde sade ara gösterim.
//! Ödünç denetimi ve kod üretimi bu gösterim üzerinde çalışır.
use crate::ast::{BinOp, UnOp};
use crate::diag::Span;
use crate::lexer::Name;
use crate::types::*;
use std::rc::Rc;

pub type Local = usize;
pub type Bb = usize;

#[derive(Clone, Debug)]
pub struct LocalDecl {
    pub ty: Ty,
    /// Kullanıcı değişkeni ise adı.
    pub name: Option<Name>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Proj {
    Deref,
    Field(usize),
    /// Enum varyantının alanı.
    Variant(usize, usize),
    /// Sabit dizi elemanı; indeks bir yereldir ve sınırı önceden denetlenmiştir.
    Index(Local),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub local: Local,
    pub proj: Vec<Proj>,
}

impl Place {
    pub fn local(l: Local) -> Place {
        Place { local: l, proj: vec![] }
    }
    pub fn with(&self, p: Proj) -> Place {
        let mut r = self.clone();
        r.proj.push(p);
        r
    }
}

#[derive(Clone, Debug)]
pub enum Operand {
    Copy(Place),
    Move(Place),
    Int(i128, Ty),
    Float(f64, Ty),
    Bool(bool),
    Char(char),
    Str(Rc<str>),
    /// Sıfır boyutlu.
    Zst(Ty),
}

#[derive(Clone, Debug)]
pub enum Agg {
    Adt(usize),
    Tuple,
    Closure(ClosureId),
}

#[derive(Clone, Debug)]
pub enum Rvalue {
    Use(Operand),
    Ref(bool, Place),
    Binary(BinOp, Operand, Operand, Ty),
    Unary(UnOp, Operand, Ty),
    Cast(Operand, Ty),
    Agg(Agg, Vec<Operand>),
    Repeat(Operand, u64),
    /// Enum varyant numarası (Int).
    Discr(Place),
    ToDyn(Operand, Ty),
    ToDynFn(Operand, Ty),
}

#[derive(Clone, Debug)]
pub enum StmtK {
    Assign(Place, Rvalue),
    Call { f: FnId, substs: Vec<Ty>, args: Vec<Operand>, dest: Place },
    CallValue { f: Place, ty: Ty, args: Vec<Operand>, dest: Place, once: bool },
    /// Değeri (hâlâ geçerliyse) yok et.
    Drop(Place),
    /// Desenle parçaları taşınan yer artık geçersiz.
    Consumed(Place),
    StorageDead(Local),
    /// `idx` < `len` denetimi.
    Bounds(Local, u64),
    /// Future'ı bir adım ilerlet: dest: Bool
    Poll { fut: Place, dest: Place },
    /// Biten Future'ın sonucunu al.
    Take { fut: Place, dest: Place },
    Nop,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub k: StmtK,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Term {
    Goto(Bb),
    If(Operand, Bb, Bb),
    Return,
    Unreachable,
    /// async: durakla. (devam, iptal)
    Suspend(Bb, Bb),
}

impl Term {
    pub fn succ(&self) -> Vec<Bb> {
        match self {
            Term::Goto(b) => vec![*b],
            Term::If(_, a, b) | Term::Suspend(a, b) => vec![*a, *b],
            _ => vec![],
        }
    }
}

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub term: Term,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Body {
    /// 0: dönüş değeri; sonra parametreler; sonra diğerleri.
    pub locals: Vec<LocalDecl>,
    pub nargs: usize,
    pub blocks: Vec<Block>,
    pub is_async: bool,
    /// Kapanış gövdesi mi? (1. parametre: ortam işaretçisi)
    pub closure: Option<ClosureId>,
    pub span: Span,
    /// Derleyicinin eklediği kopyalar: yer ve tip.
    pub notes: Vec<(Span, String)>,
    /// Bunlardan koleksiyon kopyalayanlar; bool: döngü içinde mi?
    pub heavy: Vec<(Span, String, bool)>,
}

/// Yerin tipi. `tys` yerel tiplerini verir.
pub fn place_ty(p: &Program, locals: &[LocalDecl], pl: &Place) -> Ty {
    let mut t = locals[pl.local].ty.clone();
    for x in &pl.proj {
        t = proj_ty(p, &t, x);
    }
    t
}

pub fn proj_ty(p: &Program, t: &Ty, x: &Proj) -> Ty {
    match (x, t) {
        (Proj::Deref, Ty::Ref(_, t) | Ty::Ptr(t)) => (**t).clone(),
        (Proj::Field(i), Ty::Tuple(v)) => v[*i].clone(),
        (Proj::Field(i), Ty::Adt(a, s)) => p.adts[*a].variants[0].fields[*i].ty.subst(s),
        (Proj::Field(i), Ty::Closure(c, s)) => p.closures[*c].captures[*i].ty.subst(s),
        (Proj::Variant(v, i), Ty::Adt(a, s)) => p.adts[*a].variants[*v].fields[*i].ty.subst(s),
        (Proj::Index(_), Ty::Array(t, _)) => (**t).clone(),
        _ => Ty::Error,
    }
}
