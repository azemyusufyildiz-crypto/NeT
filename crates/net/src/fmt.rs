//! Biçimlendirici. Token dizisini korur; yalnızca boşluk ve girintiyi düzenler.
//! Girinti anlam taşıdığı için çıktı yeniden ayrıştırılır ve aynı ağacı verdiği doğrulanır.
use crate::lexer::{lex, Lexed, StrPart, Token, KEYWORDS, T};

enum Item<'a> {
    Tok(&'a Token),
    Comment(&'a str, bool),
}

/// Satır girintilerini 0, 4, 8... düzeylerine çevirir: (özgün girinti, yeni girinti).
#[derive(Default)]
struct Levels {
    v: Vec<(usize, usize)>,
    /// Açık parantezin satırına ait düzey; altına inilmez.
    base: Option<usize>,
}

impl Levels {
    fn at(&mut self, col: usize) -> usize {
        let min = self.base.unwrap_or(0);
        while self.v.len() > min.max(1) && self.v.last().unwrap().0 > col {
            self.v.pop();
        }
        match self.v.last() {
            Some(&(o, n)) if col <= o && (self.base.is_some() || col == o) => n,
            Some(&(o, _)) if col < o => {
                self.v = vec![(col, 0)];
                0
            }
            top => {
                let n = top.map_or(0, |t| t.1 + 4);
                self.v.push((col, n));
                n
            }
        }
    }
    /// Yorum satırları düzey açıp kapatmaz.
    fn peek(&self, col: usize) -> usize {
        match self.v.iter().rev().find(|l| l.0 <= col) {
            Some(&(o, n)) => n + if col > o { 4 } else { 0 },
            None => 0,
        }
    }
}

pub fn format(src: &str) -> Result<String, String> {
    let lx = lex(0, src);
    if let Some(e) = lx.errors.first() {
        return Err(e.msg.clone());
    }
    let (tree, errs) = crate::parser::parse_file(&lx);
    if let Some(e) = errs.first() {
        return Err(format!("{}. satırda sözdizimi hatası: {}", src[..e.span.lo as usize].matches('\n').count() + 1, e.msg));
    }
    let mut items: Vec<(usize, usize, Item)> = vec![];
    for t in lx.tokens.iter().filter(|t| t.t != T::Eof) {
        items.push((t.span.lo as usize, t.span.hi as usize, Item::Tok(t)));
    }
    for c in &lx.comments {
        items.push((c.span.lo as usize, c.span.hi as usize, Item::Comment(&c.text, c.trailing)));
    }
    items.sort_by_key(|x| x.0);

    let mut out = String::new();
    let mut lv = Levels::default();
    let mut depth = 0usize;
    // Satır başındaki `[T]` tip parametreleri: kapanınca ardından boşluk gelir.
    let mut lead = None;
    let mut prev: Option<&T> = None;
    let mut prefix = false;
    // `x is (a, b)`: desen işleci olan `is` (metot adı değil).
    let mut is_op = false;
    let mut last_end = 0;
    let mut last_comment = false;
    let mut last_indent = 0;
    for (n, (lo, hi, it)) in items.iter().enumerate() {
        let nls = if n == 0 { 0 } else { src[last_end..*lo].matches('\n').count() };
        let new_line = nls > 0 || n == 0;
        last_end = *hi;
        if new_line {
            let start = src[..*lo].rfind('\n').map_or(0, |i| i + 1);
            let col = 1 + src[start..*lo].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum::<usize>();
            let ind = if let Item::Comment(..) = it { lv.peek(col) } else { lv.at(col) };
            if n > 0 {
                out.push('\n');
                if nls > 1 && (ind <= last_indent || last_comment) {
                    out.push('\n');
                }
            }
            out.extend(std::iter::repeat_n(' ', ind));
            last_indent = ind;
        }
        match it {
            Item::Comment(text, trailing) => {
                if !new_line {
                    out.push_str(if *trailing && text.starts_with("//") { "  " } else { " " });
                }
                out.push_str(text);
                last_comment = true;
            }
            Item::Tok(t) => {
                let is_prefix = new_line || prev.is_none_or(|p| !value(p));
                if !new_line && (last_comment || is_op || lead == Some(usize::MAX) && t.t != T::Sym(".") || space(prev.unwrap(), prefix, &t.t, is_prefix)) {
                    out.push(' ');
                }
                if lead == Some(usize::MAX) {
                    lead = None;
                }
                last_comment = false;
                out.push_str(&token_text(src, t));
                match &t.t {
                    T::Sym("(" | "[") => {
                        if new_line && t.t == T::Sym("[") && depth == 0 {
                            lead = Some(depth);
                        }
                        depth += 1;
                        if depth == 1 {
                            lv.base = Some(lv.v.len());
                        }
                    }
                    T::Sym(")" | "]") => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            if let Some(b) = lv.base.take() {
                                lv.v.truncate(b);
                            }
                        }
                        if lead == Some(depth) {
                            lead = Some(usize::MAX);
                        }
                    }
                    _ => {}
                }
                is_op = !new_line && matches!(&t.t, T::Ident(n) if &**n == "is") && prev.is_some_and(value);
                prefix = is_prefix;
                prev = Some(&t.t);
            }
        }
    }
    let mut o: String = out.lines().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n");
    if !o.is_empty() {
        o.push('\n');
    }
    let mut again = lex(0, &o);
    if !same(&lx.tokens, &mut again.tokens) || !same_tree(&tree, again, lx) {
        return Err("iç hata: biçimlendirme kodu değiştirecekti, dosyaya dokunulmadı".into());
    }
    Ok(o)
}

