//! HIR -> MIR indirgeme: ifadeler düzleştirilir, desenler dallara açılır,
//! kapsam çıkışlarında yok etme (Drop) deyimleri yerleştirilir.
use crate::ast::BinOp;
use crate::check::{is_place, pure_place};
use crate::diag::{Diag, Span};
use crate::hir::{self, BindMode, Expr, Pat, EK, PK};
use crate::mir::*;
use crate::types::*;
use std::collections::{HashMap, HashSet};

struct Loop {
    brk: Bb,
    cont: Bb,
    /// Döngü dışındaki kapsam derinliği.
    depth: usize,
    dest: Place,
}

struct Lower<'a> {
    p: &'a Program,
    env: &'a [(Ty, Bound)],
    h: &'a hir::Body,
    b: Body,
    cur: Bb,
    /// Her kapsamda ömrü biten yereller.
    scopes: Vec<Vec<Local>>,
    loops: Vec<Loop>,
    vars: HashMap<hir::LocalId, Place>,
    /// `A(x) | B(x)` desenlerinin değişkenleri: her dal aynı yerele yazar.
    or_vars: HashSet<hir::LocalId>,
    /// Koşullu dalda: parçalar taşınmaz, kopyalanır.
    clone_binds: bool,
    diags: Vec<Diag>,
}

/// Fonksiyonun ve içindeki kapanışların MIR gövdeleri.
pub fn lower_fn(p: &Program, id: FnId, h: &hir::Body) -> (Body, Vec<(ClosureId, Body)>, Vec<Diag>) {
    let f = &p.fns[id];
    let env = &f.generics.bounds;
    let mut diags = vec![];
    let b = {
        let mut l = Lower::new(p, env, h, h.span, f.is_async, None);
        l.b.locals[0].ty = f.body_ret.clone();
        for lid in &h.params {
            l.var(*lid);
        }
        l.b.nargs = h.params.len();
        l.run(&h.value);
        diags.append(&mut l.diags);
        l.b
    };
    let mut out = vec![];
    for (cid, params, body) in &h.closures {
        let c = &p.closures[*cid];
        let mut l = Lower::new(p, env, h, c.span, false, Some(*cid));
        l.b.locals[0].ty = c.ret.clone();
        let gs = f.generics.identity();
        let ct = Ty::Closure(*cid, gs);
        // FnOnce kapanışı ortamını sahiplenir, diğerleri &mut ile alır.
        let (et, ep) = if c.once { (ct, vec![]) } else { (Ty::rf(true, ct), vec![Proj::Deref]) };
        let e = l.new_local(et, Some("<ortam>".into()), c.span);
        l.scopes[0].push(e);
        for (i, cap) in c.captures.iter().enumerate() {
            let mut pr = ep.clone();
            pr.push(Proj::Field(i));
            if cap.by_ref.is_some() {
                pr.push(Proj::Deref);
            }
            l.vars.insert(cap.local, Place { local: e, proj: pr });
        }
        for lid in params {
            l.var(*lid);
        }
        l.b.nargs = 1 + params.len();
        l.run(body);
        diags.append(&mut l.diags);
        out.push((*cid, l.b));
    }
    (b, out, diags)
}

impl<'a> Lower<'a> {
    fn new(p: &'a Program, env: &'a [(Ty, Bound)], h: &'a hir::Body, span: Span, is_async: bool, closure: Option<ClosureId>) -> Self {
        let ret = LocalDecl { ty: Ty::unit(), name: None, span };
        let bb = Block { stmts: vec![], term: Term::Unreachable, span };
        Lower {
            p, env, h, cur: 0, scopes: vec![vec![]], loops: vec![], vars: HashMap::new(), or_vars: HashSet::new(), clone_binds: false, diags: vec![],
            b: Body { locals: vec![ret], nargs: 0, blocks: vec![bb], is_async, closure, span, notes: vec![], heavy: vec![] },
        }
    }

    fn run(&mut self, e: &Expr) {
        self.scopes.push(vec![]);
        self.into(Place::local(0), e);
        self.pop_scope(e.span);
        self.unwind(0, e.span);
        self.set_term(Term::Return, e.span);
    }

    // ------------------------------------------------------------ inşa yardımcıları

