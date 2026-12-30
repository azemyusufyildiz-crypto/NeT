use std::fmt::{Display, Write};
fn fib(n: i64) -> i64 { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }
fn collatz(limit: i64) -> i64 {
    let (mut best, mut at) = (0, 0);
    for i in 1..limit {
        let (mut x, mut n) = (i, 0);
        while x != 1 { x = if x % 2 == 0 { x / 2 } else { 3 * x + 1 }; n += 1 }
        if n > best { best = n; at = i }
    }
    at
}
fn place(n: i64, cols: i64, d1: i64, d2: i64) -> i64 {
    let all = (1 << n) - 1;
    if cols == all { return 1 }
    let mut free = all & !(cols | d1 | d2);
    let mut count = 0;
    while free != 0 {
        let bit = free & -free;
        free ^= bit;
        count += place(n, cols | bit, (d1 | bit) << 1, (d2 | bit) >> 1);
    }
    count
}
fn mandel(n: i64) -> i64 {
    let mut total = 0;
    for y in 0..n { for x in 0..n {
        let cr = 3.0 * (x as f64) / (n as f64) - 2.0;
        let ci = 2.0 * (y as f64) / (n as f64) - 1.0;
        let (mut a, mut b, mut k) = (0.0f64, 0.0f64, 0);
        while k < 100 && a * a + b * b < 4.0 { let t = a * a - b * b + cr; b = 2.0 * a * b + ci; a = t; k += 1 }
        total += k;
    } }
    total
}
struct Tree { left: Option<Box<Tree>>, right: Option<Box<Tree>> }
fn make(d: i64) -> Tree {
    if d == 0 { return Tree { left: None, right: None } }
    Tree { left: Some(Box::new(make(d - 1))), right: Some(Box::new(make(d - 1))) }
}
fn size(t: &Tree) -> i64 {
    let l = match &t.left { Some(x) => size(x), None => 0 };
    let r = match &t.right { Some(x) => size(x), None => 0 };
    1 + l + r
}
fn distance(a: &Vec<u8>, b: &Vec<u8>) -> i64 {
    let mut row: Vec<i64> = (0..=b.len() as i64).collect();
    for i in 0..a.len() {
        let mut diag = row[0];
        row[0] = i as i64 + 1;
        for j in 0..b.len() {
            let up = row[j + 1];
            let cost = if a[i] == b[j] { diag } else { 1 + diag.min(up).min(row[j]) };
            diag = up;
            row[j + 1] = cost;
        }
    }
    row[b.len()]
}
fn bfs(n: i64) -> i64 {
    let mut dist = vec![-1i64; (n * n) as usize];
    let mut queue = vec![0i64];
    dist[0] = 0;
    let mut head = 0;
    while head < queue.len() {
        let p = queue[head];
        head += 1;
        let (x, y) = (p % n, p / n);
        let d = dist[p as usize] + 1;
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (a, b) = (x + dx, y + dy);
            if a < 0 || b < 0 || a >= n || b >= n || (a * 7 + b * 13) % 5 == 0 && a % 3 != 0 { continue }
            let q = b * n + a;
            if dist[q as usize] < 0 { dist[q as usize] = d; queue.push(q) }
        }
    }
    queue.len() as i64
}
fn hash(n: i64) -> u64 {
    let mut h = 14695981039346656037u64;
    for i in 0..n { h = (h ^ (i & 255) as u64).wrapping_mul(1099511628211); h ^= h >> 29 }
    h
}
trait Shape { fn area(&self) -> i64; }
struct Square { a: i64 }
struct Rect { a: i64, b: i64 }
struct Tri { a: i64, b: i64 }
impl Shape for Square { fn area(&self) -> i64 { self.a * self.a } }
impl Shape for Rect { fn area(&self) -> i64 { self.a * self.b } }
impl Shape for Tri { fn area(&self) -> i64 { self.a * self.b / 2 } }
fn shapes(n: i64) -> i64 {
    let mut l: Vec<Box<dyn Shape>> = vec![];
    for i in 0..n {
        match i * 7 % 3 {
            0 => l.push(Box::new(Square { a: i % 10 })),
            1 => l.push(Box::new(Rect { a: i % 10, b: 3 })),
            _ => l.push(Box::new(Tri { a: i % 10, b: 4 })),
        }
    }
    let mut sum = 0;
    for _ in 0..20 { for s in &l { sum += s.area() } }
    sum
}
fn numbers(n: i64) -> i64 {
    let mut s = String::new();
    for i in 0..n { write!(s, "{}", i * 37 % 100003).unwrap(); s.push_str(",") }
    s.split(',').map(|p| p.parse::<i64>().unwrap_or(0)).sum()
}
fn run<T: Display>(name: &str, f: impl Fn() -> T) {
    let t = std::time::Instant::now();
    let r = f();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("{name} {r}");
    eprintln!("{name} {ms:.0} ms");
}
fn main() {
    run("fib", || fib(38));
    run("collatz", || collatz(1000000));
    run("queens", || place(12, 0, 0, 0));
    run("mandel", || mandel(700));
    run("tree", || (0..20).map(|_| size(&make(16))).sum::<i64>());
    let a: Vec<u8> = (0..3000i64).map(|i| (i * i % 26) as u8).collect();
    let b: Vec<u8> = (0..3000i64).map(|i| (i * 7 % 26) as u8).collect();
    run("edit", || distance(&a, &b));
    run("bfs", || bfs(1500));
    run("hash", || hash(60000000));
    run("dyn", || shapes(500000));
    run("text", || numbers(1000000));
}
