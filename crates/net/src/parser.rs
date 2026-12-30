//! Özyinelemeli inişli parser. Hata sonrası öğe/deyim düzeyinde toparlanır,
//! böylece tek seferde birden çok hata raporlanabilir.
//!
//! Bloklar girintiyle belirlenir. Kural tektir: bir satır, içinde bulunduğu bloğun
//! girintisinden (`indent`) daha içerideyse öncekinin devamı ya da yeni bir bloktur.
use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::lexer::{Name, StrPart, Token, T};
use std::rc::Rc;

pub struct Parser {
    toks: Vec<Token>,
    i: usize,
    pub errors: Vec<Diag>,
    /// `if x` gibi başlıklarda satır sonu ifadeyi her zaman bitirir.
    head: bool,
    /// Parantez içindeyken satır sonları anlamsızdır.
    paren: u32,
    /// İçinde bulunulan bloğun girintisi.
    indent: u32,
    /// Tek satırlık `if a: ...` gövdesindeyken alt satırdaki `else` dıştakine aittir.
    no_else: bool,
    comments: Vec<(u32, u32, String)>,
    /// Fonksiyon dışındaki deyimler; sonuncusu hatasız mı; `?` ve `await` geçiyor mu.
    top: (Vec<Stmt>, bool, bool, bool),
    depth: u32,
}

type R<X> = Result<X, ()>;

pub fn parse_file(lexed: &crate::lexer::Lexed) -> (Vec<Item>, Vec<Diag>) {
    let mut p = Parser::new(lexed.tokens.clone());
    p.comments = lexed
        .comments
        .iter()
        .filter(|c| c.text.starts_with("///"))
        .map(|c| (c.span.lo, c.span.hi, c.text[3..].trim().to_string()))
        .collect();
    let mut items = vec![];
    if !p.at_eof() {
        p.layout(false, &mut |p| p.item(&mut items));
    }
    while !p.at_eof() {
        // Fazladan kapanış parantezi ya da ilk satırdan daha soldaki bir satır.
        if p.tok().nl && !p.closer() {
            p.layout(false, &mut |p| p.item(&mut items));
        } else {
            p.expected("satır sonu");
            p.i += 1;
            p.sync();
        }
    }
    p.script(&mut items);
    (items, p.errors)
}

/// Tokenlarda (metin içi ifadeler dahil) `s` geçiyor mu?
fn mentions(ts: &[Token], s: &str) -> bool {
    ts.iter().any(|t| match &t.t {
        T::Sym(x) => *x == s,
        T::Str(ps) => ps.iter().any(|p| matches!(p, StrPart::Expr(e, _) if mentions(e, s))),
        _ => false,
    })
}
/// Her değere uyan desen mi?
fn plain(p: &Pat) -> bool {
    match &p.kind {
        PatK::Wild | PatK::Bind(..) => true,
        PatK::Tuple(v) => v.iter().all(plain),
        _ => false,
    }
}
/// `()!`
fn unit_result(span: Span) -> TypeExpr {
    let e = TypeExpr { kind: TyK::Path(vec!["Error".into()], vec![]), span };
    TypeExpr { kind: TyK::Path(vec!["Result".into()], vec![TypeExpr { kind: TyK::Tuple(vec![]), span }, e]), span }
}

fn upper(n: &str) -> bool {
    n.chars().next().is_some_and(|c| c.is_uppercase())
}

impl Parser {
    pub fn new(toks: Vec<Token>) -> Parser {
        Parser { toks, i: 0, errors: vec![], head: false, paren: 0, indent: 0, no_else: false, comments: vec![], depth: 0, top: Default::default() }
    }
    fn tok(&self) -> &Token {
        self.at(0)
    }
    fn at(&self, n: usize) -> &Token {
        &self.toks[(self.i + n).min(self.toks.len() - 1)]
    }
    fn at_eof(&self) -> bool {
        self.tok().t == T::Eof
    }
    fn is(&self, s: &str) -> bool {
        self.is_at(0, s)
    }
    fn is_at(&self, n: usize, s: &str) -> bool {
        matches!(self.at(n).t, T::Sym(x) if x == s)
    }
    fn ident_at(&self, n: usize) -> bool {
        matches!(self.at(n).t, T::Ident(_))
    }
    fn is_word(&self, w: &str) -> bool {
        let T::Ident(x) = &self.tok().t else { return false };
        &**x == w
    }
    fn eat(&mut self, s: &str) -> bool {
        let r = self.is(s);
        if r {
            self.i += 1;
        }
        r
    }
    fn span(&self) -> Span {
        self.tok().span
    }
    fn prev(&self) -> Span {
        self.toks[self.i.saturating_sub(1)].span
    }
    fn found(&self) -> String {
        match &self.tok().t {
            T::Ident(n) => format!("'{n}'"),
            T::Int(n) => format!("'{n}'"),
            T::Float(n) => format!("'{n}'"),
            T::Str(_) => "metin".into(),
            T::Char(_) => "karakter".into(),
            T::Sym(s) => format!("'{s}'"),
            T::Eof => "dosya sonu".into(),
        }
    }
    fn expected(&mut self, what: &str) {
        self.expected_or(what, self.tok().nl && !self.at_eof() && self.paren == 0)
    }
    /// `nl`: beklenen şey önceki satırın sonunda eksik.
    fn expected_or(&mut self, what: &str, nl: bool) {
        let m = format!("{what} bekleniyordu, {} bulundu", if nl { "satır sonu".into() } else { self.found() });
        let mut d = Diag::error("E0002", self.span(), m);
        let old = |n: usize| match &self.toks[self.i.saturating_sub(n)].t {
            T::Ident(w) => old_word(w),
            _ => None,
        };
        if self.is("{") || self.is("}") {
            d = d.help("süslü parantez yoktur: bloklar girintiyle, struct değerleri `Ad(alan: değer)` ile yazılır");
        } else if let Some(h) = old(0).or(old(1)) {
            d = d.help(h);
        }
        self.errors.push(d);
    }
    fn expect(&mut self, s: &'static str) -> R<()> {
        if self.eat(s) {
            return Ok(());
        }
        self.expected(&format!("'{s}'"));
        Err(())
    }
    fn ident(&mut self) -> R<Ident> {
        if let T::Ident(n) = &self.tok().t {
            let r = Ident { name: n.clone(), span: self.span() };
            self.i += 1;
            return Ok(r);
        }
        self.expected("isim");
        Err(())
    }

    // ---------------------------------------------------------------- yerleşim

    /// Sıradaki satır daha içeride mi, yani yeni bir blok mu açıyor?
    fn opens_block(&self) -> bool {
        self.tok().nl && self.tok().col > self.indent
    }
    /// Sıradaki token ifadeyi sürdürebilir mi?
    fn cont(&self) -> bool {
        !self.tok().nl || self.paren > 0 || (!self.head && self.tok().col > self.indent)
    }
    /// Açılmış bir paranteze ait olup bloğu bitiren token.
    fn closer(&self) -> bool {
        self.is(")") || self.is("]") || self.is(",")
    }
    /// Hatadan sonra bloğun bir sonraki satırına atlar.
    fn sync(&mut self) {
        while !self.at_eof() && !(self.tok().nl && self.tok().col <= self.indent && !self.closer()) {
            self.i += 1;
        }
    }
    /// Aynı girintideki satırları `f` ile ayrıştırır. `commas`: satır içinde virgülle de ayrılabilir.
    fn layout(&mut self, commas: bool, f: &mut dyn FnMut(&mut Self) -> R<()>) {
        let save = (self.indent, self.paren, self.head, self.no_else);
        let col = self.tok().col;
        loop {
            (self.indent, self.paren, self.head, self.no_else) = (col, 0, false, false);
            let start = self.i;
            let r = f(self);
            (self.indent, self.paren, self.head) = (col, 0, false);
            let comma = r.is_ok() && commas && self.eat(",");
            if r.is_err() || !(comma || self.tok().nl || self.closer()) {
                if r.is_ok() {
                    self.expected("yeni satır");
                }
                self.i += (self.i == start) as usize;
                self.sync();
            }
            if self.at_eof() || self.closer() || (self.tok().nl && self.tok().col < col) {
                break;
            }
            if self.tok().nl && self.tok().col > col {
                let s = self.span();
                self.errors.push(Diag::error("E0002", s, "beklenmeyen girinti").help("aynı bloğun satırları aynı hizada başlamalı"));
                self.sync();
                if self.at_eof() || self.tok().col < col {
                    break;
                }
            }
        }
        (self.indent, self.paren, self.head, self.no_else) = save;
    }
    /// Virgülle (parantez içinde) ayrılmış liste; kapanışı tüketir.
    fn list<X>(&mut self, close: &'static str, mut f: impl FnMut(&mut Self) -> R<X>) -> R<Vec<X>> {
        let save = (self.head, self.paren, self.no_else);
        (self.head, self.paren, self.no_else) = (false, 1, false);
        let mut v = vec![];
        let r = loop {
            if self.eat(close) {
                break Ok(v);
            }
            match f(self) {
                Ok(x) => v.push(x),
                Err(()) => break Err(()),
            }
            if !self.is(close) && !self.eat(",") {
                self.expected(&format!("',' veya '{close}'"));
                break Err(());
            }
        };
        (self.head, self.paren, self.no_else) = save;
        r
    }

