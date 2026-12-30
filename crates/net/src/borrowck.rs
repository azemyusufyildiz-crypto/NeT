//! Sahiplik ve ödünç denetimi (MIR üzerinde, akışa duyarlı).
//!
//! 1. Taşıma analizi: taşınmış değerin kullanımı, ödünçten taşıma; gereksiz Drop'lar ayıklanır.
//! 2. Bölge (yaşam süresi) çıkarımı: her referans konumuna bir bölge değişkeni verilir,
//!    alt tip kısıtları ve canlılık ile çözülür (NLL yaklaşımı).
//! 3. Çakışma denetimi: canlı ödünçlerle çelişen okuma/yazma/taşımalar raporlanır.
use crate::ast::SelfKind;
use crate::diag::{Diag, Span};
use crate::mir::*;
use crate::types::*;
use std::collections::{HashMap, HashSet, VecDeque};

type Rg = usize;

#[derive(Clone, Debug)]
enum RTy {
    Ref(Rg, bool, Box<RTy>),
    Adt(AdtId, Option<Rg>, Vec<RTy>),
    Tuple(Vec<RTy>),
    Array(Box<RTy>, u64),
    Ptr(Box<RTy>),
    /// yakalananlar, parametreler, dönüş
    Closure(ClosureId, Vec<Ty>, Vec<RTy>, Vec<RTy>, Box<RTy>),
    FnDef(FnId, Vec<RTy>),
    Leaf(Ty),
}

/// Kapanış gövdesinin, kuran fonksiyondan istediği bölge ilişkileri (a ⊇ b).
pub type ClosureReqs = HashMap<ClosureId, Vec<(usize, usize, Span)>>;

#[derive(Clone)]
struct Bits(Vec<u64>);
impl Bits {
    fn new(n: usize) -> Bits {
        Bits(vec![0; n.div_ceil(64)])
    }
    fn set(&mut self, i: usize) {
        self.0[i / 64] |= 1 << (i % 64);
    }
    fn clear(&mut self, i: usize) {
        self.0[i / 64] &= !(1 << (i % 64));
    }
    fn has(&self, i: usize) -> bool {
        self.0[i / 64] >> (i % 64) & 1 == 1
    }
    fn or(&mut self, o: &Bits) -> bool {
        let mut ch = false;
        for (a, b) in self.0.iter_mut().zip(&o.0) {
            let n = *a | b;
            ch |= n != *a;
            *a = n;
        }
        ch
    }
    fn and(&mut self, o: &Bits) -> bool {
        let mut ch = false;
        for (a, b) in self.0.iter_mut().zip(&o.0) {
            let n = *a & b;
            ch |= n != *a;
            *a = n;
        }
        ch
    }
    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().filter(|x| *x.1 != 0).flat_map(|(i, w)| {
            let mut w = *w;
            std::iter::from_fn(move || {
                let b = w.trailing_zeros() as usize;
                w &= w.wrapping_sub(1);
                (b < 64).then_some(i * 64 + b)
            })
        })
    }
}

/// Denetler; paylaşımlı ödüncün çakıştığı yerlerde ödünç alınanın o anki halini saklayıp
/// yeniden denetler. Çözüm yine bu denetimden geçmek zorundadır.
pub fn check_or_snapshot(p: &Program, fid: FnId, env: &[(Ty, Bound)], body: &mut Body, reqs: &mut ClosureReqs) -> Vec<Diag> {
    let before = body.clone();
    let mut c = Conflicts::default();
    let first = check_body(p, fid, env, body, reqs, &mut c);
    if first.is_empty() || p.strict || c.at.is_empty() {
        return first;
    }
    let mut cur = before;
    for _ in 0..8 {
        if !crate::own::snapshot(p, env, &mut cur, &c.at) {
            break;
        }
        c = Conflicts::default();
        let mut b = cur.clone();
        let ds = check_body(p, fid, env, &mut b, reqs, &mut c);
        if ds.is_empty() {
            *body = b;
            return ds;
        }
        // Saklanan kopyanın kendisi de çakışıyorsa asıl hata daha açıklayıcıdır.
        let own: Vec<Span> = c.locals.iter().filter(|l| **l >= body.locals.len()).map(|l| cur.locals[*l].span).collect();
        if !own.is_empty() {
            // Yalnızca çözülemeyen ödünçlerin hataları kalsın.
            let about = |d: &Diag| own.iter().any(|s| d.span == *s || d.labels.iter().any(|l| l.0 == *s));
            check_body(p, fid, env, body, reqs, &mut Conflicts::default());
            let v: Vec<Diag> = first.iter().filter(|d| about(d)).cloned().collect();
            return if v.is_empty() { first } else { v };
        }
        if c.at.is_empty() {
            return ds;
        }
    }
    check_body(p, fid, env, body, reqs, &mut Conflicts::default());
    first
}

/// Çakışan paylaşımlı ödünçlerin alındığı deyimler ve hatalı ödünçlerin yerelleri.
#[derive(Default)]
pub struct Conflicts {
    at: std::collections::BTreeSet<(Bb, usize)>,
    locals: Vec<Local>,
}

pub fn check_body(p: &Program, fid: FnId, env: &[(Ty, Bound)], body: &mut Body, reqs: &mut ClosureReqs, conf: &mut Conflicts) -> Vec<Diag> {
    let reach = reachable(body);
    let mut ds = verify_init(body, &reach);
    ds.extend(verify_mut(p, env, body, &reach));
    ds.extend(moves(p, env, body, &reach, None));
    // Taşıma hataları varken bölge hataları gürültü olur.
    if ds.is_empty() {
        let mut c = Cx {
            p, env, body, fid, reach, nreg: 0, cons: vec![], universal: vec![], known: HashSet::new(), locals: vec![], ds: vec![],
            reqs, conf, bound_region: None, scope_call: false,
        };
        c.run();
        ds = c.ds;
    }
    ds
}

pub fn reachable(b: &Body) -> Vec<bool> {
    let mut r = vec![false; b.blocks.len()];
    let mut w = vec![0];
    while let Some(x) = w.pop() {
        if !std::mem::replace(&mut r[x], true) {
            w.extend(b.blocks[x].term.succ());
        }
    }
    r
}

pub fn operand_places(o: &Operand) -> Option<(&Place, bool)> {
    match o {
        Operand::Copy(p) => Some((p, false)),
        Operand::Move(p) => Some((p, true)),
        _ => None,
    }
}

fn rvalue_operands(r: &Rvalue) -> Vec<&Operand> {
    match r {
        Rvalue::Use(o) | Rvalue::Unary(_, o, _) | Rvalue::Cast(o, _) | Rvalue::Repeat(o, _) | Rvalue::ToDyn(o, _) | Rvalue::ToDynFn(o, _) => {
            vec![o]
        }
        Rvalue::Binary(_, a, b, _) => vec![a, b],
        Rvalue::Agg(_, v) => v.iter().collect(),
        Rvalue::Ref(..) | Rvalue::Discr(_) => vec![],
    }
}

pub fn stmt_operands(s: &StmtK) -> Vec<&Operand> {
    match s {
        StmtK::Assign(_, r) => rvalue_operands(r),
        StmtK::Call { args, .. } | StmtK::CallValue { args, .. } => args.iter().collect(),
        _ => vec![],
    }
}

fn stmt_dest(s: &StmtK) -> Option<&Place> {
    match s {
        StmtK::Assign(d, _) | StmtK::Call { dest: d, .. } | StmtK::CallValue { dest: d, .. } | StmtK::Poll { dest: d, .. }
        | StmtK::Take { dest: d, .. } => Some(d),
        _ => None,
    }
}

/// Yere paylaşımlı bir referansın arkasından mı ulaşılıyor? (ham işaretçi zinciri sıfırlar)
fn behind_shared(p: &Program, b: &Body, pl: &Place) -> bool {
    let mut t = b.locals[pl.local].ty.clone();
    let mut shared = false;
    for x in &pl.proj {
        if let Proj::Deref = x {
            match t {
                Ty::Ref(false, _) => shared = true,
                Ty::Ptr(_) => shared = false,
                _ => {}
            }
        }
        t = proj_ty(p, &t, x);
    }
    shared
}

/// `&` arkasındaki hiçbir yer yazılmamalı ya da `&mut` alınmamalı. Tip denetleyicisi bunu
/// daha açıklayıcı iletilerle yakalar; bu geçiş gözden kaçan yollar için güvenlik ağıdır.
fn verify_mut(p: &Program, env: &[(Ty, Bound)], b: &Body, reach: &[bool]) -> Vec<Diag> {
    let mut ds: Vec<Diag> = vec![];
    for s in b.blocks.iter().zip(reach).filter(|x| *x.1).flat_map(|x| &x.0.stmts) {
        let bad = |pl: &Place| behind_shared(p, b, pl);
        let hit = match &s.k {
            StmtK::Assign(_, Rvalue::Ref(true, pl)) => bad(pl),
            StmtK::CallValue { f, ty, once: false, .. } => (!p.is_copy(ty, env) || matches!(ty, Ty::Param(..))) && bad(f),
            _ => false,
        } || stmt_dest(&s.k).is_some_and(bad);
        if hit && !ds.iter().any(|d| d.span == s.span) {
            ds.push(Diag::error("E0207", s.span, "paylaşımlı referans (&) üzerinden değiştirilemez").help("`~` referans gerekiyor"));
        }
    }
    ds
}

