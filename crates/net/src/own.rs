//! Sahiplik geçişi: taşındıktan sonra yeniden kullanılan ya da ödünçten alınmak istenen
//! değerleri kullanıcının yerine çözer. Çağrılan fonksiyon değeri yalnızca okuyorsa değer
//! bedelsiz ödünç verilir; yoksa kopyalanır ve kopyanın yeri `Body::notes`a yazılır.
//! Kopyalanamayan değerlere (dosya, kilit, `~` referans...) dokunulmaz: hatayı `borrowck` verir.
use crate::borrowck::{field_prefix, hit_moves, operand_places, path, reachable, stmt_operands};
use crate::diag::Span;
use crate::mir::*;
use crate::types::*;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Ödünç veren çağrıların hedefi: aynı fonksiyonun, maskedeki parametreleri yok etmeyen eşi.
#[derive(Default)]
pub struct Lends {
    ids: HashMap<(FnId, u64), FnId>,
    origin: HashMap<FnId, (FnId, u64)>,
    list: Vec<FnId>,
    next: FnId,
}

impl Lends {
    pub fn new(p: &Program) -> Lends {
        Lends { next: p.fns.len(), ..Default::default() }
    }
    fn split(&self, f: FnId) -> (FnId, u64) {
        self.origin.get(&f).copied().unwrap_or((f, 0))
    }
    /// `f`, `i`. argümanını yalnızca okuyor mu?
    fn reads(&self, ro: &HashMap<FnId, u64>, f: FnId, i: usize) -> bool {
        i < 62 && ro.get(&self.split(f).0).is_some_and(|r| r >> i & 1 == 1)
    }
    fn get(&mut self, f: FnId, mask: u64) -> FnId {
        let (f, m) = self.split(f);
        let k = (f, m | mask);
        if let Some(i) = self.ids.get(&k) {
            return *i;
        }
        let i = self.next;
        self.next += 1;
        self.ids.insert(k, i);
        self.origin.insert(i, k);
        self.list.push(i);
        i
    }
    /// Yeni eşlerin imzalarını programa ekler.
    pub fn declare(&self, p: &mut Program) {
        while p.fns.len() < self.next {
            let f = p.fns[self.origin[&p.fns.len()].0].clone();
            p.fns.push(f);
        }
    }
    /// `t = move x; ..; f(.., move t)` yerine `f(.., x)` yazar; x ödünç verilir.
    fn forward(&mut self, b: &mut Body, bi: Bb, si: usize, ci: usize, ai: usize) {
        let StmtK::Assign(t, Rvalue::Use(Operand::Move(pl))) = std::mem::replace(&mut b.blocks[bi].stmts[si].k, StmtK::Nop) else { return };
        if let StmtK::Call { f, args, .. } = &mut b.blocks[bi].stmts[ci].k {
            args[ai] = Operand::Copy(pl);
            *f = self.get(*f, 1 << ai);
        }
        for s in b.blocks.iter_mut().flat_map(|b| &mut b.stmts) {
            if matches!(&s.k, StmtK::Drop(q) if q.local == t.local) {
                s.k = StmtK::Nop;
            }
        }
    }
    /// Eşlerin gövdelerini, denetlenmiş asıl gövdelerden üretir.
    pub fn build(&mut self, p: &mut Program, fns: &mut HashMap<FnId, Rc<Body>>, ro: &HashMap<FnId, u64>) {
        let clone = p.traits[p.lang.traits["Clone"]].methods[0];
        let mut k = 0;
        while k < self.list.len() {
            let id = self.list[k];
            let (f, mask) = self.origin[&id];
            let mut b = (*fns[&f]).clone();
            let env = p.fns[f].generics.bounds.clone();
            let own = owners(&b);
            let lent = |l: Local| own.get(l).is_some_and(|o| o.0 & mask != 0);
            let n = b.notes.len();
            for (bi, si) in points(&b) {
                if let StmtK::Assign(_, Rvalue::Use(Operand::Move(pl))) = &b.blocks[bi].stmts[si].k {
                    if let (true, Some((ci, ai))) = (lent(pl.local), forwarded(&b, bi, si)) {
                        if matches!(&b.blocks[bi].stmts[ci].k, StmtK::Call { f, .. } if self.reads(ro, *f, ai)) {
                            self.forward(&mut b, bi, si, ci, ai);
                        }
                    }
                }
            }
            for bi in 0..b.blocks.len() {
                let old = std::mem::take(&mut b.blocks[bi].stmts);
                let mut new = Vec::with_capacity(old.len());
                for mut s in old {
                    if matches!(&s.k, StmtK::Drop(pl) | StmtK::Consumed(pl) if lent(pl.local)) {
                        s.k = StmtK::Nop;
                    }
                    let callee = if let StmtK::Call { f, .. } = &s.k { Some(*f) } else { None };
                    let alias = matches!(&s.k, StmtK::Assign(d, Rvalue::Use(_)) if d.proj.is_empty() && lent(d.local));
                    let (sp, mut mask) = (s.span, 0);
                    for (i, o) in operands_mut(&mut s.k).into_iter().enumerate() {
                        let Operand::Move(pl) = &*o else { continue };
                        if !lent(pl.local) {
                            continue;
                        }
                        let pl = pl.clone();
                        let t = place_ty(p, &b.locals, &pl);
                        if callee.is_some_and(|f| self.reads(ro, f, i)) {
                            mask |= 1 << i;
                            *o = Operand::Copy(pl);
                        } else if alias || !p.needs_drop(&t, &env) {
                            *o = Operand::Copy(pl);
                        } else {
                            *o = cloned(&mut b.locals, &mut new, clone, pl, &t, sp);
                            b.notes.push((sp, p.show(&t)));
                        }
                    }
                    if let (StmtK::Call { f, .. }, true) = (&mut s.k, mask != 0) {
                        *f = self.get(*f, mask);
                    }
                    new.push(s);
                }
                b.blocks[bi].stmts = new;
            }
            p.copies.extend(b.notes.drain(n..));
            fns.insert(id, Rc::new(b));
            k += 1;
        }
        self.declare(p);
    }
}

