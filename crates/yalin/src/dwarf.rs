//! DWARF hata ayıklama bilgisi: LLVM metadata düğümleri üretir.
//!
//! Hata ayıklama derlemesinde her fonksiyon için satır tablosu, kullanıcı kodundaki adlı
//! değişkenler için de konum ve tip yazılır; `gdb`/`lldb` ile kaynak düzeyinde izlenir.
use crate::diag::{SourceMap, Span};
use crate::mir::{Body, StmtK};
use crate::types::Ty;
use std::collections::HashMap;
use std::fmt::Write;

#[derive(Default)]
pub struct Dwarf {
    nodes: Vec<String>,
    files: HashMap<u32, usize>,
    /// Tip -> düğüm; `None` sıfır boyutlu (gösterilmeyen) tiptir.
    pub types: HashMap<Ty, Option<usize>>,
    locs: HashMap<(usize, usize, usize), usize>,
    /// Başka dosyadan gelen (makro, sabit) deyimler için kapsam.
    foreign: HashMap<(usize, u32), usize>,
    unit: usize,
}

/// Metadata metni: yalnızca tırnak, ters bölü ve denetim karakterleri kaçırılır.
pub fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for b in s.chars() {
        if b == '"' || b == '\\' || b.is_control() {
            let _ = write!(o, "\\{:02X}", b as u32);
        } else {
            o.push(b);
        }
    }
    o.push('"');
    o
}

impl Dwarf {
    pub fn new(sm: &SourceMap, root: u32) -> Dwarf {
        let mut d = Dwarf::default();
        let f = d.file(sm, root);
        d.unit = d.node(format!(
            "distinct !DICompileUnit(language: DW_LANG_C99, file: !{f}, producer: \"yalin {}\", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug)",
            env!("CARGO_PKG_VERSION")
        ));
        d
    }
    pub fn node(&mut self, s: String) -> usize {
        self.nodes.push(s);
        self.nodes.len() - 1
    }
    /// Kendine başvuran tipler için önce numara ayrılır.
    pub fn reserve(&mut self) -> usize {
        self.node(String::new())
    }
    pub fn fill(&mut self, i: usize, s: String) {
        self.nodes[i] = s;
    }
    pub fn list(v: &[usize]) -> String {
        format!("!{{{}}}", v.iter().map(|i| format!("!{i}")).collect::<Vec<_>>().join(", "))
    }
    pub fn file(&mut self, sm: &SourceMap, f: u32) -> usize {
        if let Some(i) = self.files.get(&f) {
            return *i;
        }
        let dir = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
        let i = self.node(format!("!DIFile(filename: {}, directory: {})", quote(&sm.files[f as usize].path), quote(&dir)));
        self.files.insert(f, i);
        i
    }
    pub fn function(&mut self, sm: &SourceMap, name: &str, link: &str, s: Span, types: Vec<Option<usize>>) -> usize {
        let f = self.file(sm, s.file);
        let line = sm.line_col(s.file, s.lo).0;
        let t: Vec<String> = types.iter().map(|t| t.map_or("null".into(), |i| format!("!{i}"))).collect();
        let t = self.node(format!("!{{{}}}", t.join(", ")));
        let t = self.node(format!("!DISubroutineType(types: !{t})"));
        let u = self.unit;
        self.node(format!(
            "distinct !DISubprogram(name: {}, linkageName: {}, scope: !{f}, file: !{f}, line: {line}, type: !{t}, scopeLine: {line}, spFlags: DISPFlagLocalToUnit | DISPFlagDefinition, unit: !{u})",
            quote(name), quote(link)
        ))
    }
    pub fn block(&mut self, sm: &SourceMap, scope: usize, s: Span) -> usize {
        let f = self.file(sm, s.file);
        let (l, c) = sm.line_col(s.file, s.lo);
        self.node(format!("distinct !DILexicalBlock(scope: !{scope}, file: !{f}, line: {l}, column: {c})"))
    }
    /// `home`: kapsamın ait olduğu dosya.
    pub fn loc(&mut self, sm: &SourceMap, scope: usize, home: u32, s: Span) -> usize {
        let scope = if s.file == home {
            scope
        } else if let Some(i) = self.foreign.get(&(scope, s.file)) {
            *i
        } else {
            let f = self.file(sm, s.file);
            let i = self.node(format!("!DILexicalBlockFile(scope: !{scope}, file: !{f}, discriminator: 0)"));
            self.foreign.insert((scope, s.file), i);
            i
        };
        let (l, c) = sm.line_col(s.file, s.lo);
        if let Some(i) = self.locs.get(&(scope, l, c)) {
            return *i;
        }
        let i = self.node(format!("!DILocation(line: {l}, column: {c}, scope: !{scope})"));
        self.locs.insert((scope, l, c), i);
        i
    }
    /// `arg`: 1'den başlayan parametre sırası; 0 ise yerel değişken.
    pub fn variable(&mut self, sm: &SourceMap, scope: usize, name: &str, arg: usize, s: Span, ty: usize) -> usize {
        let f = self.file(sm, s.file);
        let l = sm.line_col(s.file, s.lo).0;
        let a = if arg > 0 { format!("arg: {arg}, ") } else { String::new() };
        self.node(format!("!DILocalVariable(name: {}, {a}scope: !{scope}, file: !{f}, line: {l}, type: !{ty})", quote(name)))
    }
    pub fn finish(mut self) -> String {
        let v = self.node("!{i32 7, !\"Dwarf Version\", i32 4}".into());
        let d = self.node("!{i32 2, !\"Debug Info Version\", i32 3}".into());
        let mut o = format!("\n!llvm.dbg.cu = !{{!{}}}\n!llvm.module.flags = !{{!{v}, !{d}}}\n", self.unit);
        for (i, n) in self.nodes.iter().enumerate() {
            let _ = writeln!(o, "!{i} = {n}");
        }
        o
    }
}

/// Bir yerelin kaynakta göründüğü aralık ve sözcük kapsamı.
pub struct Var {
    pub local: usize,
    pub lo: u32,
    pub hi: u32,
    pub block: usize,
}

/// Adlı değişkenler, tanım sırasıyla. Kapsam sonu `StorageDead` deyimlerinden okunur;
/// böylece gölgelenen adlar doğru değere çözülür.
pub fn variables(b: &Body) -> Vec<Var> {
    let mut hi: HashMap<usize, u32> = HashMap::new();
    for s in b.blocks.iter().flat_map(|x| &x.stmts) {
        if let StmtK::StorageDead(l) = s.k {
            if s.span.file == b.span.file {
                let h = hi.entry(l).or_default();
                *h = (*h).max(s.span.hi);
            }
        }
    }
    let mut v: Vec<Var> = b
        .locals
        .iter()
        .enumerate()
        .skip(b.nargs + 1)
        .filter(|(_, l)| l.span.file == b.span.file && l.name.as_ref().is_some_and(|n| shown(n)))
        .map(|(i, l)| Var { local: i, lo: l.span.lo, hi: hi.get(&i).copied().filter(|h| *h > l.span.lo).unwrap_or(u32::MAX), block: 0 })
        .collect();
    v.sort_by_key(|x| x.lo);
    v
}

/// Derleyicinin ürettiği geçici adlar gösterilmez.
pub fn shown(n: &str) -> bool {
    !n.contains(['$', '#', '<'])
}
