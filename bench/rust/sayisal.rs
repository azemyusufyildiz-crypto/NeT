#[derive(Clone, Copy)]
struct B { x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64, m: f64 }
fn nbody(steps: i64) -> f64 {
    let mut b = vec![
        B { x: 0.0, y: 0.0, z: 0.0, vx: 0.0, vy: 0.0, vz: 0.0, m: 39.47 },
        B { x: 4.84, y: -1.16, z: -0.10, vx: 0.6, vy: 2.8, vz: -0.02, m: 0.037 },
        B { x: 8.34, y: 4.12, z: -0.4, vx: -1.01, vy: 1.8, vz: 0.008, m: 0.011 },
        B { x: 12.89, y: -15.11, z: -0.22, vx: 1.08, vy: 0.86, vz: -0.01, m: 0.0017 },
    ];
    for _ in 0..steps {
        for i in 0..4 { for j in i + 1..4 {
            let (p, q) = (b[i], b[j]);
            let (dx, dy, dz) = (p.x - q.x, p.y - q.y, p.z - q.z);
            let d2 = dx * dx + dy * dy + dz * dz;
            let mag = 0.001 / (d2 * d2.sqrt());
            b[i].vx -= dx * q.m * mag; b[i].vy -= dy * q.m * mag; b[i].vz -= dz * q.m * mag;
            b[j].vx += dx * p.m * mag; b[j].vy += dy * p.m * mag; b[j].vz += dz * p.m * mag;
        } }
        for p in &mut b { p.x += 0.001 * p.vx; p.y += 0.001 * p.vy; p.z += 0.001 * p.vz }
    }
    b[0].x
}
fn sieve(n: usize) -> usize {
    let mut s = vec![true; n + 1];
    let mut i = 2;
    while i * i <= n { if s[i] { let mut j = i * i; while j <= n { s[j] = false; j += i } } i += 1 }
    (2..=n).filter(|i| s[*i]).count()
}
fn matmul(n: usize) -> f64 {
    let a: Vec<f64> = (0..n * n).map(|i| (i % 7) as f64).collect();
    let b: Vec<f64> = (0..n * n).map(|i| (i % 5) as f64).collect();
    let mut c = vec![0.0; n * n];
    for i in 0..n { for k in 0..n { let x = a[i * n + k]; for j in 0..n { c[i * n + j] += x * b[k * n + j] } } }
    c.iter().sum()
}
fn main() {
    let t = std::time::Instant::now(); println!("nbody {:.9}", nbody(3000000)); eprintln!("nbody  {} ms", t.elapsed().as_millis());
    let t = std::time::Instant::now(); println!("sieve {}", sieve(20000000)); eprintln!("sieve  {} ms", t.elapsed().as_millis());
    let t = std::time::Instant::now(); println!("matmul {:?}", matmul(400)); eprintln!("matmul {} ms", t.elapsed().as_millis());
}