    fn new_local(&mut self, ty: Ty, name: Option<crate::lexer::Name>, span: Span) -> Local {
        self.b.locals.push(LocalDecl { ty, name, span });
        self.b.locals.len() - 1
    }
    /// Kullanıcı değişkeni; geçerli kapsamın sonunda yok edilir.
    fn var(&mut self, id: hir::LocalId) -> Local {
        let d = &self.h.locals[id];
        let n = if d.name.starts_with('$') { None } else { Some(d.name.clone()) };
        let l = self.new_local(d.ty.clone(), n, d.span);
        self.vars.insert(id, Place::local(l));
        self.scopes.last_mut().unwrap().push(l);
        l
    }
    fn temp(&mut self, ty: Ty, span: Span) -> Local {
        let l = self.new_local(ty, None, span);
        self.scopes.last_mut().unwrap().push(l);
        l
    }
    /// İfadeyi geçiciye hesaplar. Geçici ancak başlatma bittikten sonra kapsama girer:
    /// ifadenin içinden `return`/`break` ile çıkılırsa başlatılmamış bellek yok edilmemeli.
    fn temp_of(&mut self, e: &Expr) -> Local {
        let l = self.new_local(e.ty.clone(), None, e.span);
        self.into(Place::local(l), e);
        self.scopes.last_mut().unwrap().push(l);
        l
    }
    fn block(&mut self, span: Span) -> Bb {
        self.b.blocks.push(Block { stmts: vec![], term: Term::Unreachable, span });
        self.b.blocks.len() - 1
    }
    fn push(&mut self, k: StmtK, span: Span) {
        let c = self.cur;
        self.b.blocks[c].stmts.push(Stmt { k, span });
    }
    fn assign(&mut self, p: Place, r: Rvalue, s: Span) {
        self.push(StmtK::Assign(p, r), s);
    }
    fn set_term(&mut self, t: Term, s: Span) {
        let c = self.cur;
        self.b.blocks[c].term = t;
        self.b.blocks[c].span = s;
    }
    fn goto(&mut self, b: Bb, s: Span) {
        self.set_term(Term::Goto(b), s);
    }
    /// Bundan sonraki kod erişilemez; yeni (öncülsüz) bloğa geç.
    fn dead(&mut self, s: Span) {
        self.cur = self.block(s);
    }

    fn end_locals(&mut self, v: &[Local], s: Span) {
        let end = Span { lo: s.hi.saturating_sub(1).max(s.lo), ..s };
        for l in v.iter().rev() {
            if self.p.needs_drop(&self.b.locals[*l].ty, self.env) {
                self.push(StmtK::Drop(Place::local(*l)), end);
            }
            self.push(StmtK::StorageDead(*l), end);
        }
    }
    fn pop_scope(&mut self, s: Span) {
        let v = self.scopes.pop().unwrap();
        self.end_locals(&v, s);
    }
    /// Kapsamları kapatmadan `depth`e kadar temizlik kodu üretir (break/return).
    fn unwind(&mut self, depth: usize, s: Span) {
        let v: Vec<Local> = self.scopes[depth..].iter().flatten().copied().collect();
        self.end_locals(&v, s);
    }

    fn is_copy(&self, t: &Ty) -> bool {
        self.p.is_copy(t, self.env)
    }

    // ------------------------------------------------------------ ifadeler

    fn place(&mut self, e: &Expr) -> Place {
        match &e.k {
            EK::Local(l) => match self.vars.get(l) {
                Some(p) => p.clone(),
                None => Place::local(self.var(*l)),
            },
            EK::Field(b, i) => self.place(b).with(Proj::Field(*i)),
            EK::Deref(b) => self.place(b).with(Proj::Deref),
            EK::ArrIndex(b, i) => {
                let p = self.place(b);
                let n = if let Ty::Array(_, n) = b.ty { n } else { 0 };
                let t = self.temp_of(i);
                self.push(StmtK::Bounds(t, n), e.span);
                p.with(Proj::Index(t))
            }
            _ => {
                let t = self.temp_of(e);
                Place::local(t)
            }
        }
    }

    fn use_place(&self, p: Place, t: &Ty) -> Operand {
        if self.is_copy(t) { Operand::Copy(p) } else { Operand::Move(p) }
    }

    fn operand(&mut self, e: &Expr) -> Operand {
        match &e.k {
            EK::Int(n) => {
                self.check_lit(*n, &e.ty, e.span);
                if let Ty::Float(_) = e.ty { Operand::Float(*n as f64, e.ty.clone()) } else { Operand::Int(*n, e.ty.clone()) }
            }
            EK::Float(f) => Operand::Float(*f, e.ty.clone()),
            EK::Bool(b) => Operand::Bool(*b),
            EK::Char(c) => Operand::Char(*c),
            EK::Str(s) => Operand::Str(s.clone()),
            EK::Zst => Operand::Zst(e.ty.clone()),
            _ if is_place(e) => {
                let p = self.place(e);
                self.use_place(p, &e.ty)
            }
            _ => {
                let t = self.temp_of(e);
                self.use_place(Place::local(t), &e.ty)
            }
        }
    }

