//! Kod üretimi: MIR -> LLVM IR. Generic'ler burada somut tiplere açılır (monomorfizasyon).
//!
//! Çağrı kuralı: sayısal değerler yazmaçta, bileşik değerler işaretçiyle geçer; bileşik
//! dönüşler çağıranın verdiği ilk işaretçiye yazılır. Sıfır boyutlular hiç geçmez.
use crate::ast::{BinOp, UnOp};
use crate::diag::Span;
use crate::dwarf::{self, Dwarf};
use crate::mir::*;
use crate::types::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::rc::Rc;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Inst {
    Fn(FnId, Vec<Ty>),
    Closure(ClosureId, Vec<Ty>),
    Drop(Ty),
    /// Kutulanmış değeri yok edip belleği bırakan fonksiyon (vtable girişi).
    DropBox(Ty),
    /// FnDef ya da izlenen metot için `(ortam, args...)` köprüsü.
    Shim(FnId, Vec<Ty>, bool),
}

/// Gövdeler. Standart kütüphaneninkiler ilk istendiklerinde üretilir.
#[derive(Default)]
pub struct Mirs {
    pub fns: RefCell<HashMap<FnId, Rc<Body>>>,
    pub closures: RefCell<HashMap<ClosureId, Rc<Body>>>,
}

impl Mirs {
    fn body(&self, p: &Program, f: FnId) -> Option<Rc<Body>> {
        if let Some(b) = self.fns.borrow().get(&f) {
            return Some(b.clone());
        }
        let ds = crate::driver::lower_std(p, f, self)?;
        assert!(ds.is_empty(), "standart kütüphane hatası: {}: {}", p.fns[f].name, ds[0].msg);
        self.fns.borrow().get(&f).cloned()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Program,
    Tests,
}

struct Gen<'a> {
    p: &'a Program,
    m: &'a Mirs,
    release: bool,
    out: String,
    names: HashMap<Inst, String>,
    queue: Vec<Inst>,
    decls: HashSet<String>,
    strs: HashMap<Vec<u8>, usize>,
    layouts: HashMap<Ty, (u64, u64)>,
    vtables: HashMap<String, usize>,
    globals: String,
    /// Yalnızca hata ayıklama derlemesinde.
    dbg: Option<Dwarf>,
}

/// Enum'un bellek gösterimi.
enum Repr {
    /// Option[&T], Option[Box[T]] gibi: boş varyant = null.
    Niche { null: usize },
    /// (etiket bit sayısı, yük ofseti)
    Tagged(u64, u64),
}

pub fn generate(p: &Program, m: &Mirs, main: Option<FnId>, mode: Mode, release: bool, debug_info: bool) -> String {
    let mut g = Gen {
        p, m, release, out: String::new(), names: HashMap::new(), queue: vec![], decls: HashSet::new(), strs: HashMap::new(),
        layouts: HashMap::new(), vtables: HashMap::new(), globals: String::new(),
        dbg: None,
    };
    if debug_info {
        let root = p.modules.iter().find(|m| !m.is_std).map_or(0, |m| m.file);
        g.dbg = Some(Dwarf::new(&p.sm, root));
        g.decls.insert("declare void @llvm.dbg.declare(metadata, metadata, metadata)".into());
    }
    g.entry(main, mode);
    while let Some(i) = g.queue.pop() {
        g.instance(i);
    }
    if release {
        merge_same(&mut g.out, &mut g.globals);
    }
    let mut o = String::from("; NeT derleyicisi tarafından üretildi\n");
    let mut d: Vec<_> = g.decls.iter().cloned().collect();
    d.sort();
    for x in d {
        o += &x;
        o.push('\n');
    }
    o += &g.globals;
    o += &g.out;
    // Geliştirme aracı: NET_SANITIZE=1 ile bellek hataları AddressSanitizer'a denetletilir.
    let san = if std::env::var_os("NET_SANITIZE").is_some() { " sanitize_address" } else { "" };
    let _ = writeln!(o, "\nattributes #0 = {{ nounwind{san} }}");
    o += "attributes #1 = { cold noreturn nounwind }\nattributes #2 = { cold noinline nounwind }\n";
    if let Some(d) = g.dbg {
        o += &d.finish();
    }
    o
}

/// Metni, bilinen fonksiyon adlarından böler: (aradaki metinler, adların sıraları).
fn split_names<'t>(t: &'t str, ids: &HashMap<&str, usize>) -> (Vec<&'t str>, Vec<usize>) {
    let (mut texts, mut names, mut from, mut at) = (vec![], vec![], 0, 0);
    while let Some(i) = t[at..].find("@y") {
        let s = at + i;
        let e = t[s + 1..].find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.').map_or(t.len(), |k| s + 1 + k);
        if let Some(n) = ids.get(&t[s..e]) {
            texts.push(&t[from..s]);
            names.push(*n);
            from = e;
        }
        at = e;
    }
    texts.push(&t[from..]);
    (texts, names)
}

/// Gövdesi birebir aynı olan fonksiyonlardan (ör. `List[&A].len` ile `List[&B].len`) yalnızca
/// ilkini bırakır. Fonksiyonlar önce metinlerine göre öbeklenir; öbekler, çağırdıkları
/// fonksiyonların öbekleri ayrıştıkça bölünür. Bölünme bitince aynı öbektekiler eşdeğerdir.
fn merge_same(out: &mut String, globals: &mut String) {
    let head = "\ndefine internal ";
    let chunks: Vec<&str> = out.split_inclusive("\n}\n").collect();
    let mut ids: HashMap<&str, usize> = HashMap::new();
    for (i, c) in chunks.iter().enumerate() {
        if let (true, Some(s)) = (c.starts_with(head), c.find("@y")) {
            ids.insert(&c[s..s + c[s..].find('(').unwrap()], i);
        }
    }
    let parts: Vec<_> = chunks.iter().map(|c| split_names(c, &ids)).collect();
    let mut seen: HashMap<&[&str], usize> = HashMap::new();
    let mut class: Vec<usize> = vec![];
    for p in &parts {
        let n = seen.len();
        class.push(*seen.entry(&p.0).or_insert(n));
    }
    let mut count = seen.len();
    loop {
        let mut seen: HashMap<(usize, Vec<usize>), usize> = HashMap::new();
        let next: Vec<usize> = (0..parts.len())
            .map(|i| {
                let n = seen.len();
                *seen.entry((class[i], parts[i].1.iter().map(|x| class[*x]).collect())).or_insert(n)
            })
            .collect();
        class = next;
        if seen.len() == count {
            break;
        }
        count = seen.len();
    }
    let mut first = vec![usize::MAX; count];
    let mut names = vec![""; chunks.len()];
    ids.iter().for_each(|(n, i)| names[*i] = n);
    for (i, c) in class.iter().enumerate() {
        first[*c] = first[*c].min(i);
    }
    let write = |(texts, uses): &(Vec<&str>, Vec<usize>), to: &mut String| {
        for (i, t) in texts.iter().enumerate() {
            *to += t;
            if let Some(u) = uses.get(i) {
                *to += names[first[class[*u]]];
            }
        }
    };
    let (mut o, mut gl) = (String::with_capacity(out.len()), String::new());
    for (i, p) in parts.iter().enumerate() {
        if first[class[i]] == i {
            write(p, &mut o);
        }
    }
    write(&split_names(globals, &ids), &mut gl);
    *out = o;
    *globals = gl;
}

fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect()
}

impl<'a> Gen<'a> {
    // ------------------------------------------------------------ yerleşim

