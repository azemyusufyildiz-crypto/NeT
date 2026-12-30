//! `type X: Show, Eq, ...` türetmeleri: kaynak metin üretip aynı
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
        if !t.is_enum && fs.is_empty() {
            "_".into()
        } else if !t.is_enum {
            let l: Vec<String> = fs.iter().enumerate().map(|(i, f)| format!("{}: {pre}{i}", f.name.name)).collect();
            format!("{name}({})", l.join(", "))
        } else if fs.is_empty() {
            format!("{name}.{vn}")
        } else {
            format!("{name}.{vn}({})", v(pre, fs.len()).join(", "))
        }
    };
    // Metot 4, `when` dalları 8, dal gövdeleri 12 boşluk içeride.
    let mut s = String::new();
    match tr {
        "Show" => {
            s += "    show(self, out: ~String) = when self\n";
            for (vn, fs) in &t.variants {
                let _ = writeln!(s, "        {} ->", pat(vn, fs, "a"));
                let mut push = |x: String| {
                    let _ = writeln!(s, "            {x}");
                };
                                push(format!("out.push(\"{vn}{}\")", if fs.is_empty() { "" } else { "(" }));
                for (i, f) in fs.iter().enumerate() {
                    let sep = if i > 0 { ", " } else { "" };
                    push(if t.is_enum { format!("out.push(\"{sep}\")") } else { format!("out.push(\"{sep}{}: \")", f.name.name) });
                    push(format!("a{i}.debug(out)"));
                }
                if !fs.is_empty() {
                    push("out.push(\")\")".into());
                }
            }
        }
        "Eq" => {
            s += "    eq(self, other: &Self) -> Bool = when (self, other)\n";
            for (vn, fs) in &t.variants {
                let c: Vec<String> = (0..fs.len()).map(|i| format!("a{i}.eq(b{i})")).collect();
                let c = if c.is_empty() { "true".into() } else { c.join(" and ") };
                let _ = writeln!(s, "        ({}, {}) -> {c}", pat(vn, fs, "a"), pat(vn, fs, "b"));
            }
            if t.variants.len() > 1 {
                s += "        _ -> false\n";
            }
        }
        "Ord" => {
            s += "    cmp(self, other: &Self) -> Int = when (self, other)\n";
            for (vn, fs) in &t.variants {
                let _ = writeln!(s, "        ({}, {}) ->", pat(vn, fs, "a"), pat(vn, fs, "b"));
                for i in 0..fs.len() {
                    let _ = writeln!(s, "            c{i} := a{i}.cmp(b{i})\n            if c{i} != 0: return c{i}");
                }
                s += "            0\n";
            }
            if t.variants.len() > 1 {
                s += "        (x, y) ->\n";
                for (i, x) in [("i", "x"), ("j", "y")] {
                    let _ = writeln!(s, "            {i} := when {x}");
                    for (k, (vn, fs)) in t.variants.iter().enumerate() {
                        let args = if fs.is_empty() { String::new() } else { format!("({})", vec!["_"; fs.len()].join(", ")) };
                        let _ = writeln!(s, "                {name}.{vn}{args} -> {k}");
                    }
                }
                s += "            i - j\n";
            }
        }
        "Clone" => {
            s += "    clone(self) -> Self = when self\n";
            for (vn, fs) in &t.variants {
                let l: Vec<String> = fs
                    .iter()
                    .enumerate()
                    .map(|(i, f)| if t.is_enum { format!("a{i}.clone()") } else { format!("{}: a{i}.clone()", f.name.name) })
                    .collect();
                let to = if t.is_enum { format!("{name}.{vn}") } else { name.to_string() };
                let args = if t.is_enum && fs.is_empty() { String::new() } else { format!("({})", l.join(", ")) };
                let _ = writeln!(s, "        {} -> {to}{args}", pat(vn, fs, "a"));
            }
        }
        "Hash" => {
            s += "    hash(self) -> U64 = when self\n";
            for (k, (vn, fs)) in t.variants.iter().enumerate() {
                let _ = writeln!(s, "        {} ->\n            var h: U64 = {}", pat(vn, fs, "a"), k + 1);
                for i in 0..fs.len() {
                    let _ = writeln!(s, "            h = hash_mix(h, a{i}.hash())");
                }
                s += "            h\n";
            }
        }
        _ => {
            let (vn, fs) = match t.variants.first() {
                Some(v) if !t.is_enum || v.1.is_empty() => v,
                _ => {
                    p.err(Diag::error("E0114", d.span, "Default için ilk varyant alansız olmalı"));
                    return None;
                }
            };
            let l: Vec<String> = fs.iter().map(|f| format!("{}: Default.default()", f.name.name)).collect();
            let v = if t.is_enum { format!("{name}.{vn}") } else { format!("{name}({})", l.join(", ")) };
            let _ = writeln!(s, "    default() -> Self = {v}");
        }
    }
    let gs: Vec<String> = t.generics.iter().map(|g| format!("{}: {tr}", g.name.name)).collect();
    let ga: Vec<String> = t.generics.iter().map(|g| g.name.name.to_string()).collect();
    let (gs, ga) = if ga.is_empty() { (String::new(), String::new()) } else { (format!("[{}] ", gs.join(", ")), format!("[{}]", ga.join(", "))) };
    let src = format!("{gs}{name}{ga}: {tr}\n{s}");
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