/// Yerin, ilk alan-dışı izdüşüme kadarki yolu.
pub fn path(p: &Place) -> (Local, Vec<usize>) {
    let mut v = vec![];
    for x in &p.proj {
        match x {
            Proj::Field(i) => v.push(*i),
            _ => break,
        }
    }
    (p.local, v)
}
fn is_field_path(p: &Place) -> bool {
    p.proj.iter().all(|x| matches!(x, Proj::Field(_)))
}
pub fn field_prefix(a: &[usize], b: &[usize]) -> bool {
    prefix(a, b)
}
fn prefix(a: &[usize], b: &[usize]) -> bool {
    a.len() <= b.len() && a == &b[..a.len()]
}

fn describe(b: &Body, p: &Program, pl: &Place) -> Option<String> {
    let mut t = b.locals[pl.local].ty.clone();
    let mut s = String::new();
    let mut started = false;
    if let Some(n) = &b.locals[pl.local].name {
        if &**n != "<ortam>" {
            s = n.to_string();
            started = true;
        }
    }
    for x in &pl.proj {
        if let Proj::Field(i) = x {
            // `~[T]`in iç alanları kullanıcıya gösterilmez.
            if p.slice_of(&t).is_some() {
                break;
            }
            let n = match &t {
                Ty::Adt(a, _) => p.adts[*a].variants[0].fields[*i].name.to_string(),
                Ty::Closure(c, _) => {
                    s = p.closures[*c].captures[*i].name.to_string();
                    started = true;
                    t = proj_ty(p, &t, x);
                    continue;
                }
                _ => i.to_string(),
            };
            if started {
                s = format!("{s}.{n}");
            }
        }
        if let (Proj::Index(_), true) = (x, started) {
            s += "[..]";
        }
        t = proj_ty(p, &t, x);
    }
    started.then_some(s)
}

/// Derleyicinin kendi doğrulaması: üretilen MIR hiçbir yolda başlatılmamış bir yereli
/// okumamalı ya da yok etmemeli. Kullanıcı kodu bunu tetikleyemez; tetiklenirse derleyici hatasıdır.
fn verify_init(b: &Body, reach: &[bool]) -> Vec<Diag> {
    let n = b.locals.len();
    let mut start = Bits::new(n);
    (0..n).filter(|l| *l == 0 || *l > b.nargs).for_each(|l| start.set(l));
    let step = |s: &StmtK, un: &mut Bits| {
        if let StmtK::StorageDead(l) = s {
            un.set(*l);
        } else if let Some(d) = stmt_dest(s) {
            if d.proj.is_empty() {
                un.clear(d.local);
            }
        }
    };
    let mut inn: Vec<Bits> = (0..b.blocks.len()).map(|_| Bits::new(n)).collect();
    inn[0] = start;
    let mut work: VecDeque<Bb> = (0..b.blocks.len()).filter(|x| reach[*x]).collect();
    while let Some(x) = work.pop_front() {
        let mut un = inn[x].clone();
        b.blocks[x].stmts.iter().for_each(|s| step(&s.k, &mut un));
        for t in b.blocks[x].term.succ() {
            if inn[t].or(&un) && !work.contains(&t) {
                work.push_back(t);
            }
        }
    }
    for x in (0..b.blocks.len()).filter(|x| reach[*x]) {
        let mut un = inn[x].clone();
        for s in &b.blocks[x].stmts {
            let mut used: Vec<Local> = stmt_operands(&s.k).into_iter().filter_map(operand_places).map(|p| p.0.local).collect();
            match &s.k {
                StmtK::Drop(p) | StmtK::Assign(_, Rvalue::Ref(_, p) | Rvalue::Discr(p)) | StmtK::CallValue { f: p, .. } => used.push(p.local),
                _ => {}
            }
            if let Some(l) = used.into_iter().find(|l| un.has(*l)) {
                return vec![Diag::error("E9999", s.span, format!("derleyici iç hatası: başlatılmamış yerel (_{l}); lütfen bu programı bildirin"))];
            }
            step(&s.k, &mut un);
        }
    }
    vec![]
}

// ================================================================ taşımalar

struct Site {
    path: (Local, Vec<usize>),
    span: Span,
}

/// Sahibi sonradan yeniden kullanılan ya da hiç alınamayan taşımalar: (blok, deyim, yer).
pub fn hit_moves(p: &Program, env: &[(Ty, Bound)], body: &mut Body, reach: &[bool]) -> Vec<(Bb, usize, Place)> {
    let mut hits = vec![];
    moves(p, env, body, reach, Some(&mut hits));
    hits
}

fn moves(p: &Program, env: &[(Ty, Bound)], body: &mut Body, reach: &[bool], mut hits: Option<&mut Vec<(Bb, usize, Place)>>) -> Vec<Diag> {
    let mut ds = vec![];
    let mut sites: Vec<Site> = vec![];
    // (blok, deyim) -> o noktadaki taşımalar
    let mut at: HashMap<(Bb, usize), Vec<usize>> = HashMap::new();
    for (bi, b) in body.blocks.iter().enumerate() {
        for (si, s) in b.stmts.iter().enumerate() {
            let mut mv: Vec<&Place> =
                stmt_operands(&s.k).into_iter().filter_map(operand_places).filter(|x| x.1).map(|x| x.0).collect();
            if let StmtK::CallValue { f, ty, once: true, .. } = &s.k {
                if !p.is_copy(ty, env) {
                    mv.push(f);
                }
            }
            for pl in mv {
                if let (true, Some(d)) = (reach[bi], illegal_move(p, body, pl, s.span, hits.is_some())) {
                    match &mut hits {
                        Some(h) => h.push((bi, si, pl.clone())),
                        None => ds.push(d),
                    }
                }
                if is_field_path(pl) {
                    at.entry((bi, si)).or_default().push(sites.len());
                    sites.push(Site { path: path(pl), span: s.span });
                }
            }
            for pl in crate::own::repeated(&s.k) {
                match &mut hits {
                    Some(h) if reach[bi] => h.push((bi, si, pl)),
                    None if reach[bi] && is_field_path(&pl) => {
                        let n = describe(body, p, &pl).unwrap_or_else(|| "geçici değer".into());
                        ds.push(Diag::error("E0401", s.span, format!("'{n}' aynı ifadede iki kez taşınıyor")).help("`.clone()` kullanın ya da ödünç alın"));
                    }
                    _ => {}
                }
            }
            if let StmtK::Consumed(pl) | StmtK::Take { fut: pl, .. } = &s.k {
                if is_field_path(pl) && !matches!(s.k, StmtK::Take { .. }) {
                    at.entry((bi, si)).or_default().push(sites.len());
                    sites.push(Site { path: path(pl), span: s.span });
                }
            }
        }
    }
    if sites.is_empty() || !ds.is_empty() {
        ds.dedup_by(|a, b| a.span == b.span);
        return ds;
    }
    let mut paths: Vec<(Local, Vec<usize>)> = vec![];
    for s in &sites {
        if !paths.contains(&s.path) {
            paths.push(s.path.clone());
        }
    }
    let site_path: Vec<usize> = sites.iter().map(|s| paths.iter().position(|y| *y == s.path).unwrap()).collect();
    // Yerelin taşıma noktaları ve yolları.
    let mut of: HashMap<Local, (Vec<usize>, Vec<usize>)> = HashMap::new();
    sites.iter().enumerate().for_each(|(i, s)| of.entry(s.path.0).or_default().0.push(i));
    paths.iter().enumerate().for_each(|(i, q)| of.entry(q.0).or_default().1.push(i));
    let nb = body.blocks.len();
    let transfer = |s: &StmtK, key: (Bb, usize), may: &mut Bits, must: &mut Bits| {
        for i in at.get(&key).into_iter().flatten() {
            may.set(*i);
            must.set(site_path[*i]);
        }
        let kill = match s {
            StmtK::StorageDead(l) => Some((*l, vec![])),
            s => stmt_dest(s).filter(|d| is_field_path(d)).map(path),
        };
        if let Some(((l, f), (s, q))) = kill.and_then(|k| of.get(&k.0).map(|o| (k, o))) {
            debug_assert!(s.iter().all(|i| sites[*i].path.0 == l));
            s.iter().filter(|i| prefix(&f, &sites[**i].path.1)).for_each(|i| may.clear(*i));
            q.iter().filter(|i| prefix(&f, &paths[**i].1)).for_each(|i| must.clear(*i));
        }
    };
    let mut full = Bits::new(paths.len());
    (0..paths.len()).for_each(|i| full.set(i));
    let mut inn: Vec<(Bits, Bits)> = (0..nb).map(|_| (Bits::new(sites.len()), full.clone())).collect();
    inn[0].1 = Bits::new(paths.len());
    let mut work: VecDeque<Bb> = (0..nb).filter(|b| reach[*b]).collect();
    while let Some(b) = work.pop_front() {
        let (mut may, mut must) = inn[b].clone();
        for (si, s) in body.blocks[b].stmts.iter().enumerate() {
            transfer(&s.k, (b, si), &mut may, &mut must);
        }
        for t in body.blocks[b].term.succ() {
            let c = inn[t].0.or(&may) | inn[t].1.and(&must);
            if c && !work.contains(&t) {
                work.push_back(t);
            }
        }
    }
    let mut seen: HashSet<(Local, Span)> = HashSet::new();
    let mut nops = vec![];
    for b in 0..nb {
        if !reach[b] {
            continue;
        }
        let (mut may, mut must) = inn[b].clone();
        for (si, s) in body.blocks[b].stmts.iter().enumerate() {
            let mut check = |pl: &Place, is_write: bool| {
                let (l, f) = path(pl);
                for i in may.iter() {
                    let st = &sites[i];
                    if st.path.0 != l {
                        continue;
                    }
                    let moved_whole = prefix(&st.path.1, &f);
                    let partial = !is_write && prefix(&f, &st.path.1);
                    if !(moved_whole && !(is_write && st.path.1.len() == f.len()) || partial) {
                        continue;
                    }
                    if let Some(h) = &mut hits {
                        let k = at.iter().find(|x| x.1.contains(&i)).unwrap().0;
                        let pl = Place { local: l, proj: st.path.1.iter().map(|i| Proj::Field(*i)).collect() };
                        let hit = (k.0, k.1, pl);
                        if !h.contains(&hit) {
                            h.push(hit);
                        }
                        continue;
                    }
                    if !seen.insert((l, s.span)) {
                        return;
                    }
                    let n = describe(body, p, &Place { local: l, proj: st.path.1.iter().map(|i| Proj::Field(*i)).collect() });
                    let n = n.unwrap_or_else(|| "geçici değer".into());
                    let t = place_ty(p, &body.locals, &Place { local: l, proj: st.path.1.iter().map(|i| Proj::Field(*i)).collect() });
                    let mut d = Diag::error("E0401", s.span, format!("taşınmış değer kullanılıyor: '{n}'"));
                    d = if st.span == s.span {
                        d.help("değer döngünün önceki turunda taşındı ve kopyalanamıyor; `&` ile ödünç alın")
                    } else {
                        d.label(st.span, "sahiplik burada taşındı")
                            .help(format!("'{}' kopyalanamayan bir kaynak; parametreyi `&` ile ödünç alın ya da `Shared` ile paylaşın", p.show(&t)))
                    };
                    ds.push(d);
                    return;
                }
            };
            for (pl, _) in stmt_operands(&s.k).into_iter().filter_map(operand_places) {
                check(pl, false);
            }
            match &s.k {
                StmtK::Assign(_, Rvalue::Ref(_, pl) | Rvalue::Discr(pl)) => check(pl, false),
                StmtK::CallValue { f, .. } => check(f, false),
                StmtK::Poll { fut, .. } | StmtK::Take { fut, .. } => check(fut, false),
                _ => {}
            }
            if let Some(d) = stmt_dest(&s.k) {
                if !d.proj.is_empty() {
                    check(d, is_field_path(d));
                }
            }
            if let StmtK::Drop(pl) = &s.k {
                let (l, f) = path(pl);
                if is_field_path(pl) && must.iter().any(|i| paths[i].0 == l && prefix(&paths[i].1, &f)) {
                    nops.push((b, si));
                }
            }
            transfer(&s.k, (b, si), &mut may, &mut must);
        }
        if let Term::If(Operand::Copy(_), ..) = &body.blocks[b].term {}
    }
    if hits.is_some() {
        return ds;
    }
    for (b, s) in nops {
        body.blocks[b].stmts[s].k = StmtK::Nop;
    }
    ds
}