    fn check_lit(&mut self, n: i128, t: &Ty, s: Span) {
        if let Ty::Int(k) = t {
            let (lo, hi) = k.range();
            if n < lo || n > hi {
                self.diags.push(Diag::error("E0227", s, format!("{n} sayısı {} tipine sığmıyor ({lo}..={hi})", k.name())));
            }
        }
    }

    /// Argümanları soldan sağa değerlendirir. Sonraki argüman yan etkili olabilirse
    /// yer operandları geçiciye alınır. Alıcı ödüncü (`&mut x`) en son yapılır ki
    /// `liste.push(liste.len())` çalışsın.
    fn operands(&mut self, v: &[&Expr]) -> Vec<Operand> {
        let simple = |e: &Expr| matches!(e.k, EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Char(_) | EK::Str(_) | EK::Zst | EK::Local(_));
        // Dilim alıcıları da (`~[T]` kurulumu) alıcı ödüncü sayılır.
        fn receiver(e: &Expr) -> bool {
            match &e.k {
                EK::Ref(true, x) => pure_place(x),
                EK::Adt(_, fs, None) => fs.first().is_some_and(|f| matches!(f.1.k, EK::Ref(true, _)) && receiver(&f.1)),
                EK::Call(_, _, a) => a.len() == 1 && matches!(e.ty, Ty::Adt(..)) && matches!(a[0].k, EK::Ref(true, _)) && receiver(&a[0]),
                _ => false,
            }
        }
        let late = v.len() > 1
            && match &v[0].k {
                EK::Ref(true, _) => receiver(v[0]),
                _ => self.p.slice_of(&v[0].ty).is_some() && receiver(v[0]),
            }
            && !v[1..].iter().all(|e| simple(e));
        let mut out: Vec<Option<Operand>> = vec![None; v.len()];
        for (i, e) in v.iter().enumerate().skip(late as usize) {
            let mut o = self.operand(e);
            if let Operand::Copy(p) | Operand::Move(p) = &o {
                if is_place(e) && v[i + 1..].iter().any(|e| !simple(e)) {
                    let p = p.clone();
                    let t = self.temp(e.ty.clone(), e.span);
                    let u = self.use_place(p, &e.ty);
                    self.assign(Place::local(t), Rvalue::Use(u), e.span);
                    o = self.use_place(Place::local(t), &e.ty);
                }
            }
            out[i] = Some(o);
        }
        if late {
            out[0] = Some(self.operand(v[0]));
        }
        out.into_iter().map(|x| x.unwrap()).collect()
    }

    /// Değeri yok sayılan ifade.
    fn stmt_expr(&mut self, e: &Expr) {
        self.scopes.push(vec![]);
        if is_place(e) {
            self.place(e);
        } else {
            self.temp_of(e);
        }
        self.pop_scope(e.span);
    }