fn points(b: &Body) -> Vec<(Bb, usize)> {
    (0..b.blocks.len()).flat_map(|x| (0..b.blocks[x].stmts.len()).map(move |i| (x, i))).collect()
}

/// `t = move x` deyimindeki geçici, aynı blokta yalnızca bir çağrıya mı veriliyor ve arada x
/// değişmeden kalıyor mu? Öyleyse (çağrı, argüman sırası).
fn forwarded(b: &Body, bi: Bb, si: usize) -> Option<(usize, usize)> {
    let v = &b.blocks[bi].stmts;
    let StmtK::Assign(t, Rvalue::Use(Operand::Move(x))) = &v[si].k else { return None };
    if !t.proj.is_empty() || b.locals[t.local].name.is_some() || x.proj.iter().any(|p| matches!(p, Proj::Index(_))) {
        return None;
    }
    let l = x.local;
    for (ci, s) in v.iter().enumerate().skip(si + 1) {
        let ops = stmt_operands(&s.k);
        let moved = ops.iter().any(|o| matches!(o, Operand::Move(q) if q.local == l));
        let hit = match &s.k {
            StmtK::Assign(d, r) => d.local == l || matches!(r, Rvalue::Ref(true, q) if q.local == l) || matches!(r, Rvalue::Ref(_, q) if q.local == t.local),
            StmtK::Call { dest, .. } => dest.local == l,
            StmtK::CallValue { f, dest, .. } => f.local == l || dest.local == l,
            StmtK::Drop(q) | StmtK::Consumed(q) => q.local == l || q.local == t.local,
            StmtK::StorageDead(q) => *q == l || *q == t.local,
            StmtK::Poll { fut, dest } | StmtK::Take { fut, dest } => fut.local == l || dest.local == l,
            StmtK::Bounds(..) | StmtK::Nop => false,
        };
        let used = ops.iter().position(|o| operand_places(o).is_some_and(|q| q.0.local == t.local));
        if moved || (hit && used.is_none()) {
            return None;
        }
        if let Some(i) = used {
            let whole = matches!(ops[i], Operand::Move(q) if q.proj.is_empty());
            return (whole && i < 62 && matches!(s.k, StmtK::Call { .. })).then_some((ci, i));
        }
    }
    None
}

