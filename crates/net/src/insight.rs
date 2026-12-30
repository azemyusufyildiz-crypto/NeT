//! `net analyze`: derleyicinin eklediği kopyalar, döngü içindeki bellek ayırmaları ve sanal
//! çağrılar. Bulgular MIR'den çıkar; bir çağrının ayırma yapıp yapmadığı adına bakılarak değil,
//! ulaşabildiği bütün gövdeler (standart kütüphane dahil) izlenerek bulunur.
use crate::codegen::Mirs;
use crate::diag::{Diag, Level, Span};
use crate::dil::tr;
use crate::json::{n, obj, s, J};
use crate::mir::*;
use crate::types::*;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Alloc {
    No,
    /// `dyn`, `Fn` değeri ya da dış fonksiyon: ne çalışacağı burada bilinemez.
    Unknown,
    /// Ulaşılan bir gövde ayırma yapıyor; her çağrıda yapması gerekmez (`push`, `sort`).
    May,
}

pub struct FnReport {
    pub name: String,
    pub span: Span,
    /// Generic fonksiyonun yanıtı tipe bağlıdır: None.
    pub alloc: Option<Alloc>,
}

pub struct Report {
    pub findings: Vec<Diag>,
    pub fns: Vec<FnReport>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Node {
    Fn(FnId, Vec<Ty>),
    Closure(ClosureId, Vec<Ty>),
}

/// Gövdenin kendi ayırması ve çağırdıkları.
type Edges = Rc<(Alloc, Vec<Node>)>;

struct Graph<'a> {
    p: &'a Program,
    m: &'a Mirs,
    nodes: HashMap<Node, Edges>,
    done: HashMap<Node, Alloc>,
}

/// Bu kadar farklı gövdeye ulaşan çağrı izlenmez.
const LIMIT: usize = 20_000;

pub fn analyze(p: &Program, m: &Mirs) -> Report {
    let mut g = Graph { p, m, nodes: HashMap::new(), done: HashMap::new() };
    let mine = |f: FnId| p.modules[p.fns[f].module].path.starts_with("0#");
    let mut ids: Vec<FnId> = m.fns.borrow().keys().copied().filter(|f| mine(*f) && p.bodies.contains_key(f)).collect();
    ids.sort();
    let mut out: Vec<Diag> = p.diags.iter().filter(|d| d.level == Level::Warning).cloned().collect();
    // Döngüdeki yerler; bool: her turda mı?
    let mut looped: HashMap<Span, bool> = HashMap::new();
    let mut fns = vec![];
    let files: HashSet<u32> = p.modules.iter().filter(|m| m.path.starts_with("0#")).map(|m| m.file).collect();
    for id in ids {
        let f = &p.fns[id];
        let generic = !f.generics.names.is_empty();
        let owner = match f.container {
            Container::Impl(i) => format!("{}.", p.show(&p.impls[i].self_ty)),
            Container::Trait(t) => format!("{}.", p.traits[t].name),
            Container::None => String::new(),
        };
        // Derleyicinin türettiği metotların kaynakta adı geçmez.
        let at = f.decl.name.span;
        let written = p.sm.files[at.file as usize].text.get(at.lo as usize..at.hi as usize) == Some(&*f.name);
        let alloc = (!generic).then(|| g.alloc(Node::Fn(id, vec![])));
        fns.extend(written.then(|| FnReport { name: format!("{owner}{}", f.name), span: f.span, alloc }));
        let b = m.fns.borrow()[&id].clone();
        let mut bodies = vec![b];
        let mut k = 0;
        while k < bodies.len() {
            for c in closures(&bodies[k]) {
                bodies.extend(m.closures.borrow().get(&c).cloned());
            }
            k += 1;
        }
        for b in bodies {
            g.body(&b, &mut looped, &mut out);
        }
    }
    let warned: HashSet<Span> = out.iter().filter(|d| d.code == "U0005").map(|d| d.span).collect();
    for (sp, t) in p.copies.iter().filter(|c| files.contains(&c.0.file) && !warned.contains(&c.0)) {
        let help = "ödünç almak (`&`) yetiyorsa kopya gerekmez; bilerek ise `.clone()` yazın";
        out.push(match looped.get(sp) {
            Some(true) => Diag::warning("A0001", *sp, format!("döngünün her turunda '{t}' kopyalanıyor")),
            Some(false) => note("A0001", *sp, format!("döngüde, bazı turlarda '{t}' kopyalanıyor")),
            None => note("A0001", *sp, format!("derleyici burada '{t}' kopyalıyor")),
        }
        .help(help));
    }
    out.retain(|d| files.contains(&d.span.file));
    out.sort_by_key(|d| (d.span.file, d.span.lo, d.code));
    out.dedup_by(|a, b| a.span == b.span && a.code == b.code);
    fns.sort_by_key(|f| (f.span.file, f.span.lo));
    Report { findings: out, fns }
}

