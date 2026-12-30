//! İletilerin dili. Kaynak kodda iletiler Türkçedir; İngilizce karşılıkları `std/en.txt`
//! (derleyici) ve `std/en_rt.txt` (çalışan program) sözlüklerinden gelir.
//!
//! Sözlük satırı: `türkçe {} ⇒ english {}`. İngilizcede sıra değişiyorsa `{1}`, `{2}` yazılır.
//! Dil `NET_LANG` (tr/en) ile seçilir; yoksa sistem dili Türkçe değilse İngilizcedir.
//! Bu dosyayı `net_rt` de kullanır.
#![allow(dead_code)]
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::OnceLock;

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_english(on: bool) {
    LANG.store(1 + on as u8, Relaxed);
}
pub fn english() -> bool {
    if LANG.load(Relaxed) == 0 {
        let v = ["NET_LANG", "LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty());
        set_english(!v.is_some_and(|v| v.starts_with("tr")));
    }
    LANG.load(Relaxed) == 2
}

/// (sabit parçalar, İngilizce karşılık); en çok sabit metin içeren önce gelir.
type Catalog = Vec<(Vec<String>, String)>;

fn load(text: &str) -> Catalog {
    let un = |s: &str| s.replace("\\n", "\n");
    let mut v: Catalog = text.lines().filter_map(|l| l.split_once(" ⇒ ")).map(|(a, b)| (un(a).split("{}").map(str::to_string).collect(), un(b))).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0.iter().map(|p| p.len()).sum::<usize>()));
    v
}

fn fit<'a>(p: &[String], s: &'a str) -> Option<Vec<&'a str>> {
    let mut rest = s.strip_prefix(p[0].as_str())?;
    if p.len() == 1 {
        return rest.is_empty().then(Vec::new);
    }
    let mut args = vec![];
    for x in &p[1..p.len() - 1] {
        let i = rest.find(x.as_str())?;
        args.push(&rest[..i]);
        rest = &rest[i + x.len()..];
    }
    args.push(rest.strip_suffix(p[p.len() - 1].as_str())?);
    Some(args)
}

fn translate(c: &Catalog, s: &str, nested: bool) -> String {
    for (p, en) in c {
        let Some(args) = fit(p, s) else { continue };
        let args: Vec<String> = args.iter().map(|a| if nested { translate(c, a, true) } else { a.to_string() }).collect();
        let (mut o, mut rest, mut k) = (String::new(), en.as_str(), 0);
        while let Some(i) = rest.find('{') {
            o.push_str(&rest[..i]);
            rest = &rest[i..];
            let b = rest.as_bytes();
            let (n, len) = match b {
                [b'{', b'}', ..] => {
                    k += 1;
                    (k, 2)
                }
                [b'{', d @ b'1'..=b'9', b'}', ..] => ((d - b'0') as usize, 3),
                _ => (0, 1),
            };
            o.push_str(args.get(n.wrapping_sub(1)).map_or("{", |a| a.as_str()));
            rest = &rest[len..];
        }
        return o + rest;
    }
    s.replace("kapanış (", "closure (")
}

/// Derleyici iletisi, seçili dilde.
pub fn tr(s: &str) -> String {
    static C: OnceLock<Catalog> = OnceLock::new();
    if english() { translate(C.get_or_init(|| load(include_str!("../../../std/en.txt"))), s, true) } else { s.into() }
}
/// Çalışan programın iletisi, seçili dilde.
pub fn rt(s: &str, nested: bool) -> String {
    static C: OnceLock<Catalog> = OnceLock::new();
    if english() { translate(C.get_or_init(|| load(include_str!("../../../std/en_rt.txt"))), s, nested) } else { s.into() }
}