    fn into(&mut self, d: Place, e: &Expr) {
        let s = e.span;
        match &e.k {
            EK::Error => {}
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Char(_) | EK::Str(_) | EK::Zst => {
                let o = self.operand(e);
                self.assign(d, Rvalue::Use(o), s);
            }
            EK::Local(_) | EK::Field(..) | EK::Deref(_) | EK::ArrIndex(..) => {
                let p = self.place(e);
                let o = self.use_place(p, &e.ty);
                self.assign(d, Rvalue::Use(o), s);
            }
            EK::Ref(m, x) => {
                let p = self.place(x);
                self.assign(d, Rvalue::Ref(*m, p), s);
            }
            EK::Call(f, sub, args) => {
                if self.b.is_async && self.p.fns[*f].ext.as_deref() == Some("intrinsic") && &*self.p.fns[*f].name == "async_suspend" {
                    let (next, cancel) = (self.block(s), self.block(s));
                    self.set_term(Term::Suspend(next, cancel), s);
                    self.cur = cancel;
                    self.unwind(0, s);
                    self.set_term(Term::Return, s);
                    self.cur = next;
                    self.assign(d, Rvalue::Use(Operand::Zst(Ty::unit())), s);
                    return;
                }
                let v: Vec<&Expr> = args.iter().collect();
                let args = self.operands(&v);
                self.push(StmtK::Call { f: *f, substs: sub.clone(), args, dest: d }, s);
                if self.p.fns[*f].ret == Ty::Never {
                    self.set_term(Term::Unreachable, s);
                    self.dead(s);
                }
            }
            EK::CallValue { f, args, once } => {
                let v: Vec<&Expr> = args.iter().collect();
                let args = self.operands(&v);
                let fp = self.place(f);
                self.push(StmtK::CallValue { f: fp, ty: f.ty.clone(), args, dest: d, once: *once }, s);
                if e.ty == Ty::Never {
                    self.set_term(Term::Unreachable, s);
                    self.dead(s);
                }
            }
            EK::Unary(op, x) => {
                let o = self.operand(x);
                self.assign(d, Rvalue::Unary(*op, o, x.ty.clone()), s);
            }
            EK::Binary(op @ (BinOp::And | BinOp::Or), a, b) => {
                let c = self.cond(a);
                let (more, done, end) = (self.block(s), self.block(s), self.block(s));
                let and = *op == BinOp::And;
                self.set_term(if and { Term::If(c, more, done) } else { Term::If(c, done, more) }, s);
                self.cur = done;
                self.assign(d.clone(), Rvalue::Use(Operand::Bool(!and)), s);
                self.goto(end, s);
                self.cur = more;
                self.scoped_into(d, b);
                self.goto(end, s);
                self.cur = end;
            }
            EK::Binary(op, a, b) => {
                let mut v = self.operands(&[a, b]);
                let (y, x) = (v.pop().unwrap(), v.pop().unwrap());
                self.assign(d, Rvalue::Binary(*op, x, y, a.ty.clone()), s);
            }
            EK::Cast(x) => {
                let o = self.operand(x);
                self.assign(d, Rvalue::Cast(o, x.ty.clone()), s);
            }
            EK::Assign(l, r) => {
                let o = self.operand(r);
                // Değer hedefe yazılmadan önce tamamen hesaplanmış olmalı.
                let o = match o {
                    Operand::Copy(_) | Operand::Move(_) if is_place(r) => {
                        let t = self.temp(r.ty.clone(), r.span);
                        self.assign(Place::local(t), Rvalue::Use(o), s);
                        self.use_place(Place::local(t), &r.ty)
                    }
                    o => o,
                };
                let p = self.place(l);
                if self.p.needs_drop(&l.ty, self.env) {
                    self.push(StmtK::Drop(p.clone()), s);
                }
                self.assign(p, Rvalue::Use(o), s);
                self.assign(d, Rvalue::Use(Operand::Zst(Ty::unit())), s);
            }
            EK::AssignOp(op, l, r) => {
                let o = match self.operand(r) {
                    // `v[i] += v[0]`: sağ taraf, hedef ödünç alınmadan önce okunmuş olmalı.
                    Operand::Copy(p) => {
                        let t = self.temp(r.ty.clone(), r.span);
                        self.assign(Place::local(t), Rvalue::Use(Operand::Copy(p)), s);
                        Operand::Copy(Place::local(t))
                    }
                    o => o,
                };
                let p = self.place(l);
                self.assign(p.clone(), Rvalue::Binary(*op, Operand::Copy(p), o, l.ty.clone()), s);
                self.assign(d, Rvalue::Use(Operand::Zst(Ty::unit())), s);
            }
            EK::Adt(v, fs, base) => {
                let ex: Vec<&Expr> = fs.iter().map(|f| &f.1).collect();
                let ops = self.operands(&ex);
                let n = match &e.ty {
                    Ty::Adt(i, _) => self.p.adts[*i].variants[*v].fields.len(),
                    _ => return,
                };
                let mut all: Vec<Option<Operand>> = vec![None; n];
                for ((i, _), o) in fs.iter().zip(ops) {
                    all[*i] = Some(o);
                }
                if let Some(b) = base {
                    let bp = self.place(b);
                    for (i, o) in all.iter_mut().enumerate() {
                        if o.is_none() {
                            let p = bp.with(Proj::Field(i));
                            let t = place_ty(self.p, &self.b.locals, &p);
                            *o = Some(self.use_place(p, &t));
                        }
                    }
                }
                if all.iter().all(|x| x.is_some()) {
                    self.assign(d, Rvalue::Agg(Agg::Adt(*v), all.into_iter().flatten().collect()), s);
                }
            }
            EK::Tuple(v) => {
                let v: Vec<&Expr> = v.iter().collect();
                let ops = self.operands(&v);
                self.assign(d, Rvalue::Agg(Agg::Tuple, ops), s);
            }
            EK::Repeat(x, n) => {
                let o = self.operand(x);
                self.assign(d, Rvalue::Repeat(o, *n), s);
            }
            EK::If(c, a, b) => {
                let c = self.cond(c);
                let (t, f, end) = (self.block(s), self.block(s), self.block(s));
                self.set_term(Term::If(c, t, f), s);
                self.cur = t;
                self.scoped_into(d.clone(), a);
                self.goto(end, s);
                self.cur = f;
                match b {
                    Some(b) => self.scoped_into(d, b),
                    None => self.assign(d, Rvalue::Use(Operand::Zst(Ty::unit())), s),
                }
                self.goto(end, s);
                self.cur = end;
            }
            EK::While(c, b) => {
                let (head, body, end) = (self.block(s), self.block(s), self.block(s));
                self.goto(head, s);
                self.cur = head;
                let c = self.cond(c);
                self.set_term(Term::If(c, body, end), s);
                self.cur = body;
                self.loops.push(Loop { brk: end, cont: head, depth: self.scopes.len(), dest: d.clone() });
                self.stmt_expr(b);
                self.loops.pop();
                self.goto(head, s);
                self.cur = end;
                self.assign(d, Rvalue::Use(Operand::Zst(Ty::unit())), s);
            }
            EK::Loop(b) => {
                let (head, end) = (self.block(s), self.block(s));
                self.goto(head, s);
                self.cur = head;
                self.loops.push(Loop { brk: end, cont: head, depth: self.scopes.len(), dest: d.clone() });
                self.stmt_expr(b);
                self.loops.pop();
                self.goto(head, s);
                self.cur = end;
            }
            EK::Match(sc, arms) => self.match_(d, sc, arms, s),
            EK::Block(ss, tail) => {
                self.scopes.push(vec![]);
                for st in ss {
                    self.stmt(st);
                }
                match tail {
                    Some(t) => self.scoped_into(d, t),
                    None if e.ty != Ty::Never => self.assign(d, Rvalue::Use(Operand::Zst(Ty::unit())), s),
                    None => {}
                }
                self.pop_scope(s);
            }
            EK::Closure(id) => {
                let mut ops = vec![];
                for c in &self.p.closures[*id].captures {
                    let p = match self.vars.get(&c.local) {
                        Some(p) => p.clone(),
                        None => continue,
                    };
                    ops.push(match c.by_ref {
                        None => self.use_place(p, &c.ty),
                        Some(m) => {
                            let t = self.temp(c.ty.clone(), s);
                            self.assign(Place::local(t), Rvalue::Ref(m, p), s);
                            self.use_place(Place::local(t), &c.ty)
                        }
                    });
                }
                self.assign(d, Rvalue::Agg(Agg::Closure(*id), ops), s);
            }
            EK::Return(v) => {
                match v {
                    Some(v) => self.scoped_into(Place::local(0), v),
                    None => self.assign(Place::local(0), Rvalue::Use(Operand::Zst(Ty::unit())), s),
                }
                self.unwind(0, s);
                self.set_term(Term::Return, s);
                self.dead(s);
            }
            EK::Break(v, n) => {
                let l = &self.loops[self.loops.len() - 1 - n];
                let (brk, depth, dest) = (l.brk, l.depth, l.dest.clone());
                match v {
                    Some(v) => self.scoped_into(dest, v),
                    None => self.assign(dest, Rvalue::Use(Operand::Zst(Ty::unit())), s),
                }
                self.unwind(depth, s);
                self.goto(brk, s);
                self.dead(s);
            }
            EK::Continue(n) => {
                let l = &self.loops[self.loops.len() - 1 - n];
                let (cont, depth) = (l.cont, l.depth);
                self.unwind(depth, s);
                self.goto(cont, s);
                self.dead(s);
            }
            EK::ToDyn(x) => {
                let o = self.operand(x);
                self.assign(d, Rvalue::ToDyn(o, x.ty.clone()), s);
            }
            EK::ToDynFn(x) => {
                let o = self.operand(x);
                self.assign(d, Rvalue::ToDynFn(o, x.ty.clone()), s);
            }
            EK::Await(x) => {
                let f = self.temp_of(x);
                let r = self.temp(Ty::Bool, s);
                let (head, wait, done, cancel) = (self.block(s), self.block(s), self.block(s), self.block(s));
                self.goto(head, s);
                self.cur = head;
                self.push(StmtK::Poll { fut: Place::local(f), dest: Place::local(r) }, s);
                self.set_term(Term::If(Operand::Copy(Place::local(r)), done, wait), s);
                self.cur = wait;
                self.set_term(Term::Suspend(head, cancel), s);
                // İptal: tüm canlı yereller yok edilir.
                self.cur = cancel;
                self.unwind(0, s);
                self.set_term(Term::Return, s);
                self.cur = done;
                self.push(StmtK::Take { fut: Place::local(f), dest: d }, s);
            }
        }
    }

