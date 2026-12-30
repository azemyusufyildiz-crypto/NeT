//! Dil sunucusu (LSP, stdio üzerinden JSON-RPC): tanılama, hover, tanıma git,
//! tamamlama, belge simgeleri ve biçimlendirme.
use crate::ast::Item;
use crate::diag::{Level, Span};
use crate::json::*;
use crate::types::*;
use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};

struct Server {
    docs: HashMap<PathBuf, String>,
    /// Son çözümleme (dosya -> program).
    last: HashMap<PathBuf, Program>,
}

pub fn run() {
    let mut sv = Server { docs: HashMap::new(), last: HashMap::new() };
    let mut inp = std::io::stdin().lock();
    loop {
        let mut len = 0usize;
        loop {
            let mut l = String::new();
            if inp.read_line(&mut l).unwrap_or(0) == 0 {
                return;
            }
            let l = l.trim();
            if l.is_empty() {
                break;
            }
            if let Some((k, v)) = l.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
        }
        if len > 64 << 20 {
            return;
        }
        let mut b = vec![0; len];
        if inp.read_exact(&mut b).is_err() {
            return;
        }
        let Some(m) = parse(&String::from_utf8_lossy(&b)) else { continue };
        let method = m.get("method").str().to_string();
        if method == "exit" {
            return;
        }
        let r = sv.handle(&method, m.get("params"));
        if *m.get("id") != J::Null {
            send(match r {
                Some(r) => obj(vec![("jsonrpc", s("2.0")), ("id", m.get("id").clone()), ("result", r)]),
                None => obj(vec![
                    ("jsonrpc", s("2.0")),
                    ("id", m.get("id").clone()),
                    ("error", obj(vec![("code", J::Num(-32601.0)), ("message", s(format!("desteklenmiyor: {method}")))])),
                ]),
            });
        }
    }
}

fn send(j: J) {
    let mut o = String::new();
    j.write(&mut o);
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "Content-Length: {}\r\n\r\n{o}", o.len());
    let _ = out.flush();
}

fn from_uri(u: &str) -> PathBuf {
    let p = u.strip_prefix("file://").unwrap_or(u).as_bytes();
    let mut o = vec![];
    let mut i = 0;
    while i < p.len() {
        if p[i] == b'%' {
            if let Some(b) = p.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                o.push(b);
                i += 3;
                continue;
            }
        }
        o.push(p[i]);
        i += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&o).into_owned())
}
fn to_uri(p: &str) -> String {
    let mut o = String::from("file://");
    for b in p.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o += &format!("%{b:02X}");
        }
    }
    o
}

/// Bayt konumu -> LSP konumu (UTF-16 sütun).
fn pos(text: &str, off: usize) -> J {
    let off = off.min(text.len());
    let st = text[..off].rfind('\n').map_or(0, |i| i + 1);
    let line = text[..off].matches('\n').count();
    obj(vec![("line", n(line)), ("character", n(text[st..off].encode_utf16().count()))])
}
fn offset(text: &str, p: &J) -> usize {
    let mut st = 0;
    for _ in 0..p.get("line").num() {
        match text[st..].find('\n') {
            Some(i) => st += i + 1,
            None => return text.len(),
        }
    }
    let mut left = p.get("character").num();
    for (i, c) in text[st..].char_indices() {
        if left == 0 || c == '\n' {
            return st + i;
        }
        left = left.saturating_sub(c.len_utf16());
    }
    text.len()
}
fn range(text: &str, s: Span) -> J {
    obj(vec![("start", pos(text, s.lo as usize)), ("end", pos(text, s.hi as usize))])
}