fn illegal_move(p: &Program, body: &Body, pl: &Place, s: Span, closures: bool) -> Option<Diag> {
    let mut t = body.locals[pl.local].ty.clone();
    for (i, x) in pl.proj.iter().enumerate() {
        match (x, &t) {
            (Proj::Deref, _) => {
                if body.closure.is_some() && pl.local == 1 && i == 0 && !closures {
                    // Yakalama analizi bunu zaten raporladı (E0226).
                    t = proj_ty(p, &t, x);
                    continue;
                }
                let pt = place_ty(p, &body.locals, pl);
                let n = describe(body, p, pl).map(|n| format!("'{n}' ")).unwrap_or_default();
                return Some(
                    Diag::error("E0402", s, format!("ödünç alınmış {n}değerin sahipliği alınamaz (tip: {})", p.show(&pt)))
                        .help("bu tip kopyalanamaz: `&` ile ödünç alın ya da `mem.replace`/`Option.take` kullanın"),
                );
            }
            (Proj::Index(_), _) => {
                return Some(Diag::error("E0402", s, "dizi elemanı taşınamaz").help("ödünç alın ya da `.clone()` kullanın"));
            }
            (Proj::Field(_), Ty::Adt(a, _)) if p.adts[*a].drop_impl.is_some() => {
                return Some(Diag::error("E0402", s, format!("'{}' Drop uyguladığı için alanı dışarı taşınamaz", p.adts[*a].name)));
            }
            _ => {}
        }
        t = proj_ty(p, &t, x);
    }
    None
}

// ================================================================ bölgeler

#[derive(Clone)]
struct Loan {
    region: Rg,
    mutable: bool,
    place: Place,
    point: usize,
    span: Span,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Access {
    Read,
    /// Taşıma ya da &mut ödünç.
    Deep,
    Drop,
    /// Atama / bellekten düşme: yalnızca yerin kendisi.
    Shallow,
    Dead,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum UKind {
    Param,
    Ret,
    /// Kapanış ortamının çağrı süresi.
    Env,
    /// Kapanış tipindeki n. bölge.
    Clo(usize),
    /// Fn sınırındaki "her yaşam süresi için" parametresi.
    Placeholder,
}

struct Universal {
    r: Rg,
    kind: UKind,
    span: Span,
}

struct Cx<'a> {
    p: &'a Program,
    env: &'a [(Ty, Bound)],
    body: &'a Body,
    fid: FnId,
    reach: Vec<bool>,
    nreg: usize,
    /// a ⊇ b
    cons: Vec<(Rg, Rg, Span)>,
    universal: Vec<Universal>,
    /// Bilinen (a ⊇ b) ilişkileri.
    known: HashSet<(Rg, Rg)>,
    locals: Vec<RTy>,
    ds: Vec<Diag>,
    reqs: &'a mut ClosureReqs,
    conf: &'a mut Conflicts,
    /// Ortamdaki trait sınırlarının (`I: Iterator[&T]`) adsız bölgesi.
    bound_region: Option<Rg>,
    /// `thread.scope(..)` çağrısının sınırları işleniyor.
    scope_call: bool,
}

fn regions(t: &RTy, sig: bool, f: &mut dyn FnMut(Rg)) {
    match t {
        RTy::Ref(r, _, t) => {
            f(*r);
            regions(t, sig, f);
        }
        RTy::Adt(_, h, v) => {
            if let Some(h) = h {
                f(*h);
            }
            v.iter().for_each(|t| regions(t, sig, f));
        }
        RTy::Tuple(v) | RTy::FnDef(_, v) => v.iter().for_each(|t| regions(t, sig, f)),
        RTy::Array(t, _) | RTy::Ptr(t) => regions(t, sig, f),
        RTy::Closure(_, _, c, ps, r) => {
            c.iter().for_each(|t| regions(t, sig, f));
            if sig {
                ps.iter().for_each(|t| regions(t, sig, f));
                regions(r, sig, f);
            }
        }
        RTy::Leaf(_) => {}
    }
}
fn region_list(t: &RTy) -> Vec<Rg> {
    let mut v = vec![];
    regions(t, true, &mut |r| v.push(r));
    v
}

fn erase(p: &Program, t: &RTy) -> Ty {
    let l = |v: &[RTy]| v.iter().map(|t| erase(p, t)).collect::<Vec<_>>();
    match t {
        RTy::Ref(_, m, t) => Ty::rf(*m, erase(p, t)),
        RTy::Adt(i, _, v) => Ty::Adt(*i, l(v)),
        RTy::Tuple(v) => Ty::Tuple(l(v)),
        RTy::Array(t, n) => Ty::Array(Box::new(erase(p, t)), *n),
        RTy::Ptr(t) => Ty::Ptr(Box::new(erase(p, t))),
        RTy::Closure(i, s, ..) => Ty::Closure(*i, s.clone()),
        RTy::FnDef(i, v) => Ty::FnDef(*i, l(v)),
        RTy::Leaf(t) => t.clone(),
    }
}

/// `from` cümlesi ya da varsayılan kural: dönüş hangi parametrelerden ödünç alıyor?
/// (parametre, yalnızca iç bölgeler mi)
pub fn return_sources(p: &Program, id: FnId) -> Vec<(usize, bool)> {
    let f = &p.fns[id];
    if let Some(v) = &f.from {
        return v
            .iter()
            .map(|s| match s {
                FromSrc::Param(i) => (*i, false),
                FromSrc::SelfInner => (0, true),
            })
            .collect();
    }
    if matches!(f.self_kind, Some(SelfKind::Ref | SelfKind::Mut)) {
        return vec![(0, false)];
    }
    (0..f.params.len()).map(|i| (i, false)).collect()
}

/// Tüm tip parametreleri için ortak (eş yönlü) davranış geçerli mi?
fn covariant(p: &Program, id: AdtId, seen: &mut Vec<AdtId>) -> bool {
    if seen.contains(&id) {
        return true;
    }
    seen.push(id);
    let a = &p.adts[id];
    let is_std = p.modules[a.module].is_std;
    if is_std && ["Mutex", "Channel", "Sender", "Receiver", "Scope"].contains(&&*a.name) {
        return false;
    }
    fn go(p: &Program, t: &Ty, is_std: bool, seen: &mut Vec<AdtId>) -> bool {
        let has = |t: &Ty| t.any(&mut |t| matches!(t, Ty::Param(..) | Ty::Ref(..)) || matches!(t, Ty::Adt(i, _) if p.adts[*i].hidden));
        match t {
            Ty::Ref(true, t) => !has(t),
            Ty::Ref(false, t) | Ty::Array(t, _) => go(p, t, is_std, seen),
            Ty::Ptr(t) => is_std || !has(t),
            Ty::Tuple(v) => v.iter().all(|t| go(p, t, is_std, seen)),
            Ty::Adt(i, v) => covariant(p, *i, seen) && v.iter().all(|t| go(p, t, is_std, seen)),
            Ty::Dyn(_, v) => !v.iter().any(has),
            Ty::DynFn(v, r) => !v.iter().any(has) && !has(r),
            _ => true,
        }
    }
    a.variants.iter().flat_map(|v| &v.fields).all(|f| go(p, &f.ty, is_std, seen))
}

impl Cx<'_> {
    fn fresh(&mut self) -> Rg {
        self.nreg += 1;
        self.nreg - 1
    }
    fn uni(&mut self, kind: UKind, span: Span) -> Rg {
        let r = self.fresh();
        self.universal.push(Universal { r, kind, span });
        r
    }
    fn sub(&mut self, a: Rg, b: Rg, s: Span) {
        if a != b {
            self.cons.push((a, b, s));
        }
    }