    fn scoped_into(&mut self, d: Place, e: &Expr) {
        self.scopes.push(vec![]);
        self.into(d, e);
        self.pop_scope(e.span);
    }

    /// Koşul: geçiciler koşul hesaplanır hesaplanmaz bırakılır.
    fn cond(&mut self, e: &Expr) -> Operand {
        if let EK::Bool(b) = e.k {
            return Operand::Bool(b);
        }
        let t = self.new_local(Ty::Bool, None, e.span);
        self.scoped_into(Place::local(t), e);
        Operand::Copy(Place::local(t))
    }

    fn stmt(&mut self, s: &hir::Stmt) {
        match s {
            hir::Stmt::Expr(e) => self.stmt_expr(e),
            hir::Stmt::Let(p, e, els) => {
                if let (PK::Bind(l, BindMode::Value), None) = (&p.k, els) {
                    // Değişken, başlatıcısı bittikten sonra kapsama girer.
                    let d = &self.h.locals[*l];
                    let n = if d.name.starts_with('$') { None } else { Some(d.name.clone()) };
                    let x = self.new_local(d.ty.clone(), n, d.span);
                    self.scopes.push(vec![]);
                    self.into(Place::local(x), e);
                    let tmps = self.scopes.pop().unwrap();
                    if extends(e) {
                        // `let r = &geçici()`: geçici, blok sonuna dek yaşar.
                        self.scopes.last_mut().unwrap().extend(tmps);
                    } else {
                        self.end_locals(&tmps, e.span);
                    }
                    self.scopes.last_mut().unwrap().push(x);
                    self.vars.insert(*l, Place::local(x));
                    return;
                }
                let pl = if is_place(e) {
                    self.place(e)
                } else {
                    let t = self.temp_of(e);
                    Place::local(t)
                };
                let fail = els.as_ref().map(|_| self.block(p.span));
                self.test(p, &pl, fail);
                self.bind(p, &pl);
                if let (Some(x), Some(f)) = (els, fail) {
                    let ok = self.cur;
                    self.cur = f;
                    // Bağlamalar else kolunda henüz yok; yalnızca önceki kapsam geçerli.
                    let bound: Vec<Local> = pat_locals(p).iter().filter_map(|l| self.vars.get(l)).map(|p| p.local).collect();
                    let sc = self.scopes.last_mut().unwrap();
                    let saved = sc.clone();
                    sc.retain(|l| !bound.contains(l));
                    let t = self.new_local(Ty::unit(), None, x.span);
                    self.scoped_into(Place::local(t), x);
                    *self.scopes.last_mut().unwrap() = saved;
                    self.cur = ok;
                }
            }
        }
    }