impl Server {
    fn handle(&mut self, method: &str, p: &J) -> Option<J> {
        let file = from_uri(p.get("textDocument").get("uri").str());
        Some(match method {
            "initialize" => {
                let sync = obj(vec![("openClose", J::Bool(true)), ("change", n(1))]);
                let caps = obj(vec![
                    ("textDocumentSync", sync),
                    ("hoverProvider", J::Bool(true)),
                    ("definitionProvider", J::Bool(true)),
                    ("documentSymbolProvider", J::Bool(true)),
                    ("documentFormattingProvider", J::Bool(true)),
                    ("completionProvider", obj(vec![("triggerCharacters", J::Arr(vec![s(".")]))])),
                ]);
                obj(vec![("capabilities", caps), ("serverInfo", obj(vec![("name", s("net")), ("version", s(env!("CARGO_PKG_VERSION")))]))])
            }
            "textDocument/didOpen" => {
                self.docs.insert(file.clone(), p.get("textDocument").get("text").str().into());
                self.check(&file);
                J::Null
            }
            "textDocument/didChange" => {
                self.docs.insert(file.clone(), p.get("contentChanges").idx(0).get("text").str().into());
                self.check(&file);
                J::Null
            }
            "textDocument/didClose" => {
                self.docs.remove(&file);
                self.last.remove(&file);
                J::Null
            }
            "shutdown" | "initialized" | "textDocument/didSave" | "$/cancelRequest" => J::Null,
            "textDocument/hover" => match self.at(&file, p.get("position")) {
                Some((pr, i)) => {
                    let h = &pr.hovers[i];
                    let (sig, doc) = h.text.split_once("\n\n").unwrap_or((&h.text, ""));
                    let v = format!("```net\n{sig}\n```\n{doc}");
                    obj(vec![("contents", obj(vec![("kind", s("markdown")), ("value", s(v))]))])
                }
                None => J::Null,
            },
            "textDocument/definition" => match self.at(&file, p.get("position")) {
                Some((pr, i)) => match pr.hovers[i].def {
                    Some(d) if !pr.sm.files[d.file as usize].path.starts_with("<std>") => {
                        let f = &pr.sm.files[d.file as usize];
                        obj(vec![("uri", s(to_uri(&f.path))), ("range", range(&f.text, d))])
                    }
                    _ => J::Null,
                },
                None => J::Null,
            },
            "textDocument/formatting" => {
                let t = self.docs.get(&file)?;
                match crate::fmt::format(t) {
                    Ok(o) if o != *t => {
                        let all = Span { file: 0, lo: 0, hi: t.len() as u32 };
                        J::Arr(vec![obj(vec![("range", range(t, all)), ("newText", s(o))])])
                    }
                    _ => J::Arr(vec![]),
                }
            }
            "textDocument/documentSymbol" => self.symbols(&file),
            "textDocument/completion" => self.complete(&file, p.get("position")),
            _ => return None,
        })
    }

    fn check(&mut self, file: &Path) {
        let pk = match crate::pkg::packages_for(file) {
            Ok(p) => p,
            Err(_) => vec![crate::resolve::Package {
                name: "program".into(),
                src: file.parent().map(|p| p.to_path_buf()).unwrap_or_default(),
                deps: HashMap::new(),
            }],
        };
        let (pr, _) = crate::driver::analyze(file, pk, self.docs.clone(), true);
        let text = &self.docs[file];
        let name = file.display().to_string();
        // Derleyicinin eklediği kopyalar soluk ipucu olarak gösterilir.
        let copies: Vec<J> = pr
            .copies
            .iter()
            .map(|c| (c.0, format!("burada kopya var: {}", c.1)))
            .chain(pr.auto_mut.iter().map(|s| (*s, "bu çağrı değeri değiştiriyor (`~`)".to_string())))
            .filter(|c| pr.sm.files[c.0.file as usize].path == name)
            .map(|c| {
                obj(vec![
                    ("range", range(text, c.0)),
                    ("severity", n(4)),
                    ("source", s("net")),
                    ("message", s(crate::dil::tr(&c.1))),
                ])
            })
            .collect();
        let ds = pr
            .diags
            .iter()
            .filter(|d| pr.sm.files[d.span.file as usize].path == name)
            .map(|d| {
                let mut m = crate::dil::tr(&d.msg);
                if let Some(h) = &d.help {
                    m += &format!("\n{}: {}", crate::dil::tr("yardım"), crate::dil::tr(h));
                }
                let rel = d
                    .labels
                    .iter()
                    .map(|(sp, t)| {
                        let f = &pr.sm.files[sp.file as usize];
                        let loc = obj(vec![("uri", s(to_uri(&f.path))), ("range", range(&f.text, *sp))]);
                        obj(vec![("location", loc), ("message", s(t.as_str()))])
                    })
                    .collect();
                obj(vec![
                    ("range", range(text, d.span)),
                    ("severity", n(if d.level == Level::Error { 1 } else { 2 })),
                    ("code", s(d.code)),
                    ("source", s("net")),
                    ("message", s(m)),
                    ("relatedInformation", J::Arr(rel)),
                ])
            })
            .chain(copies)
            .collect();
        let params = obj(vec![("uri", s(to_uri(&name))), ("diagnostics", J::Arr(ds))]);
        send(obj(vec![("jsonrpc", s("2.0")), ("method", s("textDocument/publishDiagnostics")), ("params", params)]));
        self.last.insert(file.to_path_buf(), pr);
    }