    /// Şablon tipi, parametreler yerine `s`, yazılı referanslar için `lit` ile kurar.
    fn inst(&mut self, t: &Ty, s: Option<&[RTy]>, lit: &mut dyn FnMut(&mut Self) -> Rg) -> RTy {
        match t {
            Ty::Ref(m, x) => {
                let r = lit(self);
                RTy::Ref(r, *m, Box::new(self.inst(x, s, lit)))
            }
            Ty::Adt(i, v) => {
                let h = if self.p.adts[*i].hidden { Some(lit(self)) } else { None };
                RTy::Adt(*i, h, v.iter().map(|t| self.inst(t, s, lit)).collect())
            }
            Ty::Tuple(v) => RTy::Tuple(v.iter().map(|t| self.inst(t, s, lit)).collect()),
            Ty::Array(t, n) => RTy::Array(Box::new(self.inst(t, s, lit)), *n),
            Ty::Ptr(t) => RTy::Ptr(Box::new(self.inst(t, s, lit))),
            Ty::Closure(i, sub) => {
                let p = self.p;
                let c = &p.closures[*i];
                let caps = c.captures.iter().map(|c| self.inst(&c.ty.subst(sub), None, lit)).collect();
                let ps = c.params.iter().map(|t| self.inst(&t.subst(sub), None, lit)).collect();
                let r = self.inst(&c.ret.subst(sub), None, lit);
                RTy::Closure(*i, sub.clone(), caps, ps, Box::new(r))
            }
            Ty::FnDef(i, v) => RTy::FnDef(*i, v.iter().map(|t| self.inst(t, s, lit)).collect()),
            Ty::Param(i, _) => match s {
                Some(s) => s.get(*i).cloned().unwrap_or(RTy::Leaf(t.clone())),
                None => RTy::Leaf(t.clone()),
            },
            t => RTy::Leaf(t.clone()),
        }
    }
    fn fresh_ty(&mut self, t: &Ty) -> RTy {
        self.inst(t, None, &mut |c| c.fresh())
    }

    /// `a` değeri `b` tipindeki yere akıyor.
    fn flow(&mut self, a: &RTy, b: &RTy, s: Span) {
        match (a, b) {
            (RTy::Ref(r, m, t), RTy::Ref(q, n, u)) => {
                self.sub(*r, *q, s);
                if *m && *n { self.eq(t, u, s) } else { self.flow(t, u, s) }
            }
            (RTy::Adt(i, h, v), RTy::Adt(_, k, w)) => {
                let co = covariant(self.p, *i, &mut vec![]);
                if let (Some(h), Some(k)) = (h, k) {
                    self.sub(*h, *k, s);
                    if !co {
                        self.sub(*k, *h, s);
                    }
                }
                for (x, y) in v.iter().zip(w) {
                    if co { self.flow(x, y, s) } else { self.eq(x, y, s) }
                }
            }
            (RTy::Tuple(v), RTy::Tuple(w)) => v.iter().zip(w).for_each(|(x, y)| self.flow(x, y, s)),
            (RTy::Array(x, _), RTy::Array(y, _)) => self.flow(x, y, s),
            _ => self.eq(a, b, s),
        }
    }
    fn eq(&mut self, a: &RTy, b: &RTy, s: Span) {
        for (x, y) in region_list(a).into_iter().zip(region_list(b)) {
            self.sub(x, y, s);
            self.sub(y, x, s);
        }
    }

    fn proj(&mut self, t: &RTy, x: &Proj) -> RTy {
        let p = self.p;
        match (x, t) {
            (Proj::Deref, RTy::Ref(_, _, t) | RTy::Ptr(t)) => (**t).clone(),
            (Proj::Index(_), RTy::Array(t, _)) => (**t).clone(),
            (Proj::Field(i), RTy::Tuple(v)) => v[*i].clone(),
            (Proj::Field(i), RTy::Closure(_, _, c, ..)) => c[*i].clone(),
            (Proj::Field(i), RTy::Adt(a, h, v)) => {
                let h = *h;
                self.inst(&p.adts[*a].variants[0].fields[*i].ty, Some(v), &mut |c| h.unwrap_or_else(|| c.fresh()))
            }
            (Proj::Variant(k, i), RTy::Adt(a, h, v)) => {
                let h = *h;
                self.inst(&p.adts[*a].variants[*k].fields[*i].ty, Some(v), &mut |c| h.unwrap_or_else(|| c.fresh()))
            }
            _ => RTy::Leaf(Ty::Error),
        }
    }
    fn place(&mut self, pl: &Place) -> RTy {
        let mut t = self.locals[pl.local].clone();
        for x in &pl.proj {
            t = self.proj(&t, x);
        }
        t
    }
    fn operand(&mut self, o: &Operand) -> RTy {
        match o {
            Operand::Copy(p) | Operand::Move(p) => self.place(p),
            Operand::Zst(t) => self.fresh_ty(&t.clone()),
            _ => RTy::Leaf(Ty::Error),
        }
    }