fn note(code: &'static str, sp: Span, m: String) -> Diag {
    Diag { level: Level::Note, ..Diag::warning(code, sp, m) }
}

fn closures(b: &Body) -> Vec<ClosureId> {
    let mut v = vec![];
    for s in b.blocks.iter().flat_map(|b| &b.stmts) {
        if let StmtK::Assign(_, Rvalue::Agg(Agg::Closure(c), _)) = &s.k {
            v.push(*c);
        }
    }
    v
}

/// (döngü içindeki bloklar, normal akıştaki bloklar). Yalnızca paniğe giden bloklar normal
/// akışta sayılmaz: oradaki ayırma (hata metni) program sürerken gerçekleşmez.
fn flow(b: &Body) -> (Vec<bool>, Vec<bool>) {
    let k = b.blocks.len();
    let reach: Vec<Vec<bool>> = (0..k)
        .map(|i| {
            let (mut seen, mut work) = (vec![false; k], b.blocks[i].term.succ());
            while let Some(x) = work.pop() {
                if !std::mem::replace(&mut seen[x], true) {
                    work.extend(b.blocks[x].term.succ());
                }
            }
            seen
        })
        .collect();
    let cyc: Vec<bool> = (0..k).map(|i| reach[i][i]).collect();
    let end = |i: usize| cyc[i] || matches!(b.blocks[i].term, Term::Return | Term::Suspend(..));
    let hot = (0..k).map(|i| (i == 0 || reach[0][i]) && (end(i) || (0..k).any(|j| reach[i][j] && end(j)))).collect();
    (cyc, hot)
}

/// Her blok için: en içteki döngünün her turunda kesin çalışır mı? Blok, döngünün bütün geri
/// kenarlarına baskınsa evet; bir `if` dalında ya da `continue` sonrasındaysa hayır.
fn every_turn(b: &Body) -> Vec<bool> {
    let k = b.blocks.len();
    let mut pred = vec![vec![]; k];
    for (i, x) in b.blocks.iter().enumerate() {
        x.term.succ().into_iter().for_each(|s| pred[s].push(i));
    }
    // Baskınlık kümeleri; ulaşılamayan bloklar tam küme olarak kalır.
    let w = k.div_ceil(64);
    let mut dom = vec![vec![u64::MAX; w]; k];
    dom[0] = vec![0; w];
    dom[0][0] = 1;
    loop {
        let mut same = true;
        for i in 1..k {
            let mut d = vec![u64::MAX; w];
            for x in &pred[i] {
                d.iter_mut().zip(&dom[*x]).for_each(|(a, b)| *a &= b);
            }
            d[i / 64] |= 1 << (i % 64);
            if d != dom[i] {
                dom[i] = d;
                same = false;
            }
        }
        if same {
            break;
        }
    }
    let over = |a: usize, x: usize| dom[x][a / 64] >> (a % 64) & 1 == 1;
    // Doğal döngüler: başlık -> (geri kenar kaynakları, gövde).
    let mut loops: HashMap<usize, (Vec<usize>, HashSet<usize>)> = HashMap::new();
    for h in 0..k {
        for u in pred[h].iter().copied().filter(|u| over(h, *u) && dom[*u] != vec![u64::MAX; w]) {
            let e = loops.entry(h).or_insert_with(|| (vec![], HashSet::from([h])));
            e.0.push(u);
            let mut work = vec![u];
            while let Some(x) = work.pop() {
                if e.1.insert(x) {
                    work.extend(&pred[x]);
                }
            }
        }
    }
    (0..k)
        .map(|i| loops.values().filter(|l| l.1.contains(&i)).min_by_key(|l| l.1.len()).is_some_and(|l| l.0.iter().all(|u| over(i, *u))))
        .collect()
}