    /// Konumdaki en dar hover kaydı.
    fn at(&self, file: &Path, p: &J) -> Option<(&Program, usize)> {
        let pr = self.last.get(file)?;
        let off = offset(self.docs.get(file)?, p) as u32;
        let name = file.display().to_string();
        let i = (0..pr.hovers.len())
            .filter(|i| {
                let sp = pr.hovers[*i].span;
                sp.lo <= off && off <= sp.hi && pr.sm.files[sp.file as usize].path == name
            })
            .min_by_key(|i| pr.hovers[*i].span.hi - pr.hovers[*i].span.lo)?;
        Some((pr, i))
    }

    fn symbols(&self, file: &Path) -> J {
        let (Some(pr), Some(text)) = (self.last.get(file), self.docs.get(file)) else { return J::Arr(vec![]) };
        let name = file.display().to_string();
        let Some(m) = pr.modules.iter().find(|m| pr.sm.files[m.file as usize].path == name) else { return J::Arr(vec![]) };
        let mut v = vec![];
        let mut add = |nm: &str, kind: usize, sp: Span| {
            v.push(obj(vec![("name", s(nm)), ("kind", n(kind)), ("range", range(text, sp)), ("selectionRange", range(text, sp))]));
        };
        for it in &m.items {
            match it {
                Item::Fn(f) => add(&f.name.name, 12, f.name.span),
                Item::Type(t) => add(&t.name.name, if t.is_enum { 10 } else { 23 }, t.name.span),
                Item::Alias(t) => add(&t.name.name, 26, t.name.span),
                Item::Trait(t) => add(&t.name.name, 11, t.name.span),
                Item::Const(c) => add(&c.name.name, 14, c.name.span),
                Item::Macro(c) => add(&c.name.name, 12, c.name.span),
                Item::Test(t) => add(&format!("test {}", t.name), 12, t.decl.span),
                Item::Impl(i) => i.methods.iter().for_each(|f| add(&f.name.name, 6, f.name.span)),
                Item::Use(_) => {}
            }
        }
        J::Arr(v)
    }