    /// Fonksiyon imzasını örnekler; dönüş bölgesi kaynaklara bağlanır.
    fn sig(&mut self, id: FnId, s: &[RTy], sp: Span) -> (Vec<RTy>, RTy) {
        let p = self.p;
        let f = &p.fns[id];
        let params: Vec<RTy> = f.params.iter().map(|(_, t)| self.inst(t, Some(s), &mut |c| c.fresh())).collect();
        let rr = self.fresh();
        for (i, inner) in return_sources(p, id) {
            // Yalnızca imzada yazılı (tip parametresinden gelmeyen) bölgeler.
            for r in self.literal_regions(&f.params[i].1, &params[i], inner) {
                self.sub(r, rr, sp);
            }
        }
        let ret = self.inst(&f.ret, Some(s), &mut |_| rr);
        if p.is_scope_spawn(id) {
            self.scoped_spawn(&params[0], &s[f.nparent..], sp);
        }
        (params, ret)
    }
    /// `s.spawn(f)`: iş parçacığı kapsamın sonuna dek sürebilir; `f`in taşıdığı her referans
    /// `Scope`un gizli bölgesini kapsamalıdır. Kapsam gövdesi o bölgeyi evrensel görür.
    fn scoped_spawn(&mut self, me: &RTy, s: &[RTy], sp: Span) {
        let RTy::Ref(_, _, x) = me else { return };
        let RTy::Adt(_, Some(h), _) = **x else { return };
        for t in s {
            for r in region_list(t) {
                self.sub(r, h, sp);
            }
        }
        // Tip parametresinin içindeki referansların ömrü burada bilinemez. Std'nin kendi kapsamları
        // her zaman çağrının içinde açılıp kapanır.
        fn open(c: &Cx, t: &RTy) -> bool {
            match t {
                RTy::Ref(_, _, t) | RTy::Array(t, _) | RTy::Ptr(t) => open(c, t),
                RTy::Adt(_, _, v) | RTy::Tuple(v) => v.iter().any(|t| open(c, t)),
                RTy::Closure(_, _, v, ..) => v.iter().any(|t| open(c, t)),
                RTy::FnDef(..) => false,
                RTy::Leaf(t @ Ty::Param(..)) => !c.env.iter().any(|(x, b)| x == t && matches!(b, Bound::Send | Bound::Owned)),
                RTy::Leaf(_) => false,
            }
        }
        if !self.p.modules[self.p.fns[self.fid].module].is_std && s.iter().any(|t| open(self, t)) {
            self.ds.push(
                Diag::error("E0405", sp, "tip parametresinin taşıyabileceği referanslar kapsamdan kısa yaşayabilir")
                    .help("parametreye `Send` sınırı ekleyin"),
            );
        }
    }
    /// Şablonda yazılı konumlara denk gelen bölgeler.
    fn literal_regions(&self, t: &Ty, r: &RTy, skip_outer: bool) -> Vec<Rg> {
        let mut out = vec![];
        fn go(t: &Ty, r: &RTy, out: &mut Vec<Rg>) {
            match (t, r) {
                (Ty::Ref(_, t), RTy::Ref(r, _, u)) => {
                    out.push(*r);
                    go(t, u, out);
                }
                (Ty::Adt(_, v), RTy::Adt(_, h, w)) => {
                    out.extend(h);
                    v.iter().zip(w).for_each(|(t, r)| go(t, r, out));
                }
                (Ty::Tuple(v), RTy::Tuple(w)) => v.iter().zip(w).for_each(|(t, r)| go(t, r, out)),
                (Ty::Array(t, _), RTy::Array(r, _)) | (Ty::Ptr(t), RTy::Ptr(r)) => go(t, r, out),
                _ => {}
            }
        }
        match (t, r, skip_outer) {
            (Ty::Ref(_, t), RTy::Ref(_, _, r), true) => go(t, r, &mut out),
            _ => go(t, r, &mut out),
        }
        // `Self` tipinin kendisi trait'te parametredir; onun tüm bölgeleri sayılır.
        if let (Ty::Param(..) | Ty::Ref(..), true) = (t, out.is_empty() && skip_outer) {
            if let RTy::Ref(_, _, x) = r {
                out = region_list(x);
            }
        }
        out
    }

    /// Çağrılabilir bir tipin (parametreler, dönüş) imzası.
    fn callable(&mut self, t: &RTy, sp: Span) -> Option<(Vec<RTy>, RTy)> {
        let raw = |c: &mut Self, ps: &[Ty], r: &Ty| {
            let mut lits = vec![];
            let v: Vec<RTy> = ps
                .iter()
                .map(|t| {
                    c.inst(t, None, &mut |c| {
                        let r = c.fresh();
                        lits.push(r);
                        r
                    })
                })
                .collect();
            let rr = c.fresh();
            lits.iter().for_each(|l| c.sub(*l, rr, sp));
            let r = c.inst(r, None, &mut |_| rr);
            (v, r)
        };
        match t {
            RTy::Closure(_, _, _, ps, r) => Some((ps.clone(), (**r).clone())),
            RTy::FnDef(i, s) => {
                // Fonksiyon değer olarak geçse de kendi sınırlarının bölge sonuçları geçerlidir.
                let p = self.p;
                self.bounds(&p.fns[*i].generics.bounds, s, sp, 1);
                Some(self.sig(*i, s, sp))
            }
            RTy::Leaf(Ty::DynFn(ps, r)) => Some(raw(self, ps, r)),
            RTy::Leaf(t @ Ty::Param(..)) => {
                let (ps, r) = self.env.iter().find_map(|(x, b)| match b {
                    Bound::Fn { params, ret, .. } if x == t => Some((params, ret)),
                    _ => None,
                })?;
                Some(raw(self, ps, r))
            }
            _ => None,
        }
    }