    // ------------------------------------------------------------ desenler

    fn match_(&mut self, d: Place, sc: &Expr, arms: &[hir::Arm], s: Span) {
        self.scopes.push(vec![]);
        let pl = if is_place(sc) {
            self.place(sc)
        } else {
            let t = self.temp_of(sc);
            Place::local(t)
        };
        let end = self.block(s);
        for a in arms {
            let next = self.block(a.span);
            self.scopes.push(vec![]);
            self.test(&a.pat, &pl, Some(next));
            if let Some(g) = &a.guard {
                let moves = crate::walk::pat_use(self.p, self.env, &a.pat) == crate::walk::Use::Move;
                self.clone_binds = moves && self.parts_cloneable(&a.pat);
                if moves && !self.clone_binds {
                    self.diags.push(
                        Diag::error("E0302", a.span, "koşullu (if'li) dalda değer taşınarak bağlanamaz")
                            .help("eşleşeni ödünç alın: `when &değer`"),
                    );
                }
                self.bind(&a.pat, &pl);
                self.clone_binds = false;
                let c = self.cond(g);
                let ok = self.block(g.span);
                let no = self.block(g.span);
                self.set_term(Term::If(c, ok, no), g.span);
                self.cur = no;
                let n = self.scopes.len() - 1;
                self.unwind(n, g.span);
                self.goto(next, g.span);
                self.cur = ok;
            } else {
                self.bind(&a.pat, &pl);
            }
            self.scoped_into(d.clone(), &a.body);
            self.pop_scope(a.body.span);
            self.goto(end, s);
            self.cur = next;
        }
        self.set_term(Term::Unreachable, s);
        self.cur = end;
        self.pop_scope(s);
    }

    fn test_bool(&mut self, r: Rvalue, fail: Bb, s: Span) {
        let t = self.new_local(Ty::Bool, None, s);
        self.assign(Place::local(t), r, s);
        let ok = self.block(s);
        self.set_term(Term::If(Operand::Copy(Place::local(t)), ok, fail), s);
        self.cur = ok;
    }

