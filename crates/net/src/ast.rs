//! Soyut sözdizimi ağacı.
use crate::diag::Span;
use crate::lexer::{Name, Token};
use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct Ident {
    pub name: Name,
    pub span: Span,
}

impl std::fmt::Display for Ident {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

#[derive(Clone, Debug)]
pub struct TypeExpr {
    pub kind: TyK,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TyK {
    /// `a.b.Ad[T, U]`
    Path(Vec<Name>, Vec<TypeExpr>),
    SelfTy,
    Ref(bool, Box<TypeExpr>),
    Ptr(Box<TypeExpr>),
    Tuple(Vec<TypeExpr>),
    Array(Box<TypeExpr>, u64),
    /// `[T]`; yalnızca `&[T]` ve `~[T]` içinde geçerlidir.
    Slice(Box<TypeExpr>),
    /// `Self.Ad`: ilişkili tip.
    SelfAssoc(Name),
    /// `Trait[Ad = T]` içindeki bağlama.
    Bind(Ident, Box<TypeExpr>),
    Fn(Vec<TypeExpr>, Box<TypeExpr>),
    Dyn(Box<TypeExpr>),
    Infer,
}

#[derive(Clone, Debug)]
pub enum BoundExpr {
    Trait(TypeExpr),
    Fn { once: bool, params: Vec<TypeExpr>, ret: TypeExpr },
}

#[derive(Clone, Debug)]
pub struct GenericParam {
    pub name: Ident,
    pub bounds: Vec<BoundExpr>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add, Sub, Mul, Div, Rem, And, Or, BitAnd, BitOr, BitXor, Shl, Shr, Eq, Ne, Lt, Le, Gt, Ge,
}

impl BinOp {
    pub fn is_cmp(self) -> bool {
        use BinOp::*;
        matches!(self, Eq | Ne | Lt | Le | Gt | Ge)
    }
    pub fn text(self) -> &'static str {
        use BinOp::*;
        match self {
            Add => "+", Sub => "-", Mul => "*", Div => "/", Rem => "%", And => "and", Or => "or", BitAnd => "&",
            BitOr => "|", BitXor => "^", Shl => "<<", Shr => ">>", Eq => "==", Ne => "!=", Lt => "<", Le => "<=",
            Gt => ">", Ge => ">=",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprK,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum InterpPart {
    Lit(String),
    Expr(Expr, String),
}

#[derive(Clone, Debug)]
pub enum ExprK {
    Int(i128),
    Float(f64),
    Str(Rc<str>),
    Interp(Vec<InterpPart>),
    Char(char),
    Bool(bool),
    Name(Name),
    SelfVal,
    /// `List[Int]` ya da `Self` gibi ifade konumunda tip.
    Type(TypeExpr),
    Field(Box<Expr>, Ident),
    Index(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    Macro(Ident, Vec<Vec<Token>>),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Assign(Option<BinOp>, Box<Expr>, Box<Expr>),
    Ref(bool, Box<Expr>),
    Deref(Box<Expr>),
    Cast(Box<Expr>, TypeExpr),
    Range(Box<Expr>, Box<Expr>, bool),
    /// `s[1..]` aralığının yazılmamış sonu.
    End,
    /// `x = f() else return`: `Some`/`Ok` içindeki değer, yoksa `else` gövdesi.
    OrElse(Box<Expr>, Box<Expr>),
    Try(Box<Expr>),
    Await(Box<Expr>),
    Tuple(Vec<Expr>),
    List(Vec<Expr>),
    Repeat(Box<Expr>, u64),
    Struct(TypeExpr, Vec<(Ident, Expr)>, Option<Box<Expr>>),
    If(Box<Expr>, Box<Expr>, Option<Box<Expr>>),
    IfLet(Pat, Box<Expr>, Box<Expr>, Option<Box<Expr>>),
    While(Box<Expr>, Box<Expr>),
    WhileLet(Pat, Box<Expr>, Box<Expr>),
    Loop(Box<Expr>),
    For(Pat, Box<Expr>, Box<Expr>),
    Match(Box<Expr>, Vec<Arm>),
    Block(Block),
    Unsafe(Block),
    Closure { mv: bool, params: Vec<(Pat, Option<TypeExpr>)>, ret: Option<TypeExpr>, body: Box<Expr> },
    Return(Option<Box<Expr>>),
    Break(Option<Box<Expr>>),
    Continue(Option<Ident>),
    /// `dis: for ...`: `break dis` ve `continue dis` ile adı verilen döngü.
    Label(Name, Box<Expr>),
    Error,
}

#[derive(Clone, Debug)]
pub struct Arm {
    pub pat: Pat,
    pub guard: Option<Expr>,
    pub body: Expr,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Let { pat: Pat, mutable: bool, ty: Option<TypeExpr>, init: Expr, els: Option<Expr>, span: Span },
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub struct Pat {
    pub kind: PatK,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum PatK {
    Wild,
    /// Bağlama; bool: `var` ile değiştirilebilir.
    Bind(Name, bool),
    Int(i128),
    Float(f64),
    Str(Rc<str>),
    Char(char),
    Bool(bool),
    Range(i128, i128, bool, bool),
    /// `Yol(alt, ...)`; parantezsizse None.
    Variant(Vec<Name>, Option<Vec<Pat>>),
    Struct(Vec<Name>, Vec<(Ident, Pat)>, bool),
    Tuple(Vec<Pat>),
    Or(Vec<Pat>),
    /// `Ad(a, ..)`: varyantın kalan alanları.
    Rest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelfKind {
    Value,
    Ref,
    Mut,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: Ident,
    pub mutable: bool,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug)]
pub struct FnDecl {
    pub name: Ident,
    pub is_pub: bool,
    pub attrs: Vec<Name>,
    pub is_async: bool,
    pub is_unsafe: bool,
    /// `extern "C"` ya da `extern "intrinsic"`.
    pub ext: Option<Name>,
    pub generics: Vec<GenericParam>,
    pub self_kind: Option<SelfKind>,
    pub self_mutable: bool,
    pub params: Vec<Param>,
    pub ret: Option<TypeExpr>,
    pub from: Option<Vec<Ident>>,
    pub body: Option<Block>,
    /// Fonksiyon dışına yazılmış deyimlerden oluşan `main`.
    pub script: bool,
    pub doc: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct FieldDecl {
    pub name: Ident,
    pub ty: TypeExpr,
    pub is_pub: bool,
}

#[derive(Clone, Debug)]
pub struct TypeDecl {
    pub name: Ident,
    pub is_pub: bool,
    pub is_enum: bool,
    pub generics: Vec<GenericParam>,
    pub derives: Vec<Ident>,
    /// Struct için tek "varyant".
    pub variants: Vec<(Ident, Vec<FieldDecl>)>,
    pub doc: String,
}

/// `type Ad[T] = Tip`
#[derive(Clone, Debug)]
pub struct AliasDecl {
    pub name: Ident,
    pub is_pub: bool,
    pub generics: Vec<GenericParam>,
    pub ty: TypeExpr,
    pub doc: String,
}

#[derive(Clone, Debug)]
pub struct TraitDecl {
    pub name: Ident,
    pub is_pub: bool,
    pub generics: Vec<GenericParam>,
    pub supers: Vec<TypeExpr>,
    /// `type Ad: Sınır` bildirimleri.
    pub assoc: Vec<GenericParam>,
    /// Parametrelerin, sonra ilişkili tiplerin varsayılanları.
    pub defaults: Vec<Option<TypeExpr>>,
    pub methods: Vec<Rc<FnDecl>>,
    pub doc: String,
}

#[derive(Clone, Debug)]
pub struct ImplDecl {
    pub is_unsafe: bool,
    pub generics: Vec<GenericParam>,
    pub trait_: Option<TypeExpr>,
    pub self_ty: TypeExpr,
    /// `type Ad = T` tanımları.
    pub assoc: Vec<(Ident, TypeExpr)>,
    pub methods: Vec<Rc<FnDecl>>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum UseKind {
    /// `use a.b` / `use a.b as c`
    Single(Option<Ident>),
    /// `use a.{x, y}`
    Items(Vec<Ident>),
    Glob,
}

#[derive(Clone, Debug)]
pub struct UseDecl {
    pub path: Vec<Ident>,
    pub kind: UseKind,
    pub is_pub: bool,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ConstDecl {
    pub name: Ident,
    pub is_pub: bool,
    pub ty: Option<TypeExpr>,
    pub value: Expr,
}

#[derive(Clone, Debug)]
pub struct MacroDecl {
    pub name: Ident,
    pub is_pub: bool,
    pub params: Vec<Name>,
    pub variadic: bool,
    pub body: Vec<Token>,
}

#[derive(Clone, Debug)]
pub struct TestDecl {
    pub name: String,
    pub decl: Rc<FnDecl>,
}

#[derive(Clone, Debug)]
pub enum Item {
    Fn(Rc<FnDecl>),
    Type(Rc<TypeDecl>),
    Alias(Rc<AliasDecl>),
    Trait(Rc<TraitDecl>),
    Impl(Rc<ImplDecl>),
    Use(Rc<UseDecl>),
    Const(Rc<ConstDecl>),
    Macro(Rc<MacroDecl>),
    Test(Rc<TestDecl>),
}
