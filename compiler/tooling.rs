use crate::{
    ast::{Stmt, S},
    driver::{self, Options, Temp},
    lexer::{self, K},
    project::{self, Project},
};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub fn format(path: &Path, src: &str) -> Result<String, String> {
    let (_, t) = lexer::lex(src)
        .map_err(|lexer::Error(l, c, m)| project::diagnostic(path, src, l, c, &m))?;
    debug_assert!(t.iter().all(|token| token.end_col >= token.col));
    crate::parser::parse(t.clone())
        .map_err(|lexer::Error(l, c, m)| project::diagnostic(path, src, l, c, &m))?;
    let mut out = String::new();
    let mut level = 0usize;
    let mut idx = 0;
    for (l, row) in src.lines().enumerate() {
        let row = row.trim();
        let start = idx;
        while idx < t.len() && t[idx].line == l + 1 {
            idx += 1;
        }
        let ts = &t[start..idx];
        let close =
            |k: &K| matches!(k, K::Sym(")" | "]" | "}")) || matches!(k,K::Word(w) if w=="end");
        let open = |k: &K| {
            matches!(k, K::Sym("(" | "[" | "{"))
                || matches!(k,K::Word(w) if ["if","while","for","fn","struct","enum","match"].contains(&w.as_str()))
        };
        let leading = ts
            .iter()
            .take_while(|t| close(&t.k) || matches!(&t.k,K::Word(w) if w=="else"||w=="elseif"))
            .count();
        if !row.is_empty() {
            out.push_str(&"    ".repeat(level.saturating_sub(leading)));
            out.push_str(row);
        }
        out.push('\n');
        for (j, tok) in ts.iter().enumerate() {
            let syntax = t.get(start + j + 1..start + j + 3);
            let local_fn = matches!(&tok.k, K::Word(w) if w == "local")
                && matches!(syntax, Some([a, b]) if matches!(&a.k, K::Word(w) if w == "function") && matches!(&b.k, K::Word(_)));
            if local_fn || open(&tok.k) {
                level += 1;
            } else if close(&tok.k) {
                level = level.saturating_sub(1);
            }
        }
    }
    Ok(out)
}
pub fn tests(path: &Path, o: &Options) -> Result<(), String> {
    let mut files = Vec::<PathBuf>::new();
    if path.is_file() {
        files.push(path.into());
    } else {
        for e in fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                n.ends_with(".test.luar") || n.ends_with(".fail.luar")
            }) {
                files.push(p);
            }
        }
    }
    if files.is_empty() {
        return Err("no .test.luar or .fail.luar test cases found".into());
    }
    files.sort();
    let mut passed = 0;
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy();
        let failure = name.ends_with(".fail.luar");
        let src = fs::read_to_string(f).map_err(|e| e.to_string())?;
        let expected = src
            .lines()
            .find_map(|s| s.trim().strip_prefix("-- error: "));
        let stage = Temp::new()?;
        let built = Project::load(f)
            .and_then(|p| driver::compile(&p, o, &stage, if failure { "check" } else { "exe" }));
        let ok = match (failure, built) {
            (true, Err(e)) if expected.is_some_and(|v| e.contains(v)) => true,
            (true, Err(e)) => {
                eprintln!("incorrect or unspecified failure: {e}");
                false
            }
            (true, Ok(_)) => {
                eprintln!("unexpected compile success");
                false
            }
            (false, Ok(p)) => driver::run(&p, &[])?.success(),
            (false, Err(e)) => {
                eprintln!("{e}");
                false
            }
        };
        println!("{} {name}", if ok { "PASS" } else { "FAIL" });
        passed += usize::from(ok);
    }
    println!("{passed}/{} passed", files.len());
    if passed != files.len() {
        Err("some LuaR tests failed".into())
    } else {
        Ok(())
    }
}
pub fn doc(path: &Path) -> Result<(), String> {
    let p = Project::load(path)?;
    println!("# LuaR declarations");
    for (n, u) in p.units {
        println!(
            "\n## {}\n\nMode: {}",
            if n == "@entry" {
                u.path.display().to_string()
            } else {
                n
            },
            if u.adaptive { "nonstrict" } else { "strict" }
        );
        let sigs = crate::inference::signatures(&u.ast);
        for Stmt((line, _), s) in &u.ast {
            let label = match s {
                S::Fn(n, params, args, _, _) => {
                    let sig = &sigs[n];
                    let params = if params.is_empty() {
                        String::new()
                    } else {
                        format!("<{}>", params.join(", "))
                    };
                    let args = args
                        .iter()
                        .zip(&sig.args)
                        .map(|((name, _), t)| {
                            format!(
                                "{name}: {}",
                                t.as_ref()
                                    .map(crate::backend::display_ty)
                                    .unwrap_or_else(|| "?".into())
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let ret = sig
                        .ret
                        .as_ref()
                        .map(crate::backend::display_ty)
                        .unwrap_or_else(|| "?".into());
                    format!("fn {n}{params}({args}) -> {ret}")
                }
                S::Struct(n, _, _) => format!("struct {n}"),
                S::Enum(n, _, _) => format!("enum {n}"),
                _ => continue,
            };
            println!("\n- `{label}` (line {line})");
        }
    }
    Ok(())
}
pub fn lint(path: &Path) -> Result<(), String> {
    let p = Project::load(path)?;
    let t = Temp::new()?;
    driver::compile(&p, &Options::default(), &t, "check")?;
    for u in p.units.values() {
        let formatted = format(&u.path, &u.src)?;
        if formatted != u.src {
            eprintln!(
                "{}: warning: run `luar fmt` to normalize indentation and trailing space",
                u.path.display()
            );
        }
    }
    Ok(())
}
