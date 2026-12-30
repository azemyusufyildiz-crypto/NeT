//! Lexer: kaynak metni token dizisine çevirir. Satır sonları ayrı token değil,
//! token üzerindeki `nl` bayrağıdır; deyim sonlarına parser karar verir.
use crate::diag::{Diag, Span};
use std::rc::Rc;

pub type Name = Rc<str>;

#[derive(Clone, Debug, PartialEq)]
pub enum StrPart {
    Lit(String),
    /// `{ifade}` ya da `{ifade:biçim}`: içerideki tokenlar ve biçim metni.
    Expr(Vec<Token>, String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum T {
    Ident(Name),
    Int(i128),
    Float(f64),
    Str(Vec<StrPart>),
    Char(char),
    /// Anahtar kelimeler ve noktalama.
    Sym(&'static str),
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub t: T,
    pub span: Span,
    /// Bu tokendan önce satır sonu var mı?
    pub nl: bool,
    /// Tokenın bulunduğu satırın girintisi (1'den başlar; sekme 4 sayılır).
    pub col: u32,
}

pub struct Comment {
    pub span: Span,
    pub text: String,
    /// Satırın sonunda, koddan sonra mı yazılmış?
    pub trailing: bool,
}

pub const KEYWORDS: &[&str] = &[
    "var", "const", "trait", "for", "in", "if", "else", "while", "loop", "when", "do",
    "return", "break", "continue", "use", "pub", "macro", "test", "async", "await", "unsafe", "extern", "move",
    "and", "or", "not", "as", "true", "false", "self", "Self", "dyn",
];

// Uzun semboller önce gelmeli.
const SYMS: &[&str] = &[
    "<<=", ">>=", "..=", "...", ":=", "->", "=>", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>",
    "..", "||", "+", "-", "*", "/", "%", "=", "<", ">", "!", "?", "&", "|", "^", "~", "(", ")", "[", "]", "{", "}", ",", ".",
    ":", ";", "@",
];

pub struct Lexed {
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub errors: Vec<Diag>,
}

pub fn lex(file: u32, src: &str) -> Lexed {
    let mut lx = Lexer { file, src, b: src.as_bytes(), pos: 0, out: Lexed { tokens: vec![], comments: vec![], errors: vec![] } };
    lx.run(src.len());
    let mut out = lx.out;
    let n = src.len() as u32;
    out.tokens.push(Token { t: T::Eof, span: Span { file, lo: n, hi: n }, nl: true, col: 0 });
    out
}

struct Lexer<'a> {
    file: u32,
    src: &'a str,
    b: &'a [u8],
    pos: usize,
    out: Lexed,
}

fn ident_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}
fn ident_cont(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

impl<'a> Lexer<'a> {
    fn span(&self, lo: usize) -> Span {
        Span { file: self.file, lo: lo as u32, hi: self.pos as u32 }
    }
    fn err(&mut self, lo: usize, msg: impl Into<String>) {
        let s = self.span(lo);
        self.out.errors.push(Diag::error("E0001", s, msg));
    }
    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn run(&mut self, end: usize) {
        let (mut nl, mut col) = (true, 1);
        while self.pos < end {
            let lo = self.pos;
            let c = self.peek().unwrap();
            if c == '\n' {
                nl = true;
                self.pos += 1;
                continue;
            }
            if c.is_whitespace() || c == '\u{feff}' {
                self.pos += c.len_utf8();
                continue;
            }
            let rest = &self.src[lo..end];
            if nl && !rest.starts_with("//") && !rest.starts_with("/*") {
                let line = self.src[..lo].rfind('\n').map_or(0, |n| n + 1);
                col = 1 + self.src[line..lo].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum::<u32>();
            }
            if rest.starts_with("//") {
                self.pos = lo + rest.find('\n').unwrap_or(rest.len());
                let text = self.src[lo..self.pos].trim_end().to_string();
                let span = self.span(lo);
                self.out.comments.push(Comment { span, text, trailing: !nl });
                continue;
            }
            if rest.starts_with("/*") {
                let mut depth = 0;
                while self.pos < end {
                    if self.src.as_bytes()[self.pos..].starts_with(b"/*") {
                        depth += 1;
                        self.pos += 2;
                    } else if self.b[self.pos..].starts_with(b"*/") {
                        depth -= 1;
                        self.pos += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        self.pos += 1;
                    }
                }
                if depth > 0 {
                    self.pos = end;
                    self.err(lo, "blok yorumu kapatılmamış");
                }
                let text = self.src[lo..self.pos].to_string();
                let has_nl = text.contains('\n');
                let span = self.span(lo);
                self.out.comments.push(Comment { span, text, trailing: !nl });
                nl |= has_nl;
                continue;
            }
            let t = if ident_start(c) {
                while self.pos < end && self.peek().is_some_and(ident_cont) {
                    self.pos += self.peek().unwrap().len_utf8();
                }
                let w = &self.src[lo..self.pos];
                match KEYWORDS.iter().find(|k| **k == w) {
                    Some(k) => T::Sym(k),
                    None => T::Ident(w.into()),
                }
            } else if c.is_ascii_digit() {
                self.number(end)
            } else if c == '"' {
                self.string(end)
            } else if c == '`' {
                self.pos += 1;
                match self.src[self.pos..end].find('`') {
                    Some(n) => {
                        let s = self.src[self.pos..self.pos + n].to_string();
                        self.pos += n + 1;
                        T::Str(vec![StrPart::Lit(s)])
                    }
                    None => {
                        self.pos = end;
                        self.err(lo, "ham metin kapatılmamış: '`' bekleniyordu");
                        T::Str(vec![])
                    }
                }
            } else if c == '\'' {
                self.pos += 1;
                let ch = match self.peek() {
                    Some('\\') => self.escape(),
                    Some('\n') | None => {
                        self.err(lo, "karakter sabiti kapatılmamış");
                        continue;
                    }
                    Some(c) => {
                        self.pos += c.len_utf8();
                        c
                    }
                };
                if self.peek() == Some('\'') {
                    self.pos += 1;
                } else {
                    self.err(lo, "karakter sabiti tek bir karakter içermeli ve ' ile bitmeli");
                }
                T::Char(ch)
            } else if let Some(s) = SYMS.iter().find(|s| rest.starts_with(**s)) {
                self.pos += s.len();
                T::Sym(s)
            } else {
                self.pos += c.len_utf8();
                self.err(lo, format!("beklenmeyen karakter: '{c}'"));
                continue;
            };
            let span = self.span(lo);
            self.out.tokens.push(Token { t, span, nl, col });
            nl = false;
        }
    }

    fn number(&mut self, end: usize) -> T {
        let lo = self.pos;
        let rest = &self.src[lo..end];
        for (p, radix) in [("0x", 16), ("0b", 2), ("0o", 8)] {
            if rest.starts_with(p) {
                self.pos += 2;
                while self.pos < end && (self.b[self.pos].is_ascii_alphanumeric() || self.b[self.pos] == b'_') {
                    self.pos += 1;
                }
                let s = self.src[lo + 2..self.pos].replace('_', "");
                return match i128::from_str_radix(&s, radix) {
                    Ok(v) if v <= u64::MAX as i128 => T::Int(v),
                    _ => {
                        self.err(lo, "geçersiz tamsayı sabiti");
                        T::Int(0)
                    }
                };
            }
        }
        let digits = |s: &mut Self| {
            while s.pos < end && (s.b[s.pos].is_ascii_digit() || s.b[s.pos] == b'_') {
                s.pos += 1;
            }
        };
        digits(self);
        let mut float = false;
        if self.pos + 1 < end && self.b[self.pos] == b'.' && self.b[self.pos + 1].is_ascii_digit() {
            float = true;
            self.pos += 1;
            digits(self);
        }
        if self.pos < end && matches!(self.b[self.pos], b'e' | b'E') {
            let save = self.pos;
            self.pos += 1;
            if self.pos < end && matches!(self.b[self.pos], b'+' | b'-') {
                self.pos += 1;
            }
            if self.pos < end && self.b[self.pos].is_ascii_digit() {
                float = true;
                digits(self);
            } else {
                self.pos = save;
            }
        }
        if self.pos < end && self.peek().is_some_and(ident_start) {
            self.err(lo, "sayı sabitinin hemen ardından harf gelemez");
        }
        let s = self.src[lo..self.pos].replace('_', "");
        if float {
            return T::Float(s.parse().unwrap_or(0.0));
        }
        match s.parse::<i128>() {
            Ok(v) if v <= u64::MAX as i128 => T::Int(v),
            _ => {
                self.err(lo, "tamsayı sabiti 64 bite sığmıyor");
                T::Int(0)
            }
        }
    }

    fn escape(&mut self) -> char {
        let lo = self.pos;
        self.pos += 1;
        let c = match self.peek() {
            Some(c) => c,
            None => return ' ',
        };
        self.pos += c.len_utf8();
        match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '0' => '\0',
            'e' => '\x1b',
            '\\' | '"' | '\'' | '{' | '}' => c,
            'u' if self.peek() == Some('{') => {
                let close = self.src[self.pos..].find('}').map(|n| self.pos + n);
                let ch = close
                    .and_then(|e| u32::from_str_radix(&self.src[self.pos + 1..e], 16).ok())
                    .and_then(char::from_u32);
                match (close, ch) {
                    (Some(e), Some(ch)) => {
                        self.pos = e + 1;
                        ch
                    }
                    _ => {
                        self.err(lo, "geçersiz unicode kaçışı; örnek: \\u{1F600}");
                        ' '
                    }
                }
            }
            _ => {
                self.err(lo, format!("bilinmeyen kaçış dizisi: \\{c}"));
                c
            }
        }
    }

    fn string(&mut self, end: usize) -> T {
        let lo = self.pos;
        self.pos += 1;
        let mut parts = vec![];
        let mut cur = String::new();
        loop {
            if self.pos >= end {
                self.err(lo, "metin kapatılmamış: '\"' bekleniyordu");
                break;
            }
            let c = self.peek().unwrap();
            match c {
                '"' => {
                    self.pos += 1;
                    break;
                }
                '\\' => cur.push(self.escape()),
                '{' => {
                    let open = self.pos;
                    self.pos += 1;
                    let Some((expr_end, close)) = self.find_interp(end) else {
                        self.err(open, "metin içindeki '{' kapatılmamış; süslü parantez yazmak için \\{ kullanın");
                        self.pos = end;
                        break;
                    };
                    if !cur.is_empty() {
                        parts.push(StrPart::Lit(std::mem::take(&mut cur)));
                    }
                    let start = self.pos;
                    let mut sub = Lexer {
                        file: self.file,
                        src: self.src,
                        b: self.b,
                        pos: start,
                        out: Lexed { tokens: vec![], comments: vec![], errors: vec![] },
                    };
                    sub.run(expr_end);
                    self.out.errors.append(&mut sub.out.errors);
                    let mut toks = sub.out.tokens;
                    self.pos = close + 1;
                    if toks.is_empty() {
                        self.err(open, "boş '{}': içine bir ifade yazın veya \\{ \\} kullanın");
                    }
                    for t in &mut toks {
                        t.nl = false;
                    }
                    let s = Span { file: self.file, lo: expr_end as u32, hi: expr_end as u32 };
                    toks.push(Token { t: T::Eof, span: s, nl: true, col: 0 });
                    let fmt = if expr_end < close { self.src[expr_end + 1..close].to_string() } else { String::new() };
                    parts.push(StrPart::Expr(toks, fmt));
                }
                _ => {
                    cur.push(c);
                    self.pos += c.len_utf8();
                }
            }
        }
        if !cur.is_empty() {
            parts.push(StrPart::Lit(cur));
        }
        T::Str(parts)
    }

    /// `{` sonrasından başlayıp ifadenin sonunu (biçim ':' veya '}') ve kapanışı bulur.
    fn find_interp(&self, end: usize) -> Option<(usize, usize)> {
        let (mut depth, mut i, mut colon) = (0i32, self.pos, None);
        while i < end {
            match self.b[i] {
                b'(' | b'[' | b'{' => depth += 1,
                b'}' if depth == 0 => return Some((colon.unwrap_or(i), i)),
                b')' | b']' | b'}' => depth -= 1,
                b':' if depth == 0 && colon.is_none() => colon = Some(i),
                b'`' => i += self.b[i + 1..end].iter().position(|c| *c == b'`').map_or(0, |n| n + 1),
                b'"' => {
                    i += 1;
                    while i < end && self.b[i] != b'"' {
                        if self.b[i] == b'\\' {
                            i += 1;
                        }
                        i += 1;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        None
    }
}