    // ---------------------------------------------------------------- öğeler

    fn doc_before(&self, lo: u32) -> String {
        // Öğenin hemen üstündeki ardışık `///` satırları.
        let prev_end = if self.i == 0 { 0 } else { self.toks[self.i - 1].span.hi };
        self.comments.iter().filter(|c| c.0 >= prev_end && c.1 <= lo).map(|c| c.2.clone()).collect::<Vec<_>>().join("\n")
    }

    /// Sıradaki satır tanım değil de çalıştırılacak bir deyim mi?
    fn is_top_stmt(&self) -> bool {
        let opens = |n: usize| self.at(n).nl && self.at(n).t != T::Eof && self.at(n).col > self.indent && !self.is_at(n, ".");
        let x = match &self.tok().t {
            T::Sym(s) => {
                return match *s {
                    "pub" | "use" | "trait" | "const" | "macro" | "test" | "extern" | "async" | "@" | "&" | "~" | "*" | "dyn" | ")" | "]" | "}" | "{" | "," => false,
                    "unsafe" => self.is_at(1, ":") || opens(1),
                    // `[T] Kutu[T]: Tr` ile `[1, 2].iter()`
                    "[" => self.close_at(0).is_none_or(|c| {
                        let n = self.at(c + 1);
                        n.nl || !(matches!(&n.t, T::Ident(x) if upper(x)) || matches!(n.t, T::Sym("&" | "~" | "*" | "(" | "[" | "dyn")))
                    }),
                    "(" => self.close_at(0).is_none_or(|c| !self.is_at(c + 1, ":") && !opens(c + 1)),
                    _ => true,
                };
            }
            T::Ident(x) if &**x == "type" => return !self.ident_at(1),
            T::Ident(x) => x,
            _ => return true,
        };
        let (mut k, mut last) = (1, x);
        while self.is_at(k, ".") && !self.at(k).nl {
            let T::Ident(n) = &self.at(k + 1).t else { break };
            last = n;
            k += 2;
        }
        let mut after = k;
        if self.is_at(k, "[") && !self.at(k).nl {
            let Some(c) = self.close_at(k) else { return true };
            after = c + 1;
        }
        if k == 1 && !upper(last) {
            if !self.is_at(after, "(") || self.at(after).nl {
                return true;
            }
            // `f(a: T)` ve `f(..) =` tanımdır; `f(x)` çağrıdır.
            let Some(c) = self.close_at(after) else { return false };
            let mut d = 0;
            let typed = (after..c).any(|n| {
                match self.at(n).t {
                    T::Sym("(" | "[") => d += 1,
                    T::Sym(")" | "]") => d -= 1,
                    _ => {}
                }
                d == 1 && self.is_at(n, ":") && self.ident_at(n - 1)
            });
            let from = matches!(&self.at(c + 1).t, T::Ident(x) if &**x == "from") && !self.at(c + 1).nl;
            return !(typed || from || opens(c + 1) || !self.at(c + 1).nl && (self.is_at(c + 1, "->") || self.is_at(c + 1, "=")));
        }
        !(self.is_at(after, ":") || opens(after) || upper(last) && (self.at(after).nl || self.at(after).t == T::Eof))
    }

    /// Fonksiyon dışındaki deyimleri `main` yapar.
    fn script(&mut self, out: &mut Vec<Item>) {
        let (stmts, ok, try_, is_async) = std::mem::take(&mut self.top);
        let Some(first) = stmts.first() else { return };
        let span = match first {
            Stmt::Let { span, .. } => *span,
            Stmt::Expr(e) => e.span,
        };
        if out.iter().any(|x| matches!(x, Item::Fn(f) if &*f.name.name == "main")) {
            self.errors.push(Diag::error("E0102", span, "`main` varken fonksiyon dışında kod olamaz").help("kodu `main` içine taşıyın ya da `main`i kaldırın"));
            return;
        }
        let body = self.finish_block(stmts, ok, span);
        out.push(Item::Fn(Rc::new(FnDecl {
            name: Ident { name: "main".into(), span }, is_pub: false, attrs: vec![], is_async, is_unsafe: false, ext: None, generics: vec![],
            self_kind: None, self_mutable: false, params: vec![], ret: try_.then(|| unit_result(span)), from: None, body: Some(body), script: true,
            doc: String::new(), span,
        })));
    }

    fn item(&mut self, out: &mut Vec<Item>) -> R<()> {
        if self.is_top_stmt() {
            let i = self.i;
            self.top.1 = false;
            let s = self.stmt()?;
            self.top.0.push(s);
            self.top.1 = true;
            self.top.2 |= mentions(&self.toks[i..self.i], "?");
            self.top.3 |= mentions(&self.toks[i..self.i], "await");
            return Ok(());
        }
        let doc = self.doc_before(self.span().lo);
        if self.is("@") || self.is_fn_start() {
            let i = self.i;
            let mut f = self.fn_decl(doc)?;
            // `main` içinde `?` kullanılabilsin diye dönüş tipi `()!` sayılır.
            if &*f.name.name == "main" && f.ret.is_none() && mentions(&self.toks[i..self.i], "?") {
                f.ret = Some(unit_result(f.name.span));
            }
            out.push(Item::Fn(Rc::new(f)));
            return Ok(());
        }
        let start = self.span();
        if self.is_impl_start() {
            out.push(self.impl_decl()?);
            return Ok(());
        }
        let is_pub = self.eat("pub");
        if self.is_word("type") {
            return self.type_decl(is_pub, doc, out);
        }
        let it = if self.eat("use") {
            self.use_decl(start, is_pub)?
        } else if self.eat("trait") {
            let name = self.ident()?;
            let mut defaults = vec![];
            let generics = self.generics_in(Some(&mut defaults))?;
            let mut supers = vec![];
            if self.eat(":") {
                loop {
                    supers.push(self.ty()?);
                    if !self.eat("+") {
                        break;
                    }
                }
            }
            let mut assoc = vec![];
            let methods = self.members(&mut |p| {
                let name = p.ident()?;
                let bounds = if p.eat(":") { p.bound_list()? } else { vec![] };
                assoc.push(GenericParam { name, bounds });
                defaults.push(if p.eat("=") { Some(p.ty()?) } else { None });
                Ok(())
            });
            Item::Trait(Rc::new(TraitDecl { name, is_pub, generics, supers, assoc, defaults, methods, doc }))
        } else if self.eat("const") {
            let name = self.ident()?;
            let ty = if self.eat(":") { Some(self.ty()?) } else { None };
            self.expect("=")?;
            Item::Const(Rc::new(ConstDecl { name, is_pub, ty, value: self.expr()? }))
        } else if self.eat("macro") {
            self.macro_decl(is_pub)?
        } else if self.eat("test") {
            let nspan = self.span();
            let name = match &self.tok().t {
                T::Str(p) => match p.as_slice() {
                    [StrPart::Lit(s)] => s.clone(),
                    _ => "adsız".into(),
                },
                _ => {
                    self.expected("test adı (metin)");
                    return Err(());
                }
            };
            self.i += 1;
            let body = self.body(":")?;
            let id = Ident { name: format!("test {name}").into(), span: nspan };
            let decl = Rc::new(FnDecl {
                name: id, is_pub: false, attrs: vec![], is_async: false, is_unsafe: false, ext: None, generics: vec![],
                self_kind: None, self_mutable: false, params: vec![], ret: None, from: None, body: Some(body), script: false, doc: String::new(),
                span: nspan,
            });
            Item::Test(Rc::new(TestDecl { name, decl }))
        } else {
            self.expected_or("tanım (fonksiyon, type, trait, use, const, macro, test)", false);
            return Err(());
        };
        out.push(it);
        Ok(())
    }

    fn macro_decl(&mut self, is_pub: bool) -> R<Item> {
        let name = self.ident()?;
        self.expect("(")?;
        let mut variadic = false;
        let params = self.list(")", |p| {
            let n = p.ident()?.name;
            if p.eat("...") {
                variadic = true;
            } else if variadic {
                p.expected("')' (değişken sayıda parametre sonda olmalı)");
                return Err(());
            }
            Ok(n)
        })?;
        let inline = !self.opens_block();
        if inline {
            self.expect("=")?;
        }
        // Gövde token olarak saklanır; çağrıldığı yerde ayrıştırılır.
        let (s, mut d) = (self.i, 0);
        while !self.at_eof() && (d > 0 || !self.tok().nl || self.tok().col > self.indent) {
            match self.tok().t {
                T::Sym("(" | "[") => d += 1,
                T::Sym(")" | "]") => d -= 1,
                _ => {}
            }
            self.i += 1;
        }
        let mut body = self.toks[s..self.i].to_vec();
        let Some(first) = body.first_mut() else {
            self.expected("makro gövdesi");
            return Err(());
        };
        if inline {
            first.col = self.indent + 1;
        }
        first.nl = true;
        Ok(Item::Macro(Rc::new(MacroDecl { name, is_pub, params, variadic, body })))
    }