    /// Desen uymuyorsa `fail`e dallanır. `fail` yoksa desen çürütülemezdir.
    fn test(&mut self, p: &Pat, pl: &Place, fail: Option<Bb>) {
        let Some(f) = fail else { return };
        let s = p.span;
        let cp = || Operand::Copy(pl.clone());
        let eq = |k: Operand| Rvalue::Binary(BinOp::Eq, cp(), k, p.ty.clone());
        match &p.k {
            PK::Wild | PK::Bind(..) => {}
            PK::Int(n) => {
                self.check_lit(*n, &p.ty, s);
                self.test_bool(eq(Operand::Int(*n, p.ty.clone())), f, s)
            }
            PK::Float(n) => self.test_bool(eq(Operand::Float(*n, p.ty.clone())), f, s),
            PK::Bool(b) => self.test_bool(eq(Operand::Bool(*b)), f, s),
            PK::Char(c) => self.test_bool(eq(Operand::Char(*c)), f, s),
            PK::Range(a, b) => {
                let mk = |n: i128| match p.ty {
                    Ty::Char => Operand::Char(char::from_u32(n as u32).unwrap_or('\0')),
                    _ => Operand::Int(n, p.ty.clone()),
                };
                self.check_lit(*a, &p.ty, s);
                self.check_lit(*b, &p.ty, s);
                self.test_bool(Rvalue::Binary(BinOp::Ge, cp(), mk(*a), p.ty.clone()), f, s);
                self.test_bool(Rvalue::Binary(BinOp::Le, cp(), mk(*b), p.ty.clone()), f, s);
            }
            PK::Str(x) => {
                let st = p.ty.clone();
                let rt = Ty::rf(false, st.clone());
                let lit = self.new_local(st, None, s);
                self.assign(Place::local(lit), Rvalue::Use(Operand::Str(x.clone())), s);
                let (a, b) = (self.new_local(rt.clone(), None, s), self.new_local(rt, None, s));
                self.assign(Place::local(a), Rvalue::Ref(false, pl.clone()), s);
                self.assign(Place::local(b), Rvalue::Ref(false, Place::local(lit)), s);
                let r = self.new_local(Ty::Bool, None, s);
                let args = vec![Operand::Copy(Place::local(a)), Operand::Copy(Place::local(b))];
                self.push(StmtK::Call { f: self.p.lang.fns["str_eq"], substs: vec![], args, dest: Place::local(r) }, s);
                let ok = self.block(s);
                self.set_term(Term::If(Operand::Copy(Place::local(r)), ok, f), s);
                self.cur = ok;
            }
            PK::Deref(q) => self.test(q, &pl.with(Proj::Deref), fail),
            PK::Tuple(v) => {
                for (i, q) in v.iter().enumerate() {
                    self.test(q, &pl.with(Proj::Field(i)), fail);
                }
            }
            PK::Variant(v, ps) => {
                let Ty::Adt(i, _) = &p.ty else { return };
                let a = &self.p.adts[*i];
                if a.is_enum && a.variants.len() > 1 {
                    let t = self.new_local(INT, None, s);
                    self.assign(Place::local(t), Rvalue::Discr(pl.clone()), s);
                    let c = Rvalue::Binary(BinOp::Eq, Operand::Copy(Place::local(t)), Operand::Int(*v as i128, INT), INT);
                    self.test_bool(c, f, s);
                }
                for (k, q) in ps.iter().enumerate() {
                    self.test(q, &pl.with(if a.is_enum { Proj::Variant(*v, k) } else { Proj::Field(k) }), fail);
                }
            }
            PK::Or(v) => {
                let ok = self.block(s);
                for q in v {
                    let next = self.block(s);
                    self.test(q, pl, Some(next));
                    self.goto(ok, s);
                    self.cur = next;
                }
                self.goto(f, s);
                self.cur = ok;
            }
        }
    }

    /// Eşleşmiş desenin değişkenlerini bağlar.
    fn bind(&mut self, p: &Pat, pl: &Place) {
        let moves = crate::walk::pat_use(self.p, self.env, p) == crate::walk::Use::Move;
        self.bind_rec(p, pl, moves);
        if moves && !self.clone_binds {
            // Taşınmayan parçaları burada bırak, sonra bütünü geçersiz say.
            self.drop_rest(p, pl);
            self.push(StmtK::Consumed(pl.clone()), p.span);
        }
    }

