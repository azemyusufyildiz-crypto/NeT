//! Kaynak konumları ve hata mesajları (Error Handler).
use crate::dil::tr;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub file: u32,
    pub lo: u32,
    pub hi: u32,
}

impl Span {
    pub fn to(self, o: Span) -> Span {
        if self.file != o.file || o.hi < self.lo {
            return self;
        }
        Span { file: self.file, lo: self.lo, hi: o.hi.max(self.hi) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
    /// Yalnızca `net analyze` bulgularında.
    Note,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub level: Level,
    pub code: &'static str,
    pub msg: String,
    pub span: Span,
    /// İkincil konumlar: "burada taşındı" gibi.
    pub labels: Vec<(Span, String)>,
    pub help: Option<String>,
}

impl Diag {
    pub fn error(code: &'static str, span: Span, msg: impl Into<String>) -> Diag {
        Diag { level: Level::Error, code, msg: msg.into(), span, labels: vec![], help: None }
    }
    pub fn warning(code: &'static str, span: Span, msg: impl Into<String>) -> Diag {
        Diag { level: Level::Warning, ..Diag::error(code, span, msg) }
    }
    pub fn label(mut self, span: Span, msg: impl Into<String>) -> Diag {
        self.labels.push((span, msg.into()));
        self
    }
    pub fn help(mut self, h: impl Into<String>) -> Diag {
        self.help = Some(h.into());
        self
    }
}

pub struct SourceFile {
    pub path: String,
    pub text: String,
    pub lines: Vec<u32>,
}

#[derive(Default)]
pub struct SourceMap {
    pub files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn add(&mut self, path: String, text: String) -> u32 {
        let mut lines = vec![0u32];
        lines.extend(text.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i as u32 + 1));
        self.files.push(SourceFile { path, text, lines });
        self.files.len() as u32 - 1
    }
    /// 1 tabanlı satır ve sütun (sütun karakter cinsinden).
    pub fn line_col(&self, file: u32, off: u32) -> (usize, usize) {
        let f = &self.files[file as usize];
        let line = f.lines.partition_point(|l| *l <= off) - 1;
        let start = f.lines[line] as usize;
        let end = (off as usize).min(f.text.len());
        let col = f.text.get(start..end).map_or(0, |s| s.chars().count());
        (line + 1, col + 1)
    }
    pub fn loc(&self, s: Span) -> String {
        let (l, c) = self.line_col(s.file, s.lo);
        format!("{}:{}:{}", self.files[s.file as usize].path, l, c)
    }
    fn line_text(&self, file: u32, line: usize) -> &str {
        let f = &self.files[file as usize];
        let s = f.lines[line - 1] as usize;
        let e = f.lines.get(line).map_or(f.text.len(), |x| *x as usize);
        f.text[s..e].trim_end_matches(['\n', '\r'])
    }

    pub fn render(&self, d: &Diag, color: bool) -> String {
        let c = |code: &str| if color { format!("\x1b[{code}m") } else { String::new() };
        let (red, blue, bold, reset) = (c(match d.level { Level::Error => "1;31", Level::Warning => "1;33", Level::Note => "1;36" }), c("1;34"), c("1"), c("0"));
        let mut o = String::new();
        let kind = tr(match d.level { Level::Error => "hata", Level::Warning => "uyarı", Level::Note => "bilgi" });
        let _ = writeln!(o, "{red}{kind}[{}]{reset}{bold}: {}{reset}", d.code, tr(&d.msg));
        let _ = writeln!(o, "  {blue}-->{reset} {}", self.loc(d.span));
        self.snippet(&mut o, d.span, "", '^', &red, &blue, &reset);
        for (s, m) in &d.labels {
            if s.file != d.span.file {
                let _ = writeln!(o, "  {blue}-->{reset} {}", self.loc(*s));
            }
            self.snippet(&mut o, *s, &tr(m), '-', &blue, &blue, &reset);
        }
        if let Some(h) = &d.help {
            let _ = writeln!(o, "  {blue}={reset} {bold}{}{reset}: {}", tr("yardım"), tr(h));
        }
        o
    }

    #[allow(clippy::too_many_arguments)]
    fn snippet(&self, o: &mut String, s: Span, msg: &str, mark: char, col: &str, blue: &str, reset: &str) {
        let (l, c) = self.line_col(s.file, s.lo);
        let (l2, c2) = self.line_col(s.file, s.hi);
        let text = self.line_text(s.file, l);
        let n = if l2 == l { c2.saturating_sub(c).max(1) } else { text.chars().count().saturating_sub(c - 1).max(1) };
        let pad: String = text.chars().take(c - 1).map(|ch| if ch == '\t' { '\t' } else { ' ' }).collect();
        let _ = writeln!(o, "{blue}{l:>4} |{reset} {text}");
        let marks: String = std::iter::repeat_n(mark, n).collect();
        let _ = writeln!(o, "     {blue}|{reset} {pad}{col}{marks} {msg}{reset}");
    }
}