impl Graph<'_> {
    fn alloc(&mut self, root: Node) -> Alloc {
        if let Some(a) = self.done.get(&root) {
            return *a;
        }
        let (mut seen, mut work, mut r) = (HashSet::from([root.clone()]), vec![root.clone()], Alloc::No);
        while let Some(x) = work.pop() {
            if let Some(a) = self.done.get(&x) {
                r = r.max(*a);
            } else {
                let e = self.edges(&x);
                r = r.max(e.0);
                work.extend(e.1.iter().filter(|c| seen.insert((*c).clone())).cloned());
            }
            if seen.len() > LIMIT {
                r = r.max(Alloc::Unknown);
                break;
            }
            if r == Alloc::May {
                break;
            }
        }
        self.done.insert(root, r);
        r
    }

    fn edges(&mut self, x: &Node) -> Edges {
        if let Some(e) = self.nodes.get(x) {
            return e.clone();
        }
        let (body, sub) = match x {
            Node::Fn(f, s) => {
                if self.p.fns[*f].ext.is_some() {
                    let e = Rc::new((self.external(*f), vec![]));
                    self.nodes.insert(x.clone(), e.clone());
                    return e;
                }
                let b = self.m.fns.borrow().get(f).cloned();
                let b = b.or_else(|| {
                    crate::driver::lower_std(self.p, *f, self.m)?;
                    self.m.fns.borrow().get(f).cloned()
                });
                (b, s)
            }
            Node::Closure(c, s) => (self.m.closures.borrow().get(c).cloned(), s),
        };
        let mut r = (Alloc::No, vec![]);
        match body {
            None => r.0 = Alloc::Unknown,
            Some(b) => {
                let (_, hot) = flow(&b);
                for (_, bl) in b.blocks.iter().enumerate().filter(|x| hot[x.0]) {
                    for st in &bl.stmts {
                        let e = self.stmt(&b, sub, &st.k);
                        r.0 = r.0.max(e.0);
                        r.1.extend(e.1);
                    }
                }
            }
        }
        let e = Rc::new(r);
        self.nodes.insert(x.clone(), e.clone());
        e
    }

    fn external(&self, f: FnId) -> Alloc {
        let i = &self.p.fns[f];
        let writes = i.params.iter().any(|x| matches!(&x.1, Ty::Ptr(t) if matches!(&**t, Ty::Adt(a, _) if self.p.is_lang(*a, "String"))));
        if writes || ["malloc", "calloc", "realloc", "y_thread_spawn", "y_lock_new", "y_task_push", "y_tls_open"].contains(&&*i.name) {
            Alloc::May
        } else if self.p.modules[i.module].is_std {
            Alloc::No
        } else {
            Alloc::Unknown
        }
    }

    /// Tek deyimin kendi ayırması ve çağırdığı gövdeler.
    fn stmt(&self, b: &Body, sub: &[Ty], k: &StmtK) -> (Alloc, Vec<Node>) {
        let p = self.p;
        match k {
            StmtK::Assign(_, Rvalue::ToDyn(..) | Rvalue::ToDynFn(..)) => (Alloc::May, vec![]),
            StmtK::Call { f, substs, .. } => self.call(*f, substs.iter().map(|t| t.subst(sub)).collect()),
            StmtK::CallValue { ty, .. } => match ty.subst(sub) {
                Ty::FnDef(f, s) => self.call(f, s),
                Ty::Closure(c, s) => (Alloc::No, vec![Node::Closure(c, s)]),
                _ => (Alloc::Unknown, vec![]),
            },
            StmtK::Drop(pl) => {
                let mut r = (Alloc::No, vec![]);
                self.drops(&place_ty(p, &b.locals, pl).subst(sub), &mut HashSet::new(), &mut r);
                r
            }
            StmtK::Poll { .. } | StmtK::Take { .. } => (Alloc::Unknown, vec![]),
            _ => (Alloc::No, vec![]),
        }
    }

    fn call(&self, f: FnId, s: Vec<Ty>) -> (Alloc, Vec<Node>) {
        let open = s.iter().any(|t| t.any(&mut |t| matches!(t, Ty::Param(..) | Ty::Infer(_) | Ty::Error)));
        if let (Container::Trait(t), Some(me)) = (self.p.fns[f].container.clone(), s.first()) {
            if open || matches!(me, Ty::Dyn(i, _) if *i == t) {
                return (Alloc::Unknown, vec![]);
            }
        }
        match self.p.resolve_fn(f, &s) {
            Some((f, s)) => (Alloc::No, vec![Node::Fn(f, s)]),
            None => (Alloc::Unknown, vec![]),
        }
    }

    /// Yok edilen değerin (içindekilerle) çalıştıracağı `Drop` uygulamaları.
    fn drops(&self, t: &Ty, seen: &mut HashSet<Ty>, r: &mut (Alloc, Vec<Node>)) {
        if !seen.insert(t.clone()) {
            return;
        }
        match t {
            Ty::Tuple(v) => v.iter().for_each(|t| self.drops(t, seen, r)),
            Ty::Array(t, _) => self.drops(t, seen, r),
            Ty::Closure(c, s) => self.p.closures[*c].captures.iter().for_each(|x| self.drops(&x.ty.subst(s), seen, r)),
            Ty::Adt(i, v) => {
                let a = &self.p.adts[*i];
                if let (Some(im), false) = (a.drop_impl, self.p.modules[a.module].is_std) {
                    r.1.extend(self.p.impls[im].methods.values().map(|f| Node::Fn(*f, v.clone())));
                }
                a.variants.iter().flat_map(|x| &x.fields).for_each(|f| self.drops(&f.ty.subst(v), seen, r));
                // Koleksiyonlar elemanlarını ham işaretçiyle tutar.
                if self.p.modules[a.module].is_std {
                    v.iter().for_each(|t| self.drops(t, seen, r));
                }
            }
            Ty::Dyn(..) | Ty::DynFn(..) | Ty::Param(..) => r.0 = r.0.max(Alloc::Unknown),
            _ => {}
        }
    }

    /// Belleği olan (yığın dışı) değer mi?
    fn heap(&self, t: &Ty) -> bool {
        match t {
            Ty::Dyn(..) | Ty::DynFn(..) => true,
            Ty::Tuple(v) => v.iter().any(|t| self.heap(t)),
            Ty::Array(t, _) => self.heap(t),
            Ty::Adt(i, v) => {
                ["String", "List", "Map", "Set", "Box", "Shared"].iter().any(|n| self.p.is_lang(*i, n))
                    || ["Option", "Result"].iter().any(|n| self.p.is_lang(*i, n)) && v.iter().any(|t| self.heap(t))
            }
            _ => false,
        }
    }

    fn body(&mut self, b: &Body, looped: &mut HashMap<Span, bool>, out: &mut Vec<Diag>) {
        let p = self.p;
        let (cyc, hot) = flow(b);
        if !cyc.contains(&true) {
            return;
        }
        let every = every_turn(b);
        let lang = |n: &str| p.lang.fns.get(n).copied();
        let clone = p.traits[p.lang.traits["Clone"]].methods[0];
        let copied: HashSet<Span> = p.copies.iter().map(|c| c.0).collect();
        let mut grown: HashSet<Local> = HashSet::new();
        for (bi, bl) in b.blocks.iter().enumerate().filter(|x| cyc[x.0] && hot[x.0]) {
            for st in &bl.stmts {
                let sp = st.span;
                *looped.entry(sp).or_default() |= every[bi];
                if copied.contains(&sp) {
                    continue;
                }
                let fresh = |t: &Ty, dest: Option<Local>, o: &mut Vec<Diag>| {
                    let u = dest.map_or(Fate::Kept, |d| fate(p, b, d));
                    if u == Fate::Printed {
                        return;
                    }
                    let d = if every[bi] {
                        Diag::warning("A0003", sp, format!("döngünün her turunda yeni '{}' için bellek ayrılıyor", p.show(t)))
                    } else {
                        note("A0003", sp, format!("döngüde, bazı turlarda yeni '{}' için bellek ayrılıyor", p.show(t)))
                    };
                    o.push(if u == Fate::Dropped { d.help("değer aynı turda yok ediliyor; döngüden önce bir kez oluşturup yeniden kullanmayı düşünün") } else { d });
                };
                match &st.k {
                    StmtK::Assign(pl, Rvalue::ToDyn(..) | Rvalue::ToDynFn(..)) => fresh(&place_ty(p, &b.locals, pl), None, out),
                    StmtK::Call { f, substs, dest, args } => {
                        if let (Container::Trait(t), Some(Ty::Dyn(i, _))) = (p.fns[*f].container.clone(), substs.first()) {
                            if t == *i {
                                out.push(self.virt(sp, &p.fns[*f].name));
                            }
                        }
                        let t = place_ty(p, &b.locals, dest);
                        if *f == clone {
                            // Shared kopyası yalnızca sayaç artırır.
                            if self.heap(&t) && !matches!(&t, Ty::Adt(i, _) if p.is_lang(*i, "Shared")) {
                                let d = if every[bi] {
                                    Diag::warning("A0002", sp, format!("döngünün her turunda '{}' `.clone()` ile kopyalanıyor", p.show(&t)))
                                } else {
                                    note("A0002", sp, format!("döngüde, bazı turlarda '{}' `.clone()` ile kopyalanıyor", p.show(&t)))
                                };
                                out.push(d.help("kopya döngüden önce bir kez alınabilir mi, ödünç (`&`) yeter mi bakın"));
                            }
                            continue;
                        }
                        if self.empty(*f, args) {
                            continue;
                        }
                        let local = dest.proj.is_empty().then_some(dest.local);
                        if Some(*f) == lang("str_new") {
                            fresh(&t, local, out);
                        } else if self.heap(&t) {
                            let (own, next) = self.call(*f, substs.clone());
                            if own == Alloc::May || next.into_iter().any(|x| self.alloc(x) == Alloc::May) {
                                fresh(&t, local, out);
                            }
                        } else if &*p.fns[*f].name == "push" {
                            if let Some(l) = self.unsized_list(b, &cyc, args.first()) {
                                if grown.insert(l) {
                                    let n = b.locals[l].name.clone().unwrap_or_else(|| "_".into());
                                    out.push(note("A0004", sp, format!("'{n}' döngüde büyüyor; büyüdükçe belleği yeniden ayrılır")).help("eleman sayısı önceden belliyse `List.with_capacity(n)` ile başlatın"));
                                }
                            }
                        }
                    }
                    StmtK::CallValue { ty: Ty::DynFn(..), .. } => out.push(self.virt(sp, "Fn")),
                    _ => {}
                }
            }
        }
    }

    /// `[]` ve `List.new()`: bellek ilk eklemede ayrılır.
    fn empty(&self, f: FnId, args: &[Operand]) -> bool {
        let i = &self.p.fns[f];
        self.p.modules[i.module].is_std && (&*i.name == "new" && args.is_empty() || i.name.ends_with("with_capacity") && matches!(args, [Operand::Int(0, _)]))
    }

    fn virt(&self, sp: Span, n: &str) -> Diag {
        let h = if n == "Fn" { "parametre ise `[F: Fn(..)]` yazmak çağrıyı doğrudan yapar" } else { "tek bir tip kullanılıyorsa `dyn` yerine generic (`[T: Trait]`) yazın" };
        note("A0005", sp, format!("döngüde sanal çağrı: '{n}' çalışırken seçiliyor, satır içine alınamaz")).help(h)
    }

    /// `l.push(..)`: `l` bu gövdede, döngünün dışında ve kapasitesiz oluşturulmuş bir liste mi?
    fn unsized_list(&self, b: &Body, cyc: &[bool], recv: Option<&Operand>) -> Option<Local> {
        let (Operand::Move(r) | Operand::Copy(r)) = recv? else { return None };
        let all = || b.blocks.iter().enumerate().flat_map(|(i, b)| b.stmts.iter().map(move |s| (i, &s.k)));
        let l = all().find_map(|(_, k)| match k {
            StmtK::Assign(d, Rvalue::Ref(true, q)) if d == r && q.proj.is_empty() => Some(q.local),
            _ => None,
        })?;
        if !matches!(&b.locals[l].ty, Ty::Adt(i, _) if self.p.is_lang(*i, "List")) || l <= b.nargs || b.locals[l].name.is_none() {
            return None;
        }
        // Tek atama: `List.new()` ya da `[]`.
        let mut src = l;
        loop {
            let v: Vec<_> = all()
                .filter(|(_, k)| match k {
                    StmtK::Assign(d, _) | StmtK::Call { dest: d, .. } | StmtK::CallValue { dest: d, .. } => d.proj.is_empty() && d.local == src,
                    _ => false,
                })
                .collect();
            let [(bi, k)] = v[..] else { return None };
            if cyc[bi] {
                return None;
            }
            match k {
                StmtK::Assign(_, Rvalue::Use(Operand::Move(q))) if q.proj.is_empty() => src = q.local,
                StmtK::Call { f, args, .. } => return self.empty(*f, args).then_some(l),
                _ => return None,
            }
        }
    }
}

