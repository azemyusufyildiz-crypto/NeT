//! Biçimlendirici. Token dizisini korur; yalnızca boşluk ve girintiyi düzenler.
//! Çıktı yeniden taranıp aynı tokenları verdiği doğrulanır; aksi hâlde hata döner.
use crate::lexer::{lex, StrPart, Token, KEYWORDS, T};

enum Item<'a> {
    Tok(&'a Token),
    Comment(&'a str, bool),
}

pub fn format(src: &str) -> Result<String, String> {
    let lx = lex(0, src);
    if let Some(e) = lx.errors.first() {
        return Err(e.msg.clone());
    }
    let mut items: Vec<(usize, usize, Item)> = vec![];
    for t in &lx.tokens {
        if t.t != T::Eof {
            items.push((t.span.lo as usize, t.span.hi as usize, Item::Tok(t)));
        }
    }
    for c in &lx.comments {
        items.push((c.span.lo as usize, c.span.hi as usize, Item::Comment(&c.text, c.trailing)));
    }
    items.sort_by_key(|x| x.0);

    let mut out = String::new();
    // Açık parantezler: (satır başı girintisi, içerik girintisi, sıkı mı)
    let mut stack: Vec<(usize, usize, bool)> = vec![];
    let mut line_indent = 0;
    let mut prev: Option<&T> = None;
    let mut prefix = false;
    // Açık `|` parametre listesinin parantez derinliği.
    let mut bar: Option<usize> = None;
    let mut last_end = 0;
    let mut last_comment = false;
    for (n, (lo, hi, it)) in items.iter().enumerate() {
        let gap = &src[last_end..*lo];
        let mut nls = gap.matches('\n').count();
        if n == 0 {
            nls = 0;
        }
        last_end = *hi;
        let is_close = matches!(it, Item::Tok(Token { t: T::Sym(")" | "]" | "}"), .. }));
        if nls > 0 {
            // Açılıştan hemen sonra ve kapanıştan hemen önce boş satır bırakma.
            let after_open = matches!(prev, Some(T::Sym("{" | "(" | "["))) && !last_comment;
            out.push('\n');
            if nls > 1 && !after_open && !is_close {
                out.push('\n');
            }
            line_indent = match stack.last() {
                Some(s) if is_close => s.0,
                Some(s) => s.1,
                None => 0,
            };
            let cont = matches!(it, Item::Tok(Token { t: T::Sym("."), .. })) || (!is_close && !last_comment && prev.is_some_and(continues));
            if cont {
                line_indent += 1;
            }
            (0..line_indent).for_each(|_| out.push_str("    "));
        }
        match it {
            Item::Comment(text, trailing) => {
                if nls == 0 && n > 0 {
                    out.push_str(if *trailing && text.starts_with("//") { "  " } else { " " });
                }
                out.push_str(text);
                last_comment = true;
                // Yorumdan sonraki tokenın bağlamı değişmez.
                continue;
            }
            Item::Tok(t) => {
                let line_start = nls > 0 || n == 0;
                let is_prefix = line_start || prev.is_none_or(expects_operand) || prefix && matches!(prev, Some(T::Sym("&" | "*" | "-" | "~")));
                if !line_start && (last_comment || space(prev.unwrap(), prefix, bar == Some(stack.len()), &t.t, is_prefix, &stack)) {
                    out.push(' ');
                }
                last_comment = false;
                out.push_str(&src[*lo..*hi]);
                match &t.t {
                    T::Sym("{" | "(" | "[") => {
                        let tight = t.t != T::Sym("{") || matches!(prev, Some(T::Sym(".")));
                        // Aynı satırda açılan parantezler tek girinti düzeyi sayılır.
                        stack.push((line_indent, line_indent + 1, tight));
                    }
                    T::Sym(")" | "]" | "}") => {
                        stack.pop();
                    }
                    T::Sym("|") => {
                        // Kapanış parametre listesi: |x, y|
                        if bar == Some(stack.len()) {
                            bar = None;
                            prefix = false;
                            prev = Some(&T::Sym("=>"));
                            continue;
                        }
                        bar = is_prefix.then_some(stack.len());
                    }
                    _ => {}
                }
                prefix = is_prefix;
                prev = Some(&t.t);
            }
        }
    }
    let mut o: String = out.lines().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n");
    if !o.is_empty() {
        o.push('\n');
    }
    if !same(&lx.tokens, &lex(0, &o).tokens) {
        return Err("iç hata: biçimlendirme kodu değiştirecekti, dosyaya dokunulmadı".into());
    }
    Ok(o)
}

fn same(a: &[Token], b: &[Token]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.nl == y.nl
                && match (&x.t, &y.t) {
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

/// Satır sonunda kalmışsa ifadenin sürdüğünü gösteren operatörler.
fn continues(t: &T) -> bool {
    matches!(t, T::Sym("+" | "-" | "*" | "/" | "%" | "and" | "or" | "==" | "!=" | "<" | "<=" | ">" | ">=" | "=" | "|" | "^" | "<<" | ">>" | "=>"))
}

fn expects_operand(t: &T) -> bool {
    match t {
        T::Sym(s) => !matches!(*s, ")" | "]" | "}" | "self" | "Self" | "true" | "false" | "?"),
        _ => false,
    }
}

fn space(p: &T, p_prefix: bool, in_bar: bool, c: &T, c_prefix: bool, stack: &[(usize, usize, bool)]) -> bool {
    let word = |t: &T| matches!(t, T::Sym(s) if KEYWORDS.contains(s) && !matches!(*s, "self" | "Self" | "true" | "false"));
    let value = |t: &T| !matches!(t, T::Sym(_)) || matches!(t, T::Sym(")" | "]" | "self" | "Self" | "true" | "false" | "?"));
    match (p, c) {
        (_, T::Sym("," | ";" | ":" | "?" | ")" | "]" | "." | "..." )) => false,
        (T::Sym("@" | "(" | "[" | "."), _) => false,
        (T::Sym("{"), T::Sym("}")) => false,
        (T::Sym("{"), _) => !stack.last().is_some_and(|s| s.2),
        (_, T::Sym("}")) => !stack.last().is_some_and(|s| s.2),
        (_, T::Sym("{")) => true,
        (T::Ident(_), T::Sym("!")) | (T::Sym("]" | ")" | "?" | "Self"), T::Sym("!")) => false,
        (T::Sym("!"), T::Sym("(")) => false,
        (T::Sym(".." | "..="), _) | (_, T::Sym(".." | "..=")) => matches!(p, T::Sym("," | "{")),
        (T::Sym("&" | "*" | "-" | "~"), _) if p_prefix => false,
        (T::Sym("|"), _) if p_prefix && in_bar => false,
        (_, T::Sym("|")) if in_bar => false,
        (T::Sym("impl"), T::Sym("[")) => false,
        (p, T::Sym("(" | "[")) => word(p) || !value(p),
        _ => {
            let _ = c_prefix;
            true
        }
    }
}