    fn complete(&self, file: &Path, p: &J) -> J {
        let (Some(pr), Some(text)) = (self.last.get(file), self.docs.get(file)) else { return J::Arr(vec![]) };
        let off = offset(text, p);
        let is_id = |c: char| c.is_alphanumeric() || c == '_';
        let before = text[..off].trim_end_matches(is_id);
        let mut v: Vec<(String, usize, String)> = vec![];
        if let Some(b) = before.strip_suffix('.') {
            let recv = &b[b.trim_end_matches(is_id).len()..];
            let name = file.display().to_string();
            let module = pr.modules.iter().position(|m| pr.sm.files[m.file as usize].path == name);
            match module.and_then(|m| pr.lookup(m, recv)).map(|d| pr.adt_of(d).map_or(d, Def::Adt)) {
                Some(Def::Mod(m)) => {
                    for (n, (d, vis)) in &pr.modules[m].scope {
                        if *vis {
                            v.push((n.to_string(), kind(d), detail(pr, d)));
                        }
                    }
                }
                Some(Def::Adt(a)) => {
                    v.extend(pr.adts[a].variants.iter().filter(|_| pr.adts[a].is_enum).map(|x| (x.name.to_string(), 20, String::new())));
                    self.methods(pr, Some(&pr.adts[a].name), false, &mut v);
                }
                _ => {
                    // Alıcının bilinen son tipi.
                    let pre = format!("{recv}: ");
                    let ty = pr.hovers.iter().rev().find_map(|h| h.text.strip_prefix(&pre));
                    let head: Option<String> = ty.map(|t| {
                        let t = t.trim_start_matches(['&', '*']).trim_start_matches("mut ");
                        if t.ends_with('?') { "Option".into() } else { t.split(['[', '!']).next().unwrap().to_string() }
                    });
                    if let Some(a) = pr.adts.iter().find(|a| Some(&*a.name) == head.as_deref() && !a.is_enum) {
                        v.extend(a.variants.iter().flat_map(|x| &x.fields).filter(|f| f.is_pub || !pr.modules[a.module].is_std).map(|f| (f.name.to_string(), 5, pr.show(&f.ty))));
                    }
                    self.methods(pr, head.as_deref(), true, &mut v);
                }
            }
        } else {
            v.extend(crate::lexer::KEYWORDS.iter().map(|k| (k.to_string(), 14, String::new())));
            for m in [0, pr.modules.len() - 1] {
                for (n, (d, vis)) in &pr.modules[m].scope {
                    if *vis || m > 0 {
                        v.push((n.to_string(), kind(d), detail(pr, d)));
                    }
                }
            }
            for h in &pr.hovers {
                if let Some((n, t)) = h.text.split_once(": ") {
                    if n.chars().all(is_id) {
                        v.push((n.into(), 6, t.into()));
                    }
                }
            }
        }
        v.sort();
        v.dedup_by(|a, b| a.0 == b.0);
        J::Arr(v.into_iter().map(|(l, k, d)| obj(vec![("label", s(l)), ("kind", n(k)), ("detail", s(d))])).collect())
    }

    fn methods(&self, pr: &Program, head: Option<&str>, with_self: bool, v: &mut Vec<(String, usize, String)>) {
        for (n, l) in &pr.inherent {
            for (im, f) in l {
                let h = pr.show(&pr.impls[*im].self_ty);
                let h = if h.ends_with('?') { "Option" } else { h.split('[').next().unwrap() };
                if head.is_none_or(|x| x == h) && pr.fns[*f].self_kind.is_some() == with_self && (pr.fns[*f].is_pub || !pr.modules[pr.fns[*f].module].is_std) {
                    v.push((n.to_string(), 2, pr.show_sig(*f)));
                }
            }
        }
        if with_self {
            for (t, ids) in &pr.trait_impls {
                let hit = ids.iter().any(|i| pr.show(&pr.impls[*i].self_ty).split('[').next() == head);
                if hit || head.is_none() {
                    v.extend(pr.traits[*t].methods.iter().filter(|m| pr.fns[**m].self_kind.is_some()).map(|m| (pr.fns[*m].name.to_string(), 2, pr.show_sig(*m))));
                }
            }
        }
    }
}

fn kind(d: &Def) -> usize {
    match d {
        Def::Fn(_) | Def::Macro(_) => 3,
        Def::Adt(_) | Def::Alias(_) => 22,
        Def::Trait(_) => 8,
        Def::Const(_) => 21,
        Def::Mod(_) => 9,
    }
}
fn detail(p: &Program, d: &Def) -> String {
    match d {
        Def::Fn(f) => p.show_sig(*f),
        _ => String::new(),
    }
}