    /// Generic sınırların bölge düzeyindeki sonuçlarını uygular.
    fn bounds(&mut self, bs: &[(Ty, Bound)], s: &[RTy], sp: Span, depth: usize) {
        if depth > 12 {
            return;
        }
        let p = self.p;
        for (t, b) in bs {
            let st = self.inst(t, Some(s), &mut |c| c.fresh());
            match b {
                Bound::Fn { params, ret, .. } => {
                    let Some((cp, cr)) = self.callable(&st, sp) else { continue };
                    let any_ref = params.iter().any(has_lit(p)) || has_lit(p)(ret);
                    let (pin, pout) = if any_ref {
                        let a = self.uni(UKind::Placeholder, sp);
                        let b = self.uni(UKind::Placeholder, sp);
                        self.known.insert((a, b));
                        (a, b)
                    } else {
                        (0, 0)
                    };
                    for (t, c) in params.iter().zip(&cp) {
                        let mut x = self.inst(t, Some(s), &mut |_| pin);
                        // Kapsam bölgesi yer tutucu değildir: yakalanan değerler çağrı boyunca
                        // zaten ödünçte kalır, çağıran için ek koşul yoktur.
                        if let (true, RTy::Ref(_, _, a)) = (self.scope_call && depth == 0, &mut x) {
                            if let RTy::Adt(i, h, _) = &mut **a {
                                if p.is_scope(*i) {
                                    *h = Some(self.fresh());
                                }
                            }
                        }
                        self.flow(&x, c, sp);
                    }
                    let r = self.inst(ret, Some(s), &mut |_| pout);
                    self.flow(&cr, &r, sp);
                }
                Bound::Trait(tr, args) => {
                    let args: Vec<RTy> = args.iter().map(|t| self.inst(t, Some(s), &mut |c| c.fresh())).collect();
                    let et = erase(p, &st);
                    let ea: Vec<Ty> = args.iter().map(|a| erase(p, a)).collect();
                    let k = p.sel(*tr);
                    if let Ty::Param(..) = et {
                        let hit = self.env.iter().find_map(|(x, b)| match b {
                            Bound::Trait(i, a) if i == tr && *x == et && a[..k] == ea[..k] => Some(a),
                            _ => None,
                        });
                        if let Some(a) = hit {
                            let br = match self.bound_region {
                                Some(r) => r,
                                None => {
                                    let r = self.uni(UKind::Param, self.body.span);
                                    self.bound_region = Some(r);
                                    r
                                }
                            };
                            for (x, y) in a.iter().zip(&args) {
                                let x = self.inst(x, None, &mut |_| br);
                                self.eq(&x, y, sp);
                            }
                        }
                        continue;
                    }
                    let Some((im, isub)) = p.select_impl(*tr, &et, &ea) else { continue };
                    let im = &p.impls[im];
                    let mut m: Vec<Option<RTy>> = vec![None; isub.len()];
                    let h = self.fresh();
                    let mut lits = vec![];
                    rmatch(&im.self_ty, &st, &mut m, &mut lits);
                    for l in lits {
                        self.sub(l, h, sp);
                        self.sub(h, l, sp);
                    }
                    let is: Vec<RTy> = m.into_iter().zip(&isub).map(|(m, t)| m.unwrap_or_else(|| self.fresh_ty(t))).collect();
                    for (x, y) in im.trait_ref.as_ref().unwrap().1.iter().zip(&args) {
                        let x = self.inst(x, Some(&is), &mut |_| h);
                        self.eq(&x, y, sp);
                    }
                    self.bounds(&im.generics.bounds, &is, sp, depth + 1);
                }
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------ evrensel bölgeler

    /// Gövdenin imza tiplerini kurar: (parametreler, dönüş).
    fn signature(&mut self) -> (Vec<RTy>, RTy) {
        let p = self.p;
        let sp = self.body.span;
        if let Some(cid) = self.body.closure {
            let gs = p.fns[self.fid].generics.identity();
            let mut k = 0;
            let ct = self.inst(&Ty::Closure(cid, gs), None, &mut |c| {
                k += 1;
                c.uni(UKind::Clo(k - 1), sp)
            });
            let RTy::Closure(_, _, _, ps, r) = &ct else { unreachable!() };
            let (ps, r) = (ps.clone(), (**r).clone());
            let env = if p.closures[cid].once {
                ct
            } else {
                let e = self.uni(UKind::Env, sp);
                RTy::Ref(e, true, Box::new(ct))
            };
            let mut v = vec![env];
            v.extend(ps);
            return (v, r);
        }
        let f = &p.fns[self.fid];
        // Trait uygulamasında geçerli sözleşme trait'in imzasıdır.
        let mut fid = self.fid;
        let mut subst: Option<Vec<RTy>> = None;
        if let Container::Impl(i) = f.container {
            let im = &p.impls[i];
            if let Some((tr, targs)) = &im.trait_ref {
                if let Some(m) = p.traits[*tr].methods.iter().find(|m| p.fns[**m].name == f.name) {
                    fid = *m;
                    let h = self.uni(UKind::Param, sp);
                    let mut s = vec![self.inst(&im.self_ty, None, &mut |_| h)];
                    s.extend(targs.iter().map(|t| self.inst(t, None, &mut |_| h)).collect::<Vec<_>>());
                    for g in &f.generics.identity()[f.nparent..] {
                        s.push(RTy::Leaf(g.clone()));
                    }
                    subst = Some(s);
                }
            }
        }
        let t = &p.fns[fid];
        let s = subst.as_deref();
        let params: Vec<RTy> = t.params.iter().map(|(_, t)| self.inst(t, s, &mut |c| c.uni(UKind::Param, sp))).collect();
        let rr = self.uni(UKind::Ret, sp);
        for (i, inner) in return_sources(p, fid) {
            for r in self.literal_regions(&t.params[i].1, &params[i], inner) {
                self.known.insert((r, rr));
            }
        }
        // &'a X<'b> yazılabiliyorsa 'b, 'a'yı kapsar.
        fn implied(t: &RTy, outer: Option<Rg>, k: &mut HashSet<(Rg, Rg)>) {
            match t {
                RTy::Ref(r, _, t) => {
                    if let Some(o) = outer {
                        k.insert((*r, o));
                    }
                    implied(t, Some(*r), k);
                }
                RTy::Adt(_, h, v) => {
                    if let (Some(h), Some(o)) = (h, outer) {
                        k.insert((*h, o));
                    }
                    v.iter().for_each(|t| implied(t, h.or(outer), k));
                }
                RTy::Tuple(v) => v.iter().for_each(|t| implied(t, outer, k)),
                RTy::Array(t, _) | RTy::Ptr(t) => implied(t, outer, k),
                _ => {}
            }
        }
        for t in &params {
            implied(t, None, &mut self.known);
        }
        let ret = self.inst(&t.body_ret, s, &mut |_| rr);
        let has_ret_lit = has_lit(p)(&t.body_ret);
        if has_ret_lit && !self.known.iter().any(|k| k.1 == rr) && p.fns[self.fid].ext.is_none() {
            self.ds.push(
                Diag::error("E0405", sp, "fonksiyon referans döndürüyor ama ödünç alınabilecek bir referans parametresi yok")
                    .help("sahipli bir değer döndürün (ör. `&String` yerine `String`)"),
            );
        }
        (params, ret)
    }

    // ------------------------------------------------------------ ana akış

    fn run(&mut self) {
        let body = self.body;
        self.locals = body.locals.iter().map(|l| self.fresh_ty(&l.ty)).collect();
        let (params, ret) = self.signature();
        let sp = body.span;
        for (i, t) in params.iter().enumerate() {
            let l = self.locals[i + 1].clone();
            self.flow(t, &l, sp);
        }
        let r0 = self.locals[0].clone();
        self.flow(&r0, &ret, sp);
        if !self.ds.is_empty() {
            return;
        }

        // Noktalar: her blok için deyimler + sonlandırıcı.
        let mut start = vec![0; body.blocks.len() + 1];
        for (i, b) in body.blocks.iter().enumerate() {
            start[i + 1] = start[i] + b.stmts.len() + 1;
        }
        let npoints = start[body.blocks.len()];
        let mut loans: Vec<Loan> = vec![];
        for (bi, b) in body.blocks.iter().enumerate() {
            if self.reach[bi] {
                for (si, s) in b.stmts.iter().enumerate() {
                    self.stmt(s, start[bi] + si, &mut loans);
                }
            }
        }

        // Bölge değerleri: nokta kümesi + evrensel uçlar.
        let n = npoints + self.universal.len();
        let mut val: Vec<Bits> = (0..self.nreg).map(|_| Bits::new(n)).collect();
        for (i, u) in self.universal.iter().enumerate() {
            if u.kind != UKind::Placeholder {
                (0..npoints).for_each(|x| val[u.r].set(x));
            }
            val[u.r].set(npoints + i);
        }
        let live = self.liveness(&start);
        for (l, t) in self.locals.iter().enumerate() {
            let mut rs = vec![];
            regions(t, false, &mut |r| rs.push(r));
            if !rs.is_empty() {
                let v = live[l].resized(n);
                for r in rs {
                    val[r].or(&v);
                }
            }
        }
        let mut dep: Vec<Vec<Rg>> = vec![vec![]; self.nreg];
        for (a, b, _) in &self.cons {
            dep[*b].push(*a);
        }
        // Boş bölgeler kimseye bir şey katmaz.
        let mut queued: Vec<bool> = val.iter().map(|v| v.0.iter().any(|w| *w != 0)).collect();
        let mut work: VecDeque<Rg> = (0..self.nreg).filter(|r| queued[*r]).collect();
        while let Some(b) = work.pop_front() {
            queued[b] = false;
            let v = val[b].clone();
            for a in &dep[b] {
                if val[*a].or(&v) && !std::mem::replace(&mut queued[*a], true) {
                    work.push_back(*a);
                }
            }
        }
        self.check_universal(&val, npoints);
        self.check_loans(&loans, &val, &start, npoints);
    }

    fn stmt(&mut self, s: &Stmt, point: usize, loans: &mut Vec<Loan>) {
        let sp = s.span;
        let p = self.p;
        match &s.k {
            StmtK::Assign(d, r) => {
                let dt = self.place(d);
                match r {
                    Rvalue::Use(o) => {
                        let t = self.operand(o);
                        self.flow(&t, &dt, sp);
                    }
                    Rvalue::Ref(m, pl) => {
                        let r = self.fresh();
                        let t = self.place(pl);
                        self.flow(&RTy::Ref(r, *m, Box::new(t)), &dt, sp);
                        // Yeniden ödünç: geçilen referansların ömrü yeni ödüncü kapsamalı.
                        let mut track = true;
                        let mut t = self.locals[pl.local].clone();
                        let mut outer = vec![];
                        for x in &pl.proj {
                            if let Proj::Deref = x {
                                match &t {
                                    RTy::Ref(q, mm, _) => {
                                        if !*mm {
                                            outer.clear();
                                            track = false;
                                        }
                                        outer.push(*q);
                                    }
                                    _ => {
                                        outer.clear();
                                        track = false;
                                    }
                                }
                            }
                            t = self.proj(&t, x);
                        }
                        for q in outer {
                            self.sub(q, r, sp);
                        }
                        if track {
                            loans.push(Loan { region: r, mutable: *m, place: pl.clone(), point, span: sp });
                        }
                    }
                    Rvalue::Agg(k, ops) => {
                        let fts: Vec<RTy> = match (k, &dt) {
                            (Agg::Tuple, RTy::Tuple(v)) => v.clone(),
                            (Agg::Closure(_), RTy::Closure(_, _, c, ..)) => c.clone(),
                            (Agg::Adt(v), RTy::Adt(a, ..)) => {
                                let en = p.adts[*a].is_enum;
                                (0..ops.len()).map(|i| self.proj(&dt, &if en { Proj::Variant(*v, i) } else { Proj::Field(i) })).collect()
                            }
                            _ => vec![],
                        };
                        for (o, f) in ops.iter().zip(&fts) {
                            let t = self.operand(o);
                            self.flow(&t, f, sp);
                        }
                        if let Agg::Closure(id) = k {
                            let rs = region_list(&dt);
                            for (a, b, bs) in self.reqs.get(id).cloned().unwrap_or_default() {
                                self.sub(rs[a], rs[b], bs);
                            }
                        }
                    }
                    Rvalue::Repeat(o, _) => {
                        let t = self.operand(o);
                        if let RTy::Array(e, _) = &dt {
                            self.flow(&t, e, sp);
                        }
                    }
                    _ => {}
                }
            }
            StmtK::Call { f, substs, args, dest } => {
                let s: Vec<RTy> = substs.iter().map(|t| self.fresh_ty(t)).collect();
                let (ps, r) = self.sig(*f, &s, sp);
                for (a, t) in args.iter().zip(&ps) {
                    let x = self.operand(a);
                    self.flow(&x, t, sp);
                }
                let d = self.place(dest);
                self.flow(&r, &d, sp);
                self.scope_call = p.is_scope_fn(*f);
                self.bounds(&p.fns[*f].generics.bounds, &s, sp, 0);
                self.scope_call = false;
            }
            StmtK::CallValue { f, args, dest, .. } => {
                let ft = self.place(f);
                if let Some((ps, r)) = self.callable(&ft, sp) {
                    for (a, t) in args.iter().zip(&ps) {
                        let x = self.operand(a);
                        self.flow(&x, t, sp);
                    }
                    let d = self.place(dest);
                    self.flow(&r, &d, sp);
                }
            }
            _ => {}
        }
    }

    /// Her yerelin canlı olduğu noktalar.
    fn liveness(&self, start: &[usize]) -> Vec<Bits> {
        let b = self.body;
        let nl = b.locals.len();
        let np = start[b.blocks.len()];
        let interesting: Vec<bool> = self.locals.iter().map(|t| !region_list(t).is_empty()).collect();
        let step = |s: &StmtK, live: &mut Bits| {
            if let StmtK::StorageDead(l) = s {
                live.clear(*l);
                return;
            }
            if let Some(d) = stmt_dest(s) {
                if d.proj.is_empty() {
                    live.clear(d.local);
                } else if d.proj.contains(&Proj::Deref) {
                    live.set(d.local);
                }
            }
            for l in stmt_uses(self.p, self.env, b, s) {
                live.set(l);
            }
        };
        let mut out: Vec<Bits> = (0..b.blocks.len()).map(|_| Bits::new(nl)).collect();
        let mut entry = out.clone();
        // Bloğun etkisi bir kez hesaplanır: giriş = gen | (çıkış & keep).
        let mut full = Bits::new(nl);
        (0..nl).for_each(|l| full.set(l));
        let effect = |bi: Bb, mut l: Bits| {
            term_uses(&b.blocks[bi].term, &mut l);
            b.blocks[bi].stmts.iter().rev().for_each(|s| step(&s.k, &mut l));
            l
        };
        let effects: Vec<Option<(Bits, Bits)>> =
            (0..b.blocks.len()).map(|x| self.reach[x].then(|| (effect(x, Bits::new(nl)), effect(x, full.clone())))).collect();
        let mut ch = true;
        while ch {
            ch = false;
            for bi in (0..b.blocks.len()).rev() {
                let Some((gen, keep)) = &effects[bi] else { continue };
                for t in b.blocks[bi].term.succ() {
                    out[bi].or(&entry[t]);
                }
                let mut l = out[bi].clone();
                l.and(keep);
                l.or(gen);
                ch |= entry[bi].or(&l);
            }
        }
        let mut res: Vec<Bits> = (0..nl).map(|_| Bits::new(np)).collect();
        for bi in 0..b.blocks.len() {
            if !self.reach[bi] {
                continue;
            }
            let mut l = out[bi].clone();
            let n = b.blocks[bi].stmts.len();
            term_uses(&b.blocks[bi].term, &mut l);
            for x in l.iter() {
                res[x].set(start[bi] + n);
            }
            for si in (0..n).rev() {
                step(&b.blocks[bi].stmts[si].k, &mut l);
                for x in l.iter() {
                    if interesting[x] {
                        res[x].set(start[bi] + si);
                    }
                }
            }
        }
        res
    }

    fn known_outlives(&self, a: Rg, b: Rg) -> bool {
        let mut seen = HashSet::new();
        let mut w = vec![a];
        while let Some(x) = w.pop() {
            if x == b {
                return true;
            }
            if seen.insert(x) {
                w.extend(self.known.iter().filter(|k| k.0 == x).map(|k| k.1));
            }
        }
        false
    }

    /// a ⊇ b zorunluluğunu doğuran kısıtın konumu (en kısa zincir).
    fn blame(&self, a: Rg, b: Rg) -> Span {
        let mut prev: HashMap<Rg, (Rg, Span)> = HashMap::new();
        let mut q = VecDeque::from([a]);
        while let Some(x) = q.pop_front() {
            if x == b {
                break;
            }
            for (s, t, sp) in &self.cons {
                if *s == x && *t != a && !prev.contains_key(t) {
                    prev.insert(*t, (x, *sp));
                    q.push_back(*t);
                }
            }
        }
        // Zincirde gövde imzası dışında kalan son konumu seç.
        let mut cur = b;
        let mut best = self.body.span;
        while let Some((x, s)) = prev.get(&cur) {
            if *s != self.body.span {
                best = *s;
                break;
            }
            cur = *x;
            if cur == a {
                break;
            }
        }
        best
    }

    fn check_universal(&mut self, val: &[Bits], np: usize) {
        let mut reqs = vec![];
        let mut done: HashSet<Span> = HashSet::new();
        for u in &self.universal {
            let v = &val[u.r];
            if u.kind == UKind::Placeholder && (0..np).any(|i| v.has(i)) && done.insert(u.span) {
                self.ds.push(
                    Diag::error("E0406", u.span, "kapanış parametresindeki referans kapanışın dışına kaçıyor")
                        .help("referans yalnızca çağrı süresince geçerlidir; saklamak için `.clone()` kullanın"),
                );
                continue;
            }
            for (i, w) in self.universal.iter().enumerate() {
                if !v.has(np + i) || self.known_outlives(u.r, w.r) {
                    continue;
                }
                let sp = self.blame(u.r, w.r);
                match (u.kind, w.kind) {
                    (UKind::Clo(a), UKind::Clo(b)) => {
                        reqs.push((a, b, sp));
                        continue;
                    }
                    (UKind::Placeholder, _) | (_, UKind::Placeholder) => {
                        if done.insert(u.span) {
                            self.ds.push(
                                Diag::error("E0406", if w.kind == UKind::Placeholder { w.span } else { u.span }, "kapanışın referansı izin verilenden uzun yaşamalı")
                                    .help("kapanıştan referans yerine sahipli değer döndürün (`.clone()`)"),
                            );
                        }
                    }
                    (UKind::Env, _) | (_, UKind::Env) => {
                        if done.insert(sp) {
                            self.ds.push(Diag::error("E0406", sp, "yakalanan değişkenin değiştirilebilir referansı kapanışın dışına çıkamaz"));
                        }
                    }
                    (_, UKind::Ret) => {
                        if done.insert(sp) {
                            self.ds.push(
                                Diag::error("E0405", sp, "döndürülen referans, imzada kaynak olarak gösterilmeyen bir değerden ödünç alınmış")
                                    .help("dönüş tipinden sonra kaynağı belirtin: `-> &T from parametre`"),
                            );
                        }
                    }
                    _ => {
                        if done.insert(sp) {
                            self.ds.push(
                                Diag::error("E0405", sp, "bu referans, saklandığı yerden daha kısa yaşayabilir")
                                    .help("iki parametrenin yaşam süreleri ilişkisizdir; sahipli değer kullanın ya da `.clone()` edin"),
                            );
                        }
                    }
                }
            }
        }
        if let Some(c) = self.body.closure {
            self.reqs.insert(c, reqs);
        }
    }

    // ------------------------------------------------------------ çakışmalar

    fn check_loans(&mut self, loans: &[Loan], val: &[Bits], start: &[usize], np: usize) {
        if loans.is_empty() {
            return;
        }
        for l in loans {
            let esc = self.universal.iter().enumerate().any(|(i, u)| u.kind == UKind::Placeholder && val[l.region].has(np + i));
            if esc {
                self.ds.push(
                    Diag::error("E0404", l.span, "ödünç alınan değer yeterince uzun yaşamıyor").help("kapanıştan sahipli bir değer döndürün"),
                );
                return;
            }
        }
        let b = self.body;
        let n = b.blocks.len();
        let mut inn: Vec<Bits> = (0..n).map(|_| Bits::new(loans.len())).collect();
        let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut of: HashMap<Local, Vec<usize>> = HashMap::new();
        for (i, l) in loans.iter().enumerate() {
            at.entry(l.point).or_default().push(i);
            of.entry(l.place.local).or_default().push(i);
        }
        let retain = |cur: &mut Bits, pt: usize| {
            for k in 0..cur.0.len() {
                let mut w = cur.0[k];
                while w != 0 {
                    let i = k * 64 + w.trailing_zeros() as usize;
                    w &= w - 1;
                    if !val[loans[i].region].has(pt) {
                        cur.clear(i);
                    }
                }
            }
        };
        let after = |cur: &mut Bits, s: &StmtK, pt: usize| {
            let dead = match s {
                StmtK::StorageDead(l) => Some(*l),
                s => stmt_dest(s).filter(|d| d.proj.is_empty()).map(|d| d.local),
            };
            if let Some(d) = dead {
                of.get(&d).into_iter().flatten().for_each(|i| cur.clear(*i));
            }
            for i in at.get(&pt).into_iter().flatten() {
                cur.set(*i);
            }
        };
        let mut work: VecDeque<Bb> = (0..n).filter(|x| self.reach[*x]).collect();
        while let Some(x) = work.pop_front() {
            let mut cur = inn[x].clone();
            for (si, s) in b.blocks[x].stmts.iter().enumerate() {
                retain(&mut cur, start[x] + si);
                after(&mut cur, &s.k, start[x] + si);
            }
            retain(&mut cur, start[x] + b.blocks[x].stmts.len());
            for t in b.blocks[x].term.succ() {
                let mut c = cur.clone();
                retain(&mut c, start[t]);
                if inn[t].or(&c) && !work.contains(&t) {
                    work.push_back(t);
                }
            }
        }
        let mut seen: HashSet<(usize, Span)> = HashSet::new();
        for x in 0..n {
            if !self.reach[x] {
                continue;
            }
            let mut cur = inn[x].clone();
            for (si, s) in b.blocks[x].stmts.iter().enumerate() {
                let pt = start[x] + si;
                retain(&mut cur, pt);
                for (pl, mut a) in accesses(self.p, self.env, s) {
                    // Kapsam sonundaki yok etme, atamadan önceki yok etmeden ayrı raporlanır.
                    let next = b.blocks[x].stmts.get(si + 1).map(|n| &n.k);
                    if a == Access::Drop && matches!(next, Some(StmtK::StorageDead(l)) if *l == pl.local) {
                        a = Access::Dead;
                    }
                    let mut hit = None;
                    for i in cur.iter() {
                        let l = &loans[i];
                        if (a == Access::Read && !l.mutable) || !conflicts(self.p, b, &l.place, &pl, a) {
                            continue;
                        }
                        hit = Some(i);
                        break;
                    }
                    if hit.is_some() {
                        for i in cur.iter() {
                            let l = &loans[i];
                            if !l.mutable && a != Access::Read && conflicts(self.p, b, &l.place, &pl, a) {
                                let bi = start.partition_point(|x| *x <= l.point) - 1;
                                self.conf.at.insert((bi, l.point - start[bi]));
                            }
                        }
                    }
                    if let Some(i) = hit {
                        self.conf.locals.push(loans[i].place.local);
                        if seen.insert((i, s.span)) {
                            let d = self.conflict(&loans[i], &pl, a, s.span, (x, si), start);
                            self.ds.push(d);
                        }
                    }
                }
                after(&mut cur, &s.k, pt);
            }
        }
    }

    fn conflict(&self, l: &Loan, pl: &Place, a: Access, s: Span, at: (Bb, usize), start: &[usize]) -> Diag {
        let n = describe(self.body, self.p, &l.place).or_else(|| describe(self.body, self.p, pl));
        let q = n.as_ref().map(|n| format!("'{n}'")).unwrap_or("geçici değer".into());
        let kind = if l.mutable { "değiştirilebilir (~)" } else { "paylaşımlı (&)" };
        let later = self.later_use(l, at, start);
        let mut d = match a {
            Access::Dead | Access::Drop if n.is_none() || matches!(a, Access::Dead) || later.is_none() => {
                let d = Diag::error("E0404", l.span, format!("{q} yeterince uzun yaşamıyor"))
                    .label(s, if n.is_some() { "değer burada yok ediliyor, ama ödünç hâlâ kullanılıyor" } else { "geçici değer burada yok ediliyor" });
                if n.is_none() {
                    d.help("değeri önce bir değişkene bağlayın: `x := ...`")
                } else if later.is_none() {
                    d.help("yerel değere referans döndürülemez; değerin kendisini döndürün")
                } else {
                    d
                }
            }
            Access::Read => Diag::error("E0403", s, format!("{q} kullanılamaz: {kind} olarak ödünç alınmış")).label(l.span, "ödünç burada başlıyor"),
            Access::Shallow | Access::Drop => {
                Diag::error("E0403", s, format!("{q} değiştirilemez: hâlâ ödünç alınmış durumda")).label(l.span, "ödünç burada başlıyor")
            }
            _ => {
                let is_borrow = matches!(
                    self.body.blocks[at.0].stmts[at.1].k,
                    StmtK::Assign(_, Rvalue::Ref(..)) | StmtK::CallValue { once: false, .. }
                );
                let m = if is_borrow {
                    format!("{q} ~ ile ödünç alınamaz: zaten {kind} olarak ödünç alınmış")
                } else {
                    format!("{q} taşınamaz: hâlâ ödünç alınmış durumda")
                };
                Diag::error("E0403", s, m).label(l.span, "ilk ödünç burada")
            }
        };
        if let Some(u) = later {
            if u != s && u != l.span {
                d = d.label(u, "ödünç daha sonra burada kullanılıyor");
            }
        }
        d
    }

    /// Ödüncü canlı tutan sonraki kullanımın konumu.
    fn later_use(&self, l: &Loan, at: (Bb, usize), _start: &[usize]) -> Option<Span> {
        let mut set = HashSet::from([l.region]);
        let mut w = vec![l.region];
        while let Some(x) = w.pop() {
            for (a, b, _) in &self.cons {
                if *a == x && set.insert(*b) {
                    w.push(*b);
                }
            }
        }
        let holds: HashSet<Local> = self
            .locals
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                let mut f = false;
                regions(t, false, &mut |r| f |= set.contains(&r));
                f && *i != 0
            })
            .map(|x| x.0)
            .collect();
        let b = self.body;
        let mut q = VecDeque::from([(at.0, at.1 + 1)]);
        let mut seen = HashSet::new();
        while let Some((x, from)) = q.pop_front() {
            for s in &b.blocks[x].stmts[from.min(b.blocks[x].stmts.len())..] {
                if stmt_uses(self.p, self.env, b, &s.k).iter().any(|u| holds.contains(u)) {
                    return Some(s.span);
                }
            }
            for t in b.blocks[x].term.succ() {
                if seen.insert(t) {
                    q.push_back((t, 0));
                }
            }
        }
        None
    }
}

impl Bits {
    fn resized(&self, n: usize) -> Bits {
        let mut b = self.clone();
        b.0.resize(n.div_ceil(64), 0);
        b
    }
}

/// Şablonda yazılı referans (ya da gizli bölgeli tip) var mı?
fn has_lit(p: &Program) -> impl Fn(&Ty) -> bool + '_ {
    move |t| match t {
        Ty::DynFn(..) | Ty::Dyn(..) => false,
        t => p.has_refs(t, &|_| false),
    }
}