/// `c = x.clone()` ekler, `move c` döndürür.
fn cloned(locals: &mut Vec<LocalDecl>, out: &mut Vec<Stmt>, clone: FnId, pl: Place, t: &Ty, sp: Span) -> Operand {
    locals.push(LocalDecl { ty: Ty::rf(false, t.clone()), name: None, span: sp });
    locals.push(LocalDecl { ty: t.clone(), name: None, span: sp });
    let (r, c) = (locals.len() - 2, locals.len() - 1);
    out.push(Stmt { k: StmtK::Assign(Place::local(r), Rvalue::Ref(false, pl)), span: sp });
    let args = vec![Operand::Copy(Place::local(r))];
    out.push(Stmt { k: StmtK::Call { f: clone, substs: vec![t.clone()], args, dest: Place::local(c) }, span: sp });
    Operand::Move(Place::local(c))
}

/// Her yerel için (parametre biti, bütünü mü): değeri yalnızca o parametreden ya da onun
/// parçalarından taşınarak gelen ve hiç değiştirilmeyen yereller parametrenin takma adıdır.
fn owners(b: &Body) -> Vec<(u64, bool)> {
    let mut own = vec![(0, false); b.locals.len()];
    for l in 1..=b.nargs.min(62) {
        own[l] = (1 << (l - 1), true);
    }
    let mut from: Vec<Vec<Place>> = vec![vec![]; b.locals.len()];
    let mut bad = vec![false; b.locals.len()];
    for s in b.blocks.iter().flat_map(|b| &b.stmts) {
        match &s.k {
            StmtK::Assign(d, r) => {
                match r {
                    Rvalue::Use(Operand::Move(pl)) if d.proj.is_empty() => from[d.local].push(pl.clone()),
                    _ => bad[d.local] = true,
                }
                if let Rvalue::Ref(true, pl) = r {
                    bad[pl.local] = true;
                }
            }
            StmtK::Call { dest, .. } => bad[dest.local] = true,
            StmtK::CallValue { f, dest, .. } => (bad[f.local], bad[dest.local]) = (true, true),
            StmtK::Poll { fut, dest } | StmtK::Take { fut, dest } => (bad[fut.local], bad[dest.local]) = (true, true),
            _ => {}
        }
    }
    loop {
        let mut changed = false;
        for l in b.nargs + 1..b.locals.len() {
            if own[l].0 != 0 || bad[l] || from[l].is_empty() {
                continue;
            }
            let bit = own[from[l][0].local].0;
            if bit != 0 && from[l].iter().all(|x| own[x.local].0 == bit) {
                own[l] = (bit, from[l].iter().any(|x| own[x.local].1 && x.proj.is_empty()));
                changed = true;
            }
        }
        if !changed {
            return own;
        }
    }
}

