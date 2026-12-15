use crate::{
    ast::{Block, Span, Stmt, S},
    lexer, parser,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
pub const BUILTINS: &[&str] = &["core", "math", "string", "collections", "io"];
pub struct Unit {
    pub path: PathBuf,
    pub src: String,
    pub adaptive: bool,
    pub ast: Block,
}
pub struct Project {
    pub entry: String,
    pub units: BTreeMap<String, Unit>,
}
pub fn diagnostic(path: &Path, src: &str, line: usize, col: usize, message: &str) -> String {
    diagnostic_span(path, src, Span::point((line, col)), message)
}
pub fn diagnostic_span(path: &Path, src: &str, span: Span, message: &str) -> String {
    let (line, col) = span.start;
    let excerpt = src.lines().nth(line.saturating_sub(1)).unwrap_or("");
    let caret = excerpt
        .chars()
        .take(col.saturating_sub(1))
        .map(|c| if c == '\t' { '\t' } else { ' ' })
        .collect::<String>();
    let line_end = excerpt.chars().count() + 1;
    let end = if line == span.end.0 {
        span.end.1.min(line_end)
    } else {
        line_end
    };
    let underline = "~".repeat(end.saturating_sub(col + 1));
    format!(
        "{}:{line}:{col}: {message}\n  |\n{line} | {excerpt}\n  | {caret}^{underline}",
        path.display()
    )
}
pub fn read(path: &Path) -> Result<Unit, String> {
    let src = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let shown =
        |lexer::Error(l, c, m)| diagnostic(path, &src, l, c, &format!("error[frontend]: {m}"));
    let (adaptive, t) = lexer::lex(&src).map_err(shown)?;
    let ast = parser::parse_all(t)
        .map_err(|errors| errors.into_iter().map(shown).collect::<Vec<_>>().join("\n"))?;
    Ok(Unit {
        path: path.into(),
        src,
        adaptive,
        ast,
    })
}
fn imports<'a>(b: &'a Block, out: &mut Vec<(&'a str, (usize, usize))>) {
    for Stmt(p, s) in b {
        match s {
            S::Import(n, _) => out.push((n, *p)),
            S::Fn(_, _, _, _, b) | S::While(_, b) | S::For(_, _, _, b) => imports(b, out),
            S::If(arms, b) => {
                for (_, a) in arms {
                    imports(a, out);
                }
                imports(b, out);
            }
            S::Match(_, arms) => {
                for (_, _, a) in arms {
                    imports(a, out);
                }
            }
            _ => {}
        }
    }
}
impl Project {
    pub fn load(path: &Path) -> Result<Self, String> {
        let root = path.parent().unwrap_or_else(|| Path::new("."));
        let mut p = Self {
            entry: "@entry".into(),
            units: BTreeMap::new(),
        };
        p.load_unit("@entry", path, root, &mut BTreeSet::new())?;
        Ok(p)
    }
    fn load_unit(
        &mut self,
        key: &str,
        path: &Path,
        root: &Path,
        visiting: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        if self.units.contains_key(key) {
            return Ok(());
        }
        if visiting.len() >= 128 {
            return Err("module graph depth limit exceeded".into());
        }
        if !visiting.insert(key.into()) {
            return Err(format!("circular import involving `{key}`"));
        }
        let unit = read(path)?;
        let mut uses = Vec::new();
        imports(&unit.ast, &mut uses);
        for (name, (l, c)) in uses {
            if BUILTINS.contains(&name) {
                continue;
            }
            if !name
                .as_bytes()
                .first()
                .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
                || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Err(diagnostic(
                    path,
                    &unit.src,
                    l,
                    c,
                    "error[module]: expected a simple module name",
                ));
            }
            self.load_unit(name, &root.join(format!("{name}.luar")), root, visiting)
                .map_err(|e| {
                    format!(
                        "{}\n  caused by: {e}",
                        diagnostic(path, &unit.src, l, c, "error[module]: import failed")
                    )
                })?;
        }
        visiting.remove(key);
        self.units.insert(key.into(), unit);
        Ok(())
    }
}
