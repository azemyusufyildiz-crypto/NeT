// sirala.nt'nin eşi: aynı girdi, `slice::sort` (kararlı, driftsort).
// `--cfg ayni` ile NeT'in algoritmasının Rust çevirisini kullanır.
#[cfg(ayni)]
mod ayni;
struct Lcg(i64);
impl Lcg {
    fn next(&mut self) -> i64 {
        self.0 = (self.0 * 1103515245 + 12345) % 2147483648;
        self.0
    }
}
fn uret(tur: &str, n: i64, r: &mut Lcg) -> Vec<i64> {
    let mut l = Vec::with_capacity(n as usize);
    match tur {
        "rastgele" => for _ in 0..n { l.push(r.next()) },
        "sirali" => for i in 0..n { l.push(i) },
        "ters" => for i in 0..n { l.push(n - i) },
        "tekrarli" => {
            let mut k = 1;
            while k * k < n { k += 1 }
            for _ in 0..n { l.push(r.next() / 8 % k) }
        }
        "esit" => for _ in 0..n { l.push(r.next() / 8 % 4) },
        "neredeyse" => {
            for i in 0..n { l.push(i) }
            for _ in 0..n / 100 + 1 {
                let a = r.next() / 8 % n;
                let b = r.next() / 8 % n;
                l.swap(a as usize, b as usize);
            }
        }
        _ => panic!("{}", tur),
    }
    l
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: i64 = a[2].parse().unwrap();
    let mut r = Lcg(42);
    let total: i64 = a.get(3).map_or(4000000, |x| x.parse().unwrap());
    let k = (total / n).max(1);
    let mut v: Vec<Vec<i64>> = (0..k).map(|_| uret(&a[1], n, &mut r)).collect();
    let t = std::time::Instant::now();
    for l in &mut v {
        #[cfg(ayni)]
        ayni::sort(l);
        #[cfg(not(ayni))]
        l.sort();
    }
    let ms = t.elapsed().as_secs_f64() * 1e3;
    let mut h = 0;
    for l in &v {
        for i in 1..n as usize { assert!(l[i - 1] <= l[i]) }
        for x in l { h = (h * 31 + x) % 1000000007 }
    }
    let durum = std::fs::read_to_string("/proc/self/status").unwrap();
    let tepe = durum.lines().find_map(|l| l.strip_prefix("VmHWM:")).unwrap();
    println!("{ms} {h} {}", tepe.trim().trim_end_matches(" kB"));
}
