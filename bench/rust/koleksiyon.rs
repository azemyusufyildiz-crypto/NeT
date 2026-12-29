use std::collections::HashMap;
fn main() {
    let t = std::time::Instant::now();
    let mut m: HashMap<i64, i64> = HashMap::new();
    let mut x: i64 = 12345;
    for _ in 0..2000000 { x = (x * 1103515245 + 12345) % 2147483648; *m.entry(x % 500000).or_insert(0) += 1 }
    println!("{}", m.len()); eprintln!("map    {} ms", t.elapsed().as_millis());
    let t = std::time::Instant::now();
    let mut l = Vec::new();
    for _ in 0..1000000 { x = (x * 1103515245 + 12345) % 2147483648; l.push(x) }
    l.sort();
    println!("{}", l[500000]); eprintln!("sort   {} ms", t.elapsed().as_millis());
    let t = std::time::Instant::now();
    let mut w: HashMap<String, i64> = HashMap::new();
    for i in 0..500000 { *w.entry(format!("kelime{}", i % 1000)).or_insert(0) += 1 }
    println!("{}", w.len()); eprintln!("string {} ms", t.elapsed().as_millis());
}