    fn bind_rec(&mut self, p: &Pat, pl: &Place, moves: bool) {
        match &p.k {
            PK::Bind(l, m) => {
                let v = if self.or_vars.contains(l) { self.vars[l].local } else { self.var(*l) };
                let r = match m {
                    BindMode::Value if self.clone_binds && !self.is_copy(&p.ty) => {
                        let r = self.new_local(Ty::rf(false, p.ty.clone()), None, p.span);
                        self.assign(Place::local(r), Rvalue::Ref(false, pl.clone()), p.span);
                        let f = self.p.traits[self.p.lang.traits["Clone"]].methods[0];
                        let args = vec![Operand::Copy(Place::local(r))];
                        self.push(StmtK::Call { f, substs: vec![p.ty.clone()], args, dest: Place::local(v) }, p.span);
                        self.b.notes.push((p.span, self.p.show(&p.ty)));
                        return;
                    }
                    BindMode::Value => Rvalue::Use(self.use_place(pl.clone(), &p.ty)),
                    BindMode::Ref(m) => Rvalue::Ref(*m, pl.clone()),
                };
                self.assign(Place::local(v), r, p.span);
            }
            PK::Deref(q) => self.bind_rec(q, &pl.with(Proj::Deref), moves),
            PK::Tuple(v) => v.iter().enumerate().for_each(|(i, q)| self.bind_rec(q, &pl.with(Proj::Field(i)), moves)),
            PK::Variant(v, ps) => {
                let en = matches!(&p.ty, Ty::Adt(i, _) if self.p.adts[*i].is_enum);
                for (k, q) in ps.iter().enumerate() {
                    self.bind_rec(q, &pl.with(if en { Proj::Variant(*v, k) } else { Proj::Field(k) }), moves);
                }
            }
            PK::Or(v) if !pat_locals(p).is_empty() => {
                // Hangi dalın uyduğu bilinmez: bağlarken yeniden sınanır; son dal kesindir.
                for l in pat_locals(p) {
                    if self.or_vars.insert(l) {
                        self.var(l);
                    }
                }
                let ok = self.block(p.span);
                for (i, q) in v.iter().enumerate() {
                    let next = if i + 1 < v.len() { Some(self.block(p.span)) } else { None };
                    self.test(q, pl, next);
                    self.bind_rec(q, pl, moves);
                    if moves && !self.clone_binds {
                        self.drop_rest(q, pl);
                    }
                    self.goto(ok, p.span);
                    self.cur = next.unwrap_or(ok);
                }
            }
            _ => {}
        }
    }

    fn parts_cloneable(&self, p: &Pat) -> bool {
        match &p.k {
            PK::Bind(_, BindMode::Value) => self.is_copy(&p.ty) || self.p.cloneable(&p.ty, self.env, &[]),
            PK::Deref(q) => self.parts_cloneable(q),
            PK::Tuple(v) | PK::Variant(_, v) | PK::Or(v) => v.iter().all(|q| self.parts_cloneable(q)),
            _ => true,
        }
    }

    fn drop_rest(&mut self, p: &Pat, pl: &Place) {
        match &p.k {
            PK::Bind(..) | PK::Deref(_) => {}
            PK::Or(_) if !pat_locals(p).is_empty() => {}
            PK::Tuple(v) => v.iter().enumerate().for_each(|(i, q)| self.drop_rest(q, &pl.with(Proj::Field(i)))),
            PK::Variant(v, ps) => {
                let Ty::Adt(i, _) = &p.ty else { return };
                if self.p.adts[*i].drop_impl.is_some() {
                    let t = self.p.show(&p.ty);
                    self.diags.push(Diag::error("E0303", p.span, format!("'{t}' tipi Drop uyguladığı için parçalarına ayrılamaz")));
                    return;
                }
                let en = self.p.adts[*i].is_enum;
                for (k, q) in ps.iter().enumerate() {
                    self.drop_rest(q, &pl.with(if en { Proj::Variant(*v, k) } else { Proj::Field(k) }));
                }
            }
            _ => {
                if self.p.needs_drop(&p.ty, self.env) {
                    self.push(StmtK::Drop(pl.clone()), p.span);
                }
            }
        }
    }
}

fn pat_locals(p: &Pat) -> Vec<hir::LocalId> {
    match &p.k {
        PK::Bind(l, _) => vec![*l],
        PK::Deref(q) => pat_locals(q),
        PK::Or(v) => pat_locals(&v[0]),
        PK::Tuple(v) | PK::Variant(_, v) => v.iter().flat_map(pat_locals).collect(),
        _ => vec![],
    }
}

/// `let` başlatıcısındaki geçicilerin ömrü blok sonuna uzatılmalı mı?
fn extends(e: &Expr) -> bool {
    match &e.k {
        EK::Ref(_, x) => {
            let mut x = x;
            // Bir çağrı sonucunun içinden yeniden ödünç (`&*f(..)`) uzatılmaz.
            while let EK::Field(b, _) = &x.k {
                x = b;
            }
            !matches!(x.k, EK::Deref(_))
        }
        EK::Adt(_, fs, _) => fs.iter().any(|f| extends(&f.1)),
        EK::Tuple(v) => v.iter().any(extends),
        _ => false,
    }
}
