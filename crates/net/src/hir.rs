//! Tipli ara gösterim (HIR): isimler çözülmüş, tüm örtük dönüşümler açık.
use crate::ast::{BinOp, UnOp};
use crate::diag::Span;
use crate::lexer::Name;
use crate::types::*;
use std::rc::Rc;

pub type LocalId = usize;

#[derive(Clone, Debug)]
pub struct Local {
    pub name: Name,
    pub ty: Ty,
    pub mutable: bool,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Body {
    pub locals: Vec<Local>,
    /// (yerel, parametre deseni) — desen basit bir isimse None.
    pub params: Vec<LocalId>,
    pub value: Expr,
    pub closures: Vec<(ClosureId, Vec<LocalId>, Expr)>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub k: EK,
    pub ty: Ty,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum EK {
    Int(i128),
    Float(f64),
    Bool(bool),
    Char(char),
    Str(Rc<str>),
    /// Sıfır boyutlu değer: `()` ya da fonksiyon öğesi.
    Zst,
    Local(LocalId),
    Field(Box<Expr>, usize),
    Deref(Box<Expr>),
    ArrIndex(Box<Expr>, Box<Expr>),
    Ref(bool, Box<Expr>),
    Call(FnId, Vec<Ty>, Vec<Expr>),
    CallValue { f: Box<Expr>, args: Vec<Expr>, once: bool },
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Cast(Box<Expr>),
    Assign(Box<Expr>, Box<Expr>),
    AssignOp(BinOp, Box<Expr>, Box<Expr>),
    Adt(usize, Vec<(usize, Expr)>, Option<Box<Expr>>),
    Tuple(Vec<Expr>),
    Repeat(Box<Expr>, u64),
    If(Box<Expr>, Box<Expr>, Option<Box<Expr>>),
    While(Box<Expr>, Box<Expr>),
    Loop(Box<Expr>),
    Match(Box<Expr>, Vec<Arm>),
    Block(Vec<Stmt>, Option<Box<Expr>>),
    Closure(ClosureId),
    Return(Option<Box<Expr>>),
    /// Sayı: kaç iç döngü atlanır (0: en içteki).
    Break(Option<Box<Expr>>, usize),
    Continue(usize),
    ToDyn(Box<Expr>),
    ToDynFn(Box<Expr>),
    Await(Box<Expr>),
    Error,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    /// Son alan: `let ... else` gövdesi.
    Let(Pat, Expr, Option<Expr>),
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub struct Arm {
    pub pat: Pat,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Pat {
    pub k: PK,
    pub ty: Ty,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindMode {
    Value,
    Ref(bool),
}

#[derive(Clone, Debug)]
pub enum PK {
    Wild,
    Bind(LocalId, BindMode),
    Int(i128),
    Float(f64),
    Bool(bool),
    Char(char),
    Str(Rc<str>),
    Range(i128, i128),
    /// Referansın arkasına bak.
    Deref(Box<Pat>),
    /// (varyant, alan desenleri)
    Variant(usize, Vec<Pat>),
    Tuple(Vec<Pat>),
    Or(Vec<Pat>),
}
