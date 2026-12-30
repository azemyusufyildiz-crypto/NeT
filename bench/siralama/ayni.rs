//! NeT'in `sort` algoritmasının (std/prelude.base.nt) Rust'a birebir çevirisi. Yalnızca ölçüm
//! içindir: algoritma farkını derleyici farkından ayırır.
use std::ptr::{copy, null, read};

unsafe fn insertion<T, L: FnMut(&T, &T) -> bool>(v: *mut T, from: usize, n: usize, f: &mut L) {
    for j in from..n {
        let x = std::mem::ManuallyDrop::new(read(v.add(j)));
        let mut k = j;
        while k > 0 && f(&x, &*v.add(k - 1)) {
            copy(v.add(k - 1), v.add(k), 1);
            k -= 1;
        }
        copy(&*x, v.add(k), 1);
    }
}
unsafe fn merge_two<T, L: FnMut(&T, &T) -> bool>(src: *const T, dst: *mut T, n: usize, f: &mut L) -> bool {
    let m = n / 2;
    let (mut a, mut b) = (src, src.add(m));
    let (mut ae, mut be) = (src.wrapping_add(m).wrapping_sub(1), src.add(n - 1));
    let (mut d, mut de) = (dst, dst.add(n - 1));
    for _ in 0..m {
        let r = f(&*b, &*a);
        copy(if r { b } else { a }, d, 1);
        b = b.wrapping_add(r as usize);
        a = a.wrapping_add(!r as usize);
        d = d.wrapping_add(1);
        let l = f(&*be, &*ae);
        copy(if l { ae } else { be }, de, 1);
        ae = ae.wrapping_sub(l as usize);
        be = be.wrapping_sub(!l as usize);
        de = de.wrapping_sub(1);
    }
    if n & 1 == 1 {
        let r = a > ae;
        copy(if r { b } else { a }, d, 1);
        b = b.wrapping_add(r as usize);
        a = a.wrapping_add(!r as usize);
    }
    a == ae.wrapping_add(1) && b == be.wrapping_add(1)
}
unsafe fn sort_four<T, L: FnMut(&T, &T) -> bool>(v: *const T, d: *mut T, f: &mut L) {
    let at = |i: usize| v.add(i);
    let c1 = f(&*at(1), &*at(0)) as usize;
    let c2 = f(&*at(3), &*at(2)) as usize;
    let (a, b, c, e) = (at(c1), at(1 - c1), at(2 + c2), at(3 - c2));
    let c3 = f(&*c, &*a);
    let c4 = f(&*e, &*b);
    let lo = if c3 { c } else { a };
    let hi = if c4 { b } else { e };
    let ul = if c3 { a } else if c4 { c } else { b };
    let ur = if c4 { e } else if c3 { b } else { c };
    let c5 = f(&*ur, &*ul);
    copy(lo, d, 1);
    copy(if c5 { ur } else { ul }, d.add(1), 1);
    copy(if c5 { ul } else { ur }, d.add(2), 1);
    copy(hi, d.add(3), 1);
}
unsafe fn sort_small<T, L: FnMut(&T, &T) -> bool>(v: *mut T, t: *mut T, n: usize, f: &mut L) {
    if n < 2 {
        return;
    }
    let m = n / 2;
    for (lo, len) in [(0, m), (m, n - m)] {
        let (from, to) = (v.add(lo), t.add(lo));
        let k = if m >= 8 {
            let tmp = t.add(n);
            sort_four(from, tmp, f);
            sort_four(from.add(4), tmp.add(4), f);
            if !merge_two(tmp, to, 8, f) {
                copy(tmp, to, 8);
            }
            8
        } else if m >= 4 {
            sort_four(from, to, f);
            4
        } else {
            copy(from, to, 1);
            1
        };
        copy(from.add(k), to.add(k), len - k);
        insertion(to, k, len, f);
    }
    if !merge_two(t, v, n, f) {
        copy(t, v, n);
    }
}
unsafe fn median<T, L: FnMut(&T, &T) -> bool>(a: *const T, b: *const T, c: *const T, f: &mut L) -> *const T {
    let x = f(&*a, &*b);
    if x != f(&*a, &*c) {
        return a;
    }
    if f(&*b, &*c) == x { b } else { c }
}
unsafe fn partition<T, L: FnMut(&T, &T) -> bool>(v: *mut T, t: *mut T, n: usize, p: *const T, eq: bool, f: &mut L) -> usize {
    let pivot = std::mem::ManuallyDrop::new(read(p));
    let mut l = 0;
    let mut r = t.add(n - 1);
    let mut i = 0;
    let mut step = |i: usize| {
        let x = v.add(i);
        let left = if eq { !f(&pivot, &*x) } else { f(&*x, &pivot) };
        copy(x, (if left { t } else { r }).wrapping_add(l), 1);
        l += left as usize;
        r = r.wrapping_sub(1);
    };
    while i + 4 <= n {
        for j in 0..4 {
            step(i + j);
        }
        i += 4;
    }
    for i in i..n {
        step(i);
    }
    copy(t, v, l);
    for i in l..n {
        copy(t.add(n - 1 - (i - l)), v.add(i), 1);
    }
    l
}
unsafe fn quick<T, L: FnMut(&T, &T) -> bool>(mut v: *mut T, t: *mut T, mut n: usize, mut depth: u32, mut low: *const T, f: &mut L) {
    while n > 32 {
        if depth == 0 {
            // NeT burada birleştirmeli sıralamaya döner; ölçülen girdiler bu yola girmez.
            panic!("derinlik bitti");
        }
        depth -= 1;
        let e = n / 8;
        let at = |i: usize| v.add(i * e) as *const T;
        let p = if n < 128 {
            median(at(1), at(4), at(7), f)
        } else {
            let (x, y, z) = (median(at(0), at(1), at(2), f), median(at(3), at(4), at(5), f), median(at(6), at(7), v.add(n - 1), f));
            median(x, y, z, f)
        };
        let mut l = 0;
        if low.is_null() || f(&*low, &*p) {
            let pivot = std::mem::ManuallyDrop::new(read(p));
            l = partition(v, t, n, p, false, f);
            if l > 0 {
                quick(v.add(l), t, n - l, depth, &*pivot, f);
            }
        }
        if l > 0 {
            n = l;
            continue;
        }
        l = partition(v, t, n, p, true, f);
        v = v.add(l);
        n -= l;
        low = null();
    }
    sort_small(v, t, n, f);
}
unsafe fn merge_halves<T, L: FnMut(&T, &T) -> bool>(v: *mut T, t: *mut T, m: usize, n: usize, f: &mut L) {
    if !f(&*v.add(m), &*v.add(m - 1)) {
        return;
    }
    copy(v, t, m);
    let (mut a, mut b, mut k) = (0, m, 0);
    while a < m && b < n {
        let (x, y) = (t.add(a), v.add(b));
        let right = f(&*y, &*x);
        copy(if right { y } else { x }, v.add(k), 1);
        b += right as usize;
        a += !right as usize;
        k += 1;
    }
    copy(t.add(a), v.add(k), m - a);
}
pub fn sort<T: Ord>(s: &mut [T]) {
    let n = s.len();
    if n < 2 {
        return;
    }
    let f = &mut |a: &T, b: &T| a < b;
    let mut i = 1;
    if s[1] < s[0] {
        while i < n && s[i] < s[i - 1] {
            i += 1;
        }
        s[..i].reverse();
    }
    while i < n && s[i] >= s[i - 1] {
        i += 1;
    }
    if i == n {
        return;
    }
    let base = s.as_mut_ptr();
    unsafe {
        if n <= 20 {
            return insertion(base, i, n, f);
        }
        let depth = 2 * (usize::BITS - n.leading_zeros());
        let m = if n > 8388608 / size_of::<T>().max(1) { n / 2 } else { 0 };
        let mut buf: Vec<T> = Vec::with_capacity(n - m + 8);
        let t = buf.as_mut_ptr();
        if m > 0 {
            quick(base, t, m, depth, null(), f);
        }
        quick(base.add(m), t, n - m, depth, null(), f);
        if m > 0 {
            merge_halves(base, t, m, n, f);
        }
    }
}
