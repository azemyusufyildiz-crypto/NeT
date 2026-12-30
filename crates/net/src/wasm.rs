//! LLVM IR metninden WebAssembly'ye çeviri (tarayıcıdaki deneme sayfası için).
//!
//! Genel bir LLVM çeviricisi değildir: yalnızca `codegen.rs`in ürettiği alt kümeyi tanır ve
//! tanımadığı satırda hata döndürür. İşaretçiler 64 bit kalır (yerleşimler yerel hedefle aynı),
//! belleğe erişirken 32 bite kısaltılır. `declare` edilen her fonksiyon "env" modülünden alınır.
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum T {
    I(u32),
    Ptr,
    F64,
    F32,
    /// {iN, i1}
    Pair(u32),
    Void,
}
impl T {
    fn val(self) -> u8 {
        match self {
            T::I(64) | T::Ptr => 0x7e,
            T::I(_) | T::Pair(_) | T::Void => 0x7f,
            T::F64 => 0x7c,
            T::F32 => 0x7d,
        }
    }
    fn wide(self) -> bool {
        self.val() == 0x7e
    }
    fn mask(self) -> Option<i64> {
        match self {
            T::I(n) if n < 32 => Some((1 << n) - 1),
            _ => None,
        }
    }
}
type R<X> = Result<X, String>;

fn ty(s: &str) -> R<T> {
    Ok(match s {
        "ptr" => T::Ptr,
        "double" => T::F64,
        "float" => T::F32,
        "void" => T::Void,
        _ => {
            if let Some(n) = s.strip_prefix('i').and_then(|n| n.parse().ok()) {
                T::I(n)
            } else if let Some(n) = s.strip_prefix("{i").and_then(|x| x.split(',').next()).and_then(|n| n.parse().ok()) {
                T::Pair(n)
            } else {
                return Err(format!("bilinmeyen tip: {s}"));
            }
        }
    })
}
/// Baştaki tipi ayırır: (tip, kalan).
fn take_ty(s: &str) -> R<(T, &str)> {
    let s = s.trim_start();
    let n = if s.starts_with('{') { s.find('}').map_or(s.len(), |i| i + 1) } else { s.find([' ', ',']).unwrap_or(s.len()) };
    Ok((ty(&s[..n])?, s[n..].trim_start()))
}
fn leb(o: &mut Vec<u8>, mut n: u64) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        o.push(if n == 0 { b } else { b | 0x80 });
        if n == 0 {
            return;
        }
    }
}
fn sleb(o: &mut Vec<u8>, mut n: i64) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        let end = (n == 0 && b & 0x40 == 0) || (n == -1 && b & 0x40 != 0);
        o.push(if end { b } else { b | 0x80 });
        if end {
            return;
        }
    }
}
fn section(o: &mut Vec<u8>, id: u8, n: usize, body: &[u8]) {
    let mut b = vec![];
    leb(&mut b, n as u64);
    b.extend(body);
    o.push(id);
    leb(o, b.len() as u64);
    o.extend(b);
}

/// (tip, değer, işaret genişletmesi istendi mi)
type Arg<'a> = (T, &'a str, bool);

fn args(s: &str) -> R<Vec<Arg<'_>>> {
    if s.trim().is_empty() {
        return Ok(vec![]);
    }
    s.split(", ")
        .map(|a| {
            let (t, mut v) = take_ty(a)?;
            let mut sx = false;
            for w in ["noalias", "zeroext", "signext"] {
                if let Some(r) = v.strip_prefix(w) {
                    sx |= w == "signext";
                    v = r.trim_start();
                }
            }
            Ok((t, v, sx))
        })
        .collect()
}

struct Func<'a> {
    name: &'a str,
    ret: T,
    params: Vec<Arg<'a>>,
    /// (etiket, komutlar)
    blocks: Vec<(&'a str, Vec<&'a str>)>,
}

#[derive(Default)]
struct Module<'a> {
    types: Vec<Vec<u8>>,
    /// ad -> (sıra, dönüş, 32 bitlik arayüz mü)
    fns: HashMap<&'a str, (u32, T, bool)>,
    globals: HashMap<&'a str, u32>,
    table: Vec<u32>,
    slots: HashMap<u32, u32>,
}
/// JS ile sık konuşan bellek fonksiyonları BigInt yerine 32 bit sayı alır.
const NARROW: [&str; 4] = ["malloc", "calloc", "free", "memcmp"];
const STACK: u32 = 8 << 20;

impl Module<'_> {
    fn sig(&mut self, ps: &[T], r: T, narrow: bool) -> u32 {
        let v = |t: T| if narrow { 0x7f } else { t.val() };
        let mut b = vec![0x60];
        leb(&mut b, ps.len() as u64);
        b.extend(ps.iter().map(|t| v(*t)));
        if r == T::Void {
            b.push(0);
        } else {
            b.extend([1, v(r)]);
        }
        match self.types.iter().position(|t| *t == b) {
            Some(i) => i as u32,
            None => {
                self.types.push(b);
                self.types.len() as u32 - 1
            }
        }
    }
    /// Fonksiyonun tablo sırası (işaretçi değeri); 0 null'dır.
    fn slot(&mut self, f: u32) -> u32 {
        let t = &mut self.table;
        *self.slots.entry(f).or_insert_with(|| {
            t.push(f);
            t.len() as u32
        })
    }
}

fn unquote(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let (mut o, mut i) = (vec![], 0);
    while i < b.len() {
        if b[i] == b'\\' && i + 2 < b.len() + 0 {
            o.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'?'));
            i += 3;
        } else {
            o.push(b[i]);
            i += 1;
        }
    }
    o
}