#[derive(PartialEq, Eq)]
enum Fate {
    /// Saklanıyor ya da başka bir fonksiyona veriliyor.
    Kept,
    /// Hiçbir yere taşınmadan yok ediliyor.
    Dropped,
    /// Yalnızca yazdırılıyor; yazdırma zaten çok daha pahalıdır.
    Printed,
}

/// Yerel değişkendeki yeni değerin sonu. Değişkenden değişkene taşımalar izlenir.
fn fate(p: &Program, b: &Body, l: Local) -> Fate {
    let printers: Vec<FnId> = ["print", "eprint"].iter().filter_map(|n| p.lang.fns.get(n).copied()).collect();
    let (mut same, mut refs) = (HashSet::from([l]), HashSet::new());
    let mut printed = false;
    loop {
        let k = (same.len(), refs.len());
        for s in b.blocks.iter().flat_map(|b| &b.stmts) {
            let gives = |o: &Operand| matches!(o, Operand::Move(q) if same.contains(&q.local));
            match &s.k {
                StmtK::Assign(d, Rvalue::Use(o)) if gives(o) => {
                    if !d.proj.is_empty() || d.local == 0 {
                        return Fate::Kept;
                    }
                    same.insert(d.local);
                }
                StmtK::Assign(d, Rvalue::Ref(_, q)) if same.contains(&q.local) || refs.contains(&q.local) => drop(refs.insert(d.local)),
                StmtK::Assign(d, Rvalue::Use(Operand::Copy(q) | Operand::Move(q))) if refs.contains(&q.local) => drop(refs.insert(d.local)),
                StmtK::Assign(_, Rvalue::Agg(_, v)) if v.iter().any(gives) => return Fate::Kept,
                StmtK::Assign(_, Rvalue::ToDyn(o, _) | Rvalue::ToDynFn(o, _) | Rvalue::Repeat(o, _)) if gives(o) => return Fate::Kept,
                StmtK::Call { args, .. } | StmtK::CallValue { args, .. } if args.iter().any(gives) => return Fate::Kept,
                StmtK::Call { f, args, .. } if printers.contains(f) => {
                    printed |= args.iter().any(|o| matches!(o, Operand::Copy(q) | Operand::Move(q) if refs.contains(&q.local)));
                }
                _ => {}
            }
        }
        if k == (same.len(), refs.len()) {
            return if printed { Fate::Printed } else { Fate::Dropped };
        }
    }
}