    fn layout(&mut self, t: &Ty) -> (u64, u64) {
        if let Some(l) = self.layouts.get(t) {
            return *l;
        }
        let l = match t {
            Ty::Int(k) => (k.bits() as u64 / 8, k.bits() as u64 / 8),
            Ty::Float(b) => (*b as u64 / 8, *b as u64 / 8),
            Ty::Bool => (1, 1),
            Ty::Char => (4, 4),
            Ty::Ref(..) | Ty::Ptr(_) => (8, 8),
            Ty::DynFn(..) | Ty::Dyn(..) => (16, 8),
            Ty::Never | Ty::FnDef(..) | Ty::Error | Ty::Infer(_) | Ty::Param(..) => (0, 1),
            Ty::Array(t, n) => {
                let (s, a) = self.layout(t);
                (s * n, a)
            }
            Ty::Tuple(v) => self.seq(v).1,
            Ty::Closure(..) => {
                let f = self.fields(t);
                self.seq(&f).1
            }
            Ty::Adt(i, s) => {
                let a = &self.p.adts[*i];
                if !a.is_enum {
                    let f = self.fields(t);
                    self.seq(&f).1
                } else {
                    match self.repr(*i, s) {
                        Repr::Niche { .. } => (8, 8),
                        Repr::Tagged(bits, off) => {
                            let (mut size, mut al) = (bits / 8, bits / 8);
                            for v in 0..a.variants.len() {
                                let f = self.variant_fields(*i, s, v);
                                let (_, (s, a)) = self.seq(&f);
                                if s > 0 {
                                    size = size.max(off + s);
                                }
                                al = al.max(a);
                            }
                            (size.next_multiple_of(al), al)
                        }
                    }
                }
            }
        };
        self.layouts.insert(t.clone(), l);
        l
    }
    /// Alan ofsetleri ve toplam (boyut, hizalama).
    fn seq(&mut self, v: &[Ty]) -> (Vec<u64>, (u64, u64)) {
        let (mut off, mut al, mut out) = (0u64, 1, vec![]);
        for t in v {
            let (s, a) = self.layout(t);
            off = off.next_multiple_of(a);
            out.push(off);
            off += s;
            al = al.max(a);
        }
        (out, (off.next_multiple_of(al), al))
    }
    fn fields(&self, t: &Ty) -> Vec<Ty> {
        match t {
            Ty::Tuple(v) => v.clone(),
            Ty::Closure(c, s) => self.p.closures[*c].captures.iter().map(|c| c.ty.subst(s)).collect(),
            Ty::Adt(i, s) => self.p.adts[*i].variants.first().map_or(vec![], |v| v.fields.iter().map(|f| f.ty.subst(s)).collect()),
            _ => vec![],
        }
    }
    fn variant_fields(&self, i: AdtId, s: &[Ty], v: usize) -> Vec<Ty> {
        self.p.adts[i].variants[v].fields.iter().map(|f| f.ty.subst(s)).collect()
    }
    /// Tek işaretçiden oluşan ve hiç null olmayan tip. `Box` ile `Shared` yalnızca `alloc_array` sonucuyla kurulur.
    fn never_null(&self, t: &Ty) -> bool {
        match t {
            Ty::Ref(..) => true,
            Ty::Adt(i, _) => matches!(&*self.p.adts[*i].name, "Box" | "Shared") && self.p.modules[self.p.adts[*i].module].is_std,
            _ => false,
        }
    }
    fn repr(&mut self, i: AdtId, s: &[Ty]) -> Repr {
        let n = self.p.adts[i].variants.len();
        if n == 2 {
            for (e, f) in [(0, 1), (1, 0)] {
                let vf = self.variant_fields(i, s, f);
                if self.p.adts[i].variants[e].fields.is_empty() && matches!(vf.as_slice(), [t] if self.never_null(t)) {
                    return Repr::Niche { null: e };
                }
            }
        }
        let bits = if n <= 256 { 8 } else { 32 };
        let mut al = 1;
        for v in 0..n {
            let f = self.variant_fields(i, s, v);
            al = al.max(self.seq(&f).1 .1);
        }
        Repr::Tagged(bits, (bits / 8).next_multiple_of(al))
    }
    fn size(&mut self, t: &Ty) -> u64 {
        self.layout(t).0
    }
    /// Yazmaçta taşınabilen tiplerin LLVM karşılığı.
    fn scalar(&mut self, t: &Ty) -> Option<&'static str> {
        Some(match t {
            Ty::Int(k) => match k.bits() {
                8 => "i8",
                16 => "i16",
                32 => "i32",
                _ => "i64",
            },
            Ty::Float(64) => "double",
            Ty::Float(_) => "float",
            Ty::Bool => "i8",
            Ty::Char => "i32",
            Ty::Ref(..) | Ty::Ptr(_) => "ptr",
            Ty::Adt(i, s) if self.p.adts[*i].is_enum => match self.repr(*i, s) {
                Repr::Niche { .. } => "ptr",
                Repr::Tagged(b, _) if self.p.adts[*i].variants.iter().all(|v| v.fields.is_empty()) => {
                    if self.p.adts[*i].variants.is_empty() {
                        return None;
                    }
                    if b == 8 { "i8" } else { "i32" }
                }
                _ => return None,
            },
            Ty::Adt(..) | Ty::Tuple(_) | Ty::Closure(..) => {
                let f = self.fields(t);
                let v: Vec<Ty> = f.into_iter().filter(|t| self.size(t) > 0).collect();
                match v.as_slice() {
                    [x] => return self.scalar(x),
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    // ------------------------------------------------------------ hata ayıklama tipleri

    fn di(&mut self) -> &mut Dwarf {
        self.dbg.as_mut().unwrap()
    }
    fn di_member(&mut self, name: &str, t: &Ty, off: u64) -> Option<usize> {
        let b = self.di_type(t)?;
        let s = self.size(t) * 8;
        Some(self.di().node(format!(
            "!DIDerivedType(tag: DW_TAG_member, name: {}, baseType: !{b}, size: {s}, offset: {})", dwarf::quote(name), off * 8
        )))
    }
    fn di_fields(&mut self, names: &[String], ts: &[Ty], base: u64) -> String {
        let (off, _) = self.seq(ts);
        let v: Vec<usize> = names.iter().zip(ts).zip(off).filter_map(|((n, t), o)| self.di_member(n, t, base + o)).collect();
        Dwarf::list(&v)
    }
    /// Tipin DWARF karşılığı; sıfır boyutluysa None.
    fn di_type(&mut self, t: &Ty) -> Option<usize> {
        if let Some(i) = self.di().types.get(t) {
            return *i;
        }
        let bits = self.size(t) * 8;
        if bits == 0 {
            self.di().types.insert(t.clone(), None);
            return None;
        }
        let i = self.di().reserve();
        self.di().types.insert(t.clone(), Some(i));
        let name = dwarf::quote(&self.p.show(t));
        let basic = |e: &str| format!("!DIBasicType(name: {name}, size: {bits}, encoding: {e})");
        let strct = |e: String| format!("distinct !DICompositeType(tag: DW_TAG_structure_type, name: {name}, size: {bits}, elements: {e})");
        let nth = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>();
        let s = match t {
            Ty::Int(IntK::U8) => basic("DW_ATE_unsigned_char"),
            Ty::Int(k) => basic(if k.signed() { "DW_ATE_signed" } else { "DW_ATE_unsigned" }),
            Ty::Float(_) => basic("DW_ATE_float"),
            Ty::Bool => basic("DW_ATE_boolean"),
            Ty::Char => basic("DW_ATE_UTF"),
            Ty::Ref(_, x) | Ty::Ptr(x) => self.di_pointer(x),
            Ty::Array(x, n) => {
                let b = self.di_type(x)?;
                let r = self.di().node(format!("!DISubrange(count: {n})"));
                format!("!DICompositeType(tag: DW_TAG_array_type, baseType: !{b}, size: {bits}, elements: !{{!{r}}})")
            }
            Ty::Dyn(..) | Ty::DynFn(..) => {
                let p = Ty::Ptr(Box::new(Ty::Int(IntK::U8)));
                strct(self.di_fields(&["veri".into(), "tablo".into()], &[p.clone(), p], 0))
            }
            Ty::Tuple(v) => {
                // C tabanlı ayıklayıcılar `.0` yazamaz; alanlar `_0`, `_1` adını alır.
                let n: Vec<String> = nth(v.len()).iter().map(|n| format!("_{n}")).collect();
                strct(self.di_fields(&n, v, 0))
            }
            Ty::Closure(c, _) => {
                let n: Vec<String> = self.p.closures[*c].captures.iter().map(|c| c.name.to_string()).collect();
                let f = self.fields(t);
                strct(self.di_fields(&n, &f, 0))
            }
            Ty::Adt(a, _) if !self.p.adts[*a].is_enum => {
                let n: Vec<String> = self.p.adts[*a].variants[0].fields.iter().map(|f| f.name.to_string()).collect();
                let f = self.fields(t);
                strct(self.di_fields(&n, &f, 0))
            }
            Ty::Adt(a, sub) => match self.repr(*a, sub) {
                Repr::Niche { null } => {
                    let f = self.variant_fields(*a, sub, 1 - null);
                    match &f[0] {
                        Ty::Ref(_, x) => self.di_pointer(x),
                        x => {
                            let b = self.di_type(x)?;
                            format!("!DIDerivedType(tag: DW_TAG_typedef, name: {name}, baseType: !{b})")
                        }
                    }
                }
                Repr::Tagged(b, off) => {
                    let vs: Vec<(String, Vec<String>)> = self.p.adts[*a]
                        .variants
                        .iter()
                        .map(|v| (v.name.to_string(), v.fields.iter().map(|f| f.name.to_string()).collect()))
                        .collect();
                    let e: Vec<usize> = vs
                        .iter()
                        .enumerate()
                        .map(|(i, v)| self.di().node(format!("!DIEnumerator(name: {}, value: {i}, isUnsigned: true)", dwarf::quote(&v.0))))
                        .collect();
                    let base = self.di_type(&Ty::Int(if b == 8 { IntK::U8 } else { IntK::U32 }))?;
                    let tag = |n: &str| {
                        format!("distinct !DICompositeType(tag: DW_TAG_enumeration_type, name: {n}, baseType: !{base}, size: {b}, elements: {})", Dwarf::list(&e))
                    };
                    if vs.iter().all(|v| v.1.is_empty()) {
                        tag(&name)
                    } else {
                        // { varyant, veri: union { Ad { alanlar } ... } }
                        let show = self.p.show(t);
                        let tn = self.di().node(tag(&dwarf::quote(&format!("{show}.varyant"))));
                        let mut us = vec![];
                        for (k, (vn, fnames)) in vs.iter().enumerate() {
                            let f = self.variant_fields(*a, sub, k);
                            let vbits = self.seq(&f).1 .0 * 8;
                            if vbits == 0 {
                                continue;
                            }
                            let ns: Vec<String> = fnames.iter().map(|n| if n.starts_with(|c: char| c.is_ascii_digit()) { format!("_{n}") } else { n.clone() }).collect();
                            let el = self.di_fields(&ns, &f, 0);
                            let st = self.di().node(format!(
                                "distinct !DICompositeType(tag: DW_TAG_structure_type, name: {}, size: {vbits}, elements: {el})", dwarf::quote(&format!("{show}.{vn}"))
                            ));
                            us.push(self.di().node(format!("!DIDerivedType(tag: DW_TAG_member, name: {}, baseType: !{st}, size: {vbits})", dwarf::quote(vn))));
                        }
                        let ub = bits - off * 8;
                        let mut ms = vec![self.di().node(format!("!DIDerivedType(tag: DW_TAG_member, name: \"varyant\", baseType: !{tn}, size: {b})"))];
                        if !us.is_empty() {
                            let u = self.di().node(format!("distinct !DICompositeType(tag: DW_TAG_union_type, size: {ub}, elements: {})", Dwarf::list(&us)));
                            ms.push(self.di().node(format!("!DIDerivedType(tag: DW_TAG_member, name: \"veri\", baseType: !{u}, size: {ub}, offset: {})", off * 8)));
                        }
                        strct(Dwarf::list(&ms))
                    }
                }
            },
            Ty::Never | Ty::FnDef(..) | Ty::Error | Ty::Infer(_) | Ty::Param(..) => return None,
        };
        self.di().fill(i, s);
        Some(i)
    }
    fn di_pointer(&mut self, x: &Ty) -> String {
        let b = self.di_type(x).map_or("null".into(), |i| format!("!{i}"));
        format!("!DIDerivedType(tag: DW_TAG_pointer_type, baseType: {b}, size: 64)")
    }

    // ------------------------------------------------------------ isimler ve sabitler

    fn name(&mut self, i: Inst) -> String {
        if let Some(n) = self.names.get(&i) {
            return n.clone();
        }
        let base = match &i {
            Inst::Fn(f, _) => {
                let f = &self.p.fns[*f];
                match f.container {
                    Container::Impl(im) => format!("{}.{}", sanitize(&self.p.show(&self.p.impls[im].self_ty)), sanitize(&f.name)),
                    _ => sanitize(&f.name),
                }
            }
            Inst::Closure(..) => "kapanis".into(),
            Inst::Drop(_) => "drop".into(),
            Inst::DropBox(_) => "dropbox".into(),
            Inst::Shim(..) => "kopru".into(),
        };
        let n = format!("@y{}.{}", self.names.len(), base);
        self.names.insert(i.clone(), n.clone());
        self.queue.push(i);
        n
    }

    fn cstr(&mut self, b: &[u8]) -> String {
        let n = self.strs.len();
        let i = *self.strs.entry(b.to_vec()).or_insert(n);
        if i == n {
            let mut s = String::new();
            for c in b {
                if c.is_ascii_graphic() && *c != b'"' && *c != b'\\' || *c == b' ' {
                    s.push(*c as char);
                } else {
                    let _ = write!(s, "\\{c:02X}");
                }
            }
            let _ = writeln!(self.globals, "@s{i} = private unnamed_addr constant [{} x i8] c\"{s}\\00\"", b.len() + 1);
        }
        format!("@s{i}")
    }
    fn loc(&mut self, s: Span) -> String {
        let l = self.p.sm.loc(s);
        self.cstr(l.as_bytes())
    }

    fn vtable(&mut self, entries: Vec<String>) -> String {
        let body = format!(
            "constant [{} x ptr] [{}]",
            entries.len(),
            entries.iter().map(|e| format!("ptr {e}")).collect::<Vec<_>>().join(", ")
        );
        let n = self.vtables.len();
        let i = *self.vtables.entry(body.clone()).or_insert(n);
        if i == n {
            let _ = writeln!(self.globals, "@vt{i} = private unnamed_addr {body}");
        }
        format!("@vt{i}")
    }

    /// (dönüş llvm tipi, parametre listesi, sret var mı)
    fn abi(&mut self, params: &[Ty], ret: &Ty) -> (&'static str, Vec<(usize, &'static str)>, bool) {
        let mut v = vec![];
        for (i, t) in params.iter().enumerate() {
            if self.size(t) > 0 {
                v.push((i, self.scalar(t).unwrap_or("ptr")));
            }
        }
        if self.size(ret) == 0 {
            return ("void", v, false);
        }
        match self.scalar(ret) {
            Some(s) => (s, v, false),
            None => ("void", v, true),
        }
    }

    // ------------------------------------------------------------ giriş noktası

    fn entry(&mut self, main: Option<FnId>, mode: Mode) {
        self.decls.insert("declare void @y_init(i32, ptr)".into());
        self.decls.insert("declare i32 @y_exit_flush(i32)".into());
        self.decls.insert("declare void @y_panic(ptr, i64, ptr) #1".into());
        self.decls.insert("declare ptr @malloc(i64)".into());
        self.decls.insert("declare ptr @calloc(i64, i64)".into());
        self.decls.insert("declare void @free(ptr)".into());
        self.decls.insert("declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)".into());
        self.decls.insert("declare void @llvm.memmove.p0.p0.i64(ptr, ptr, i64, i1)".into());
        let mut b = String::from("\ndefine i32 @main(i32 %argc, ptr %argv) #0 {\n  call void @y_init(i32 %argc, ptr %argv)\n");
        if mode == Mode::Tests {
            self.decls.insert("declare i64 @y_test_index()".into());
            b += "  %i = call i64 @y_test_index()\n  switch i64 %i, label %end [\n";
            for i in 0..self.p.tests.len() {
                let _ = writeln!(b, "    i64 {i}, label %t{i}");
            }
            b += "  ]\n";
            for (i, (_, f)) in self.p.tests.iter().enumerate() {
                let n = self.name(Inst::Fn(*f, vec![]));
                let _ = write!(b, "t{i}:\n  call void {n}()\n  br label %end\n");
            }
            b += "end:\n  %r = call i32 @y_exit_flush(i32 0)\n  ret i32 %r\n}\n";
            self.out += &b;
            return;
        }
        let f = main.expect("main yok");
        let info = &self.p.fns[f];
        let mut ret = info.ret.clone();
        let mut call = self.name(Inst::Fn(f, vec![]));
        if info.is_async {
            // async main: std.task.run ile sürülür.
            let _ = writeln!(b, "  %fut = call ptr {call}()");
            let m = self.p.modules.iter().position(|m| m.path == "std.task").unwrap();
            let Some((Def::Fn(run), _)) = self.p.modules[m].scope.get("run") else { unreachable!() };
            call = self.name(Inst::Fn(*run, vec![info.body_ret.clone()]));
            ret = info.body_ret.clone();
        }
        let fut = if info.is_async { "ptr %fut" } else { "" };
        if self.size(&ret) == 0 {
            let _ = writeln!(b, "  call void {call}({fut})");
            b += "  %r = call i32 @y_exit_flush(i32 0)\n  ret i32 %r\n}\n";
        } else {
            let (s, _) = self.layout(&ret);
            let h = self.name(Inst::Fn(self.p.lang.fns["main_result"], vec![]));
            let sep = if fut.is_empty() { "" } else { ", " };
            let _ = write!(
                b,
                "  %res = alloca [{s} x i8], align 8\n  call void {call}(ptr %res{sep}{fut})\n  %c = call i64 {h}(ptr %res)\n  %c32 = trunc i64 %c to i32\n  %r = call i32 @y_exit_flush(i32 %c32)\n  ret i32 %r\n}}\n"
            );
        }
        self.out += &b;
    }

    fn instance(&mut self, i: Inst) {
        let name = self.names[&i].clone();
        match i {
            Inst::Fn(f, s) => {
                let Some(b) = self.m.body(self.p, f) else { return };
                let track = self.p.fns[f].track;
                let cold = self.p.fns[f].decl.attrs.iter().any(|a| &**a == "cold");
                let mut fg = FnGen::new(self, b, s);
                fg.track = track;
                fg.cold = cold;
                fg.dname = match fg.g.p.fns[f].container {
                    Container::Impl(im) => format!("{}.{}", fg.g.p.show(&fg.g.p.impls[im].self_ty), fg.g.p.fns[f].name),
                    _ => fg.g.p.fns[f].name.to_string(),
                };
                fg.run(&name);
            }
            Inst::Closure(c, s) => {
                let Some(b) = self.m.closures.borrow().get(&c).cloned() else { return };
                FnGen::new(self, b, s).run(&name);
            }
            Inst::Drop(t) => self.drop_glue(&name, &t),
            Inst::DropBox(t) => {
                let mut o = format!("\ndefine internal void {name}(ptr %p) #0 {{\n");
                if self.p.needs_drop(&t, &[]) {
                    let d = self.name(Inst::Drop(t.clone()));
                    let _ = writeln!(o, "  call void {d}(ptr %p)");
                }
                o += "  call void @free(ptr %p)\n  ret void\n}\n";
                self.out += &o;
            }
            Inst::Shim(f, s, skip_env) => {
                // (sret?, ortam, args...) -> f(sret?, args..., konum?)
                let fi = &self.p.fns[f];
                let ps: Vec<Ty> = fi.params.iter().map(|p| p.1.subst(&s)).collect();
                let ret = fi.ret.subst(&s);
                let (rt, args, sret) = self.abi(&ps, &ret);
                let mut formal = vec![];
                let mut actual = vec![];
                if sret {
                    formal.push("ptr %ret".to_string());
                    actual.push("ptr %ret".to_string());
                }
                if skip_env {
                    formal.push("ptr %env".into());
                }
                for (i, t) in &args {
                    formal.push(format!("{t} %a{i}"));
                    actual.push(format!("{t} %a{i}"));
                }
                if fi.track {
                    let l = self.loc(fi.span);
                    actual.push(format!("ptr {l}"));
                }
                let target = self.name(Inst::Fn(f, s));
                let (r, e) = if rt == "void" { ("", "ret void".to_string()) } else { ("%r = ", format!("ret {rt} %r")) };
                let _ = write!(
                    self.out,
                    "\ndefine internal {rt} {name}({}) #0 {{\n  {r}call {rt} {target}({})\n  {e}\n}}\n",
                    formal.join(", "),
                    actual.join(", ")
                );
            }
        }
    }

    fn drop_glue(&mut self, name: &str, t: &Ty) {
        let mut o = format!("\ndefine internal void {name}(ptr %p) #0 {{\n");
        let mut n = 0;
        let fields = |g: &mut Self, o: &mut String, fs: &[Ty], base: u64, n: &mut usize| {
            let (off, _) = g.seq(fs);
            for (f, x) in fs.iter().zip(off) {
                if g.p.needs_drop(f, &[]) {
                    *n += 1;
                    let d = g.name(Inst::Drop(f.clone()));
                    let _ = write!(o, "  %f{n} = getelementptr inbounds i8, ptr %p, i64 {}\n  call void {d}(ptr %f{n})\n", base + x);
                }
            }
        };
        match t {
            Ty::Tuple(_) | Ty::Closure(..) => {
                let fs = self.fields(t);
                fields(self, &mut o, &fs, 0, &mut n);
            }
            Ty::Array(e, k) => {
                let s = self.size(e);
                let d = self.name(Inst::Drop((**e).clone()));
                for i in 0..*k {
                    let _ = write!(o, "  %e{i} = getelementptr inbounds i8, ptr %p, i64 {}\n  call void {d}(ptr %e{i})\n", i * s);
                }
            }
            Ty::DynFn(..) | Ty::Dyn(..) => {
                o += "  %d = load ptr, ptr %p\n  %vp = getelementptr inbounds i8, ptr %p, i64 8\n  %vt = load ptr, ptr %vp\n  %f = load ptr, ptr %vt\n  call void %f(ptr %d)\n";
            }
            Ty::Adt(i, s) => {
                if let Some(im) = self.p.adts[*i].drop_impl {
                    if let Some(f) = self.p.impls[im].methods.get("drop") {
                        let d = self.name(Inst::Fn(*f, s.clone()));
                        let _ = writeln!(o, "  call void {d}(ptr %p)");
                    }
                }
                if !self.p.adts[*i].is_enum {
                    let fs = self.fields(t);
                    fields(self, &mut o, &fs, 0, &mut n);
                } else if let Repr::Niche { null } = self.repr(*i, s) {
                    o += "  %t = load ptr, ptr %p\n  %z = icmp eq ptr %t, null\n  br i1 %z, label %end, label %dolu\ndolu:\n";
                    let fs = self.variant_fields(*i, s, 1 - null);
                    fields(self, &mut o, &fs, 0, &mut n);
                    o += "  br label %end\nend:\n";
                } else if let Repr::Tagged(bits, off) = self.repr(*i, s) {
                    let k = self.p.adts[*i].variants.len();
                    let mut cases = String::new();
                    let mut blocks = String::new();
                    for v in 0..k {
                        let fs = self.variant_fields(*i, s, v);
                        if fs.iter().any(|f| self.p.needs_drop(f, &[])) {
                            let _ = write!(cases, " i{bits} {v}, label %v{v}");
                            let _ = writeln!(blocks, "v{v}:");
                            fields(self, &mut blocks, &fs, off, &mut n);
                            blocks += "  br label %end\n";
                        }
                    }
                    let _ = write!(o, "  %t = load i{bits}, ptr %p\n  switch i{bits} %t, label %end [{cases} ]\n{blocks}end:\n");
                }
            }
            _ => {}
        }
        o += "  ret void\n}\n";
        self.out += &o;
    }
}

// ================================================================ fonksiyon gövdesi

struct FnGen<'g, 'a> {
    g: &'g mut Gen<'a>,
    b: Rc<Body>,
    s: Vec<Ty>,
    tys: Vec<LocalDecl>,
    o: String,
    allocas: String,
    n: usize,
    track: bool,
    cold: bool,
    /// Taşınabilen yollar ve bayrak adresleri.
    flags: Vec<((Local, Vec<usize>), String)>,
    /// async: durum numarası -> (devam, iptal)
    states: Vec<(Bb, Bb)>,
    /// Hata ayıklayıcıda görünen ad.
    dname: String,
    /// Fonksiyonun DWARF düğümü ve değişken kapsamları.
    sp: Option<usize>,
    vars: Vec<dwarf::Var>,
    /// Üretilen komutlara eklenen konum: `, !dbg !N`.
    at: String,
}

impl<'g, 'a> FnGen<'g, 'a> {
    fn new(g: &'g mut Gen<'a>, b: Rc<Body>, s: Vec<Ty>) -> Self {
        let tys = b.locals.iter().map(|l| LocalDecl { ty: l.ty.subst(&s), ..l.clone() }).collect();
        FnGen { g, b, s, tys, o: String::new(), allocas: String::new(), n: 0, track: false, cold: false, flags: vec![], states: vec![],
            dname: "kapanış".into(), sp: None, vars: vec![], at: String::new() }
    }
    fn t(&mut self) -> String {
        self.n += 1;
        format!("%t{}", self.n)
    }
    fn l(&mut self, s: impl AsRef<str>) {
        self.o.push_str("  ");
        self.o.push_str(s.as_ref());
        self.o.push_str(&self.at);
        self.o.push('\n');
    }
    fn def(&mut self, s: impl AsRef<str>) -> String {
        let t = self.t();
        let _ = writeln!(self.o, "  {t} = {}{}", s.as_ref(), self.at);
        t
    }
    fn label(&mut self, n: &str) {
        let _ = writeln!(self.o, "{n}:");
    }
    fn newl(&mut self) -> String {
        self.n += 1;
        format!("x{}", self.n)
    }
    fn alloca(&mut self, t: &Ty) -> String {
        let (s, a) = self.g.layout(t);
        self.n += 1;
        let n = format!("%a{}", self.n);
        let _ = writeln!(self.allocas, "  {n} = alloca [{} x i8], align {}", s.max(1), a.max(1));
        n
    }
    fn gep(&mut self, p: &str, off: u64) -> String {
        if off == 0 { p.to_string() } else { self.def(format!("getelementptr inbounds i8, ptr {p}, i64 {off}")) }
    }
    fn copy(&mut self, d: &str, s: &str, t: &Ty) {
        let (n, _) = self.g.layout(t);
        if n == 0 || d == s {
            return;
        }
        match self.g.scalar(t) {
            Some(st) => {
                let v = self.def(format!("load {st}, ptr {s}"));
                self.l(format!("store {st} {v}, ptr {d}"));
            }
            None => self.l(format!("call void @llvm.memcpy.p0.p0.i64(ptr {d}, ptr {s}, i64 {n}, i1 false)")),
        }
    }

    /// Sonraki komutların kaynak konumunu ayarlar.
    fn set_loc(&mut self, s: Span) {
        let Some(sp) = self.sp else { return };
        let home = self.b.span.file;
        let scope = if s.file == home { self.vars.iter().rfind(|v| v.lo < s.lo && s.lo < v.hi).map_or(sp, |v| v.block) } else { sp };
        let p = self.g.p;
        let l = self.g.di().loc(&p.sm, scope, home, s);
        self.at = format!(", !dbg !{l}");
    }

    /// DISubprogram ve değişken bildirimleri. `addr`, yerelin adres değeri ile DIExpression işlemlerini verir.
    fn debug_info(&mut self, name: &str, ret: &Ty, params: &[Ty], addr: &dyn Fn(usize) -> (String, String)) -> String {
        if self.g.dbg.is_none() {
            return String::new();
        }
        let p = self.g.p;
        let b = self.b.clone();
        // Std gövdelerinde yalnızca satır tablosu yeterli.
        let user = !p.sm.files[b.span.file as usize].path.starts_with("<std>");
        let ts: Vec<Option<usize>> =
            if user { std::iter::once(ret).chain(params).map(|t| self.g.di_type(t)).collect() } else { vec![None] };
        let dn = self.dname.clone();
        let sp = self.g.di().function(&p.sm, &dn, &name[1..], b.span, ts);
        self.sp = Some(sp);
        let mut out = String::new();
        if user {
            let mut vars = dwarf::variables(&b);
            for i in 0..vars.len() {
                let lo = vars[i].lo;
                let parent = vars[..i].iter().rfind(|v| v.lo < lo && lo < v.hi).map_or(sp, |v| v.block);
                vars[i].block = self.g.di().block(&p.sm, parent, b.locals[vars[i].local].span);
            }
            let mut decl = |c: &mut Self, l: usize, scope: usize, arg: usize| {
                let d = &b.locals[l];
                let Some(n) = d.name.as_ref().filter(|n| dwarf::shown(n)) else { return };
                let Some(t) = c.g.di_type(&c.tys[l].ty.clone()) else { return };
                let v = c.g.di().variable(&p.sm, scope, n, arg, d.span, t);
                let at = c.g.di().loc(&p.sm, scope, b.span.file, d.span);
                let (a, e) = addr(l);
                let _ = writeln!(out, "  call void @llvm.dbg.declare(metadata ptr {a}, metadata !{v}, metadata !DIExpression({e})), !dbg !{at}");
            };
            for l in 1..=b.nargs {
                decl(self, l, sp, l);
            }
            for v in &vars {
                decl(self, v.local, v.block, 0);
            }
            self.vars = vars;
        }
        self.set_loc(b.span);
        out
    }

    fn run(mut self, name: &str) {
        let b = self.b.clone();
        let nl = b.locals.len();
        // Taşıma bayrakları.
        let mut paths: Vec<(Local, Vec<usize>)> = vec![];
        for s in b.blocks.iter().flat_map(|b| &b.stmts) {
            for pl in moved_places(&s.k) {
                if let Some(x) = field_path(pl) {
                    if !paths.contains(&x) {
                        paths.push(x);
                    }
                }
            }
        }
        // Yalnızca Drop edilen yerellerin bayrağı gerekir.
        let dropped: HashSet<Local> =
            b.blocks.iter().flat_map(|b| &b.stmts).filter_map(|s| if let StmtK::Drop(p) = &s.k { Some(p.local) } else { None }).collect();
        paths.retain(|p| dropped.contains(&p.0));

        let ret = self.tys[0].ty.clone();
        let params: Vec<Ty> = self.tys[1..=b.nargs].iter().map(|l| l.ty.clone()).collect();
        let (rt, args, sret) = self.g.abi(&params, &ret);
        let mut formal = vec![];
        if b.is_async {
            return self.run_async(name, paths, &args);
        }
        if sret {
            formal.push("ptr noalias %l0".to_string());
        } else {
            let (s, a) = self.g.layout(&ret);
            let _ = writeln!(self.allocas, "  %l0 = alloca [{} x i8], align {}", s.max(1), a);
        }
        let mut stores = String::new();
        let mut by_ptr = std::collections::BTreeSet::new();
        for (i, t) in &args {
            let l = i + 1;
            if self.g.scalar(&params[*i]).is_some() {
                let at = if matches!(params[*i], Ty::Ref(true, _)) { " noalias" } else { "" };
                formal.push(format!("{t}{at} %p{l}"));
                let _ = writeln!(stores, "  store {t} %p{l}, ptr %l{l}");
            } else {
                formal.push(format!("ptr %l{l}"));
                by_ptr.insert(l);
            }
        }
        if self.track {
            formal.push("ptr %loc".into());
        }
        for l in 1..nl {
            if !by_ptr.contains(&l) {
                let (s, a) = self.g.layout(&self.tys[l].ty.clone());
                let _ = writeln!(self.allocas, "  %l{l} = alloca [{} x i8], align {}", s.max(1), a);
            }
        }
        for (i, p) in paths.into_iter().enumerate() {
            let _ = writeln!(self.allocas, "  %flag{i} = alloca i8");
            let _ = writeln!(stores, "  store i8 0, ptr %flag{i}");
            self.flags.push((p, format!("%flag{i}")));
        }
        if self.g.dbg.is_some() {
            // Yazmaçta gelen adresler ayıklayıcı için yığında saklanır.
            for l in &by_ptr {
                let _ = writeln!(self.allocas, "  %dp{l} = alloca ptr");
                let _ = writeln!(stores, "  store ptr %l{l}, ptr %dp{l}");
            }
        }
        stores += &self.debug_info(name, &ret, &params, &|l| {
            if by_ptr.contains(&l) { (format!("%dp{l}"), "DW_OP_deref".into()) } else { (format!("%l{l}"), String::new()) }
        });
        self.blocks();
        let out = format!(
            "\ndefine internal {rt} {name}({}) #{}{} {{\nentry:\n{}{stores}  br label %b0\n{}}}\n",
            formal.join(", "),
            if self.cold { 2 } else { 0 },
            self.sp.map_or(String::new(), |s| format!(" !dbg !{s}")),
            self.allocas,
            self.o
        );
        self.g.out += &out;
    }

    /// async fn: `name` çerçeveyi kurar; `name.r(çerçeve, iptal) -> bitti mi` bir adım ilerletir.
    /// Çerçeve: [0] devam fn, [8] durum, [16] sonuç, ardından tüm yereller ve bayraklar.
    fn run_async(mut self, name: &str, paths: Vec<(Local, Vec<usize>)>, args: &[(usize, &'static str)]) {
        let b = self.b.clone();
        let mut off = 16u64;
        let mut offs = vec![];
        for l in 0..b.locals.len() {
            let (s, a) = self.g.layout(&self.tys[l].ty.clone());
            off = off.next_multiple_of(a);
            offs.push(off);
            off += s;
        }
        let rname = format!("{name}.r");
        let mut geps = String::new();
        for (l, o) in offs.iter().enumerate() {
            let _ = writeln!(geps, "  %l{l} = getelementptr inbounds i8, ptr %fr, i64 {o}");
        }
        for (i, p) in paths.into_iter().enumerate() {
            let _ = writeln!(geps, "  %flag{i} = getelementptr inbounds i8, ptr %fr, i64 {off}");
            off += 1;
            self.flags.push((p, format!("%flag{i}")));
        }
        let size = off.next_multiple_of(16);
        // Kurucu
        let mut formal = vec![];
        let mut body = format!("  %fr = call ptr @calloc(i64 1, i64 {size})\n  store ptr {rname}, ptr %fr\n");
        for (i, t) in args {
            let l = i + 1;
            formal.push(format!("{t} %p{l}"));
            let _ = writeln!(body, "  %d{l} = getelementptr inbounds i8, ptr %fr, i64 {}", offs[l]);
            if self.g.scalar(&self.tys[l].ty.clone()).is_some() {
                let _ = writeln!(body, "  store {t} %p{l}, ptr %d{l}");
            } else {
                let s = self.g.size(&self.tys[l].ty.clone());
                let _ = writeln!(body, "  call void @llvm.memcpy.p0.p0.i64(ptr %d{l}, ptr %p{l}, i64 {s}, i1 false)");
            }
        }
        let ctor = format!("\ndefine internal ptr {name}({}) #0 {{\n{body}  ret ptr %fr\n}}\n", formal.join(", "));
        let (ret, params) = (self.tys[0].ty.clone(), self.tys[1..=b.nargs].iter().map(|l| l.ty.clone()).collect::<Vec<_>>());
        if self.g.dbg.is_some() {
            self.allocas += "  %dfr = alloca ptr\n";
            geps += "  store ptr %fr, ptr %dfr\n";
        }
        geps += &self.debug_info(&rname, &ret, &params, &|l| ("%dfr".into(), format!("DW_OP_deref, DW_OP_plus_uconst, {}", offs[l])));
        self.blocks();
        self.set_loc(b.span);
        // Başlamadan iptal: parametreleri bırak. Bitmiş ama alınmamış: sonucu bırak.
        self.label("cancel0");
        for l in 1..=b.nargs {
            let t = self.tys[l].ty.clone();
            if self.g.p.needs_drop(&t, &[]) {
                let d = self.g.name(Inst::Drop(t));
                self.l(format!("call void {d}(ptr %l{l})"));
            }
        }
        self.l("ret i8 1");
        self.label("canceldone");
        let t = self.tys[0].ty.clone();
        if self.g.p.needs_drop(&t, &[]) {
            let d = self.g.name(Inst::Drop(t));
            self.l(format!("call void {d}(ptr %l0)"));
        }
        self.l("ret i8 1");
        self.label("ready");
        self.l("ret i8 1");
        let mut sw = String::from("  switch i64 %st, label %ready [ i64 0, label %b0");
        let mut sc = String::from("  switch i64 %st, label %ready [ i64 0, label %cancel0 i64 -1, label %canceldone");
        for (i, (r, c)) in self.states.iter().enumerate() {
            let _ = write!(sw, " i64 {}, label %b{r}", i + 1);
            let _ = write!(sc, " i64 {}, label %b{c}", i + 1);
        }
        let out = format!(
            "{ctor}\ndefine internal i8 {rname}(ptr %fr, i8 %cancel) #0{} {{\nentry:\n{}{geps}  %stp = getelementptr inbounds i8, ptr %fr, i64 8\n  %st = load i64, ptr %stp\n  %isc = icmp ne i8 %cancel, 0\n  br i1 %isc, label %docancel, label %doresume\ndoresume:\n{sw} ]\ndocancel:\n{sc} ]\n{}}}\n",
            self.sp.map_or(String::new(), |s| format!(" !dbg !{s}")), self.allocas, self.o
        );
        self.g.out += &out;
    }

    fn blocks(&mut self) {
        let b = self.b.clone();
        for (i, bb) in b.blocks.iter().enumerate() {
            self.label(&format!("b{i}"));
            for s in &bb.stmts {
                self.set_loc(s.span);
                self.stmt(s);
            }
            self.set_loc(bb.span);
            match &bb.term {
                Term::Goto(t) => self.l(format!("br label %b{t}")),
                Term::If(c, a, z) => {
                    let v = self.val(c);
                    let c = self.def(format!("icmp ne i8 {v}, 0"));
                    self.l(format!("br i1 {c}, label %b{a}, label %b{z}"));
                }
                Term::Unreachable => self.l("unreachable"),
                Term::Return if b.is_async => {
                    self.l("store i64 -1, ptr %stp");
                    self.l("ret i8 1");
                }
                Term::Return => {
                    let t = self.tys[0].ty.clone();
                    match (self.g.size(&t), self.g.scalar(&t)) {
                        (0, _) | (_, None) => self.l("ret void"),
                        (_, Some(s)) => {
                            let v = self.def(format!("load {s}, ptr %l0"));
                            self.l(format!("ret {s} {v}"));
                        }
                    }
                }
                Term::Suspend(r, c) => {
                    self.states.push((*r, *c));
                    let n = self.states.len();
                    self.l(format!("store i64 {n}, ptr %stp"));
                    self.l("ret i8 0");
                }
            }
        }
    }

    // ------------------------------------------------------------ yerler ve operandlar

    fn ty(&self, p: &Place) -> Ty {
        place_ty(self.g.p, &self.tys, p)
    }

    fn addr(&mut self, p: &Place) -> String {
        let mut a = format!("%l{}", p.local);
        let mut t = self.tys[p.local].ty.clone();
        for x in &p.proj {
            a = match x {
                Proj::Deref => self.def(format!("load ptr, ptr {a}")),
                Proj::Field(i) => {
                    let f = self.g.fields(&t);
                    let o = self.g.seq(&f).0[*i];
                    self.gep(&a, o)
                }
                Proj::Variant(v, i) => {
                    let Ty::Adt(id, s) = &t else { unreachable!() };
                    let base = match self.g.repr(*id, s) {
                        Repr::Niche { .. } => 0,
                        Repr::Tagged(_, o) => o,
                    };
                    let f = self.g.variant_fields(*id, s, *v);
                    let o = self.g.seq(&f).0[*i];
                    self.gep(&a, base + o)
                }
                Proj::Index(l) => {
                    let Ty::Array(e, _) = &t else { unreachable!() };
                    let s = self.g.size(e);
                    let i = self.def(format!("load i64, ptr %l{l}"));
                    let m = self.def(format!("mul i64 {i}, {s}"));
                    self.def(format!("getelementptr inbounds i8, ptr {a}, i64 {m}"))
                }
            };
            t = proj_ty(self.g.p, &t, x);
        }
        a
    }

    fn op_ty(&self, o: &Operand) -> Ty {
        match o {
            Operand::Copy(p) | Operand::Move(p) => self.ty(p),
            Operand::Int(_, t) | Operand::Float(_, t) | Operand::Zst(t) => t.subst(&self.s),
            Operand::Bool(_) => Ty::Bool,
            Operand::Char(_) => Ty::Char,
            Operand::Str(_) => self.g.p.string(),
        }
    }

    /// Yazmaç değeri (yalnızca scalar tipler için).
    fn val(&mut self, o: &Operand) -> String {
        match o {
            Operand::Copy(p) | Operand::Move(p) => {
                let t = self.ty(p);
                let a = self.addr(p);
                let s = self.g.scalar(&t).unwrap_or("i8");
                let v = self.def(format!("load {s}, ptr {a}"));
                if let Operand::Move(p) = o {
                    self.mark_moved(p);
                }
                v
            }
            Operand::Int(n, t) => match t {
                Ty::Float(b) => float_lit(*n as f64, *b),
                _ => n.to_string(),
            },
            Operand::Float(f, t) => float_lit(*f, if let Ty::Float(b) = t { *b } else { 64 }),
            Operand::Bool(b) => (*b as u8).to_string(),
            Operand::Char(c) => (*c as u32).to_string(),
            _ => "0".into(),
        }
    }

    /// Operandı `d` adresine yazar.
    fn store(&mut self, d: &str, o: &Operand) {
        match o {
            Operand::Copy(p) | Operand::Move(p) => {
                let t = self.ty(p);
                if self.g.size(&t) > 0 {
                    let a = self.addr(p);
                    self.copy(d, &a, &t);
                }
                if let Operand::Move(p) = o {
                    self.mark_moved(p);
                }
            }
            Operand::Str(s) => {
                let g = self.g.cstr(s.as_bytes());
                self.l(format!("store ptr {g}, ptr {d}"));
                let a = self.gep(d, 8);
                self.l(format!("store i64 {}, ptr {a}", s.len()));
                let a = self.gep(d, 16);
                self.l(format!("store i64 0, ptr {a}"));
            }
            Operand::Zst(_) => {}
            o => {
                let t = self.op_ty(o);
                let st = self.g.scalar(&t).unwrap();
                let v = self.val(o);
                self.l(format!("store {st} {v}, ptr {d}"));
            }
        }
    }

    /// Çağrı argümanı: "tip değer" (sıfır boyutluysa None).
    fn arg(&mut self, o: &Operand) -> Option<String> {
        let t = self.op_ty(o);
        if self.g.size(&t) == 0 {
            if let Operand::Move(p) = o {
                self.mark_moved(p);
            }
            return None;
        }
        if let Some(s) = self.g.scalar(&t) {
            let v = self.val(o);
            return Some(format!("{s} {v}"));
        }
        if let Operand::Move(p) = o {
            // Sahiplik devredildiği için kaynağın adresi doğrudan verilebilir.
            let a = self.addr(p);
            self.mark_moved(p);
            return Some(format!("ptr {a}"));
        }
        let a = self.alloca(&t);
        self.store(&a, o);
        Some(format!("ptr {a}"))
    }

    fn mark_moved(&mut self, p: &Place) {
        if let Some(x) = field_path(p) {
            if let Some(f) = self.flags.iter().find(|f| f.0 == x).map(|f| f.1.clone()) {
                self.l(format!("store i8 1, ptr {f}"));
            }
        }
    }
    fn mark_init(&mut self, p: &Place) {
        if let Some((l, v)) = field_path(p) {
            let fs: Vec<String> =
                self.flags.iter().filter(|f| f.0 .0 == l && f.0 .1.len() >= v.len() && f.0 .1[..v.len()] == v[..]).map(|f| f.1.clone()).collect();
            for f in fs {
                self.l(format!("store i8 0, ptr {f}"));
            }
        }
    }

    // ------------------------------------------------------------ denetimler

    fn panic_if(&mut self, cond: &str, msg: &str, s: Span) {
        let (bad, ok) = (self.newl(), self.newl());
        self.l(format!("br i1 {cond}, label %{bad}, label %{ok}, !prof !{{!\"branch_weights\", i32 1, i32 100000}}"));
        self.label(&bad);
        let m = self.g.cstr(msg.as_bytes());
        let l = self.loc(s);
        self.l(format!("call void @y_panic(ptr {m}, i64 {}, ptr {l}) #1", msg.len()));
        self.l("unreachable");
        self.label(&ok);
    }
    fn loc(&mut self, s: Span) -> String {
        if self.track { "%loc".into() } else { self.g.loc(s) }
    }

    // ------------------------------------------------------------ deyimler

    fn stmt(&mut self, s: &Stmt) {
        let sp = s.span;
        match &s.k {
            StmtK::Nop | StmtK::StorageDead(_) => {}
            StmtK::Assign(d, r) => {
                self.assign(d, r, sp);
                self.mark_init(d);
            }
            StmtK::Consumed(p) => self.mark_moved(p),
            StmtK::Drop(p) => {
                let t = self.ty(p);
                if self.g.p.needs_drop(&t, &[]) {
                    self.drop_place(p, &t);
                }
            }
            StmtK::Bounds(l, n) => {
                let i = self.def(format!("load i64, ptr %l{l}"));
                let c = self.def(format!("icmp uge i64 {i}, {n}"));
                self.panic_if(&c, &format!("\x01dizi indeksi sınır dışında (uzunluk {n})"), sp);
            }
            StmtK::Call { f, substs, args, dest } => {
                let sub: Vec<Ty> = substs.iter().map(|t| t.subst(&self.s)).collect();
                self.call(*f, sub, args, dest, sp);
                self.mark_init(dest);
            }
            StmtK::CallValue { f, ty, args, dest, once } => {
                self.call_value(f, &ty.subst(&self.s), args, dest, *once, sp);
                self.mark_init(dest);
            }
            StmtK::Poll { fut, dest } => {
                let a = self.addr(fut);
                let fr = self.def(format!("load ptr, ptr {a}"));
                let f = self.def(format!("load ptr, ptr {fr}"));
                let r = self.def(format!("call i8 {f}(ptr {fr}, i8 0)"));
                let d = self.addr(dest);
                self.l(format!("store i8 {r}, ptr {d}"));
            }
            StmtK::Take { fut, dest } => {
                let a = self.addr(fut);
                let fr = self.def(format!("load ptr, ptr {a}"));
                self.take_result(&fr, dest);
                self.mark_init(dest);
            }
        }
    }

    fn take_result(&mut self, fr: &str, dest: &Place) {
        let t = self.ty(dest);
        let (_, al) = self.g.layout(&t);
        let r = self.gep(fr, 16u64.next_multiple_of(al));
        let d = self.addr(dest);
        self.copy(&d, &r, &t);
        let st = self.gep(fr, 8);
        self.l(format!("store i64 -2, ptr {st}"));
    }

    fn drop_place(&mut self, p: &Place, t: &Ty) {
        let path = field_path(p);
        let mut end = None;
        if let Some((l, v)) = &path {
            let guards: Vec<String> =
                self.flags.iter().filter(|f| f.0 .0 == *l && f.0 .1.len() <= v.len() && f.0 .1[..] == v[..f.0 .1.len()]).map(|f| f.1.clone()).collect();
            if !guards.is_empty() {
                let e = self.newl();
                for g in guards {
                    let v = self.def(format!("load i8, ptr {g}"));
                    let c = self.def(format!("icmp ne i8 {v}, 0"));
                    let go = self.newl();
                    self.l(format!("br i1 {c}, label %{e}, label %{go}"));
                    self.label(&go);
                }
                end = Some(e);
            }
            let partial = self.flags.iter().any(|f| f.0 .0 == *l && f.0 .1.len() > v.len() && f.0 .1[..v.len()] == v[..]);
            if partial {
                for (i, ft) in self.g.fields(t).into_iter().enumerate() {
                    if self.g.p.needs_drop(&ft, &[]) {
                        self.drop_place(&p.with(Proj::Field(i)), &ft);
                    }
                }
                if let Some(e) = end {
                    self.l(format!("br label %{e}"));
                    self.label(&e);
                }
                return;
            }
        }
        let a = self.addr(p);
        let d = self.g.name(Inst::Drop(t.clone()));
        self.l(format!("call void {d}(ptr {a})"));
        if let Some(e) = end {
            self.l(format!("br label %{e}"));
            self.label(&e);
        }
    }

    fn put(&mut self, d: &Place, st: &str, v: &str) {
        let a = self.addr(d);
        self.l(format!("store {st} {v}, ptr {a}"));
    }

    fn assign(&mut self, d: &Place, r: &Rvalue, sp: Span) {
        let dt = self.ty(d);
        match r {
            Rvalue::Use(o) => {
                if self.g.size(&dt) == 0 {
                    if let Operand::Move(p) = o {
                        self.mark_moved(p);
                    }
                    return;
                }
                let a = self.addr(d);
                self.store(&a, o);
            }
            Rvalue::Ref(_, p) => {
                let x = self.addr(p);
                self.put(d, "ptr", &x);
            }
            Rvalue::Binary(op, a, b, t) => {
                let t = t.subst(&self.s);
                let (v, st) = self.binary(*op, a, b, &t, sp);
                self.put(d, st, &v);
            }
            Rvalue::Unary(op, x, t) => {
                let t = t.subst(&self.s);
                let v = self.val(x);
                let st = self.g.scalar(&t).unwrap_or("i8");
                let r = match (op, &t) {
                    (UnOp::Neg, Ty::Float(_)) => self.def(format!("fneg {st} {v}")),
                    (UnOp::Neg, _) => {
                        if !self.g.release {
                            let Ty::Int(k) = &t else { unreachable!() };
                            let c = self.def(format!("icmp eq {st} {v}, {}", k.range().0));
                            self.panic_if(&c, "\x01tamsayı taşması: işaret değiştirme", sp);
                        }
                        self.def(format!("sub {st} 0, {v}"))
                    }
                    (UnOp::Not, _) => self.def(format!("xor i8 {v}, 1")),
                    (UnOp::BitNot, _) => self.def(format!("xor {st} {v}, -1")),
                };
                self.put(d, st, &r);
            }
            Rvalue::Cast(x, from) => {
                let from = from.subst(&self.s);
                let v = self.val(x);
                let r = self.cast(&v, &from, &dt);
                let st = self.g.scalar(&dt).unwrap();
                self.put(d, st, &r);
            }
            Rvalue::Agg(k, ops) => {
                let a = self.addr(d);
                let (fs, base) = match (k, &dt) {
                    (Agg::Adt(v), Ty::Adt(i, s)) if self.g.p.adts[*i].is_enum => match self.g.repr(*i, s) {
                        Repr::Niche { null } => {
                            if *v == null {
                                self.l(format!("store ptr null, ptr {a}"));
                            }
                            (self.g.variant_fields(*i, s, *v), 0)
                        }
                        Repr::Tagged(b, o) => {
                            self.l(format!("store i{b} {v}, ptr {a}"));
                            (self.g.variant_fields(*i, s, *v), o)
                        }
                    },
                    _ => (self.g.fields(&dt), 0),
                };
                let (off, _) = self.g.seq(&fs);
                for (o, x) in ops.iter().zip(off) {
                    let t = self.op_ty(o);
                    if self.g.size(&t) == 0 {
                        if let Operand::Move(p) = o {
                            self.mark_moved(p);
                        }
                        continue;
                    }
                    let f = self.gep(&a, base + x);
                    self.store(&f, o);
                }
            }
            Rvalue::Repeat(o, n) => {
                let Ty::Array(e, _) = &dt else { return };
                let s = self.g.size(e);
                if s == 0 || *n == 0 {
                    return;
                }
                let tmp = self.alloca(e);
                self.store(&tmp, o);
                let base = self.addr(d);
                let i = self.alloca(&INT);
                self.l(format!("store i64 0, ptr {i}"));
                let (h, e2, b) = (self.newl(), self.newl(), self.newl());
                self.l(format!("br label %{h}"));
                self.label(&h);
                let v = self.def(format!("load i64, ptr {i}"));
                let c = self.def(format!("icmp ult i64 {v}, {n}"));
                self.l(format!("br i1 {c}, label %{b}, label %{e2}"));
                self.label(&b);
                let m = self.def(format!("mul i64 {v}, {s}"));
                let q = self.def(format!("getelementptr inbounds i8, ptr {base}, i64 {m}"));
                self.copy(&q, &tmp, e);
                let v2 = self.def(format!("add i64 {v}, 1"));
                self.l(format!("store i64 {v2}, ptr {i}"));
                self.l(format!("br label %{h}"));
                self.label(&e2);
            }
            Rvalue::Discr(p) => {
                let t = self.ty(p);
                let a = self.addr(p);
                let v = self.discr(&a, &t);
                self.put(d, "i64", &v);
            }
            Rvalue::ToDyn(o, t) => {
                let t = t.subst(&self.s);
                let Ty::Dyn(tr, targs) = &dt else { return };
                let mut e = vec![self.g.name(Inst::DropBox(t.clone()))];
                for m in &self.g.p.traits[*tr].methods {
                    let sub: Vec<Ty> = std::iter::once(t.clone()).chain(targs.iter().cloned()).collect();
                    let (f, s) = self.g.p.resolve_fn(*m, &sub).expect("trait metodu çözülemedi");
                    let i = if self.g.p.fns[f].track { Inst::Shim(f, s, false) } else { Inst::Fn(f, s) };
                    e.push(self.g.name(i));
                }
                self.make_box(d, o, &t, e);
            }
            Rvalue::ToDynFn(o, t) => {
                let t = t.subst(&self.s);
                let call = match &t {
                    Ty::Closure(c, s) => self.g.name(Inst::Closure(*c, s.clone())),
                    Ty::FnDef(f, s) => {
                        let (f, s) = self.g.p.resolve_fn(*f, s).expect("fonksiyon çözülemedi");
                        self.g.name(Inst::Shim(f, s, true))
                    }
                    Ty::DynFn(..) => {
                        // Zaten kutulu (generic F = Fn(..)): olduğu gibi aktar.
                        let a = self.addr(d);
                        return self.store(&a, o);
                    }
                    _ => return,
                };
                let e = vec![self.g.name(Inst::DropBox(t.clone())), call];
                self.make_box(d, o, &t, e);
            }
        }
    }

    fn make_box(&mut self, d: &Place, o: &Operand, t: &Ty, vt: Vec<String>) {
        let n = self.g.size(t).max(1);
        let m = self.def(format!("call ptr @malloc(i64 {n})"));
        self.store(&m, o);
        let vt = self.g.vtable(vt);
        let a = self.addr(d);
        self.l(format!("store ptr {m}, ptr {a}"));
        let v = self.gep(&a, 8);
        self.l(format!("store ptr {vt}, ptr {v}"));
    }

    fn discr(&mut self, a: &str, t: &Ty) -> String {
        let Ty::Adt(i, s) = t else { return "0".into() };
        match self.g.repr(*i, s) {
            Repr::Niche { null } => {
                let v = self.def(format!("load ptr, ptr {a}"));
                let c = self.def(format!("icmp {} ptr {v}, null", if null == 0 { "ne" } else { "eq" }));
                self.def(format!("zext i1 {c} to i64"))
            }
            Repr::Tagged(b, _) => {
                let v = self.def(format!("load i{b}, ptr {a}"));
                self.def(format!("zext i{b} {v} to i64"))
            }
        }
    }

    fn cast(&mut self, v: &str, from: &Ty, to: &Ty) -> String {
        let bits = |t: &Ty| match t {
            Ty::Int(k) => (k.bits(), k.signed()),
            Ty::Bool => (8, false),
            Ty::Char => (32, false),
            _ => (0, false),
        };
        let fl = |b: u8| if b == 64 { "double" } else { "float" };
        match (from, to) {
            (Ty::Float(a), Ty::Float(b)) if a == b => v.into(),
            (Ty::Float(64), Ty::Float(_)) => self.def(format!("fptrunc double {v} to float")),
            (Ty::Float(_), Ty::Float(_)) => self.def(format!("fpext float {v} to double")),
            (Ty::Float(a), t) => {
                // Doygun dönüşüm: sınır dışı değerler en yakın sınıra, NaN sıfıra.
                let (n, s) = bits(t);
                let f = format!("llvm.fpto{}i.sat.i{n}.f{a}", if s { "s" } else { "u" });
                self.g.decls.insert(format!("declare i{n} @{f}({})", fl(*a)));
                self.def(format!("call i{n} @{f}({} {v})", fl(*a)))
            }
            (f, Ty::Float(b)) => {
                let (n, s) = bits(f);
                self.def(format!("{} i{n} {v} to {}", if s { "sitofp" } else { "uitofp" }, fl(*b)))
            }
            (f, t) => {
                let ((n, s), (m, _)) = (bits(f), bits(t));
                match n.cmp(&m) {
                    std::cmp::Ordering::Equal => v.into(),
                    std::cmp::Ordering::Greater => self.def(format!("trunc i{n} {v} to i{m}")),
                    _ => self.def(format!("{} i{n} {v} to i{m}", if s { "sext" } else { "zext" })),
                }
            }
        }
    }

    fn binary(&mut self, op: BinOp, a: &Operand, b: &Operand, t: &Ty, sp: Span) -> (String, &'static str) {
        use BinOp::*;
        let st = self.g.scalar(t).unwrap_or("i8");
        let x = self.val(a);
        let mut y = self.val(b);
        if op.is_cmp() {
            let (signed, float) = match t {
                Ty::Int(k) => (k.signed(), false),
                Ty::Float(_) => (false, true),
                _ => (false, false),
            };
            let c = match (op, float) {
                (Eq, true) => "oeq", (Ne, true) => "une", (Lt, true) => "olt", (Le, true) => "ole", (Gt, true) => "ogt", (Ge, true) => "oge",
                (Eq, _) => "eq",
                (Ne, _) => "ne",
                (Lt, _) => if signed { "slt" } else { "ult" },
                (Le, _) => if signed { "sle" } else { "ule" },
                (Gt, _) => if signed { "sgt" } else { "ugt" },
                _ => if signed { "sge" } else { "uge" },
            };
            let r = self.def(format!("{} {c} {st} {x}, {y}", if float { "fcmp" } else { "icmp" }));
            return (self.def(format!("zext i1 {r} to i8")), "i8");
        }
        if let Ty::Float(_) = t {
            let i = match op {
                Add => "fadd",
                Sub => "fsub",
                Mul => "fmul",
                Div => "fdiv",
                _ => "frem",
            };
            return (self.def(format!("{i} {st} {x}, {y}")), st);
        }
        let (bits, signed, min) = match t {
            Ty::Int(k) => (k.bits(), k.signed(), k.range().0),
            _ => (8, false, 0),
        };
        let r = match op {
            Add | Sub | Mul => {
                let n = match op {
                    Add => "add",
                    Sub => "sub",
                    _ => "mul",
                };
                if self.g.release {
                    self.def(format!("{n} {st} {x}, {y}"))
                } else {
                    let f = format!("llvm.{}{n}.with.overflow.{st}", if signed { "s" } else { "u" });
                    self.g.decls.insert(format!("declare {{{st}, i1}} @{f}({st}, {st})"));
                    let p = self.def(format!("call {{{st}, i1}} @{f}({st} {x}, {st} {y})"));
                    let c = self.def(format!("extractvalue {{{st}, i1}} {p}, 1"));
                    self.panic_if(&c, &format!("\x01tamsayı taşması: '{}' işlemi {} sınırını aştı", op.text(), self.g.p.show(t)), sp);
                    self.def(format!("extractvalue {{{st}, i1}} {p}, 0"))
                }
            }
            Div | Rem => {
                let z = self.def(format!("icmp eq {st} {y}, 0"));
                self.panic_if(&z, "\x01sıfıra bölme", sp);
                if signed {
                    let a = self.def(format!("icmp eq {st} {x}, {min}"));
                    let b = self.def(format!("icmp eq {st} {y}, -1"));
                    let c = self.def(format!("and i1 {a}, {b}"));
                    self.panic_if(&c, "\x01tamsayı taşması: bölme", sp);
                }
                let i = match (op, signed) {
                    (Div, true) => "sdiv",
                    (Div, false) => "udiv",
                    (_, true) => "srem",
                    _ => "urem",
                };
                self.def(format!("{i} {st} {x}, {y}"))
            }
            BitAnd => self.def(format!("and {st} {x}, {y}")),
            BitOr => self.def(format!("or {st} {x}, {y}")),
            BitXor => self.def(format!("xor {st} {x}, {y}")),
            _ => {
                let bt = self.op_ty(b);
                if !self.g.release {
                    let s2 = self.g.scalar(&bt).unwrap();
                    let c = self.def(format!("icmp uge {s2} {y}, {bits}"));
                    self.panic_if(&c, "\x01kaydırma miktarı tipin bit sayısını aşıyor", sp);
                }
                y = self.cast(&y, &bt, t);
                let m = self.def(format!("and {st} {y}, {}", bits - 1));
                let i = match (op, signed) {
                    (Shl, _) => "shl",
                    (_, true) => "ashr",
                    _ => "lshr",
                };
                self.def(format!("{i} {st} {x}, {m}"))
            }
        };
        (r, st)
    }

    // ------------------------------------------------------------ çağrılar

    /// Çağrı komutunu üretir ve sonucu `dest`e yazar.
    fn emit_call(&mut self, target: &str, args: Vec<String>, dest: &Place, ret: &Ty) {
        let (rt, _, sret) = self.g.abi(&[], ret);
        let mut v = vec![];
        if sret {
            v.push(format!("ptr {}", self.addr(dest)));
        }
        v.extend(args);
        let a = v.join(", ");
        if rt == "void" {
            self.l(format!("call void {target}({a})"));
        } else {
            let r = self.def(format!("call {rt} {target}({a})"));
            self.put(dest, rt, &r);
        }
    }

    fn call(&mut self, f: FnId, sub: Vec<Ty>, args: &[Operand], dest: &Place, sp: Span) {
        let p = self.g.p;
        let fi = &p.fns[f];
        if fi.ext.as_deref() == Some("intrinsic") {
            return self.intrinsic(&fi.name.clone(), &sub, args, dest, sp);
        }
        let ret = fi.ret.subst(&sub);
        if let (Container::Trait(tr), Some(Ty::Dyn(d, _))) = (fi.container, sub.first()) {
            if *d == tr {
                // Sanal çağrı: self, {veri, vtable} çiftine işaretçidir.
                let me = self.val(&args[0]);
                let data = self.def(format!("load ptr, ptr {me}"));
                let vp = self.gep(&me, 8);
                let vt = self.def(format!("load ptr, ptr {vp}"));
                let k = p.traits[tr].methods.iter().position(|m| *m == f).unwrap() as u64;
                let e = self.gep(&vt, 8 * (k + 1));
                let fp = self.def(format!("load ptr, ptr {e}"));
                let mut v = vec![format!("ptr {data}")];
                v.extend(args[1..].iter().filter_map(|a| self.arg(a)).collect::<Vec<_>>());
                return self.emit_call(&fp, v, dest, &ret);
            }
        }
        let mut v: Vec<String> = args.iter().filter_map(|a| self.arg(a)).collect();
        if fi.ext.is_some() {
            let (rt, ps, _) = {
                let pt: Vec<Ty> = fi.params.iter().map(|p| p.1.clone()).collect();
                self.g.abi(&pt, &ret)
            };
            // x86-64 gibi hedeflerde 32 bitten kısa tamsayıları çağıran genişletir.
            let ext = |t: &Ty| match t {
                Ty::Int(k) if k.bits() < 32 => if k.signed() { " signext" } else { " zeroext" },
                Ty::Bool => " zeroext",
                _ => "",
            };
            let attr: Vec<&str> = ps.iter().map(|p| ext(&fi.params[p.0].1)).collect();
            for (a, x) in v.iter_mut().zip(&attr) {
                if let (Some((t, val)), false) = (a.clone().split_once(' '), x.is_empty()) {
                    *a = format!("{t}{x} {val}");
                }
            }
            if !["malloc", "calloc", "free", "y_panic"].contains(&&*fi.name) {
                self.g.decls.insert(format!("declare {rt} @{}({})", fi.name, ps.iter().zip(&attr).map(|(p, x)| format!("{}{x}", p.1)).collect::<Vec<_>>().join(", ")));
            }
            let n = format!("@{}", fi.name);
            return self.emit_call(&n, v, dest, &ret);
        }
        let Some((id, s)) = p.resolve_fn(f, &sub) else {
            panic!("iç hata: {} için uygulama bulunamadı: {}", fi.name, sub.iter().map(|t| p.show(t)).collect::<Vec<_>>().join(", "));
        };
        if p.fns[id].track {
            v.push(format!("ptr {}", self.loc(sp)));
        }
        if p.fns[id].ext.is_some() {
            return self.call(id, s, args, dest, sp);
        }
        let n = self.g.name(Inst::Fn(id, s));
        self.emit_call(&n, v, dest, &ret);
    }

    fn call_value(&mut self, f: &Place, t: &Ty, args: &[Operand], dest: &Place, once: bool, sp: Span) {
        let ret = self.ty(dest);
        match t {
            Ty::FnDef(id, s) => self.call(*id, s.clone(), args, dest, sp),
            Ty::Closure(c, s) => {
                let ci = &self.g.p.closures[*c];
                let by_value = ci.once;
                let ret = ci.ret.subst(s);
                let a: Vec<String> = args.iter().filter_map(|a| self.arg(a)).collect();
                let mut v = vec![];
                if by_value {
                    v.extend(self.arg(&Operand::Move(f.clone())));
                } else {
                    v.push(format!("ptr {}", self.addr(f)));
                }
                v.extend(a);
                let n = self.g.name(Inst::Closure(*c, s.clone()));
                self.emit_call(&n, v, dest, &ret);
                if once && !by_value {
                    self.drop_once(f, t);
                }
            }
            Ty::DynFn(..) => {
                let a: Vec<String> = args.iter().filter_map(|a| self.arg(a)).collect();
                let me = self.addr(f);
                let data = self.def(format!("load ptr, ptr {me}"));
                let vp = self.gep(&me, 8);
                let vt = self.def(format!("load ptr, ptr {vp}"));
                let e = self.gep(&vt, 8);
                let fp = self.def(format!("load ptr, ptr {e}"));
                let mut v = vec![format!("ptr {data}")];
                v.extend(a);
                self.emit_call(&fp, v, dest, &ret);
                if once {
                    self.drop_once(f, t);
                }
            }
            _ => {}
        }
    }
    fn drop_once(&mut self, f: &Place, t: &Ty) {
        if self.g.p.needs_drop(t, &[]) {
            let a = self.addr(f);
            let d = self.g.name(Inst::Drop(t.clone()));
            self.l(format!("call void {d}(ptr {a})"));
        }
        self.mark_moved(f);
    }

    fn intrinsic(&mut self, n: &str, sub: &[Ty], args: &[Operand], dest: &Place, sp: Span) {
        let t = sub.first().cloned().unwrap_or(INT);
        let size = self.g.size(&t);
        match n {
            "ptr_read" => {
                let p = self.val(&args[0]);
                let d = self.addr(dest);
                self.copy(&d, &p, &t);
            }
            "ptr_write" => {
                let p = self.val(&args[0]);
                if size > 0 {
                    self.store(&p, &args[1]);
                } else if let Operand::Move(p) = &args[1] {
                    self.mark_moved(p);
                }
            }
            "ptr_offset" => {
                let p = self.val(&args[0]);
                let i = self.val(&args[1]);
                // Çarpım ayrı yazılırsa LLVM `l[j]` ile `l[j + 1]`i döngü turları arasında eşleştiremez.
                let r = self.def(format!("getelementptr [{size} x i8], ptr {p}, i64 {i}"));
                self.put(dest, "ptr", &r);
            }
            "ptr_cast" | "ptr_of" => {
                let p = self.val(&args[0]);
                self.put(dest, "ptr", &p);
            }
            "ptr_copy" => {
                let (d, s, n) = (self.val(&args[0]), self.val(&args[1]), self.val(&args[2]));
                let m = self.def(format!("mul i64 {n}, {size}"));
                self.l(format!("call void @llvm.memmove.p0.p0.i64(ptr {d}, ptr {s}, i64 {m}, i1 false)"));
            }
            "size_of" => self.put(dest, "i64", &size.to_string()),
            "needs_drop" => {
                let v = self.g.p.needs_drop(&t, &[]) as u8;
                self.put(dest, "i8", &v.to_string());
            }
            "drop_in_place" => {
                if self.g.p.needs_drop(&t, &[]) {
                    let p = self.val(&args[0]);
                    let d = self.g.name(Inst::Drop(t));
                    self.l(format!("call void {d}(ptr {p})"));
                }
            }
            "forget" => {
                if let Operand::Move(p) = &args[0] {
                    self.mark_moved(p);
                }
            }
            "null" => self.put(dest, "ptr", "null"),
            "addr" => {
                let p = self.val(&args[0]);
                let r = self.def(format!("ptrtoint ptr {p} to i64"));
                self.put(dest, "i64", &r);
            }
            "caller_location" => {
                let l = self.loc(sp);
                self.put(dest, "ptr", &l);
            }
            "atomic_add" => {
                let (p, v) = (self.val(&args[0]), self.val(&args[1]));
                let r = self.def(format!("atomicrmw add ptr {p}, i64 {v} seq_cst"));
                self.put(dest, "i64", &r);
            }
            "atomic_load" => {
                let p = self.val(&args[0]);
                let r = self.def(format!("load atomic i64, ptr {p} seq_cst, align 8"));
                self.put(dest, "i64", &r);
            }
            "atomic_store" => {
                let (p, v) = (self.val(&args[0]), self.val(&args[1]));
                self.l(format!("store atomic i64 {v}, ptr {p} seq_cst, align 8"));
            }
            "atomic_cas" => {
                let (p, a, b) = (self.val(&args[0]), self.val(&args[1]), self.val(&args[2]));
                let r = self.def(format!("cmpxchg ptr {p}, i64 {a}, i64 {b} seq_cst seq_cst"));
                let c = self.def(format!("extractvalue {{i64, i1}} {r}, 1"));
                let z = self.def(format!("zext i1 {c} to i8"));
                self.put(dest, "i8", &z);
            }
            "wrapping_add" | "wrapping_sub" | "wrapping_mul" => {
                let st = self.g.scalar(&t).unwrap();
                let (a, b) = (self.val(&args[0]), self.val(&args[1]));
                let r = self.def(format!("{} {st} {a}, {b}", &n[9..]));
                self.put(dest, st, &r);
            }
            "add_overflows" | "sub_overflows" | "mul_overflows" => {
                let st = self.g.scalar(&t).unwrap();
                let s = matches!(&t, Ty::Int(k) if k.signed());
                let f = format!("llvm.{}{}.with.overflow.{st}", if s { "s" } else { "u" }, &n[..3]);
                self.g.decls.insert(format!("declare {{{st}, i1}} @{f}({st}, {st})"));
                let (a, b) = (self.val(&args[0]), self.val(&args[1]));
                let r = self.def(format!("call {{{st}, i1}} @{f}({st} {a}, {st} {b})"));
                let c = self.def(format!("extractvalue {{{st}, i1}} {r}, 1"));
                let z = self.def(format!("zext i1 {c} to i8"));
                self.put(dest, "i8", &z);
            }
            "float_bits" => {
                let v = self.val(&args[0]);
                let r = self.def(format!("bitcast double {v} to i64"));
                self.put(dest, "i64", &r);
            }
            "float_from_bits" => {
                let v = self.val(&args[0]);
                let r = self.def(format!("bitcast i64 {v} to double"));
                self.put(dest, "double", &r);
            }
            "future_poll" | "future_take" | "future_drop" => {
                let a = self.val(&args[0]);
                let fr = self.def(format!("load ptr, ptr {a}"));
                if n == "future_take" {
                    return self.take_result(&fr, dest);
                }
                let f = self.def(format!("load ptr, ptr {fr}"));
                let c = (n == "future_drop") as u8;
                let r = self.def(format!("call i8 {f}(ptr {fr}, i8 {c})"));
                if c == 1 {
                    self.l(format!("call void @free(ptr {fr})"));
                } else {
                    self.put(dest, "i8", &r);
                }
            }
            _ => panic!("iç hata: bilinmeyen intrinsic '{n}'"),
        }
    }
}

fn float_lit(f: f64, bits: u8) -> String {
    // LLVM float sabitleri double bit deseniyle yazılır.
    let v = if bits == 32 { f as f32 as f64 } else { f };
    format!("0x{:016X}", v.to_bits())
}

fn field_path(p: &Place) -> Option<(Local, Vec<usize>)> {
    let mut v = vec![];
    for x in &p.proj {
        match x {
            Proj::Field(i) => v.push(*i),
            _ => return None,
        }
    }
    Some((p.local, v))
}

fn moved_places(s: &StmtK) -> Vec<&Place> {
    let ops: Vec<&Operand> = match s {
        StmtK::Assign(_, r) => match r {
            Rvalue::Use(o) | Rvalue::Unary(_, o, _) | Rvalue::Cast(o, _) | Rvalue::Repeat(o, _) | Rvalue::ToDyn(o, _) | Rvalue::ToDynFn(o, _) => {
                vec![o]
            }
            Rvalue::Binary(_, a, b, _) => vec![a, b],
            Rvalue::Agg(_, v) => v.iter().collect(),
            _ => vec![],
        },
        StmtK::Call { args, .. } => args.iter().collect(),
        StmtK::CallValue { args, f, once, .. } => {
            let mut v: Vec<&Place> = args.iter().filter_map(|a| if let Operand::Move(p) = a { Some(p) } else { None }).collect();
            if *once {
                v.push(f);
            }
            return v;
        }
        StmtK::Consumed(p) => return vec![p],
        _ => vec![],
    };
    ops.into_iter().filter_map(|o| if let Operand::Move(p) = o { Some(p) } else { None }).collect()
}