pub fn translate(ir: &str) -> R<Vec<u8>> {
    let mut m = Module::default();
    let mut imports: Vec<(&str, u32)> = vec![];
    let mut funcs: Vec<Func> = vec![];
    let mut consts: Vec<(&str, &str)> = vec![];
    let mut lines = ir.lines();
    while let Some(l) = lines.next() {
        if let Some(d) = l.strip_prefix("declare ") {
            let (r, rest) = take_ty(d)?;
            let rest = rest.trim_start_matches("signext ").trim_start_matches("zeroext ");
            let (n, a) = rest.split_once('(').ok_or("declare")?;
            let n = &n[1..];
            if n.starts_with("llvm.") {
                continue;
            }
            let a = &a[..a.rfind(')').ok_or("declare")?];
            let ps: Vec<T> = args(a)?.iter().map(|a| a.0).collect();
            let narrow = NARROW.contains(&n);
            let t = m.sig(&ps, r, narrow);
            m.fns.insert(n, (imports.len() as u32, r, narrow));
            imports.push((n, t));
        } else if let Some(d) = l.strip_prefix("define ") {
            let (r, rest) = take_ty(d.trim_start_matches("internal "))?;
            let (n, a) = rest.split_once('(').ok_or("define")?;
            let a = &a[..a.rfind(')').ok_or("define")?];
            let mut f = Func { name: &n[1..], ret: r, params: args(a)?, blocks: vec![("entry", vec![])] };
            for l in lines.by_ref() {
                if l == "}" {
                    break;
                }
                if let Some(x) = l.strip_suffix(':').filter(|x| !x.starts_with(' ')) {
                    if f.blocks.len() == 1 && f.blocks[0].1.is_empty() && x == "entry" {
                        continue;
                    }
                    f.blocks.push((x, vec![]));
                } else if !l.trim().is_empty() {
                    f.blocks.last_mut().unwrap().1.push(l.trim());
                }
            }
            funcs.push(f);
        } else if let Some(g) = l.strip_prefix('@') {
            let (n, v) = g.split_once(" = ").ok_or("genel tanım")?;
            consts.push((n, v));
        }
    }
    // Çeviricinin kendi gerekleri.
    for (n, ps, r) in [("fmod", vec![T::F64, T::F64], T::F64), ("y_stack_overflow", vec![], T::Void)] {
        if !m.fns.contains_key(n) {
            let t = m.sig(&ps, r, false);
            m.fns.insert(n, (imports.len() as u32, r, false));
            imports.push((n, t));
        }
    }
    let mut ftypes = vec![];
    for f in &funcs {
        let ps: Vec<T> = f.params.iter().map(|p| p.0).collect();
        ftypes.push(m.sig(&ps, f.ret, false));
        m.fns.insert(f.name, ((imports.len() + ftypes.len() - 1) as u32, f.ret, false));
    }
    // Sabit veri.
    let mut data: Vec<u8> = vec![];
    const BASE: u32 = 1024;
    for (n, v) in &consts {
        while data.len() % 16 != 0 {
            data.push(0);
        }
        m.globals.insert(n, BASE + data.len() as u32);
        if let Some(i) = v.find(" c\"") {
            data.extend(unquote(&v[i + 3..v.rfind('"').unwrap()]));
        } else {
            let i = v.find("] [").ok_or_else(|| format!("bilinmeyen genel: {v}"))?;
            for e in v[i + 3..v.rfind(']').unwrap()].split(", ") {
                let e = e.trim_start_matches("ptr ");
                let x = match e.strip_prefix('@') {
                    Some(f) => {
                        let f = m.fns.get(f).ok_or_else(|| format!("tanımsız: {e}"))?.0;
                        m.slot(f)
                    }
                    None => 0,
                };
                data.extend((x as u64).to_le_bytes());
            }
        }
    }
    let low = (BASE + data.len() as u32).next_multiple_of(16);
    let top = low + STACK;

    let mut code = vec![];
    for f in &funcs {
        let b = Gen::new(&mut m, f, low)?.run().map_err(|e| format!("{}: {e}", f.name))?;
        leb(&mut code, b.len() as u64);
        code.extend(b);
    }

    let name = |o: &mut Vec<u8>, s: &str| {
        leb(o, s.len() as u64);
        o.extend(s.as_bytes());
    };
    let mut o = b"\0asm\x01\0\0\0".to_vec();
    section(&mut o, 1, m.types.len(), &m.types.concat());
    let mut b = vec![];
    for (n, t) in &imports {
        name(&mut b, "env");
        name(&mut b, n);
        b.push(0);
        leb(&mut b, *t as u64);
    }
    section(&mut o, 2, imports.len(), &b);
    b = vec![];
    ftypes.iter().for_each(|t| leb(&mut b, *t as u64));
    section(&mut o, 3, ftypes.len(), &b);
    b = vec![0x70, 0];
    leb(&mut b, m.table.len() as u64 + 1);
    section(&mut o, 4, 1, &b);
    b = vec![0];
    leb(&mut b, (top as u64).div_ceil(65536) + 16);
    section(&mut o, 5, 1, &b);
    // Genel 0: yığın göstergesi; 1: heap başlangıcı.
    b = vec![0x7f, 1, 0x41];
    sleb(&mut b, top as i64);
    b.extend([0x0b, 0x7f, 0, 0x41]);
    sleb(&mut b, top as i64);
    b.push(0x0b);
    section(&mut o, 6, 2, &b);
    b = vec![];
    let main = m.fns.get("main").ok_or("main yok")?.0;
    for (n, k, i) in [("memory", 2, 0), ("table", 1, 0), ("heap", 3, 1), ("sp", 3, 0), ("main", 0, main)] {
        name(&mut b, n);
        b.push(k);
        leb(&mut b, i as u64);
    }
    section(&mut o, 7, 5, &b);
    b = vec![0, 0x41, 1, 0x0b];
    leb(&mut b, m.table.len() as u64);
    m.table.iter().for_each(|f| leb(&mut b, *f as u64));
    section(&mut o, 9, 1, &b);
    section(&mut o, 10, funcs.len(), &code);
    b = vec![0, 0x41];
    sleb(&mut b, BASE as i64);
    b.push(0x0b);
    leb(&mut b, data.len() as u64);
    b.extend(&data);
    section(&mut o, 11, 1, &b);
    Ok(o)
}