    /// `ad(` ya da `ad[`; fonksiyon adları küçük harfle başlar.
    fn is_fn_start(&self) -> bool {
        let mut n = 0;
        let mut ext = false;
        while let T::Sym(s) = self.at(n).t {
            match s {
                "pub" | "async" | "unsafe" => n += 1,
                "extern" => {
                    ext = true;
                    n += 1 + matches!(self.at(n + 1).t, T::Str(_)) as usize;
                }
                _ => return false,
            }
        }
        matches!(&self.at(n).t, T::Ident(x) if ext || !upper(x)) && (self.is_at(n + 1, "(") || self.is_at(n + 1, "["))
    }

    /// Tiple başlayan öğe: `Nokta: Show`, `[T] Kutu[T]`.
    fn is_impl_start(&self) -> bool {
        let n = self.is("unsafe") as usize;
        match &self.at(n).t {
            T::Ident(x) => upper(x) || self.is_at(n + 1, "."),
            T::Sym(s) => ["[", "&", "~", "*", "(", "dyn"].contains(s),
            _ => false,
        }
    }

    fn impl_decl(&mut self) -> R<Item> {
        let start = self.span();
        let is_unsafe = self.eat("unsafe");
        let generics = self.generics()?;
        let self_ty = self.ty()?;
        let trait_ = if self.eat(":") { Some(self.ty()?) } else { None };
        let span = start.to(self.prev());
        let mut assoc = vec![];
        let methods = self.members(&mut |p| {
            let name = p.ident()?;
            p.expect("=")?;
            assoc.push((name, p.ty()?));
            Ok(())
        });
        Ok(Item::Impl(Rc::new(ImplDecl { is_unsafe, generics, trait_, self_ty, assoc, methods, span })))
    }

    fn skip_balanced(&mut self) -> R<()> {
        let mut d = 0;
        loop {
            match self.tok().t {
                T::Sym("(" | "[") => d += 1,
                T::Sym(")" | "]") => d -= 1,
                T::Eof => {
                    self.expected("kapanış parantezi");
                    return Err(());
                }
                _ => {}
            }
            self.i += 1;
            if d == 0 {
                return Ok(());
            }
        }
    }

    fn use_decl(&mut self, start: Span, is_pub: bool) -> R<Item> {
        let mut path = vec![self.ident()?];
        let mut kind = UseKind::Single(None);
        while self.eat(".") {
            if self.eat("(") {
                kind = UseKind::Items(self.list(")", |p| p.ident())?);
                break;
            }
            if self.eat("*") {
                kind = UseKind::Glob;
                break;
            }
            if self.is("{") {
                let d = Diag::error("E0002", self.span(), "'use' içinde süslü parantez kullanılmaz");
                self.errors.push(d.help("birden çok ad için `use modül.(a, b)` yazın"));
                return Err(());
            }
            path.push(self.ident()?);
        }
        if matches!(kind, UseKind::Single(_)) && self.eat("as") {
            kind = UseKind::Single(Some(self.ident()?));
        }
        Ok(Item::Use(Rc::new(UseDecl { path, kind, is_pub, span: start.to(self.prev()) })))
    }

    /// `x, y: Int` biçiminde ad listesi mi? (Tipler büyük harfle başlar.)
    fn names_ahead(&self) -> bool {
        let mut n = 0;
        loop {
            n += (self.is_at(n, "pub") || self.is_at(n, "var")) as usize;
            if !matches!(&self.at(n).t, T::Ident(x) if !upper(x)) {
                return false;
            }
            if self.is_at(n + 1, ":") {
                return true;
            }
            if !self.is_at(n + 1, ",") {
                return false;
            }
            n += 2;
        }
    }

    /// `[pub] ad {, [pub] ad} : T`
    fn field_group(&mut self, all_pub: bool, out: &mut Vec<FieldDecl>) -> R<()> {
        let mut names = vec![];
        loop {
            let is_pub = self.eat("pub") || all_pub;
            names.push((self.ident()?, is_pub));
            if !self.eat(",") {
                break;
            }
        }
        self.expect(":")?;
        let ty = self.ty()?;
        out.extend(names.into_iter().map(|(name, is_pub)| FieldDecl { name, ty: ty.clone(), is_pub }));
        Ok(())
    }

    fn variant(&mut self) -> R<(Ident, Vec<FieldDecl>)> {
        let n = self.ident()?;
        let mut fs = vec![];
        if self.is("(") && !self.tok().nl {
            self.i += 1;
            self.list(")", |p| {
                if p.names_ahead() {
                    return p.field_group(true, &mut fs);
                }
                let name = Ident { name: fs.len().to_string().into(), span: p.span() };
                fs.push(FieldDecl { name, ty: p.ty()?, is_pub: true });
                Ok(())
            })?;
        }
        Ok((n, fs))
    }

    /// `type Ad =` sonrasında varyant değil tip mi var? `A(..)`, `A | B` ve bloklu yazım varyanttır.
    fn alias_ahead(&self) -> bool {
        let T::Ident(x) = &self.tok().t else { return true };
        let n = self.at(1);
        if &**x == "dyn" || [".", "[", "?", "!"].iter().any(|s| self.is_at(1, s)) && !n.nl {
            return true;
        }
        if self.is_at(1, "(") && !n.nl {
            return &**x == "Fn";
        }
        !self.is_at(1, "|") && (matches!(n.t, T::Eof) || n.nl && n.col <= self.indent)
    }

    fn type_decl(&mut self, is_pub: bool, doc: String, out: &mut Vec<Item>) -> R<()> {
        self.i += 1;
        let name = self.ident()?;
        let generics = self.generics()?;
        let (mut derives, mut fields, mut variants, mut methods) = (vec![], vec![], vec![], vec![]);
        if self.eat("(") {
            self.list(")", |p| p.field_group(false, &mut fields))?;
        }
        if self.eat(":") {
            loop {
                derives.push(self.ident()?);
                if !self.eat(",") {
                    break;
                }
            }
        }
        let plain = fields.is_empty() && derives.is_empty();
        if self.eat("=") {
            if plain && self.alias_ahead() {
                if let Some(g) = generics.iter().find(|g| !g.bounds.is_empty()) {
                    self.errors.push(Diag::error("E0002", g.name.span, "tip takma adında sınır yazılamaz"));
                }
                let ty = self.ty()?;
                out.push(Item::Alias(Rc::new(AliasDecl { name, is_pub, generics, ty, doc })));
                return Ok(());
            }
            loop {
                variants.push(self.variant()?);
                if !(self.cont() && self.eat("|")) {
                    break;
                }
            }
        }
        if self.opens_block() {
            self.layout(true, &mut |p| {
                if p.is("@") || p.is_fn_start() {
                    let doc = p.doc_before(p.span().lo);
                    methods.push(Rc::new(p.fn_decl(doc)?));
                } else if matches!(&p.tok().t, T::Ident(x) if upper(x)) && !p.is_at(1, ":") {
                    variants.push(p.variant()?);
                } else if p.is("pub") || p.ident_at(0) {
                    p.field_group(false, &mut fields)?;
                } else {
                    p.expected_or("alan, varyant ya da metot", false);
                    return Err(());
                }
                Ok(())
            });
        }
        let is_enum = !variants.is_empty();
        if is_enum && !fields.is_empty() {
            self.errors.push(Diag::error("E0002", name.span, format!("'{name}' hem alan hem varyant içeriyor")).help("ortak alanları ayrı bir tipe koyun"));
        }
        if !is_enum {
            variants.push((name.clone(), fields));
        }
        let span = name.span;
        let path = |n: &Ident, args| TypeExpr { kind: TyK::Path(vec![n.name.clone()], args), span: n.span };
        let self_ty = path(&name, generics.iter().map(|g| path(&g.name, vec![])).collect());
        out.push(Item::Type(Rc::new(TypeDecl { name, is_pub, is_enum, generics: generics.clone(), derives, variants, doc })));
        if !methods.is_empty() {
            out.push(Item::Impl(Rc::new(ImplDecl { is_unsafe: false, generics, trait_: None, self_ty, assoc: vec![], methods, span })));
        }
        Ok(())
    }

    /// Trait ya da uygulama gövdesi: metotlar ve `type` öğeleri (`ty` ile ayrıştırılır).
    fn members(&mut self, ty: &mut dyn FnMut(&mut Self) -> R<()>) -> Vec<Rc<FnDecl>> {
        let mut v = vec![];
        if self.opens_block() {
            self.layout(false, &mut |p| {
                if p.is_word("type") && p.ident_at(1) {
                    p.i += 1;
                    return ty(p);
                }
                if !p.is("@") && !p.is_fn_start() {
                    p.expected_or("metot ya da 'type'", false);
                    return Err(());
                }
                let doc = p.doc_before(p.span().lo);
                v.push(Rc::new(p.fn_decl(doc)?));
                Ok(())
            });
        }
        v
    }

