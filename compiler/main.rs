mod ast;
mod backend;
mod driver;
mod inference;
mod lexer;
mod parser;
mod project;
mod tooling;
use driver::{Options, Temp};
use project::Project;
use std::{env, fs, process};
const HELP:&str="LuaR 0.1.0\nUsage: luar <command> [path] [options]\n  build  Compile to a native executable (default), LLVM IR, object, or generated Rust\n  run    Compile and execute; arguments may follow --\n  check  Parse, check types and ownership, and emit no files\n  test   Run .test.luar and .fail.luar fixtures (default: tests/)\n  fmt    Normalize indentation; --check reports a difference without writing\n  lint   Check types and ownership and report formatting issues\n  clean  Remove a marked .luar-build directory\n  doc    Emit Markdown declarations\n  lsp    Start the Python 3 stdio language server\n  version\nBuild flags: --debug (default), --release, --target TRIPLE, --native-cpu,\n             --emit=exe|llvm-ir|obj|rust, -o FILE";
fn run_cli() -> Result<i32, String> {
    let mut args = env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "help".into());
    let params = args.collect::<Vec<_>>();
    match cmd.as_str() {
        "--help" | "help" | "-h" => {
            println!("{HELP}");
            return Ok(0);
        }
        "version" | "--version" | "-V" => {
            println!("luar {}", env!("CARGO_PKG_VERSION"));
            return Ok(0);
        }
        "lsp" => {
            if !params.is_empty() {
                return Err("lsp does not take arguments".into());
            }
            return driver::lsp();
        }
        "clean" => {
            if !params.is_empty() {
                return Err("clean does not take arguments".into());
            }
            driver::clean()?;
            return Ok(0);
        }
        "check" | "build" | "run" | "test" | "fmt" | "lint" | "doc" => {}
        _ => return Err(format!("unknown command `{cmd}`; see `luar help`")),
    }
    let mut fmt_check = false;
    let mut params = params;
    if cmd == "fmt" {
        params.retain(|a| {
            if a == "--check" {
                fmt_check = true;
                false
            } else {
                true
            }
        });
    }
    let o = Options::parse(params)?;
    if (cmd != "build" && (o.emit.is_some() || o.output.is_some()))
        || (cmd != "run" && !o.args.is_empty())
        || (["fmt", "doc", "lint"].contains(&cmd.as_str())
            && (o.mode.is_some() || o.native_cpu || o.target.is_some()))
    {
        return Err(format!("unsupported option for `{cmd}`"));
    }
    let path = match &o.path {
        Some(p) => p.clone(),
        None if cmd == "test" => "tests".into(),
        None => driver::default_path()?,
    };
    match cmd.as_str() {
        "fmt" => {
            let src = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let out = tooling::format(&path, &src)?;
            if out != src {
                if fmt_check {
                    return Err(format!("{} needs formatting", path.display()));
                }
                fs::write(path, out).map_err(|e| e.to_string())?;
            }
        }
        "lint" => tooling::lint(&path)?,
        "doc" => tooling::doc(&path)?,
        "test" => tooling::tests(&path, &o)?,
        "build" | "check" | "run" => {
            let project = Project::load(&path)?;
            let work = Temp::new()?;
            let kind = if cmd == "check" {
                "check"
            } else {
                o.emit.as_deref().unwrap_or("exe")
            };
            let built = driver::compile(&project, &o, &work, kind)?;
            if cmd == "run" {
                return Ok(driver::run(&built, &o.args)?.code().unwrap_or(1));
            }
            if cmd == "build" {
                let out = if let Some(p) = &o.output {
                    p.clone()
                } else {
                    let dir = driver::build_directory(o.mode == Some(true))?;
                    let stem = path
                        .file_stem()
                        .ok_or("invalid source filename")?
                        .to_string_lossy();
                    let extension = match kind {
                        "llvm-ir" => ".ll",
                        "obj" if cfg!(windows) => ".obj",
                        "obj" => ".o",
                        "rust" => ".rs",
                        _ => env::consts::EXE_SUFFIX,
                    };
                    dir.join(format!("{stem}{extension}"))
                };
                driver::output(&built, &out)?;
                println!("{}", out.display());
            }
        }
        _ => unreachable!(),
    }
    Ok(0)
}
fn main() {
    match run_cli() {
        Ok(code) => process::exit(code),
        Err(e) => {
            eprintln!("{e}");
            process::exit(1);
        }
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;
    use std::path::Path;
    #[test]
    fn lexer_reports_conflicting_directives() {
        assert!(lexer::lex("--!strict\n--!nonstrict").is_err());
    }
    #[test]
    fn lexer_tracks_positions_and_escapes() {
        let (_, ts) = lexer::lex("-- hi\n   \"a\\nβ\" ~= 1e2").unwrap();
        assert_eq!((ts[0].line, ts[0].col), (2, 4));
        assert_eq!(ts[0].end_col, 10);
        assert_eq!(ts[0].k, lexer::K::Str("a\nβ".into()));
        assert_eq!(ts[1].k, lexer::K::Sym("!="));
    }
    #[test]
    fn lexer_rejects_invalid_input() {
        for s in ["@", "\"bad\\y\"", "1e", "\"bad"] {
            assert!(lexer::lex(s).is_err());
        }
    }
    #[test]
    fn parser_rejects_malformed_blocks() {
        for s in ["if true then print(1)", "local x 3", "match x do A =>"] {
            assert!(parser::parse(lexer::lex(s).unwrap().1).is_err());
        }
    }
    #[test]
    fn parser_recovers_at_next_declaration() {
        let src = "local a =\nlocal b : = 2\nlocal ok = 3\n";
        let errors = parser::parse_all(lexer::lex(src).unwrap().1).unwrap_err();
        assert_eq!(errors.len(), 2);
        assert!(errors[0].2.contains("expected expression"));
        assert_eq!((errors[1].0, errors[1].1), (2, 11));
    }
    #[test]
    fn parser_caps_diagnostic_count() {
        let src = "local = 0\n".repeat(100);
        assert_eq!(
            parser::parse_all(lexer::lex(&src).unwrap().1)
                .unwrap_err()
                .len(),
            12
        );
    }
    #[test]
    fn parser_enforces_nesting_limit() {
        let s = format!("local x = {}1{}", "(".repeat(180), ")".repeat(180));
        assert!(parser::parse(lexer::lex(&s).unwrap().1).is_err());
    }
    #[test]
    fn formatter_preserves_comments_and_strings() {
        let s = "if true then\nprint(\"end\") -- keep\nend\n";
        let path = Path::new("t.luar");
        let f = tooling::format(path, s).unwrap();
        assert_eq!(f, "if true then\n    print(\"end\") -- keep\nend\n");
        assert_eq!(tooling::format(path, &f).unwrap(), f);
    }
}