/// Adresin bilinen biçimi: taban + sabit.
#[derive(Clone, Copy)]
enum Base {
    Frame,
    Local(u32),
}

struct Gen<'m, 'a, 'f> {
    m: &'m mut Module<'a>,
    f: &'f Func<'a>,
    o: Vec<u8>,
    nparams: u32,
    locals: Vec<u8>,
    vars: HashMap<&'a str, (u32, T)>,
    addrs: HashMap<&'a str, (Base, u32)>,
    /// Adresi alınmayan yereller wasm yereline yükseltilir.
    regs: HashMap<&'a str, (u32, T)>,
    frame: u32,
    fp: u32,
    low: u32,
    succ: Vec<Vec<usize>>,
    rpo: Vec<usize>,
    merge: Vec<bool>,
    kids: Vec<Vec<usize>>,
    header: Vec<bool>,
    /// Açık yapılar: Some(b) -> b'ye dallanma hedefi.
    ctx: Vec<Option<usize>>,
    /// İndirgenemeyen akış: (döngü derinliği tabanı, pc yereli).
    dispatch: Option<u32>,
}

impl<'a, 'f> Gen<'_, 'a, 'f> {
    fn new<'m>(m: &'m mut Module<'a>, f: &'f Func<'a>, low: u32) -> R<Gen<'m, 'a, 'f>> {
        let mut g = Gen {
            m, f, o: vec![], nparams: f.params.len() as u32, locals: vec![], vars: HashMap::new(), addrs: HashMap::new(), regs: HashMap::new(),
            frame: 0, fp: 0, low, succ: vec![], rpo: vec![], merge: vec![], kids: vec![], header: vec![], ctx: vec![], dispatch: None,
        };
        for (i, p) in f.params.iter().enumerate() {
            g.vars.insert(p.1, (i as u32, p.0));
        }
        g.fp = g.local(0x7f);
        g.allocas()?;
        g.flow()?;
        Ok(g)
    }
    fn local(&mut self, t: u8) -> u32 {
        self.locals.push(t);
        self.nparams + self.locals.len() as u32 - 1
    }

    // ------------------------------------------------------------ yereller

    fn allocas(&mut self) -> R<()> {
        // ad -> (boyut, hizalama, tek erişim tipi, kaçıyor mu)
        let mut al: Vec<(&'a str, u32, u32)> = vec![];
        let mut acc: HashMap<&'a str, (Option<T>, bool)> = HashMap::new();
        let f = self.f;
        let ins = || f.blocks.iter().flat_map(|b| b.1.iter().copied());
        for l in ins() {
            let Some((n, r)) = l.split_once(" = alloca ") else { continue };
            let (t, a) = r.split_once(", align ").map_or((r, 8), |(t, a)| (t, a.parse().unwrap_or(8)));
            let size = match t.strip_prefix('[') {
                Some(x) => x.split(' ').next().and_then(|n| n.parse().ok()).ok_or("alloca")?,
                None => match ty(t)? {
                    T::I(n) => n.div_ceil(8),
                    _ => 8,
                },
            };
            al.push((n, size, a));
            acc.insert(n, (None, false));
        }
        for l in ins().filter(|l| !l.contains(" = alloca ")) {
            let plain = |r: &'a str| -> Option<(T, &'a str, &'a str)> {
                // `load T, ptr %p` / `store T v, ptr %p`
                let (t, rest) = take_ty(r).ok()?;
                let (v, p) = rest.trim_start_matches(',').trim_start().rsplit_once("ptr ")?;
                Some((t, v.trim_end_matches([' ', ',']), p))
            };
            let hit = match l.split_once(" = load ") {
                Some((_, r)) if !r.starts_with("atomic") => plain(r),
                _ => l.strip_prefix("store ").filter(|r| !r.starts_with("atomic")).and_then(plain),
            };
            if let Some((t, v, p)) = hit {
                if let Some(e) = acc.get_mut(p) {
                    match e.0 {
                        None => e.0 = Some(t),
                        Some(u) if u == t => {}
                        _ => e.1 = true,
                    }
                }
                if let Some(e) = acc.get_mut(v) {
                    e.1 = true;
                }
                continue;
            }
            for w in l.split([' ', ',', '(', ')']).filter(|w| w.starts_with('%')) {
                if let Some(e) = acc.get_mut(w) {
                    e.1 = true;
                }
            }
        }
        for (n, size, a) in al {
            match acc[n] {
                (Some(t), false) => {
                    let i = self.local(t.val());
                    self.regs.insert(n, (i, t));
                }
                (None, false) => {}
                _ => {
                    self.frame = self.frame.next_multiple_of(a.max(1));
                    self.addrs.insert(n, (Base::Frame, self.frame));
                    self.frame += size;
                }
            }
        }
        self.frame = self.frame.next_multiple_of(16);
        Ok(())
    }

    // ------------------------------------------------------------ akış çizgesi

    fn flow(&mut self) -> R<()> {
        let f = self.f;
        let ids: HashMap<&str, usize> = f.blocks.iter().enumerate().map(|(i, b)| (b.0, i)).collect();
        for b in &f.blocks {
            let last = b.1.last().ok_or("boş blok")?;
            let mut v = vec![];
            if last.starts_with("br ") || last.starts_with("switch ") {
                for x in last.split("label %").skip(1) {
                    let n = x.split([',', ' ', ']']).next().unwrap();
                    v.push(*ids.get(n).ok_or_else(|| format!("etiket yok: {n}"))?);
                }
            }
            self.succ.push(v);
        }
        let n = f.blocks.len();
        // Ters son sıra (yinelemeli DFS).
        let (mut post, mut seen, mut st) = (vec![], vec![false; n], vec![(0usize, 0usize)]);
        seen[0] = true;
        while let Some((b, i)) = st.pop() {
            if let Some(&s) = self.succ[b].get(i) {
                st.push((b, i + 1));
                if !std::mem::replace(&mut seen[s], true) {
                    st.push((s, 0));
                }
            } else {
                post.push(b);
            }
        }
        post.reverse();
        self.rpo = vec![usize::MAX; n];
        post.iter().enumerate().for_each(|(i, b)| self.rpo[*b] = i);
        let mut preds: Vec<Vec<usize>> = vec![vec![]; n];
        for &b in &post {
            for &s in &self.succ[b] {
                preds[s].push(b);
            }
        }
        // Baskın düğümler (Cooper-Harvey-Kennedy).
        let mut dom = vec![usize::MAX; n];
        dom[0] = 0;
        let mut ch = true;
        while ch {
            ch = false;
            for &b in post.iter().skip(1) {
                let mut d = usize::MAX;
                for &p in &preds[b] {
                    if dom[p] == usize::MAX {
                        continue;
                    }
                    if d == usize::MAX {
                        d = p;
                        continue;
                    }
                    let (mut x, mut y) = (p, d);
                    while x != y {
                        while self.rpo[x] > self.rpo[y] {
                            x = dom[x];
                        }
                        while self.rpo[y] > self.rpo[x] {
                            y = dom[y];
                        }
                    }
                    d = x;
                }
                if dom[b] != d {
                    dom[b] = d;
                    ch = true;
                }
            }
        }
        self.merge = vec![false; n];
        self.header = vec![false; n];
        self.kids = vec![vec![]; n];
        let mut reducible = true;
        for &b in &post {
            let fw = preds[b].iter().filter(|p| self.rpo[**p] < self.rpo[b]).count();
            self.merge[b] = fw > 1;
            for &p in preds[b].iter().filter(|p| self.rpo[**p] >= self.rpo[b]) {
                self.header[b] = true;
                let mut x = p;
                while x != b && x != 0 {
                    x = dom[x];
                }
                reducible &= x == b;
            }
            if b != 0 {
                self.kids[dom[b]].push(b);
            }
        }
        for k in &mut self.kids {
            k.sort_by_key(|b| std::cmp::Reverse(self.rpo[*b]));
        }
        if !reducible {
            let pc = self.local(0x7f);
            self.dispatch = Some(pc);
        }
        Ok(())
    }

    fn run(mut self) -> R<Vec<u8>> {
        // Giriş: çerçeve ayır, taşmayı denetle.
        if self.frame > 0 {
            self.o.extend([0x23, 0, 0x41]);
            sleb(&mut self.o, self.frame as i64);
            self.o.extend([0x6b, 0x22]);
            leb(&mut self.o, self.fp as u64);
            self.o.extend([0x24, 0]);
            self.get(self.fp);
            self.o.push(0x41);
            sleb(&mut self.o, self.low as i64);
            self.o.extend([0x48, 0x04, 0x40]);
            let i = self.m.fns["y_stack_overflow"].0;
            self.call(i);
            self.o.extend([0x00, 0x0b]);
        }
        if self.dispatch.is_some() {
            self.dispatched()?;
        } else {
            self.tree(0)?;
        }
        self.o.extend([0x00, 0x0b]);
        let mut b = vec![];
        leb(&mut b, self.locals.len() as u64);
        for t in &self.locals {
            b.extend([1, *t]);
        }
        b.extend(self.o);
        Ok(b)
    }
    fn dispatched(&mut self) -> R<()> {
        let live: Vec<usize> = (0..self.succ.len()).filter(|b| self.rpo[*b] != usize::MAX).collect();
        let pc = self.dispatch.unwrap();
        self.o.extend([0x03, 0x40]);
        self.ctx.push(Some(usize::MAX));
        for _ in &live {
            self.o.extend([0x02, 0x40]);
            self.ctx.push(None);
        }
        self.get(pc);
        self.o.push(0x0e);
        leb(&mut self.o, live.len() as u64);
        for b in 0..self.succ.len() {
            if let Some(i) = live.iter().position(|x| *x == b) {
                debug_assert!(i < live.len());
                leb(&mut self.o, i as u64);
            }
        }
        leb(&mut self.o, 0);
        for (i, b) in live.iter().enumerate() {
            self.o.push(0x0b);
            self.ctx.pop();
            // pc, canlı blokların sırasıdır.
            let _ = i;
            self.block(*b)?;
        }
        self.o.push(0x0b);
        self.ctx.pop();
        Ok(())
    }
    /// Ramsey (2022), "Beyond Relooper": baskınlık ağacından yapısal akış.
    fn tree(&mut self, b: usize) -> R<()> {
        if self.header[b] {
            self.o.extend([0x03, 0x40]);
            self.ctx.push(Some(b));
        }
        let ys: Vec<usize> = self.kids[b].iter().copied().filter(|k| self.merge[*k]).collect();
        for y in &ys {
            self.o.extend([0x02, 0x40]);
            self.ctx.push(Some(*y));
        }
        self.block(b)?;
        for y in ys.iter().rev() {
            self.o.push(0x0b);
            self.ctx.pop();
            self.tree(*y)?;
        }
        if self.header[b] {
            self.o.push(0x0b);
            self.ctx.pop();
        }
        Ok(())
    }
    fn branch(&mut self, from: usize, to: usize) -> R<()> {
        if let Some(pc) = self.dispatch {
            let i = (0..to).filter(|b| self.rpo[*b] != usize::MAX).count();
            self.o.push(0x41);
            sleb(&mut self.o, i as i64);
            self.set(pc);
            self.o.push(0x0c);
            let d = self.ctx.len() - 1;
            leb(&mut self.o, d as u64);
            return Ok(());
        }
        if self.rpo[to] <= self.rpo[from] || self.merge[to] {
            let d = self.ctx.iter().rev().position(|c| *c == Some(to)).ok_or("dal hedefi açık değil")?;
            self.o.push(0x0c);
            leb(&mut self.o, d as u64);
            return Ok(());
        }
        self.tree(to)
    }
    fn block(&mut self, b: usize) -> R<()> {
        let f = self.f;
        let (last, body) = f.blocks[b].1.split_last().unwrap();
        for l in body {
            self.ins(l).map_err(|e| format!("{e} [{l}]"))?;
        }
        let s = self.succ[b].clone();
        if *last == "unreachable" {
            self.o.push(0x00);
        } else if let Some(r) = last.strip_prefix("ret ") {
            let (t, v) = take_ty(r)?;
            if t != T::Void {
                self.val(t, v)?;
            }
            if self.frame > 0 {
                self.get(self.fp);
                self.o.push(0x41);
                sleb(&mut self.o, self.frame as i64);
                self.o.extend([0x6a, 0x24, 0]);
            }
            self.o.push(0x0f);
        } else if let Some(r) = last.strip_prefix("br i1 ") {
            self.val(T::I(1), r.split(',').next().unwrap())?;
            self.when(b, s[0])?;
            self.branch(b, s[1])?;
        } else if last.starts_with("br ") {
            self.branch(b, s[0])?;
        } else if let Some(r) = last.strip_prefix("switch ") {
            // switch T v, label %d [ T c, label %x ... ]
            let (t, r) = take_ty(r)?;
            let (v, r) = r.split_once(',').ok_or("switch")?;
            let cases = &r[r.find('[').ok_or("switch")? + 1..];
            for (i, c) in cases.split(", label").enumerate().take(s.len() - 1) {
                let c = c.trim_end().rsplit(' ').next().unwrap();
                self.val(t, v)?;
                self.val(t, c)?;
                self.o.push(if t.wide() { 0x51 } else { 0x46 });
                self.when(b, s[i + 1])?;
            }
            self.branch(b, s[0])?;
        } else {
            return Err(format!("bilinmeyen sonlandırıcı: {last}"));
        }
        Ok(())
    }
    fn when(&mut self, b: usize, to: usize) -> R<()> {
        self.o.extend([0x04, 0x40]);
        self.ctx.push(None);
        self.branch(b, to)?;
        self.ctx.pop();
        self.o.push(0x0b);
        Ok(())
    }

    // ------------------------------------------------------------ değerler

    fn get(&mut self, i: u32) {
        self.o.push(0x20);
        leb(&mut self.o, i as u64);
    }
    fn set(&mut self, i: u32) {
        self.o.push(0x21);
        leb(&mut self.o, i as u64);
    }
    fn call(&mut self, i: u32) {
        self.o.push(0x10);
        leb(&mut self.o, i as u64);
    }
    fn int(&mut self, t: T, n: i64) {
        if t.wide() {
            self.o.push(0x42);
            sleb(&mut self.o, n);
        } else {
            self.o.push(0x41);
            sleb(&mut self.o, t.mask().map_or(n as i32 as i64, |m| n & m));
        }
    }
    fn val(&mut self, t: T, v: &str) -> R<()> {
        if v.starts_with('%') {
            if let Some((i, _)) = self.vars.get(v) {
                self.get(*i);
            } else if let Some((b, off)) = self.addrs.get(v).copied() {
                match b {
                    Base::Frame => {
                        self.get(self.fp);
                        self.o.push(0x41);
                        sleb(&mut self.o, off as i64);
                        self.o.extend([0x6a, 0xad]);
                    }
                    Base::Local(l) => {
                        self.get(l);
                        self.int(T::Ptr, off as i64);
                        self.o.push(0x7c);
                    }
                }
            } else if self.f.blocks[0].1.iter().any(|l| l.starts_with(v) && l.contains("= alloca")) {
                self.int(T::Ptr, 16);
            } else {
                return Err(format!("tanımsız değer {v}"));
            }
            return Ok(());
        }
        if let Some(n) = v.strip_prefix('@') {
            let x = match self.m.globals.get(n) {
                Some(a) => *a,
                None => {
                    let f = self.m.fns.get(n).ok_or_else(|| format!("tanımsız {v}"))?.0;
                    self.m.slot(f)
                }
            };
            self.int(T::Ptr, x as i64);
            return Ok(());
        }
        match t {
            T::F64 | T::F32 => {
                let x = match v.strip_prefix("0x") {
                    Some(h) => f64::from_bits(u64::from_str_radix(h, 16).map_err(|e| e.to_string())?),
                    None => v.parse().map_err(|_| format!("sayı: {v}"))?,
                };
                if t == T::F64 {
                    self.o.push(0x44);
                    self.o.extend(x.to_le_bytes());
                } else {
                    self.o.push(0x43);
                    self.o.extend((x as f32).to_le_bytes());
                }
            }
            _ => {
                let n = match v {
                    "null" | "false" | "undef" | "poison" => 0,
                    "true" => 1,
                    _ => v.parse::<i64>().or_else(|_| v.parse::<u64>().map(|x| x as i64)).map_err(|_| format!("sabit: {v}"))?,
                };
                self.int(t, n);
            }
        }
        Ok(())
    }
    /// Dar tamsayıyı işaretli olarak genişletir (yığında i32 kalır).
    fn sx(&mut self, t: T) {
        match t {
            T::I(8) => self.o.push(0xc0),
            T::I(16) => self.o.push(0xc1),
            T::I(1) => {
                self.o.extend([0x41, 0x1f, 0x74, 0x41, 0x1f, 0x75]);
            }
            _ => {}
        }
    }
    fn norm(&mut self, t: T) {
        if let Some(m) = t.mask() {
            self.o.push(0x41);
            sleb(&mut self.o, m);
            self.o.push(0x71);
        }
    }
    fn def(&mut self, n: &'a str, t: T) {
        let i = self.local(t.val());
        self.vars.insert(n, (i, t));
        self.set(i);
    }
    /// Adresi i32 olarak yığına koyar, bellek komutunun sabit kaymasını döndürür.
    fn addr(&mut self, p: &str) -> R<u32> {
        if let Some((b, off)) = self.addrs.get(p).copied() {
            match b {
                Base::Frame => self.get(self.fp),
                Base::Local(l) => {
                    self.get(l);
                    self.o.push(0xa7);
                }
            }
            return Ok(off);
        }
        self.val(T::Ptr, p)?;
        self.o.push(0xa7);
        Ok(0)
    }
    fn mem(&mut self, load: bool, t: T, off: u32) {
        let (op, al) = match (t, load) {
            (T::I(1 | 8), true) => (0x2d, 0),
            (T::I(16), true) => (0x2f, 1),
            (T::I(32), true) => (0x28, 2),
            (T::I(_) | T::Ptr, true) => (0x29, 3),
            (T::F64, true) => (0x2b, 3),
            (_, true) => (0x2a, 2),
            (T::I(1 | 8), false) => (0x3a, 0),
            (T::I(16), false) => (0x3b, 1),
            (T::I(32), false) => (0x36, 2),
            (T::I(_) | T::Ptr, false) => (0x37, 3),
            (T::F64, false) => (0x39, 3),
            (_, false) => (0x38, 2),
        };
        // Hizalama yalnızca ipucudur; 0 (bir bayt) her zaman geçerlidir.
        let _ = al;
        self.o.extend([op, 0]);
        leb(&mut self.o, off as u64);
    }

    // ------------------------------------------------------------ komutlar

    fn ins(&mut self, l: &'a str) -> R<()> {
        if let Some(r) = l.strip_prefix("store ") {
            let r = r.strip_prefix("atomic ").unwrap_or(r);
            let (t, r) = take_ty(r)?;
            let (v, p) = r.split_once(", ptr ").ok_or("store")?;
            let p = p.split([' ', ',']).next().unwrap();
            if let Some((i, _)) = self.regs.get(p).copied() {
                self.val(t, v)?;
                self.set(i);
                return Ok(());
            }
            let off = self.addr(p)?;
            self.val(t, v)?;
            self.mem(false, t, off);
            return Ok(());
        }
        if let Some(r) = l.strip_prefix("call ") {
            return self.calls(None, r);
        }
        let (n, r) = l.split_once(" = ").ok_or("bilinmeyen komut")?;
        let (op, r) = r.split_once(' ').ok_or("bilinmeyen komut")?;
        match op {
            "alloca" => {}
            "call" => self.calls(Some(n), r)?,
            "load" => {
                let (t, r) = take_ty(r.strip_prefix("atomic ").unwrap_or(r))?;
                let p = r.trim_start_matches([',', ' ']).strip_prefix("ptr ").ok_or("load")?.split([' ', ',']).next().unwrap();
                if let Some((i, _)) = self.regs.get(p).copied() {
                    self.get(i);
                } else {
                    let off = self.addr(p)?;
                    self.mem(true, t, off);
                }
                self.def(n, t);
            }
            "getelementptr" => {
                let r = r.trim_start_matches("inbounds ");
                let (size, r) = match r.strip_prefix('[').and_then(|r| r.split_once(" x i8]")) {
                    Some((n, r)) => (n.parse::<i64>().map_err(|_| "gep")?, r),
                    None => {
                        let (t, r) = take_ty(r)?;
                        let size = match t {
                            T::I(k) => k as i64 / 8,
                            T::F32 => 4,
                            _ => 8,
                        };
                        (size, r)
                    }
                };
                let (p, i) = r.trim_start_matches([',', ' ']).trim_start_matches("ptr ").split_once(", i64 ").ok_or("gep")?;
                if let Some(k) = i.parse::<i64>().ok().and_then(|k| u32::try_from(k * size).ok()).filter(|k| *k < 1 << 30) {
                    let a = match (self.addrs.get(p), self.vars.get(p)) {
                        (Some((b, o)), _) => Some((*b, o + k)),
                        (None, Some((l, _))) => Some((Base::Local(*l), k)),
                        _ => None,
                    };
                    if let Some(a) = a {
                        self.addrs.insert(n, a);
                        return Ok(());
                    }
                }
                self.val(T::Ptr, p)?;
                self.val(T::I(64), i)?;
                if size != 1 {
                    self.int(T::I(64), size);
                    self.o.push(0x7e);
                }
                self.o.push(0x7c);
                self.def(n, T::Ptr);
            }
            "icmp" => {
                let (c, r) = r.split_once(' ').ok_or("icmp")?;
                let (t, r) = take_ty(r)?;
                let (a, b) = r.split_once(", ").ok_or("icmp")?;
                let signed = c.starts_with('s');
                for x in [a, b] {
                    self.val(t, x)?;
                    if signed {
                        self.sx(t);
                    }
                }
                let i = ["eq", "ne", "slt", "ult", "sgt", "ugt", "sle", "ule", "sge", "uge"].iter().position(|x| *x == c).ok_or("icmp")?;
                self.o.push(if t.wide() { 0x51 } else { 0x46 } + i as u8);
                self.def(n, T::I(1));
            }
            "fcmp" => {
                let (c, r) = r.split_once(' ').ok_or("fcmp")?;
                let (t, r) = take_ty(r)?;
                let (a, b) = r.split_once(", ").ok_or("fcmp")?;
                self.val(t, a)?;
                self.val(t, b)?;
                let i = ["oeq", "une", "olt", "ogt", "ole", "oge"].iter().position(|x| *x == c).ok_or("fcmp")?;
                self.o.push(if t == T::F64 { 0x61 } else { 0x5b } + i as u8);
                self.def(n, T::I(1));
            }
            "add" | "sub" | "mul" | "sdiv" | "udiv" | "srem" | "urem" | "and" | "or" | "xor" | "shl" | "lshr" | "ashr" => {
                let (t, r) = take_ty(r)?;
                let (a, b) = r.split_once(", ").ok_or("işlem")?;
                let signed = matches!(op, "sdiv" | "srem" | "ashr");
                for x in [a, b] {
                    self.val(t, x)?;
                    if signed {
                        self.sx(t);
                    }
                }
                let i = ["add", "sub", "mul", "sdiv", "udiv", "srem", "urem", "and", "or", "xor", "shl", "ashr", "lshr"].iter().position(|x| *x == op).unwrap();
                self.o.push(if t.wide() { 0x7c } else { 0x6a } + i as u8);
                self.norm(t);
                self.def(n, t);
            }
            "fadd" | "fsub" | "fmul" | "fdiv" | "frem" => {
                let (t, r) = take_ty(r)?;
                let (a, b) = r.split_once(", ").ok_or("işlem")?;
                let widen = op == "frem" && t == T::F32;
                for x in [a, b] {
                    self.val(t, x)?;
                    if widen {
                        self.o.push(0xbb);
                    }
                }
                if op == "frem" {
                    let i = self.m.fns["fmod"].0;
                    self.call(i);
                    if widen {
                        self.o.push(0xb6);
                    }
                } else {
                    let i = ["fadd", "fsub", "fmul", "fdiv"].iter().position(|x| *x == op).unwrap();
                    self.o.push(if t == T::F64 { 0xa0 } else { 0x92 } + i as u8);
                }
                self.def(n, t);
            }
            "fneg" => {
                let (t, v) = take_ty(r)?;
                self.val(t, v)?;
                self.o.push(if t == T::F64 { 0x9a } else { 0x8c });
                self.def(n, t);
            }
            "trunc" | "zext" | "sext" | "ptrtoint" | "inttoptr" | "bitcast" | "sitofp" | "uitofp" | "fptrunc" | "fpext" => {
                let (a, r) = take_ty(r)?;
                let (v, b) = r.split_once(" to ").ok_or("dönüşüm")?;
                let b = ty(b.trim())?;
                self.val(a, v)?;
                match op {
                    "trunc" => {
                        if a.wide() {
                            self.o.push(0xa7);
                        }
                        self.norm(b);
                    }
                    "zext" if b.wide() => self.o.push(0xad),
                    "sext" => {
                        self.sx(a);
                        if b.wide() {
                            self.o.push(0xac);
                        } else {
                            self.norm(b);
                        }
                    }
                    "bitcast" => self.o.push(match (a, b) {
                        (T::F64, _) => 0xbd,
                        (T::F32, _) => 0xbc,
                        (_, T::F64) => 0xbf,
                        (_, T::F32) => 0xbe,
                        _ => return Err("bitcast".into()),
                    }),
                    "sitofp" | "uitofp" => {
                        let s = op == "sitofp";
                        if s {
                            self.sx(a);
                        }
                        let base = if b == T::F64 { 0xb7 } else { 0xb2 };
                        self.o.push(base + if a.wide() { 2 } else { 0 } + !s as u8);
                    }
                    "fptrunc" => self.o.push(0xb6),
                    "fpext" => self.o.push(0xbb),
                    _ => {}
                }
                self.def(n, b);
            }
            "extractvalue" => {
                let (t, r) = take_ty(r)?;
                let T::Pair(k) = t else { return Err("extractvalue".into()) };
                let (v, i) = r.split_once(", ").ok_or("extractvalue")?;
                let (base, _) = *self.vars.get(v).ok_or("extractvalue")?;
                let x = if i == "0" { (base, T::I(k)) } else { (base + 1, T::I(1)) };
                self.vars.insert(n, x);
            }
            "atomicrmw" => {
                // Tek iş parçacığı: sıradan oku-topla-yaz.
                let (p, r) = r.strip_prefix("add ptr ").and_then(|r| r.split_once(", i64 ")).ok_or("atomicrmw")?;
                let v = r.split(' ').next().unwrap();
                let off = self.addr(p)?;
                self.mem(true, T::I(64), off);
                self.def(n, T::I(64));
                let off = self.addr(p)?;
                self.val(T::I(64), n)?;
                self.val(T::I(64), v)?;
                self.o.push(0x7c);
                self.mem(false, T::I(64), off);
            }
            "cmpxchg" => {
                let r = r.strip_prefix("ptr ").ok_or("cmpxchg")?;
                let mut it = r.split(", i64 ");
                let (p, a, b) = (it.next().unwrap(), it.next().ok_or("cmpxchg")?, it.next().ok_or("cmpxchg")?.split(' ').next().unwrap());
                let (x, ok) = (self.local(0x7e), self.local(0x7f));
                let off = self.addr(p)?;
                self.mem(true, T::I(64), off);
                self.set(x);
                self.get(x);
                self.val(T::I(64), a)?;
                self.o.push(0x51);
                self.set(ok);
                self.get(ok);
                self.o.extend([0x04, 0x40]);
                let off = self.addr(p)?;
                self.val(T::I(64), b)?;
                self.mem(false, T::I(64), off);
                self.o.push(0x0b);
                self.vars.insert(n, (x, T::Pair(64)));
            }
            _ => return Err("bilinmeyen komut".into()),
        }
        Ok(())
    }

    fn calls(&mut self, n: Option<&'a str>, r: &'a str) -> R<()> {
        let (ret, r) = take_ty(r)?;
        let r = r.trim_start_matches("signext ").trim_start_matches("zeroext ");
        let (f, a) = r.split_once('(').ok_or("call")?;
        let a = args(&a[..a.rfind(')').ok_or("call")?])?;
        if let Some(x) = f.strip_prefix("@llvm.") {
            return self.intrinsic(n, ret, x, &a);
        }
        let narrow = f.strip_prefix('@').is_some_and(|x| NARROW.contains(&x));
        for (t, v, sx) in &a {
            self.val(*t, v)?;
            if *sx {
                self.sx(*t);
            }
            if narrow && t.wide() {
                self.o.push(0xa7);
            }
        }
        if let Some(x) = f.strip_prefix('@') {
            let i = self.m.fns.get(x).ok_or_else(|| format!("tanımsız fonksiyon {x}"))?.0;
            self.call(i);
        } else {
            let ps: Vec<T> = a.iter().map(|x| x.0).collect();
            let t = self.m.sig(&ps, ret, false);
            self.val(T::Ptr, f)?;
            self.o.extend([0xa7, 0x11]);
            leb(&mut self.o, t as u64);
            self.o.push(0);
        }
        if ret != T::Void {
            if narrow && ret.wide() {
                self.o.push(0xad);
            }
            // Dışarıdan gelen dar sonuçların üst bitleri belirsizdir.
            self.norm(ret);
            match n {
                Some(n) => self.def(n, ret),
                None => self.o.push(0x1a),
            }
        }
        Ok(())
    }

    fn intrinsic(&mut self, n: Option<&'a str>, ret: T, f: &str, a: &[Arg<'a>]) -> R<()> {
        if f.starts_with("memcpy") || f.starts_with("memmove") {
            for x in &a[..3] {
                self.val(x.0, x.1)?;
                self.o.push(0xa7);
            }
            self.o.extend([0xfc, 10, 0, 0]);
            return Ok(());
        }
        let n = n.ok_or("yerleşik")?;
        if let Some(r) = f.strip_prefix("fpto") {
            let s = r.starts_with('s');
            self.val(a[0].0, a[0].1)?;
            let base = if ret.wide() { 4 } else { 0 } + if a[0].0 == T::F64 { 2 } else { 0 } + !s as u8;
            self.o.extend([0xfc, base]);
            if let T::I(k @ (8 | 16)) = ret {
                // 32 bite doyurulmuş değer dar aralığa sıkıştırılır.
                let (lo, hi) = if s { (-(1i64 << (k - 1)), (1i64 << (k - 1)) - 1) } else { (0, (1i64 << k) - 1) };
                let x = self.local(0x7f);
                for (lim, cmp) in [(hi, if s { 0x4a } else { 0x4b }), (lo, if s { 0x48 } else { 0x49 })] {
                    self.set(x);
                    self.o.push(0x41);
                    sleb(&mut self.o, lim);
                    self.get(x);
                    self.get(x);
                    self.o.push(0x41);
                    sleb(&mut self.o, lim);
                    self.o.extend([cmp, 0x1b]);
                }
                self.norm(ret);
            }
            self.def(n, ret);
            return Ok(());
        }
        let T::Pair(k) = ret else { return Err(format!("yerleşik {f}")) };
        let (s, op) = (f.starts_with('s'), &f[1..4]);
        let opi = ["add", "sub", "mul"].iter().position(|x| *x == op).ok_or("taşma")? as u8;
        let (r, c) = (self.local(T::I(k).val()), self.local(0x7f));
        self.vars.insert(n, (r, ret));
        let (x, y) = (self.local(0x7e), self.local(0x7e));
        for (v, l) in [(a[0], x), (a[1], y)] {
            self.val(v.0, v.1)?;
            if k < 64 {
                if s {
                    self.sx(v.0);
                }
                self.o.push(if s { 0xac } else { 0xad });
            }
            self.set(l);
        }
        self.get(x);
        self.get(y);
        self.o.push(0x7c + opi);
        if k < 64 {
            // 64 bitte hesapla, geri genişletince değişiyorsa taşmıştır.
            let w = self.local(0x7e);
            self.set(w);
            self.get(w);
            self.o.push(0xa7);
            self.norm(T::I(k));
            self.set(r);
            self.get(r);
            if s {
                self.sx(T::I(k));
            }
            self.o.push(if s { 0xac } else { 0xad });
            self.get(w);
            self.o.push(0x52);
            self.set(c);
            return Ok(());
        }
        self.set(r);
        match (s, opi) {
            (true, 0) | (true, 1) => {
                // add: (x^r)&(y^r) < 0; sub: (x^y)&(x^r) < 0
                let (p, q) = if opi == 0 { ((x, r), (y, r)) } else { ((x, y), (x, r)) };
                for (u, v) in [p, q] {
                    self.get(u);
                    self.get(v);
                    self.o.push(0x85);
                }
                self.o.extend([0x83, 0x42, 0, 0x53]);
            }
            (false, 0) => {
                self.get(r);
                self.get(x);
                self.o.push(0x54);
            }
            (false, 1) => {
                self.get(x);
                self.get(y);
                self.o.push(0x54);
            }
            _ => {
                // İki yanı da 32 bite sığıyorsa taşamaz; yoksa bölerek denetle.
                for v in [x, y] {
                    self.get(v);
                    self.get(v);
                    self.o.extend(if s { [0xa7, 0xac] } else { [0xa7, 0xad] });
                    self.o.push(0x52);
                }
                self.o.extend([0x72, 0x04, 0x7f]);
                self.get(x);
                self.o.extend([0x50, 0x04, 0x7f, 0x41, 0, 0x05]);
                if s {
                    // -1 * MIN bölmede tuzak olur; ayrı ele al.
                    self.get(x);
                    self.o.extend([0x42, 0x7f, 0x51, 0x04, 0x7f]);
                    self.get(y);
                    self.int(T::I(64), i64::MIN);
                    self.o.extend([0x51, 0x05]);
                }
                self.get(r);
                self.get(x);
                self.o.push(if s { 0x7f } else { 0x80 });
                self.get(y);
                self.o.push(0x52);
                if s {
                    self.o.push(0x0b);
                }
                self.o.extend([0x0b, 0x05, 0x41, 0, 0x0b]);
            }
        }
        self.set(c);
        Ok(())
    }
}
