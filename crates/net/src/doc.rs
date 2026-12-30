//! Belge üretici: `///` açıklamaları ve gerçek imzalardan Markdown üretir.
use crate::ast::Item;
use crate::types::*;
use std::fmt::Write;

pub fn module(p: &Program, m: ModId, title: &str) -> String {
    let mut o = format!("## {title}\n");
    let md = &p.modules[m];
    let para = |o: &mut String, d: &str| {
        if !d.is_empty() {
            let _ = writeln!(o, "\n{}", d.replace('\n', " "));
        }
    };
    let line = |id: FnId| {
        let f = &p.fns[id];
        let d = f.decl.doc.replace('\n', " ");
        let from = f.decl.from.as_ref().map_or(String::new(), |v| format!(" from {}", v.iter().map(|i| &*i.name).collect::<Vec<_>>().join(", ")));
        format!("- `{}{from}`{}{d}\n", p.show_sig(id), if d.is_empty() { "" } else { " — " })
    };
    let mut fns = String::new();
    let mut consts = String::new();
    for it in &md.items {
        match it {
            Item::Type(t) if t.is_pub => {
                let Some((Def::Adt(id), _)) = md.scope.get(&t.name.name).copied() else { continue };
                let a = &p.adts[id];
                let g = if a.generics.names.is_empty() { String::new() } else { format!("[{}]", a.generics.names.join(", ")) };
                let _ = writeln!(o, "\n### type `{}{g}`", a.name);
                para(&mut o, &t.doc);
                if a.is_enum {
                    let v: Vec<String> = a
                        .variants
                        .iter()
                        .map(|v| {
                            let f: Vec<String> = v.fields.iter().map(|f| p.show(&f.ty)).collect();
                            if f.is_empty() { format!("`{}`", v.name) } else { format!("`{}({})`", v.name, f.join(", ")) }
                        })
                        .collect();
                    let _ = writeln!(o, "\nVaryantlar: {}", v.join(", "));
                } else {
                    let v: Vec<String> =
                        a.variants[0].fields.iter().filter(|f| f.is_pub).map(|f| format!("`{}: {}`", f.name, p.show(&f.ty))).collect();
                    if !v.is_empty() {
                        let _ = writeln!(o, "\nAlanlar: {}", v.join(", "));
                    }
                }
                methods(p, &mut o, &|t| matches!(t, Ty::Adt(i, _) if *i == id), &line);
            }
            Item::Alias(t) if t.is_pub => {
                let Some((Def::Alias(id), _)) = md.scope.get(&t.name.name).copied() else { continue };
                let a = &p.aliases[id];
                let g = if a.names.is_empty() { String::new() } else { format!("[{}]", a.names.join(", ")) };
                let _ = writeln!(o, "\n### type `{}{g} = {}`", t.name.name, a.ty.as_ref().map_or(String::new(), |t| p.show(t)));
                para(&mut o, &t.doc);
            }
            Item::Trait(t) if t.is_pub && &*t.name.name != "SendMarker" => {
                let Some((Def::Trait(id), _)) = md.scope.get(&t.name.name).copied() else { continue };
                let tr = &p.traits[id];
                let def = |i: usize| tr.defaults[i].as_ref().map_or(String::new(), |d| format!(" = {}", p.show(d)));
                let k = tr.defaults.len() - tr.assoc.len();
                let gs: Vec<String> = tr.generics.names[1..=k].iter().enumerate().map(|(i, n)| format!("{n}{}", def(i))).collect();
                let g = if gs.is_empty() { String::new() } else { format!("[{}]", gs.join(", ")) };
                let _ = writeln!(o, "\n### trait `{}{g}`", tr.name);
                para(&mut o, &t.doc);
                o.push('\n');
                tr.assoc.iter().enumerate().for_each(|(i, a)| o += &format!("- `type {a}{}`\n", def(k + i)));
                tr.methods.iter().for_each(|f| o += &line(*f));
            }
            Item::Fn(f) if f.is_pub => {
                let internal = f.ext.is_some()
                    || ["str_", "list_", "show_", "to_error", "main_result", "hash_mix", "last_os", "slice_", "string_view"].iter().any(|x| f.name.name.starts_with(x)) && m == 0;
                if let (Some((Def::Fn(id), _)), false) = (md.scope.get(&f.name.name).copied(), internal) {
                    fns += &line(id);
                }
            }
            Item::Const(c) if c.is_pub => {
                let _ = writeln!(consts, "- `const {}`", c.name.name);
            }
            _ => {}
        }
    }
    if m == 0 {
        for (n, t) in [("Int", INT), ("Float", FLOAT), ("Char", Ty::Char)] {
            let _ = writeln!(o, "\n### tip `{n}`");
            if n == "Int" {
                o += "\nDiğer tamsayı tipleri (I8, I16, I32, Byte, U16, U32, U64) aynı metotlara sahiptir; `abs` ve `sign` yalnızca işaretlilerde vardır.\n";
            }
            methods(p, &mut o, &|x| *x == t, &line);
        }
    }
    if !consts.is_empty() {
        let _ = write!(o, "\n### Sabitler\n\n{consts}");
    }
    if !fns.is_empty() {
        let _ = write!(o, "\n### Fonksiyonlar\n\n{fns}");
    }
    o
}

fn methods(p: &Program, o: &mut String, is: &dyn Fn(&Ty) -> bool, line: &dyn Fn(FnId) -> String) {
    let mut v: Vec<FnId> = vec![];
    let mut traits: Vec<&str> = vec![];
    for im in &p.impls {
        if !is(&im.self_ty) {
            continue;
        }
        match &im.trait_ref {
            None => v.extend(im.methods.values().filter(|f| p.fns[**f].is_pub)),
            Some((t, _)) if &*p.traits[*t].name != "SendMarker" => traits.push(&p.traits[*t].name),
            _ => {}
        }
    }
    v.sort();
    traits.sort();
    traits.dedup();
    if !v.is_empty() {
        o.push('\n');
    }
    v.iter().for_each(|f| *o += &line(*f));
    if !traits.is_empty() {
        let _ = writeln!(o, "\nUyguladığı trait'ler: {}", traits.join(", "));
    }
}