/// Tokenın metni; metin içindeki `{ifade}`lerin boşlukları da düzenlenir.
fn token_text(src: &str, t: &Token) -> String {
    let (mut at, hi) = (t.span.lo as usize, t.span.hi as usize);
    let mut out = String::new();
    if let T::Str(parts) = &t.t {
        for p in parts {
            let StrPart::Expr(ts, _) = p else { continue };
            let Some((end, ts)) = ts.split_last().filter(|x| !x.1.is_empty()) else { continue };
            let (a, b) = (ts[0].span.lo as usize, end.span.lo as usize);
            if src[a..b].contains("//") || src[a..b].contains("/*") {
                continue;
            }
            out.push_str(&src[at..a]);
            at = b;
            let (mut prev, mut prefix): (Option<&T>, bool) = (None, false);
            for t in ts {
                let is_prefix = prev.is_none_or(|p| !value(p));
                if prev.is_some_and(|p| space(p, prefix, &t.t, is_prefix)) {
                    out.push(' ');
                }
                out.push_str(&token_text(src, t));
                (prev, prefix) = (Some(&t.t), is_prefix);
            }
        }
    }
    out + &src[at..hi]
}

/// Tokenlar aynı mı? Aynıysa `b`nin konumlarını `a`nınkilerle değiştirir.
fn same(a: &[Token], b: &mut [Token]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            y.span = x.span;
            x.nl == y.nl
                && match (&x.t, &mut y.t) {
                    (T::Str(p), T::Str(q)) => {
                        p.len() == q.len()
                            && p.iter().zip(q).all(|z| match z {
                                (StrPart::Expr(m, f), StrPart::Expr(n, g)) => f == g && same(m, n),
                                (x, y) => x == y,
                            })
                    }
                    (x, y) => x == y,
                }
        })
}

/// Yeni girintilerle de aynı ağaç mı çıkıyor? (Tokenların `col` alanı dışında.)
fn same_tree(tree: &[crate::ast::Item], b: Lexed, a: Lexed) -> bool {
    let text = |t: &[crate::ast::Item]| {
        let s = format!("{t:?}");
        let mut o = String::with_capacity(s.len());
        for (i, p) in s.split(", col: ").enumerate() {
            o.push_str(if i == 0 { p } else { p.trim_start_matches(|c: char| c.is_ascii_digit()) });
        }
        o
    };
    let (t, errs) = crate::parser::parse_file(&Lexed { comments: a.comments, ..b });
    errs.is_empty() && text(tree) == text(&t)
}

/// Bir değeri bitiren token: ardından gelen `-`, `&`, `(` ikili işlem ya da çağrıdır.
fn value(t: &T) -> bool {
    !matches!(t, T::Sym(_)) || matches!(t, T::Sym(")" | "]" | "self" | "Self" | "true" | "false" | "?" | "!"))
}

fn space(p: &T, p_prefix: bool, c: &T, c_prefix: bool) -> bool {
    let word = |t: &T| matches!(t, T::Sym(s) if KEYWORDS.contains(s) && !matches!(*s, "self" | "Self" | "true" | "false"));
    match (p, c) {
        (_, T::Sym("," | ";" | ":" | "?" | ")" | "]" | "...")) => false,
        (T::Sym("@" | "(" | "[" | "."), _) => false,
        // `..` ile `.alan` bitişik yazılırsa `...` okunur.
        (T::Sym(".." | "..="), T::Sym(".")) => true,
        (T::Sym("&" | "*" | "-" | "~" | "^"), _) if p_prefix => false,
        (_, T::Sym(".")) => c_prefix,
        (T::Sym(".." | "..="), _) => false,
        (_, T::Sym(".." | "..=")) => matches!(p, T::Sym(",")) || word(p),
        (T::Ident(_) | T::Sym("]" | ")" | "?" | "!" | "Self"), T::Sym("!")) => false,
        (p, T::Sym("(" | "[")) => word(p) || !value(p),
        _ => true,
    }
}