    fn generics(&mut self) -> R<Vec<GenericParam>> {
        self.generics_in(None)
    }
    /// `defs` verilirse `T = Varsayılan` da okunur (yalnızca trait'lerde).
    fn generics_in(&mut self, mut defs: Option<&mut Vec<Option<TypeExpr>>>) -> R<Vec<GenericParam>> {
        if !self.eat("[") {
            return Ok(vec![]);
        }
        self.list("]", |p| {
            let name = p.ident()?;
            let bounds = if p.eat(":") { p.bound_list()? } else { vec![] };
            if let Some(d) = &mut defs {
                d.push(if p.eat("=") { Some(p.ty()?) } else { None });
            }
            Ok(GenericParam { name, bounds })
        })
    }

    fn bound_list(&mut self) -> R<Vec<BoundExpr>> {
        let mut v = vec![self.bound()?];
        while self.eat("+") {
            v.push(self.bound()?);
        }
        Ok(v)
    }

    fn bound(&mut self) -> R<BoundExpr> {
        for (w, once) in [("Fn", false), ("FnOnce", true)] {
            if self.is_word(w) && self.is_at(1, "(") {
                self.i += 2;
                let params = self.list(")", |p| p.ty())?;
                let ret = self.fn_ret()?;
                return Ok(BoundExpr::Fn { once, params, ret });
            }
        }
        Ok(BoundExpr::Trait(self.ty()?))
    }

    fn fn_ret(&mut self) -> R<TypeExpr> {
        if self.eat("->") {
            return self.ty();
        }
        Ok(TypeExpr { kind: TyK::Tuple(vec![]), span: self.prev() })
    }

    fn fn_decl(&mut self, doc: String) -> R<FnDecl> {
        let mut attrs = vec![];
        while self.eat("@") {
            attrs.push(self.ident()?.name);
        }
        let is_pub = self.eat("pub");
        let is_unsafe = self.eat("unsafe");
        let is_async = self.eat("async");
        let mut ext = None;
        if self.eat("extern") {
            ext = Some("C".into());
            if let T::Str(p) = &self.tok().t {
                if let [StrPart::Lit(s)] = p.as_slice() {
                    ext = Some(s.as_str().into());
                }
                self.i += 1;
            }
        }
        let name = self.ident()?;
        let generics = self.generics()?;
        self.expect("(")?;
        let (mut self_kind, mut self_mutable) = (None, false);
        let mut first = true;
        let mut params: Vec<Param> = vec![];
        self.list(")", |p| {
            if std::mem::take(&mut first) {
                let two = p.is_at(1, "self");
                self_kind = if p.is("self") {
                    Some(SelfKind::Ref)
                } else if two && p.is("~") {
                    Some(SelfKind::Mut)
                } else if two && (p.is("move") || p.is("var")) {
                    self_mutable = p.is("var");
                    Some(SelfKind::Value)
                } else {
                    None
                };
                if self_kind.is_some() {
                    p.i += 1 + two as usize;
                    return Ok(());
                }
            }
            // `a, b: Int`: tip, kendinden önceki tipsiz adlara da geçerlidir.
            let mut names = vec![];
            loop {
                let mutable = p.eat("var");
                names.push((p.ident()?, mutable));
                if !(p.is(",") && p.names_ahead_after_comma()) {
                    break;
                }
                p.i += 1;
            }
            p.expect(":")?;
            let ty = p.ty()?;
            params.extend(names.into_iter().map(|(name, mutable)| Param { name, mutable, ty: ty.clone() }));
            Ok(())
        })?;
        let ret = if self.cont() && self.eat("->") { Some(self.ty()?) } else { None };
        let mut from = None;
        if self.is_word("from") && !self.tok().nl {
            self.i += 1;
            let mut v = vec![];
            loop {
                let s = self.span();
                if self.eat("self") {
                    v.push(Ident { name: "self".into(), span: s });
                } else if self.eat("Self") {
                    v.push(Ident { name: "Self".into(), span: s });
                } else {
                    v.push(self.ident()?);
                }
                if !self.eat(",") {
                    break;
                }
            }
            from = Some(v);
        }
        let body = if self.opens_block() || self.is("=") {
            Some(self.body("=")?)
        } else if self.tok().nl || self.at_eof() {
            None
        } else {
            self.expected("'=' veya girintili gövde");
            return Err(());
        };
        Ok(FnDecl {
            span: name.span, name, is_pub, attrs, is_async, is_unsafe, ext, generics, self_kind, self_mutable, params, ret, from, body, script: false, doc,
        })
    }

    fn names_ahead_after_comma(&mut self) -> bool {
        self.i += 1;
        let r = self.names_ahead();
        self.i -= 1;
        r
    }

    // ---------------------------------------------------------------- tipler

    pub fn ty(&mut self) -> R<TypeExpr> {
        let lo = self.span();
        let kind = if self.eat("&") {
            TyK::Ref(false, Box::new(self.ty()?))
        } else if self.eat("~") {
            TyK::Ref(true, Box::new(self.ty()?))
        } else if self.eat("*") {
            TyK::Ptr(Box::new(self.ty()?))
        } else if self.eat("Self") {
            if self.is(".") && !self.tok().nl && self.ident_at(1) {
                self.i += 1;
                TyK::SelfAssoc(self.ident()?.name)
            } else {
                TyK::SelfTy
            }
        } else if self.eat("dyn") {
            TyK::Dyn(Box::new(self.path_ty()?))
        } else if self.eat("(") {
            let mut v = self.list(")", |p| p.ty())?;
            if v.len() == 1 {
                v.pop().unwrap().kind
            } else {
                TyK::Tuple(v)
            }
        } else if self.eat("[") {
            let t = self.ty()?;
            if self.eat("]") {
                return Ok(TypeExpr { kind: TyK::Slice(Box::new(t)), span: lo.to(self.prev()) });
            }
            self.expect(";")?;
            let n = match self.tok().t {
                T::Int(n) => n as u64,
                _ => {
                    self.expected("dizi uzunluğu (tamsayı)");
                    return Err(());
                }
            };
            self.i += 1;
            self.expect("]")?;
            TyK::Array(Box::new(t), n)
        } else if self.is_word("Fn") && self.is_at(1, "(") {
            self.i += 2;
            let ps = self.list(")", |p| p.ty())?;
            let r = self.fn_ret()?;
            TyK::Fn(ps, Box::new(r))
        } else if self.is_word("_") {
            self.i += 1;
            TyK::Infer
        } else {
            self.path_ty()?.kind
        };
        let mut t = TypeExpr { kind, span: lo.to(self.prev()) };
        loop {
            let w = if self.is("?") {
                "Option"
            } else if self.is("!") {
                "Result"
            } else {
                return Ok(t);
            };
            self.i += 1;
            let span = lo.to(self.prev());
            let mut args = vec![t];
            if w == "Result" {
                args.push(TypeExpr { kind: TyK::Path(vec!["Error".into()], vec![]), span });
            }
            t = TypeExpr { kind: TyK::Path(vec![w.into()], args), span };
        }
    }

    fn path_ty(&mut self) -> R<TypeExpr> {
        let lo = self.span();
        let mut path = vec![match &self.tok().t {
            T::Ident(_) => self.ident()?.name,
            _ => {
                self.expected("tip");
                return Err(());
            }
        }];
        while self.is(".") && !self.tok().nl && self.ident_at(1) {
            self.i += 1;
            path.push(self.ident()?.name);
        }
        let args = if self.is("[") && !self.tok().nl {
            self.i += 1;
            self.list("]", |p| {
                if matches!(p.tok().t, T::Ident(_)) && p.is_at(1, "=") {
                    let n = p.ident()?;
                    p.i += 1;
                    let t = p.ty()?;
                    let span = n.span.to(p.prev());
                    return Ok(TypeExpr { kind: TyK::Bind(n, Box::new(t)), span });
                }
                p.ty()
            })?
        } else {
            vec![]
        };
        Ok(TypeExpr { kind: TyK::Path(path, args), span: lo.to(self.prev()) })
    }

    // ---------------------------------------------------------------- deyimler

    /// Girintili blok; sıradaki satır daha içeride olmalı.
    pub fn block(&mut self) -> Block {
        let lo = self.span();
        let mut stmts = vec![];
        let mut last_ok = false;
        self.layout(false, &mut |p| {
            last_ok = false;
            stmts.push(p.stmt()?);
            last_ok = true;
            Ok(())
        });
        self.finish_block(stmts, last_ok, lo)
    }

    fn finish_block(&self, mut stmts: Vec<Stmt>, ok: bool, lo: Span) -> Block {
        let mut tail = None;
        if ok && matches!(stmts.last(), Some(Stmt::Expr(_))) {
            if let Some(Stmt::Expr(e)) = stmts.pop() {
                // `()` boş bloktur.
                tail = Some(Box::new(e)).filter(|e| !matches!(&e.kind, ExprK::Tuple(v) if v.is_empty()));
            }
        }
        Block { stmts, tail, span: lo.to(self.prev()) }
    }