/// Dallardan gelip tek çağrıya verilen geçici: `f(if k: a else b)`. Bütün kaynaklar ödünç
/// arkasındaysa ve çağrılan yalnızca okuyorsa değer yerine referans taşınır.
fn lend_joined(b: &mut Body, bi: Bb, si: usize, ro: &HashMap<FnId, u64>, lends: &mut Lends) -> bool {
    let StmtK::Assign(t, _) = &b.blocks[bi].stmts[si].k else { return false };
    let t = t.local;
    if t <= b.nargs || b.locals[t].name.is_some() {
        return false;
    }
    let (mut defs, mut call) = (vec![], None);
    for (x, i) in points(b) {
        let k = &b.blocks[x].stmts[i].k;
        match k {
            StmtK::Assign(d, Rvalue::Use(Operand::Move(pl))) if d.local == t => {
                if !d.proj.is_empty() || !matches!(pl.proj.first(), Some(Proj::Deref)) {
                    return false;
                }
                defs.push((x, i, pl.clone()));
                continue;
            }
            StmtK::Drop(q) if q.local == t && q.proj.is_empty() => continue,
            StmtK::StorageDead(q) if *q == t => continue,
            StmtK::Call { f, args, dest, .. } if dest.local != t => {
                let used: Vec<usize> = (0..args.len()).filter(|i| operand_places(&args[*i]).is_some_and(|q| q.0.local == t)).collect();
                match used[..] {
                    [] => {}
                    [a] if call.is_none() && lends.reads(ro, *f, a) && matches!(&args[a], Operand::Move(q) if q.proj.is_empty()) => call = Some((x, i, a)),
                    _ => return false,
                }
                continue;
            }
            _ => {}
        }
        if touches(k, t) {
            return false;
        }
    }
    let Some((x, i, a)) = call else { return false };
    b.locals.push(LocalDecl { ty: Ty::rf(false, b.locals[t].ty.clone()), name: None, span: b.locals[t].span });
    let r = b.locals.len() - 1;
    for (x, i, pl) in defs {
        b.blocks[x].stmts[i].k = StmtK::Assign(Place::local(r), Rvalue::Ref(false, pl));
    }
    if let StmtK::Call { f, args, .. } = &mut b.blocks[x].stmts[i].k {
        args[a] = Operand::Copy(Place::local(r).with(Proj::Deref));
        *f = lends.get(*f, 1 << a);
    }
    for s in b.blocks.iter_mut().flat_map(|b| &mut b.stmts) {
        if matches!(&s.k, StmtK::Drop(q) if q.local == t) {
            s.k = StmtK::Nop;
        }
    }
    true
}

/// Deyim `t` yereline dokunuyor mu?
fn touches(k: &StmtK, t: Local) -> bool {
    stmt_operands(k).iter().any(|o| operand_places(o).is_some_and(|q| q.0.local == t))
        || match k {
            StmtK::Assign(d, r) => d.local == t || matches!(r, Rvalue::Ref(_, q) | Rvalue::Discr(q) if q.local == t),
            StmtK::Call { dest, .. } => dest.local == t,
            StmtK::CallValue { f, dest, .. } => f.local == t || dest.local == t,
            StmtK::Drop(q) | StmtK::Consumed(q) => q.local == t,
            StmtK::StorageDead(q) | StmtK::Bounds(q, _) => *q == t,
            StmtK::Poll { fut, dest } | StmtK::Take { fut, dest } => fut.local == t || dest.local == t,
            StmtK::Nop => false,
        }
}

