//! `struct X with Show, Eq, ...` türetmeleri: kaynak metin üretip aynı
//! lexer/parser'dan geçirir, böylece ayrı bir kod yolu gerekmez.
use crate::ast::*;
use crate::diag::Diag;
use crate::lexer::lex;
use crate::types::Program;
use std::fmt::Write;

pub fn derive(p: &mut Program, t: &TypeDecl, d: &Ident) -> Option<ImplDecl> {
    let tr: &str = &d.name;
    if !["Show", "Eq", "Ord", "Clone", "Hash", "Default"].contains(&tr) {
        p.err(
            Diag::error("E0114", d.span, format!("'{tr}' otomatik türetilemez"))
                .help("türetilebilenler: Copy, Clone, Show, Eq, Ord, Hash, Default"),
        );
        return None;
    }
    let name = &t.name.name;
    let v = |pre: &str, n: usize| (0..n).map(|i| format!("{pre}{i}")).collect::<Vec<_>>();
    let pat = |vn: &Ident, fs: &[FieldDecl], pre: &str| -> String {
        if !t.is_enum {
            let l: Vec<String> = fs.iter().enumerate().map(|(i, f)| format!("{}: {pre}{i}", f.name.name)).collect();
            format!("{name} {{ {} }}", l.join(", "))
        } else if fs.is_empty() {
            format!("{name}.{vn}")
        } else {
            format!("{name}.{vn}({})", v(pre, fs.len()).join(", "))
        }
    };
    let mut s = String::new();
    let _ = match tr {
        "Show" => {
            s += "fn show(&self, out: &mut String) { match self {\n";
            for (vn, fs) in &t.variants {
                let _ = writeln!(s, "{} => {{", pat(vn, fs, "a"));
                let (open, close) = if !t.is_enum { (" { ", " }") } else { ("(", ")") };
                let _ = writeln!(s, "out.push(\"{vn}{}\")", if fs.is_empty() { String::new() } else { open.replace('{', "\\{") });
                for (i, f) in fs.iter().enumerate() {
                    let sep = if i > 0 { ", " } else { "" };
                    if t.is_enum {
                        let _ = writeln!(s, "out.push(\"{sep}\")");
                    } else {
                        let _ = writeln!(s, "out.push(\"{sep}{}: \")", f.name.name);
                    }
                    let _ = writeln!(s, "a{i}.debug(out)");
                }
                if !fs.is_empty() {
                    let _ = writeln!(s, "out.push(\"{}\")", close.replace('}', "\\}"));
                }
                s += "}\n";
            }
            s += "} }";
            Ok(())
        }
        "Eq" => {
            s += "fn eq(&self, other: &Self) -> Bool { match (self, other) {\n";
            for (vn, fs) in &t.variants {
                let c: Vec<String> = (0..fs.len()).map(|i| format!("a{i}.eq(b{i})")).collect();
                let c = if c.is_empty() { "true".into() } else { c.join(" and ") };
                let _ = writeln!(s, "({}, {}) => {c}", pat(vn, fs, "a"), pat(vn, fs, "b"));
            }
            if t.variants.len() > 1 {
                s += "_ => false\n";
            }
            write!(s, "}} }}")
        }
        "Ord" => {
            s += "fn cmp(&self, other: &Self) -> Int { match (self, other) {\n";
            for (vn, fs) in &t.variants {
                let _ = writeln!(s, "({}, {}) => {{", pat(vn, fs, "a"), pat(vn, fs, "b"));
                for i in 0..fs.len() {
                    let _ = writeln!(s, "let c{i} = a{i}.cmp(b{i})\nif c{i} != 0 {{ return c{i} }}");
                }
                s += "0 }\n";
            }
            if t.variants.len() > 1 {
                s += "(x, y) => {\nlet i = match x {\n";
                for side in 0..2 {
                    for (k, (vn, fs)) in t.variants.iter().enumerate() {
                        let args = if fs.is_empty() { String::new() } else { format!("({})", vec!["_"; fs.len()].join(", ")) };
                        let _ = writeln!(s, "{name}.{vn}{args} => {k}");
                    }
                    s += if side == 0 { "}\nlet j = match y {\n" } else { "}\ni - j }\n" };
                }
            }
            write!(s, "}} }}")
        }
        "Clone" => {
            s += "fn clone(&self) -> Self { match self {\n";
            for (vn, fs) in &t.variants {
                let body = if !t.is_enum {
                    let l: Vec<String> = fs.iter().enumerate().map(|(i, f)| format!("{}: a{i}.clone()", f.name.name)).collect();
                    format!("{name} {{ {} }}", l.join(", "))
                } else if fs.is_empty() {
                    format!("{name}.{vn}")
                } else {
                    format!("{name}.{vn}({})", (0..fs.len()).map(|i| format!("a{i}.clone()")).collect::<Vec<_>>().join(", "))
                };
                let _ = writeln!(s, "{} => {body}", pat(vn, fs, "a"));
            }
            write!(s, "}} }}")
        }
        "Hash" => {
            s += "fn hash(&self) -> U64 { match self {\n";
            for (k, (vn, fs)) in t.variants.iter().enumerate() {
                let _ = writeln!(s, "{} => {{ var h: U64 = {}", pat(vn, fs, "a"), k + 1);
                for i in 0..fs.len() {
                    let _ = writeln!(s, "h = hash_mix(h, a{i}.hash())");
                }
                s += "h }\n";
            }
            write!(s, "}} }}")
        }
        _ => {
            let (vn, fs) = match t.variants.first() {
                Some(v) if !t.is_enum || v.1.is_empty() => v,
                _ => {
                    p.err(Diag::error("E0114", d.span, "Default için enum'un ilk varyantı alansız olmalı"));
                    return None;
                }
            };
            if t.is_enum {
                write!(s, "fn default() -> Self {{ {name}.{vn} }}")
            } else {
                let l: Vec<String> = fs.iter().map(|f| format!("{}: Default.default()", f.name.name)).collect();
                write!(s, "fn default() -> Self {{ {name} {{ {} }} }}", l.join(", "))
            }
        }
    };
    let gs: Vec<String> = t.generics.iter().map(|g| format!("{}: {tr}", g.name.name)).collect();
    let ga: Vec<String> = t.generics.iter().map(|g| g.name.name.to_string()).collect();
    let (gs, ga) = if ga.is_empty() { (String::new(), String::new()) } else { (format!("[{}]", gs.join(", ")), format!("[{}]", ga.join(", "))) };
    let src = format!("impl{gs} {tr} for {name}{ga} {{\n{s}\n}}\n");
    let mut lexed = lex(d.span.file, &src);
    // Üretilen kodun hataları türetme adının konumunda gösterilir.
    fn fix(ts: &mut [crate::lexer::Token], s: crate::diag::Span) {
        for t in ts {
            t.span = s;
        }
    }
    fix(&mut lexed.tokens, d.span);
    let (items, errs) = crate::parser::parse_file(&lexed);
    p.diags.extend(errs);
    match items.into_iter().next() {
        Some(Item::Impl(i)) => {
            let mut im = (*i).clone();
            for (g, orig) in im.generics.iter_mut().zip(&t.generics) {
                g.bounds.extend(orig.bounds.clone());
            }
            Some(im)
        }
        _ => None,
    }
}