    /// Gövde: alt satırda girintili blok ya da `sep`ten sonra aynı satırda tek deyim.
    fn body(&mut self, sep: &'static str) -> R<Block> {
        if self.opens_block() {
            return Ok(self.block());
        }
        if self.tok().nl && self.paren == 0 || !sep.is_empty() && !self.eat(sep) {
            self.expected(&if sep.is_empty() { "girintili blok".into() } else { format!("'{sep}' veya girintili blok") });
            return Err(());
        }
        if self.opens_block() {
            return Ok(self.block());
        }
        let lo = self.span();
        let s = self.stmt()?;
        Ok(self.finish_block(vec![s], true, lo))
    }
    fn body_expr(&mut self, sep: &'static str) -> R<Expr> {
        let b = self.body(sep)?;
        Ok(Expr { span: b.span, kind: ExprK::Block(b) })
    }
    /// Kapanış ve `when` dalı gövdesi: ifade ya da girintili blok.
    fn arrow_body(&mut self) -> R<Expr> {
        if self.opens_block() {
            let b = self.block();
            return Ok(Expr { span: b.span, kind: ExprK::Block(b) });
        }
        if self.let_ahead(false) {
            return self.body_expr("");
        }
        self.expr()
    }

    /// Sırada `desen :=` (ya da `typed` ise `desen : T`) var mı?
    fn let_ahead(&self, typed: bool) -> bool {
        let mut n = 0;
        loop {
            if n > 0 && self.at(n).nl {
                return false;
            }
            match self.at(n).t {
                T::Ident(_) | T::Int(_) | T::Char(_) | T::Str(_) | T::Float(_) => {}
                T::Sym("." | "|" | "-" | ".." | "..=" | "true" | "false" | "var") => {}
                T::Sym("(") => match self.close_at(n) {
                    Some(m) => n = m,
                    None => return false,
                },
                T::Sym(":=") => return true,
                T::Sym(":") => return typed && n > 0,
                _ => return false,
            }
            n += 1;
        }
    }
    /// `n`. tokendaki `(` parantezinin kapanışı.
    fn close_at(&self, mut n: usize) -> Option<usize> {
        let mut d = 0;
        loop {
            match self.at(n).t {
                T::Sym("(" | "[") => d += 1,
                T::Sym(")" | "]") => d -= 1,
                T::Eof => return None,
                _ => {}
            }
            if d == 0 {
                return Some(n);
            }
            n += 1;
        }
    }

    fn stmt(&mut self) -> R<Stmt> {
        let lo = self.span();
        // `dis: for x in l`
        if self.ident_at(0) && self.is_at(1, ":") && !self.at(2).nl && matches!(self.at(2).t, T::Sym("for" | "while" | "loop")) {
            let n = self.ident()?.name;
            self.i += 1;
            let e = self.primary()?;
            return Ok(Stmt::Expr(self.mk(lo, ExprK::Label(n, Box::new(e)))));
        }
        let mutable = self.is("var");
        if mutable || self.let_ahead(true) {
            self.i += mutable as usize;
            let pat = self.pat_single()?;
            let ty = if self.eat(":") { Some(self.ty()?) } else { None };
            self.expect(if mutable || ty.is_some() { "=" } else { ":=" })?;
            let init = self.expr()?;
            let els = if self.cont() && self.eat("else") { Some(self.body_expr("")?) } else { None };
            // `x: Int = 5`, `x = 5` gibi sonradan değişebilir.
            let mutable = mutable || ty.is_some();
            // `x := f() else return`: desen her değere uyuyorsa `else`, olmayan değer içindir.
            let (init, els) = match els {
                Some(b) if plain(&pat) => (Expr { span: init.span, kind: ExprK::OrElse(Box::new(init), Box::new(b)) }, None),
                els => (init, els),
            };
            return Ok(Stmt::Let { pat, mutable, ty, init, els, span: lo.to(self.prev()) });
        }
        let mut e = self.expr()?;
        if let ExprK::Assign(None, _, r) = &mut e.kind {
            if !self.no_else && self.cont() && self.eat("else") {
                let b = self.body_expr("")?;
                **r = Expr { span: r.span, kind: ExprK::OrElse(r.clone(), Box::new(b)) };
                e.span = lo.to(self.prev());
            }
        }
        Ok(Stmt::Expr(e))
    }

    // ---------------------------------------------------------------- ifadeler

    pub fn expr(&mut self) -> R<Expr> {
        self.depth += 1;
        if self.depth > 200 {
            let s = self.span();
            self.errors.push(Diag::error("E0002", s, "ifade çok derin iç içe geçmiş"));
            self.depth -= 1;
            self.i = self.toks.len() - 1;
            return Err(());
        }
        let r = self.assign();
        self.depth -= 1;
        r
    }

    fn mk(&self, lo: Span, kind: ExprK) -> Expr {
        Expr { kind, span: lo.to(self.prev()) }
    }

    fn assign(&mut self) -> R<Expr> {
        let lo = self.span();
        let l = self.range()?;
        let op = match self.tok().t {
            T::Sym("=") => None,
            T::Sym("+=") => Some(BinOp::Add),
            T::Sym("-=") => Some(BinOp::Sub),
            T::Sym("*=") => Some(BinOp::Mul),
            T::Sym("/=") => Some(BinOp::Div),
            T::Sym("%=") => Some(BinOp::Rem),
            T::Sym("&=") => Some(BinOp::BitAnd),
            T::Sym("|=") => Some(BinOp::BitOr),
            T::Sym("^=") => Some(BinOp::BitXor),
            T::Sym("<<=") => Some(BinOp::Shl),
            T::Sym(">>=") => Some(BinOp::Shr),
            _ => return Ok(l),
        };
        if !self.cont() {
            return Ok(l);
        }
        self.i += 1;
        let r = self.expr()?;
        Ok(self.mk(lo, ExprK::Assign(op, Box::new(l), Box::new(r))))
    }

    fn range(&mut self) -> R<Expr> {
        let lo = self.span();
        let l = self.binary(0)?;
        if self.cont() && (self.is("..") || self.is("..=")) {
            let inc = self.is("..=");
            self.i += 1;
            // `s[1..]`
            let r = if !inc && self.is("]") { self.mk(lo, ExprK::End) } else { self.binary(0)? };
            return Ok(self.mk(lo, ExprK::Range(Box::new(l), Box::new(r), inc)));
        }
        Ok(l)
    }

    fn binop(&self) -> Option<(BinOp, u8)> {
        use BinOp::*;
        let T::Sym(s) = self.tok().t else { return None };
        Some(match s {
            "or" => (Or, 1),
            "and" => (And, 2),
            "==" => (Eq, 4), "!=" => (Ne, 4), "<" => (Lt, 4), "<=" => (Le, 4), ">" => (Gt, 4), ">=" => (Ge, 4),
            "|" => (BitOr, 5),
            "^" => (BitXor, 6),
            "&" => (BitAnd, 7),
            "<<" => (Shl, 8), ">>" => (Shr, 8),
            "+" => (Add, 9), "-" => (Sub, 9),
            "*" => (Mul, 10), "/" => (Div, 10), "%" => (Rem, 10),
            _ => return None,
        })
    }

    fn binary(&mut self, min: u8) -> R<Expr> {
        let lo = self.span();
        let mut l = if min <= 3 && self.is("not") {
            self.i += 1;
            let e = self.binary(3)?;
            self.mk(lo, ExprK::Unary(UnOp::Not, Box::new(e)))
        } else {
            self.cast()?
        };
        while let Some((op, p)) = self.binop() {
            if p < min || !self.cont() {
                break;
            }
            let os = self.span();
            self.i += 1;
            let r = self.binary(p + 1)?;
            if op.is_cmp() {
                if let Some((o2, _)) = self.binop() {
                    if o2.is_cmp() && self.cont() {
                        self.errors.push(
                            Diag::error("E0002", os, "karşılaştırmalar zincirlenemez")
                                .help("`a < b and b < c` biçiminde yazın"),
                        );
                        return Err(());
                    }
                }
            }
            l = self.mk(lo, ExprK::Binary(op, Box::new(l), Box::new(r)));
        }
        Ok(l)
    }