/// Her fonksiyonun, yalnızca okuduğu (değiştirmediği, bütünüyle taşımadığı) parametreleri.
/// Parçası başka yere taşınıyorsa ödünç alan eşte yalnızca o parça kopyalanır.
pub fn read_only(p: &Program, bodies: &[(FnId, Body)]) -> HashMap<FnId, u64> {
    let mut ro: HashMap<FnId, u64> = HashMap::new();
    for (id, b) in bodies {
        let f = &p.fns[*id];
        if p.modules[f.module].is_std || f.is_async || b.is_async || matches!(f.container, Container::Trait(_)) {
            continue;
        }
        let m = (0..b.nargs.min(62)).filter(|i| !p.is_copy(&b.locals[i + 1].ty, &f.generics.bounds)).fold(0, |m, i| m | 1 << i);
        if m != 0 {
            ro.insert(*id, m);
        }
    }
    let owns: Vec<Vec<(u64, bool)>> = bodies.iter().map(|x| owners(&x.1)).collect();
    // En büyük sabit nokta: iyimser başlanır, çürütülen parametreler çıkarılır.
    loop {
        let mut changed = false;
        for ((id, b), own) in bodies.iter().zip(&owns) {
            let env = &p.fns[*id].generics.bounds;
            let Some(old) = ro.get(id).copied() else { continue };
            let mut m = old;
            let bit = |l: Local| if (1..=62).contains(&l) { 1u64 << (l - 1) } else { 0 };
            for (bi, si) in points(b) {
                let s = &b.blocks[bi].stmts[si];
                let takes = |f: &FnId, i: usize| i < 62 && ro.get(f).is_some_and(|r| r >> i & 1 == 1);
                let ops = stmt_operands(&s.k);
                for (i, o) in ops.iter().enumerate() {
                    if let Operand::Move(pl) = o {
                        let (o, all) = own[pl.local];
                        if o & m == 0 {
                            continue;
                        }
                        let ok = matches!(&s.k, StmtK::Call { f, .. } if takes(f, i))
                            || forwarded(b, bi, si).is_some_and(|(c, a)| matches!(&b.blocks[bi].stmts[c].k, StmtK::Call { f, .. } if takes(f, a)))
                            || matches!(&s.k, StmtK::Assign(d, Rvalue::Use(_)) if d.proj.is_empty() && own[d.local].0 == o)
                            || (!all || !pl.proj.is_empty()) && p.cloneable(&place_ty(p, &b.locals, pl), env, &[]);
                        if !ok {
                            m &= !o;
                        }
                    }
                }
                match &s.k {
                    StmtK::Assign(d, r) => {
                        m &= !bit(d.local);
                        if let Rvalue::Ref(true, pl) = r {
                            m &= !bit(pl.local);
                        }
                    }
                    StmtK::Call { dest, .. } => m &= !bit(dest.local),
                    StmtK::CallValue { f, dest, .. } => m &= !(bit(f.local) | bit(dest.local)),
                    StmtK::Poll { fut, dest } | StmtK::Take { fut, dest } => m &= !(bit(fut.local) | bit(dest.local)),
                    _ => {}
                }
            }
            if m != old {
                ro.insert(*id, m);
                changed = true;
            }
        }
        if !changed {
            return ro;
        }
    }
}

fn starts(a: &Place, b: &Place) -> bool {
    a.local == b.local && b.proj.len() >= a.proj.len() && a.proj[..] == b.proj[..a.proj.len()]
}
fn inside(a: Span, b: Span) -> bool {
    a.file == b.file && a.lo >= b.lo && a.hi <= b.hi
}

