//! Dil sunucusunun ihtiyaç duyduğu küçük JSON okuyucu/yazıcı.
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

pub fn s(x: impl Into<String>) -> J {
    J::Str(x.into())
}
pub fn n(x: usize) -> J {
    J::Num(x as f64)
}
pub fn obj(v: Vec<(&str, J)>) -> J {
    J::Obj(v.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

impl J {
    pub fn get(&self, k: &str) -> &J {
        match self {
            J::Obj(v) => v.iter().find(|x| x.0 == k).map_or(&J::Null, |x| &x.1),
            _ => &J::Null,
        }
    }
    pub fn idx(&self, i: usize) -> &J {
        if let J::Arr(v) = self { v.get(i).unwrap_or(&J::Null) } else { &J::Null }
    }
    pub fn str(&self) -> &str {
        if let J::Str(s) = self { s } else { "" }
    }
    pub fn num(&self) -> usize {
        if let J::Num(n) = self { *n as usize } else { 0 }
    }
    pub fn write(&self, o: &mut String) {
        match self {
            J::Null => o.push_str("null"),
            J::Bool(b) => drop(write!(o, "{b}")),
            J::Num(n) => drop(write!(o, "{n}")),
            J::Str(s) => {
                o.push('"');
                for c in s.chars() {
                    match c {
                        '"' => o.push_str("\\\""),
                        '\\' => o.push_str("\\\\"),
                        '\n' => o.push_str("\\n"),
                        c if (c as u32) < 32 => drop(write!(o, "\\u{:04x}", c as u32)),
                        c => o.push(c),
                    }
                }
                o.push('"');
            }
            J::Arr(v) => {
                o.push('[');
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    x.write(o);
                }
                o.push(']');
            }
            J::Obj(v) => {
                o.push('{');
                for (i, (k, x)) in v.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    s(k.as_str()).write(o);
                    o.push(':');
                    x.write(o);
                }
                o.push('}');
            }
        }
    }
}

pub fn parse(t: &str) -> Option<J> {
    let mut p = P { b: t.as_bytes(), t, i: 0, depth: 0 };
    let v = p.value()?;
    p.ws();
    (p.i == p.b.len()).then_some(v)
}
struct P<'a> {
    b: &'a [u8],
    t: &'a str,
    i: usize,
    depth: u32,
}
impl P<'_> {
    fn ws(&mut self) {
        while self.b.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        let r = self.b.get(self.i) == Some(&c);
        self.i += r as usize;
        r
    }
    fn value(&mut self) -> Option<J> {
        self.ws();
        self.depth += 1;
        if self.depth > 200 {
            return None;
        }
        let r = match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut v = vec![];
                if !self.eat(b'}') {
                    loop {
                        self.ws();
                        let k = self.string()?;
                        if !self.eat(b':') {
                            return None;
                        }
                        v.push((k, self.value()?));
                        if self.eat(b'}') {
                            break;
                        }
                        if !self.eat(b',') {
                            return None;
                        }
                    }
                }
                J::Obj(v)
            }
            b'[' => {
                self.i += 1;
                let mut v = vec![];
                if !self.eat(b']') {
                    loop {
                        v.push(self.value()?);
                        if self.eat(b']') {
                            break;
                        }
                        if !self.eat(b',') {
                            return None;
                        }
                    }
                }
                J::Arr(v)
            }
            b'"' => J::Str(self.string()?),
            _ => {
                let st = self.i;
                while self.b.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'+' | b'.')) {
                    self.i += 1;
                }
                match &self.t[st..self.i] {
                    "null" => J::Null,
                    "true" => J::Bool(true),
                    "false" => J::Bool(false),
                    x => J::Num(x.parse().ok()?),
                }
            }
        };
        self.depth -= 1;
        Some(r)
    }
    fn hex(&mut self) -> Option<u32> {
        let r = u32::from_str_radix(self.t.get(self.i..self.i + 4)?, 16).ok()?;
        self.i += 4;
        Some(r)
    }
    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut o = String::new();
        loop {
            let c = self.t.get(self.i..)?.chars().next()?;
            self.i += c.len_utf8();
            match c {
                '"' => return Some(o),
                '\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'n' => o.push('\n'),
                        b't' => o.push('\t'),
                        b'r' => o.push('\r'),
                        b'b' => o.push('\u{8}'),
                        b'f' => o.push('\u{c}'),
                        b'u' => {
                            let mut c = self.hex()?;
                            if (0xD800..0xDC00).contains(&c) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                self.i += 2;
                                c = 0x10000 + ((c - 0xD800) << 10) + (self.hex()?.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            o.push(char::from_u32(c).unwrap_or('\u{fffd}'));
                        }
                        e => o.push(e as char),
                    }
                }
                c => o.push(c),
            }
        }
    }
}