    fn cast(&mut self) -> R<Expr> {
        let lo = self.span();
        let mut e = self.unary()?;
        while self.cont() {
            if self.eat("as") {
                let t = self.ty()?;
                e = self.mk(lo, ExprK::Cast(Box::new(e), t));
            } else if self.is_word("is") {
                // `x is Desen` == `match x { Desen => true, _ => false }`
                self.i += 1;
                let pat = self.pat()?;
                let span = lo.to(self.prev());
                let arm = |kind, val| Arm { pat: Pat { kind, span }, guard: None, body: Expr { kind: ExprK::Bool(val), span } };
                let arms = vec![Arm { pat, ..arm(PatK::Wild, true) }, arm(PatK::Wild, false)];
                e = self.mk(lo, ExprK::Match(Box::new(e), arms));
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn unary(&mut self) -> R<Expr> {
        let lo = self.span();
        let kind = if self.eat("-") {
            let e = self.unary()?;
            match e.kind {
                ExprK::Int(n) if n > 0 => ExprK::Int(-n),
                ExprK::Float(n) if n > 0.0 => ExprK::Float(-n),
                _ => ExprK::Unary(UnOp::Neg, Box::new(e)),
            }
        } else if self.eat("^") {
            ExprK::Unary(UnOp::BitNot, Box::new(self.unary()?))
        } else if self.eat("not") {
            ExprK::Unary(UnOp::Not, Box::new(self.unary()?))
        } else if self.eat("&") {
            ExprK::Ref(false, Box::new(self.unary()?))
        } else if self.eat("~") {
            ExprK::Ref(true, Box::new(self.unary()?))
        } else if self.eat("*") {
            ExprK::Deref(Box::new(self.unary()?))
        } else {
            return self.postfix();
        };
        Ok(self.mk(lo, kind))
    }

    fn postfix(&mut self) -> R<Expr> {
        let lo = self.span();
        let mut e = if self.eat("await") {
            // `await f(x)?` == `(await f(x))?`
            let p = self.primary()?;
            let inner = self.postfix_ops(lo, p, false)?;
            self.mk(lo, ExprK::Await(Box::new(inner)))
        } else {
            self.primary()?
        };
        e = self.postfix_ops(lo, e, true)?;
        Ok(e)
    }

    fn postfix_ops(&mut self, lo: Span, mut e: Expr, allow_try: bool) -> R<Expr> {
        loop {
            if !self.cont() {
                return Ok(e);
            }
            if self.eat(".") {
                let f = if let T::Int(n) = self.tok().t {
                    let s = self.span();
                    self.i += 1;
                    Ident { name: n.to_string().into(), span: s }
                } else if let T::Float(_) = self.tok().t {
                    // `t.0.1` lexer'da ondalık görünür.
                    let s = self.span();
                    self.errors.push(Diag::error("E0002", s, "iç içe demet erişiminde parantez kullanın: (t.0).1"));
                    return Err(());
                } else {
                    self.ident()?
                };
                e = self.mk(lo, ExprK::Field(Box::new(e), f));
                continue;
            }
            if self.is("(") {
                self.i += 1;
                let args = self.list(")", |p| p.expr())?;
                e = self.mk(lo, ExprK::Call(Box::new(e), args));
            } else if self.is("[") {
                self.i += 1;
                let mut v = self.list("]", |p| {
                    if !p.is("..") && !p.is("..=") {
                        return p.expr();
                    }
                    // `s[..n]`
                    let (lo, inc) = (p.span(), p.is("..="));
                    p.i += 1;
                    let zero = Expr { kind: ExprK::Int(0), span: lo };
                    let r = if !inc && p.is("]") { p.mk(lo, ExprK::End) } else { p.binary(0)? };
                    Ok(p.mk(lo, ExprK::Range(Box::new(zero), Box::new(r), inc)))
                })?;
                if v.len() != 1 {
                    self.errors.push(Diag::error("E0002", lo.to(self.prev()), "indeks tek bir ifade olmalı"));
                    return Err(());
                }
                e = self.mk(lo, ExprK::Index(Box::new(e), Box::new(v.pop().unwrap())));
            } else if allow_try && self.is("?") {
                self.i += 1;
                e = self.mk(lo, ExprK::Try(Box::new(e)));
            } else {
                return Ok(e);
            }
        }
    }

    /// `Ad[...]` ifadesinde köşeli parantezin tip argümanı olup olmadığını dener.
    fn try_type_args(&mut self) -> Option<TypeExpr> {
        let (i, ne, pd, ns) = (self.i, self.errors.len(), self.paren, self.head);
        let r = self.path_ty();
        let ok = r.is_ok() && !self.tok().nl && (self.is(".") || self.struct_ahead(0));
        if ok {
            if let Ok(TypeExpr { kind: TyK::Path(_, a), .. }) = &r {
                if !a.is_empty() {
                    return r.ok();
                }
            }
        }
        self.i = i;
        self.errors.truncate(ne);
        self.paren = pd;
        self.head = ns;
        None
    }

    /// `(alan:`, `(..taban` ya da `()`: struct değeri.
    fn struct_ahead(&self, n: usize) -> bool {
        self.is_at(n, "(")
            && !self.at(n).nl
            && (self.is_at(n + 1, ")") || self.is_at(n + 1, "..") || (self.ident_at(n + 1) && self.is_at(n + 2, ":")))
    }

    /// `["a": 1]` == `var m = Map.new(); m.insert("a", 1); m`
    fn map_lit(&self, lo: Span, pairs: Vec<(Expr, Expr)>) -> Expr {
        let name = |n: &str| self.mk(lo, ExprK::Name(n.into()));
        let call = |f: Expr, n: &str, a: Vec<Expr>| {
            let f = self.mk(lo, ExprK::Field(Box::new(f), Ident { name: n.into(), span: lo }));
            self.mk(lo, ExprK::Call(Box::new(f), a))
        };
        let init = call(name("Map"), "new", vec![]);
        if pairs.is_empty() {
            return init;
        }
        // `#` kaynakta isim olamaz; kullanıcının adlarıyla çakışmaz.
        let pat = Pat { kind: PatK::Bind("#m".into(), false), span: lo };
        let mut stmts = vec![Stmt::Let { pat, mutable: true, ty: None, init, els: None, span: lo }];
        stmts.extend(pairs.into_iter().map(|(k, v)| Stmt::Expr(call(name("#m"), "insert", vec![k, v]))));
        self.mk(lo, ExprK::Block(Block { stmts, tail: Some(Box::new(name("#m"))), span: lo.to(self.prev()) }))
    }

    fn struct_lit(&mut self, t: TypeExpr) -> R<Expr> {
        let lo = t.span;
        let mut base = None;
        self.expect("(")?;
        let fields = self.list(")", |p| {
            if p.eat("..") {
                base = Some(Box::new(p.expr()?));
                return Ok(None);
            }
            let n = p.ident()?;
            p.expect(":")?;
            // `x:` == `x: x`
            let v = if p.is(",") || p.is(")") { Expr { kind: ExprK::Name(n.name.clone()), span: n.span } } else { p.expr()? };
            Ok(Some((n, v)))
        })?;
        Ok(self.mk(lo, ExprK::Struct(t, fields.into_iter().flatten().collect(), base)))
    }

    fn cond(&mut self) -> R<Expr> {
        let save = (self.head, self.paren);
        (self.head, self.paren) = (true, 0);
        let r = self.expr();
        (self.head, self.paren) = save;
        r
    }
    /// `[desen :=] ifade` başlığı.
    fn head(&mut self) -> R<(Option<Pat>, Box<Expr>)> {
        let pat = if self.let_ahead(false) {
            let p = self.pat()?;
            self.expect(":=")?;
            Some(p)
        } else {
            None
        };
        Ok((pat, Box::new(self.cond()?)))
    }

    /// `x =>`, `(a, b) =>`, `(a: Int) -> Int =>`
    fn closure_ahead(&mut self) -> bool {
        if self.is("move") || self.ident_at(0) && self.is_at(1, "=>") {
            return true;
        }
        if !self.is("(") {
            return false;
        }
        let Some(n) = self.close_at(0) else { return false };
        if !self.is_at(n + 1, "->") {
            return self.is_at(n + 1, "=>");
        }
        let (i, ne) = (self.i, self.errors.len());
        self.i += n + 2;
        let r = self.ty().is_ok() && self.is("=>");
        self.i = i;
        self.errors.truncate(ne);
        r
    }
    fn closure(&mut self) -> R<Expr> {
        let lo = self.span();
        let mv = self.eat("move");
        let mut ret = None;
        let params = if self.eat("(") {
            let v = self.list(")", |p| {
                let pt = p.pat_single()?;
                let t = if p.eat(":") { Some(p.ty()?) } else { None };
                Ok((pt, t))
            })?;
            if self.eat("->") {
                ret = Some(self.ty()?);
            }
            v
        } else {
            let id = self.ident()?;
            let kind = if &*id.name == "_" { PatK::Wild } else { PatK::Bind(id.name, false) };
            vec![(Pat { kind, span: id.span }, None)]
        };
        self.expect("=>")?;
        let body = Box::new(self.arrow_body()?);
        Ok(self.mk(lo, ExprK::Closure { mv, params, ret, body }))
    }

    fn arm(&mut self) -> R<Arm> {
        let pat = self.pat()?;
        let guard = if self.eat("if") { Some(self.expr()?) } else { None };
        self.expect("->")?;
        Ok(Arm { pat, guard, body: self.arrow_body()? })
    }

    fn primary(&mut self) -> R<Expr> {
        let lo = self.span();
        if self.closure_ahead() {
            return self.closure();
        }
        let t = self.tok().t.clone();
        let kind = match t {
            T::Int(n) => {
                self.i += 1;
                ExprK::Int(n)
            }
            T::Float(n) => {
                self.i += 1;
                ExprK::Float(n)
            }
            T::Char(c) => {
                self.i += 1;
                ExprK::Char(c)
            }
            T::Str(parts) => {
                self.i += 1;
                return self.string(lo, parts);
            }
            T::Ident(n) => {
                if self.is_at(1, "!") && self.is_at(2, "(") && !self.toks[self.i + 1].nl {
                    let id = self.ident()?;
                    self.i += 1;
                    let args = self.macro_args()?;
                    return Ok(self.mk(lo, ExprK::Macro(id, args)));
                }
                if self.is_at(1, "[") && upper(&n) {
                    if let Some(t) = self.try_type_args() {
                        if self.struct_ahead(0) {
                            return self.struct_lit(t);
                        }
                        return Ok(self.mk(lo, ExprK::Type(t)));
                    }
                }
                // modül.Tip(x: ...) ya da Tip(x: ...)
                let mut k = 1;
                while self.is_at(k, ".") && !self.at(k).nl && self.ident_at(k + 1) {
                    k += 2;
                }
                if matches!(&self.at(k - 1).t, T::Ident(x) if upper(x)) && self.struct_ahead(k) {
                    let t = self.path_ty()?;
                    return self.struct_lit(t);
                }
                self.i += 1;
                ExprK::Name(n)
            }
            T::Sym(s) => match s {
                "true" | "false" => {
                    self.i += 1;
                    ExprK::Bool(s == "true")
                }
                "self" => {
                    self.i += 1;
                    ExprK::SelfVal
                }
                "Self" => {
                    self.i += 1;
                    let t = TypeExpr { kind: TyK::SelfTy, span: lo };
                    if self.struct_ahead(0) {
                        return self.struct_lit(t);
                    }
                    ExprK::Type(t)
                }
                "(" => {
                    self.i += 1;
                    let mut trailing = false;
                    let mut v = self.list(")", |p| {
                        let e = p.expr()?;
                        trailing = p.is(",");
                        Ok(e)
                    })?;
                    if v.len() == 1 && !trailing {
                        let mut e = v.pop().unwrap();
                        e.span = lo.to(self.prev());
                        return Ok(e);
                    }
                    ExprK::Tuple(v)
                }
                "[" => {
                    self.i += 1;
                    let mut rep = None;
                    let mut pairs = vec![];
                    let empty_map = self.is(":") && self.is_at(1, "]");
                    self.i += empty_map as usize;
                    let mut v = self.list("]", |p| {
                        let e = p.expr()?;
                        if p.eat(":") {
                            pairs.push((e.clone(), p.expr()?));
                            return Ok(e);
                        }
                        if p.eat(";") {
                            if let T::Int(n) = p.tok().t {
                                rep = Some(n as u64);
                                p.i += 1;
                            } else {
                                p.expected("dizi uzunluğu (tamsayı)");
                                return Err(());
                            }
                        }
                        Ok(e)
                    })?;
                    if empty_map || !pairs.is_empty() {
                        if pairs.len() != v.len() {
                            self.errors.push(Diag::error("E0002", lo.to(self.prev()), "sözlükte her öğe `anahtar: değer` olmalı"));
                            return Err(());
                        }
                        return Ok(self.map_lit(lo, pairs));
                    }
                    match rep {
                        Some(n) if v.len() == 1 => ExprK::Repeat(Box::new(v.pop().unwrap()), n),
                        _ => ExprK::List(v),
                    }
                }
                // `.x` == `self.x`
                "." if !self.at(1).nl && matches!(self.at(1).t, T::Ident(_) | T::Int(_)) => {
                    self.i += 1;
                    let f = match &self.tok().t {
                        T::Ident(n) => n.clone(),
                        T::Int(n) => n.to_string().into(),
                        _ => unreachable!(),
                    };
                    let f = Ident { name: f, span: self.span() };
                    self.i += 1;
                    ExprK::Field(Box::new(Expr { kind: ExprK::SelfVal, span: lo }), f)
                }
                "do" => {
                    self.i += 1;
                    return self.body_expr(":");
                }
                "unsafe" => {
                    self.i += 1;
                    ExprK::Unsafe(self.body(":")?)
                }
                "if" => {
                    self.i += 1;
                    let (pat, c) = self.head()?;
                    let ne = std::mem::replace(&mut self.no_else, true);
                    let th = self.body_expr(":");
                    self.no_else = ne;
                    let th = Box::new(th?);
                    let t = self.tok();
                    let mine = !t.nl || self.paren > 0 || (!ne && t.col >= self.indent);
                    let el = if mine && self.eat("else") {
                        Some(Box::new(if self.is("if") && !self.tok().nl { self.primary()? } else { self.body_expr("")? }))
                    } else {
                        None
                    };
                    match pat {
                        Some(p) => ExprK::IfLet(p, c, th, el),
                        None => ExprK::If(c, th, el),
                    }
                }
                "while" => {
                    self.i += 1;
                    let (pat, c) = self.head()?;
                    let b = Box::new(self.body_expr(":")?);
                    match pat {
                        Some(p) => ExprK::WhileLet(p, c, b),
                        None => ExprK::While(c, b),
                    }
                }
                "loop" => {
                    self.i += 1;
                    ExprK::Loop(Box::new(self.body_expr(":")?))
                }
                "for" => {
                    self.i += 1;
                    let p = self.pat()?;
                    self.expect("in")?;
                    let it = Box::new(self.cond()?);
                    ExprK::For(p, it, Box::new(self.body_expr(":")?))
                }
                "when" => {
                    self.i += 1;
                    let s = Box::new(self.cond()?);
                    let mut arms = vec![];
                    if self.opens_block() {
                        self.layout(true, &mut |p| {
                            arms.push(p.arm()?);
                            Ok(())
                        });
                    } else {
                        self.expect(":")?;
                        loop {
                            arms.push(self.arm()?);
                            if !self.eat(",") {
                                break;
                            }
                        }
                    }
                    ExprK::Match(s, arms)
                }
                "return" | "break" => {
                    self.i += 1;
                    let end = self.tok().nl || matches!(self.tok().t, T::Eof | T::Sym(")" | "," | "]" | "else"));
                    let v = if end { None } else { Some(Box::new(self.expr()?)) };
                    if s == "return" {
                        ExprK::Return(v)
                    } else {
                        ExprK::Break(v)
                    }
                }
                "continue" => {
                    self.i += 1;
                    ExprK::Continue(if self.ident_at(0) && !self.tok().nl { Some(self.ident()?) } else { None })
                }
                _ => {
                    self.expected("ifade");
                    return Err(());
                }
            },
            T::Eof => {
                self.expected("ifade");
                return Err(());
            }
        };
        Ok(self.mk(lo, kind))
    }

    fn string(&mut self, lo: Span, parts: Vec<StrPart>) -> R<Expr> {
        if parts.iter().all(|p| matches!(p, StrPart::Lit(_))) {
            let s: String = parts.iter().map(|p| if let StrPart::Lit(s) = p { s.as_str() } else { "" }).collect();
            return Ok(Expr { kind: ExprK::Str(s.into()), span: lo });
        }
        let mut out = vec![];
        for p in parts {
            out.push(match p {
                StrPart::Lit(s) => InterpPart::Lit(s),
                StrPart::Expr(toks, f) => InterpPart::Expr(self.sub_expr(toks)?, f),
            });
        }
        Ok(Expr { kind: ExprK::Interp(out), span: lo })
    }

    fn sub_expr(&mut self, toks: Vec<Token>) -> R<Expr> {
        let mut p = Parser::new(toks);
        p.paren = 1;
        p.depth = self.depth;
        let r = p.expr();
        if r.is_ok() && !p.at_eof() {
            p.expected("'}'");
        }
        let bad = !p.errors.is_empty();
        self.errors.append(&mut p.errors);
        if bad {
            return Err(());
        }
        r
    }

    fn macro_args(&mut self) -> R<Vec<Vec<Token>>> {
        let start = self.i + 1;
        self.skip_balanced()?;
        let end = self.i - 1;
        let (mut out, mut cur, mut d) = (vec![], vec![], 0);
        for t in &self.toks[start..end] {
            match t.t {
                T::Sym("(" | "[") => d += 1,
                T::Sym(")" | "]") => d -= 1,
                T::Sym(",") if d == 0 => {
                    out.push(std::mem::take(&mut cur));
                    continue;
                }
                _ => {}
            }
            cur.push(t.clone());
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        Ok(out)
    }

    // ---------------------------------------------------------------- desenler

    pub fn pat(&mut self) -> R<Pat> {
        let lo = self.span();
        let p = self.pat_single()?;
        if !self.is("|") {
            return Ok(p);
        }
        let mut v = vec![p];
        while self.eat("|") {
            v.push(self.pat_single()?);
        }
        Ok(Pat { kind: PatK::Or(v), span: lo.to(self.prev()) })
    }

    /// Varyant alanlarının desenleri; en çok bir `..` içerebilir.
    fn variant_pats(&mut self) -> R<Vec<Pat>> {
        let mut rest = false;
        self.list(")", |p| {
            if !p.is("..") {
                return p.pat();
            }
            let span = p.span();
            if rest {
                p.errors.push(Diag::error("E0002", span, "desende yalnızca bir '..' olabilir"));
                return Err(());
            }
            rest = true;
            p.i += 1;
            Ok(Pat { kind: PatK::Rest, span })
        })
    }

    fn pat_int(&mut self) -> Option<(i128, bool)> {
        let neg = self.is("-");
        match self.toks[(self.i + neg as usize).min(self.toks.len() - 1)].t {
            T::Int(n) => {
                self.i += 1 + neg as usize;
                Some((if neg { -n } else { n }, false))
            }
            T::Char(c) if !neg => {
                self.i += 1;
                Some((c as i128, true))
            }
            _ => None,
        }
    }

    fn pat_single(&mut self) -> R<Pat> {
        let lo = self.span();
        let kind = if let Some((n, ch)) = self.pat_int() {
            if self.is("..") || self.is("..=") {
                let inc = self.is("..=");
                self.i += 1;
                let Some((m, c2)) = self.pat_int() else {
                    self.expected("aralık üst sınırı");
                    return Err(());
                };
                if ch != c2 {
                    self.errors.push(Diag::error("E0002", lo, "aralık sınırları aynı türde olmalı"));
                }
                PatK::Range(n, if inc { m } else { m - 1 }, ch, inc)
            } else if ch {
                PatK::Char(char::from_u32(n as u32).unwrap())
            } else {
                PatK::Int(n)
            }
        } else if self.eat("(") {
            let mut v = self.list(")", |p| p.pat())?;
            if v.len() == 1 {
                return Ok(v.pop().unwrap());
            }
            PatK::Tuple(v)
        } else if self.is("true") || self.is("false") {
            let b = self.is("true");
            self.i += 1;
            PatK::Bool(b)
        } else if self.eat("var") {
            PatK::Bind(self.ident()?.name, true)
        } else {
            match self.tok().t.clone() {
                T::Float(f) => {
                    self.i += 1;
                    PatK::Float(f)
                }
                T::Sym("-") if matches!(self.toks[self.i + 1].t, T::Float(_)) => {
                    let T::Float(f) = self.toks[self.i + 1].t else { unreachable!() };
                    self.i += 2;
                    PatK::Float(-f)
                }
                T::Str(p) => {
                    self.i += 1;
                    match p.as_slice() {
                        [] => PatK::Str("".into()),
                        [StrPart::Lit(s)] => PatK::Str(s.as_str().into()),
                        _ => {
                            self.errors.push(Diag::error("E0002", lo, "desende metin içi ifade kullanılamaz"));
                            return Err(());
                        }
                    }
                }
                T::Ident(n) if &*n == "_" => {
                    self.i += 1;
                    PatK::Wild
                }
                T::Ident(_) => {
                    let mut path: Vec<Name> = vec![self.ident()?.name];
                    while self.is(".") && !self.tok().nl {
                        self.i += 1;
                        path.push(self.ident()?.name);
                    }
                    let upper = upper(path.last().unwrap());
                    if upper && self.is("(") && !self.tok().nl && self.ident_at(1) && self.is_at(2, ":") {
                        self.i += 1;
                        let mut rest = false;
                        let fs = self.list(")", |p| {
                            if p.eat("..") {
                                rest = true;
                                return Ok(None);
                            }
                            let n = p.ident()?;
                            p.expect(":")?;
                            let q = if p.is(",") || p.is(")") {
                                Pat { kind: PatK::Bind(n.name.clone(), false), span: n.span }
                            } else {
                                p.pat()?
                            };
                            Ok(Some((n, q)))
                        })?;
                        PatK::Struct(path, fs.into_iter().flatten().collect(), rest)
                    } else if self.is("(") && !self.tok().nl {
                        self.i += 1;
                        PatK::Variant(path, Some(self.variant_pats()?))
                    } else if upper || path.len() > 1 {
                        PatK::Variant(path, None)
                    } else {
                        PatK::Bind(path.pop().unwrap(), false)
                    }
                }
                _ => {
                    self.expected("desen");
                    return Err(());
                }
            }
        };
        Ok(Pat { kind, span: lo.to(self.prev()) })
    }
}

/// Makro çağrısını token düzeyinde açar: parametreler yerine argüman tokenları
/// konur, gövdede `x :=`, `var x`, `for x`, `x =>` ile tanımlanan isimler hijyen için yeniden adlandırılır.
pub fn expand_macro(m: &MacroDecl, args: &[Vec<Token>], n: usize, call: Span) -> Result<Expr, Vec<Diag>> {
    let fixed = m.params.len() - m.variadic as usize;
    if args.len() < fixed || (!m.variadic && args.len() > fixed) {
        return Err(vec![Diag::error(
            "E0003",
            call,
            format!("'{}!' makrosu {} argüman bekliyor, {} verildi", m.name.name, m.params.len(), args.len()),
        )]);
    }
    let mut renames: Vec<Name> = vec![];
    let mut define = |t: &Token| match &t.t {
        T::Ident(x) if !m.params.contains(x) && !renames.contains(x) => renames.push(x.clone()),
        _ => {}
    };
    for (i, t) in m.body.iter().enumerate() {
        match t.t {
            T::Sym("var" | "for") => m.body.get(i + 1).into_iter().for_each(&mut define),
            T::Sym(":=" | "=>") if i > 0 => {
                // `x`, `(a, b)` ya da `Some(x)`: soldaki desenin adları.
                let (mut j, mut d) = (i, 0);
                while j > 0 {
                    j -= 1;
                    match m.body[j].t {
                        T::Sym(")") => d += 1,
                        T::Sym("(") => d -= 1,
                        T::Ident(ref x) if !upper(x) => define(&m.body[j]),
                        _ => {}
                    }
                    if d <= 0 {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    let sym = |s: &'static str, span| Token { t: T::Sym(s), span, nl: false, col: 1 };
    let mut out = vec![];
    subst(&m.body, m, args, fixed, &renames, n, &sym, &mut out);
    out.push(Token { t: T::Eof, span: call, nl: true, col: 0 });
    let mut p = Parser::new(out);
    let b = p.block();
    if !p.at_eof() {
        p.expected("makro gövdesinin sonu");
    }
    match p.errors.is_empty() {
        true => Ok(Expr { span: call, kind: ExprK::Block(b) }),
        false => Err(p.errors.into_iter().map(|d| d.label(call, "bu makro çağrısında")).collect()),
    }
}

/// Argümanı, makro satırından daha içeride sayılacak biçimde yerleştirir.
fn paste(a: &[Token], col: u32, out: &mut Vec<Token>) {
    out.extend(a.iter().map(|t| Token { col: t.col + col, ..t.clone() }));
}

/// Eski sözdiziminden kalan sözcükler için öneri.
fn old_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "fn" => "fonksiyon anahtar kelimesiz yazılır: `topla(a, b: Int) -> Int = a + b`",
        "let" => "değişken `x := değer` ile tanımlanır",
        "struct" | "enum" => "tipler `type Ad` ile tanımlanır",
        "impl" => "trait uygulaması `Tip: Trait`, metotlar `type` gövdesine yazılır",
        "match" => "`match` yerine `when` yazın",
        "mut" => "`&mut x` yerine `~x` yazın",
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
fn subst(
    body: &[Token], m: &MacroDecl, args: &[Vec<Token>], fixed: usize, renames: &[Name], n: usize,
    sym: &dyn Fn(&'static str, Span) -> Token, out: &mut Vec<Token>,
) {
    for t in body {
        match &t.t {
            T::Ident(x) => {
                if let Some(k) = m.params.iter().position(|p| p == x) {
                    if m.variadic && k == fixed {
                        for (j, a) in args[fixed..].iter().enumerate() {
                            if j > 0 {
                                out.push(sym(",", t.span));
                            }
                            paste(a, t.col, out);
                        }
                    } else {
                        let mut open = sym("(", t.span);
                        (open.nl, open.col) = (t.nl, t.col);
                        out.push(open);
                        paste(&args[k], t.col, out);
                        out.push(sym(")", t.span));
                    }
                } else if renames.contains(x) {
                    out.push(Token { t: T::Ident(format!("{x}#{n}").into()), ..t.clone() });
                } else {
                    out.push(t.clone());
                }
            }
            T::Str(parts) => {
                let parts = parts
                    .iter()
                    .map(|p| match p {
                        StrPart::Lit(s) => StrPart::Lit(s.clone()),
                        StrPart::Expr(ts, f) => {
                            let mut v = vec![];
                            subst(ts, m, args, fixed, renames, n, sym, &mut v);
                            StrPart::Expr(v, f.clone())
                        }
                    })
                    .collect();
                out.push(Token { t: T::Str(parts), ..t.clone() });
            }
            _ => out.push(t.clone()),
        }
    }
}