/// Gövdedeki sahiplik çakışmalarını ödünç ya da kopyayla çözer.
pub fn resolve(p: &Program, env: &[(Ty, Bound)], b: &mut Body, ro: &HashMap<FnId, u64>, lends: &mut Lends) {
    note_copied(p, b);
    let reach = reachable(b);
    let hits = hit_moves(p, env, b, &reach);
    if hits.is_empty() {
        return;
    }
    let ty = |b: &Body, pl: &Place| place_ty(p, &b.locals, pl);
    let mut conv: HashSet<(Bb, usize, Place)> = HashSet::new();
    let mut nops: HashSet<(Bb, usize)> = HashSet::new();
    let stmts = points(b);
    for (bi, si, pl) in hits {
        // Desenle parçalanan değer: bütün parçalar birlikte kopyalanır, asıl değer yerinde kalır.
        let at = b.blocks[bi].stmts[si].span;
        let group = stmts.iter().find_map(|(x, i)| {
            let s = &b.blocks[*x].stmts[*i];
            matches!(&s.k, StmtK::Consumed(q) if starts(q, &pl) && inside(at, s.span)).then(|| (s.k.clone(), s.span))
        });
        let Some((StmtK::Consumed(whole), sp)) = group else {
            if p.cloneable(&ty(b, &pl), env, &[]) {
                if let Some((ci, ai)) = forwarded(b, bi, si) {
                    let reads = matches!(&b.blocks[bi].stmts[ci].k, StmtK::Call { f, .. } if ro.get(&lends.split(*f).0).is_some_and(|r| r >> ai & 1 == 1));
                    if reads {
                        lends.forward(b, bi, si, ci, ai);
                        continue;
                    }
                }
                let direct = matches!(&b.blocks[bi].stmts[si].k, StmtK::Assign(_, Rvalue::Use(Operand::Move(q))) if *q == pl);
                if direct && lend_joined(b, bi, si, ro, lends) {
                    continue;
                }
                conv.insert((bi, si, pl));
            }
            continue;
        };
        let (mut parts, mut off, mut ok) = (vec![], vec![], true);
        for (x, i) in &stmts {
            let s = &b.blocks[*x].stmts[*i];
            if !inside(s.span, sp) {
                continue;
            }
            match &s.k {
                StmtK::Assign(_, Rvalue::Use(Operand::Move(q))) if starts(&whole, q) => {
                    ok &= p.cloneable(&ty(b, q), env, &[]);
                    parts.push((*x, *i, q.clone()));
                }
                StmtK::Drop(q) if starts(&whole, q) => off.push((*x, *i)),
                StmtK::Consumed(q) if *q == whole => off.push((*x, *i)),
                _ => {}
            }
        }
        if ok {
            conv.extend(parts);
            nops.extend(off);
        }
    }
    let clone = p.traits[p.lang.traits["Clone"]].methods[0];
    let mut noted: Vec<(Bb, Span, Ty)> = vec![];
    for bi in 0..b.blocks.len() {
        if !conv.iter().any(|c| c.0 == bi) && !nops.iter().any(|n| n.0 == bi) {
            continue;
        }
        let old = std::mem::take(&mut b.blocks[bi].stmts);
        let mut new = Vec::with_capacity(old.len() + 4);
        for (si, mut s) in old.into_iter().enumerate() {
            if nops.contains(&(bi, si)) {
                s.k = StmtK::Nop;
            }
            let lendable = match &s.k {
                StmtK::Call { f, .. } => ro.get(&lends.split(*f).0).copied().unwrap_or(0),
                _ => 0,
            };
            let sp = s.span;
            let mut mask = 0;
            for (i, o) in operands_mut(&mut s.k).into_iter().enumerate() {
                let Operand::Move(pl) = &*o else { continue };
                if !conv.contains(&(bi, si, pl.clone())) {
                    continue;
                }
                let pl = pl.clone();
                let t = place_ty(p, &b.locals, &pl);
                if i < 62 && lendable >> i & 1 == 1 {
                    mask |= 1 << i;
                    *o = Operand::Copy(pl);
                } else if !p.needs_drop(&t, env) {
                    *o = Operand::Copy(pl); // yalnız bitlerden oluşan değer
                } else {
                    noted.push((bi, sp, t.clone()));
                    *o = cloned(&mut b.locals, &mut new, clone, pl, &t, sp);
                }
            }
            if let (StmtK::Call { f, .. }, true) = (&mut s.k, mask != 0) {
                *f = lends.get(*f, mask);
            }
            new.push(s);
        }
        b.blocks[bi].stmts = new;
    }
    noted.into_iter().for_each(|(bi, s, t)| note(p, b, bi, s, &t));
}

/// Kendini (dolaylı da olsa) çağıran fonksiyonlar.
pub fn recursive(fns: &HashMap<FnId, Vec<FnId>>, id: FnId) -> bool {
    let (mut seen, mut work) = (HashSet::new(), vec![id]);
    while let Some(f) = work.pop() {
        for g in fns.get(&f).into_iter().flatten() {
            if *g == id {
                return true;
            }
            if seen.insert(*g) {
                work.push(*g);
            }
        }
    }
    false
}
/// Gövdenin doğrudan çağırdığı fonksiyonlar.
pub fn calls(b: &Body) -> impl Iterator<Item = FnId> + '_ {
    b.blocks.iter().flat_map(|b| &b.stmts).filter_map(|s| if let StmtK::Call { f, .. } = &s.k { Some(*f) } else { None })
}