fn rmatch(t: &Ty, r: &RTy, m: &mut Vec<Option<RTy>>, lits: &mut Vec<Rg>) {
    match (t, r) {
        (Ty::Param(i, _), r) => {
            if m[*i].is_none() {
                m[*i] = Some(r.clone());
            }
        }
        (Ty::Ref(_, t), RTy::Ref(q, _, r)) => {
            lits.push(*q);
            rmatch(t, r, m, lits);
        }
        (Ty::Adt(_, v), RTy::Adt(_, h, w)) => {
            lits.extend(h);
            v.iter().zip(w).for_each(|(t, r)| rmatch(t, r, m, lits));
        }
        (Ty::Tuple(v), RTy::Tuple(w)) => v.iter().zip(w).for_each(|(t, r)| rmatch(t, r, m, lits)),
        (Ty::Array(t, _), RTy::Array(r, _)) | (Ty::Ptr(t), RTy::Ptr(r)) => rmatch(t, r, m, lits),
        _ => {}
    }
}

fn term_uses(t: &Term, live: &mut Bits) {
    match t {
        Term::If(Operand::Copy(p), ..) => live.set(p.local),
        Term::Return => live.set(0),
        _ => {}
    }
}

fn stmt_uses(p: &Program, env: &[(Ty, Bound)], b: &Body, s: &StmtK) -> Vec<Local> {
    let mut v: Vec<Local> = stmt_operands(s).into_iter().filter_map(operand_places).map(|x| x.0.local).collect();
    match s {
        StmtK::Assign(_, Rvalue::Ref(_, pl) | Rvalue::Discr(pl)) => v.push(pl.local),
        StmtK::CallValue { f, .. } => v.push(f.local),
        StmtK::Drop(pl) if p.needs_drop(&place_ty(p, &b.locals, pl), env) => v.push(pl.local),
        StmtK::Poll { fut, .. } | StmtK::Take { fut, .. } => v.push(fut.local),
        _ => {}
    }
    v
}