/// Kararlı JSON biçimi: alan adları ve düzeyler İngilizce, iletiler seçili dildedir.
pub fn json(p: &Program, r: &Report) -> String {
    let at = |sp: Span| {
        let (l, c) = p.sm.line_col(sp.file, sp.lo);
        let (l2, c2) = p.sm.line_col(sp.file, sp.hi);
        vec![("file", s(p.sm.files[sp.file as usize].path.clone())), ("line", n(l)), ("column", n(c)), ("end_line", n(l2)), ("end_column", n(c2))]
    };
    let fs = r.findings.iter().map(|d| {
        let level = match d.level {
            Level::Error => "error",
            Level::Warning => "warning",
            Level::Note => "note",
        };
        let mut v = vec![("code", s(d.code)), ("level", s(level)), ("message", s(tr(&d.msg)))];
        v.push(("help", d.help.as_ref().map_or(J::Null, |h| s(tr(h)))));
        v.extend(at(d.span));
        obj(v)
    });
    let fns = r.fns.iter().map(|f| {
        let a = match f.alloc {
            None => "generic",
            Some(Alloc::No) => "no",
            Some(Alloc::Unknown) => "unknown",
            Some(Alloc::May) => "may",
        };
        let mut v = vec![("name", s(f.name.clone())), ("allocates", s(a))];
        v.extend(at(f.span));
        obj(v)
    });
    let mut o = String::new();
    obj(vec![("version", n(1)), ("findings", J::Arr(fs.collect())), ("functions", J::Arr(fns.collect()))]).write(&mut o);
    o
}