/// Kopyayı kaydeder; döngüdeki ve özyinelemedeki koleksiyon kopyaları ayrıca uyarı olur.
fn note(p: &Program, b: &mut Body, bi: Bb, s: Span, t: &Ty) {
    let n = p.show(t);
    let big = t.any(&mut |t| matches!(t, Ty::Adt(i, _) if ["List", "Map", "Set"].iter().any(|n| p.is_lang(*i, n))));
    if big {
        let (mut seen, mut work) = (vec![false; b.blocks.len()], b.blocks[bi].term.succ());
        while let Some(x) = work.pop() {
            if !std::mem::replace(&mut seen[x], true) {
                work.extend(b.blocks[x].term.succ());
            }
        }
        b.heavy.push((s, n.clone(), seen[bi]));
    }
    b.notes.push((s, n));
}

/// `&` elemanlardan sahipli değer üreten dönüşümler (`List[&T]` -> `List[T]`) de kopyadır.
fn note_copied(p: &Program, b: &mut Body) {
    let fs = ["list_copied", "option_copied", "view_copied", "result_copied"].map(|n| p.lang.fns.get(n).copied());
    for (bi, si) in points(b) {
        let s = &b.blocks[bi].stmts[si];
        if let StmtK::Call { f, dest, .. } = &s.k {
            if fs.contains(&Some(*f)) {
                let (sp, t) = (s.span, place_ty(p, &b.locals, dest));
                note(p, b, bi, sp, &t);
            }
        }
    }
}

fn join(mut a: Place, rest: Vec<Proj>) -> Place {
    a.proj.extend(rest);
    a
}

/// Ödünç alınan yerin saklanması gereken bütünü ve onun içindeki yol. Dizi elemanına referans
/// bütün dizi demek olabilir (dilim: ilk eleman + uzunluk). Kütüphanenin özel alanlarından
/// geçen bir referansın kaç elemana uzandığı bilinemez: None.
fn whole(p: &Program, b: &Body, pl: &Place) -> Option<(Place, Vec<Proj>)> {
    let mut t = b.locals[pl.local].ty.clone();
    let mut cut = pl.proj.len();
    for (i, x) in pl.proj.iter().enumerate() {
        match (x, &t) {
            (Proj::Field(k), Ty::Adt(a, _)) if p.modules[p.adts[*a].module].is_std && !p.adts[*a].variants[0].fields[*k].is_pub => return None,
            (Proj::Index(_), _) => cut = cut.min(i),
            _ => {}
        }
        t = proj_ty(p, &t, x);
    }
    Some((Place { local: pl.local, proj: pl.proj[..cut].to_vec() }, pl.proj[cut..].to_vec()))
}