fn accesses(p: &Program, env: &[(Ty, Bound)], s: &Stmt) -> Vec<(Place, Access)> {
    let mut v: Vec<(Place, Access)> = stmt_operands(&s.k)
        .into_iter()
        .filter_map(operand_places)
        .map(|(p, m)| (p.clone(), if m { Access::Deep } else { Access::Read }))
        .collect();
    match &s.k {
        StmtK::Assign(_, Rvalue::Ref(m, pl)) => v.push((pl.clone(), if *m { Access::Deep } else { Access::Read })),
        StmtK::Assign(_, Rvalue::Discr(pl)) => v.push((pl.clone(), Access::Read)),
        StmtK::CallValue { f, ty, .. } if !matches!(ty, Ty::FnDef(..)) => {
            let stateless = p.is_copy(ty, env) && !matches!(ty, Ty::Param(..));
            v.push((f.clone(), if stateless { Access::Read } else { Access::Deep }));
        }
        StmtK::Drop(pl) => v.push((pl.clone(), Access::Drop)),
        StmtK::StorageDead(l) => v.push((Place::local(*l), Access::Dead)),
        StmtK::Poll { fut, .. } | StmtK::Take { fut, .. } => v.push((fut.clone(), Access::Deep)),
        _ => {}
    }
    if let Some(d) = stmt_dest(&s.k) {
        v.push((d.clone(), Access::Shallow));
    }
    v
}

fn conflicts(p: &Program, b: &Body, loan: &Place, acc: &Place, a: Access) -> bool {
    if loan.local != acc.local {
        return false;
    }
    for (x, y) in loan.proj.iter().zip(&acc.proj) {
        match (x, y) {
            (Proj::Index(_), Proj::Index(_)) => {}
            (x, y) if x == y => {}
            _ => return false,
        }
    }
    if loan.proj.len() > acc.proj.len() {
        // Erişilen yer, ödünç alınanın öneki.
        let rest = &loan.proj[acc.proj.len()..];
        if rest.contains(&Proj::Deref) && matches!(a, Access::Shallow | Access::Dead | Access::Drop) {
            // Referans değişkenin kendisi gidiyor; gösterdiği yer etkilenmez.
            let _ = (p, b);
            return false;
        }
    }
    true
}