/// Verilen `r = &x` deyimlerini `t = x'in kopyası; r = &t` yapar. `t` fonksiyon sonuna dek yaşar;
/// deyim yeniden çalışırsa eski kopya bırakılır. Hiçbiri kopyalanamıyorsa false.
pub fn snapshot(p: &Program, env: &[(Ty, Bound)], b: &mut Body, at: &std::collections::BTreeSet<(Bb, usize)>) -> bool {
    let clone = p.traits[p.lang.traits["Clone"]].methods[0];
    let mut done = false;
    let (mut opts, mut plains) = (vec![], vec![]);
    for (bi, si) in at.iter().rev() {
        let s = b.blocks[*bi].stmts[*si].clone();
        let StmtK::Assign(d, Rvalue::Ref(false, pl)) = s.k else { continue };
        let Some((pl, rest)) = whole(p, b, &pl) else { continue };
        let t = place_ty(p, &b.locals, &pl);
        let plain = p.is_copy(&t, env);
        if !plain && !p.cloneable(&t, env, &[]) {
            continue;
        }
        done = true;
        let sp = s.span;
        let mk = |k: StmtK| Stmt { k, span: sp };
        let mut local = |ty: Ty| {
            b.locals.push(LocalDecl { ty, name: None, span: sp });
            b.locals.len() - 1
        };
        let new = if plain || !p.needs_drop(&t, env) {
            let c = Place::local(local(t.clone()));
            plains.push(c.local);
            vec![mk(StmtK::Assign(c.clone(), Rvalue::Use(Operand::Copy(pl)))), mk(StmtK::Assign(d, Rvalue::Ref(false, join(c, rest))))]
        } else {
            let o = Place::local(local(p.adt("Option", vec![t.clone()])));
            let r = Place::local(local(Ty::rf(false, t.clone())));
            let c = Place::local(local(t.clone()));
            opts.push(o.clone());
            vec![
                mk(StmtK::Drop(o.clone())),
                mk(StmtK::Assign(r.clone(), Rvalue::Ref(false, pl))),
                mk(StmtK::Call { f: clone, substs: vec![t.clone()], args: vec![Operand::Copy(r)], dest: c.clone() }),
                mk(StmtK::Assign(o.clone(), Rvalue::Agg(Agg::Adt(1), vec![Operand::Move(c)]))),
                mk(StmtK::Assign(d, Rvalue::Ref(false, join(o.with(Proj::Variant(1, 0)), rest)))),
            ]
        };
        b.blocks[*bi].stmts.splice(*si..*si + 1, new);
        if p.needs_drop(&t, env) {
            note(p, b, *bi, sp, &t);
        }
    }
    let sp = b.span;
    // Saklanan kopya da fonksiyonla birlikte ölür: ona referans dışarı çıkamaz.
    for x in &mut b.blocks {
        if let Term::Return = x.term {
            x.stmts.extend(plains.iter().map(|l| Stmt { k: StmtK::StorageDead(*l), span: sp }));
        }
    }
    for o in opts {
        b.blocks[0].stmts.insert(0, Stmt { k: StmtK::Assign(o.clone(), Rvalue::Agg(Agg::Adt(0), vec![])), span: sp });
        for x in &mut b.blocks {
            if let Term::Return = x.term {
                x.stmts.push(Stmt { k: StmtK::Drop(o.clone()), span: sp });
                x.stmts.push(Stmt { k: StmtK::StorageDead(o.local), span: sp });
            }
        }
    }
    done
}

fn operands_mut(s: &mut StmtK) -> Vec<&mut Operand> {
    match s {
        StmtK::Assign(_, r) => match r {
            Rvalue::Use(o) | Rvalue::Unary(_, o, _) | Rvalue::Cast(o, _) | Rvalue::Repeat(o, _) | Rvalue::ToDyn(o, _) | Rvalue::ToDynFn(o, _) => vec![o],
            Rvalue::Binary(_, a, b, _) => vec![a, b],
            Rvalue::Agg(_, v) => v.iter_mut().collect(),
            Rvalue::Ref(..) | Rvalue::Discr(_) => vec![],
        },
        StmtK::Call { args, .. } | StmtK::CallValue { args, .. } => args.iter_mut().collect(),
        _ => vec![],
    }
}

/// Aynı deyimde birden çok kez taşınan yerler (`f(l, l)`).
pub fn repeated(s: &StmtK) -> Vec<Place> {
    let v: Vec<&Place> = stmt_operands(s).into_iter().filter_map(operand_places).filter(|x| x.1).map(|x| x.0).collect();
    let clash = |a: &Place, b: &Place| {
        let (x, y) = (path(a), path(b));
        x.0 == y.0 && (field_prefix(&x.1, &y.1) || field_prefix(&y.1, &x.1))
    };
    v.iter().enumerate().filter(|(i, a)| v.iter().enumerate().any(|(j, b)| *i != j && clash(a, b))).map(|(_, a)| (*a).clone()).collect()
}
