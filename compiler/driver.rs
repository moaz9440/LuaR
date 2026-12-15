use crate::{
    backend,
    project::{self, Project},
};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    sync::atomic::{AtomicUsize, Ordering},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Result<Self, String> {
        for _ in 0..1024 {
            let p = env::temp_dir().join(format!(
                "luar-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let b = fs::DirBuilder::new();
            #[cfg(unix)]
            let b = {
                use std::os::unix::fs::DirBuilderExt;
                let mut b = b;
                b.mode(0o700);
                b
            };
            match b.create(&p) {
                Ok(()) => return Ok(Self(p)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("could not reserve a build directory".into())
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[derive(Default)]
pub struct Options {
    pub path: Option<PathBuf>,
    pub output: Option<PathBuf>,
    pub target: Option<String>,
    pub mode: Option<bool>,
    pub emit: Option<String>,
    pub args: Vec<String>,
    pub native_cpu: bool,
}
impl Options {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut o = Self::default();
        let mut a = args.into_iter();
        while let Some(s) = a.next() {
            match s.as_str() {
                "--" => {
                    o.args.extend(a);
                    break;
                }
                "--release" | "--debug" => {
                    if o.mode.replace(s == "--release").is_some() {
                        return Err("choose a single build profile".into());
                    }
                }
                "-o" | "--output" => {
                    o.output = Some(PathBuf::from(a.next().ok_or("missing output path")?));
                }
                "--target" => o.target = Some(a.next().ok_or("missing target triple")?),
                "--native-cpu" => o.native_cpu = true,
                x if x.starts_with("--emit=") => {
                    let v = &x[7..];
                    if !["llvm-ir", "obj", "exe", "rust"].contains(&v) {
                        return Err(format!("unknown output type `{v}`"));
                    }
                    o.emit = Some(v.into());
                }
                x if x.starts_with('-') => return Err(format!("unknown option `{x}`")),
                _ => {
                    if o.path.replace(s.into()).is_some() {
                        return Err("expected only one source path".into());
                    }
                }
            }
        }
        if o.native_cpu && o.target.is_some() {
            return Err("--native-cpu cannot be combined with --target".into());
        }
        Ok(o)
    }
}
pub fn compile(project: &Project, o: &Options, work: &Temp, kind: &str) -> Result<PathBuf, String> {
    let source = backend::lower(project)?;
    let path = work.0.join("generated.rs");
    fs::write(&path, &source.text).map_err(|e| e.to_string())?;
    if kind == "rust" {
        return Ok(path);
    }
    let artifact = work.0.join(if kind == "exe" {
        format!("program{}", env::consts::EXE_SUFFIX)
    } else {
        "output".into()
    });
    let release = o.mode.unwrap_or(false);
    let mut rustc = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()));
    rustc.args([
        "--edition=2021",
        "--crate-name",
        "luar_program",
        "--error-format=short",
        "-C",
        "overflow-checks=yes",
        "-C",
        if release {
            "opt-level=3"
        } else {
            "opt-level=0"
        },
        "-C",
        if release {
            "debuginfo=0"
        } else {
            "debuginfo=2"
        },
    ]);
    let emit = match kind {
        "exe" => "link",
        "check" => "metadata",
        other => other,
    };
    rustc
        .arg(format!("--emit={emit}"))
        .arg(&path)
        .arg("-o")
        .arg(&artifact);
    if o.native_cpu {
        rustc.args(["-C", "target-cpu=native"]);
    }
    if let Some(t) = &o.target {
        rustc.arg("--target").arg(t);
    }
    let r = rustc
        .output()
        .map_err(|e| format!("cannot start rustc: {e}; install Rust 1.75 or newer"))?;
    let mut report = String::new();
    for l in String::from_utf8_lossy(&r.stderr).lines() {
        if let Some(rest) = l
            .strip_prefix(path.to_string_lossy().as_ref())
            .and_then(|s| s.strip_prefix(':'))
        {
            let mut p = rest.splitn(3, ':');
            let line = p.next().and_then(|v| v.parse::<usize>().ok());
            let col = p.next().and_then(|v| v.parse::<usize>().ok());
            let msg = p.next().unwrap_or(l).trim();
            if let Some((n, span)) = line.zip(col).and_then(|(l, c)| source.location(l, c)) {
                let u = &project.units[n];
                let msg = msg.replace("lr_", "");
                report.push_str(&project::diagnostic_span(&u.path, &u.src, span, &msg));
                report.push('\n');
                continue;
            }
        }
        report.push_str(l);
        report.push('\n');
    }
    if !r.status.success() {
        return Err(report.trim_end().into());
    }
    if !report.is_empty() {
        eprint!("{report}");
    }
    Ok(artifact)
}
pub fn default_path() -> Result<PathBuf, String> {
    let cfg = Path::new("luar.toml");
    if !cfg.exists() {
        return Ok("main.luar".into());
    }
    let s = fs::read_to_string(cfg).map_err(|e| e.to_string())?;
    for l in s.lines() {
        if let Some((k, v)) = l.split_once('=') {
            if k.trim() == "entry" {
                let v = v.trim();
                if let Some(path) = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
                    return Ok(path.into());
                }
                return Err("luar.toml: expected quoted entry path".into());
            }
        }
    }
    Ok("main.luar".into())
}
pub fn run(path: &Path, args: &[String]) -> Result<ExitStatus, String> {
    Command::new(path)
        .args(args)
        .status()
        .map_err(|e| format!("{}: {e}", path.display()))
}
pub fn lsp() -> Result<i32, String> {
    let current = env::current_exe().map_err(|e| e.to_string())?;
    let run = |python: &std::ffi::OsStr, launcher: bool| -> io::Result<ExitStatus> {
        let mut cmd = Command::new(python);
        if launcher {
            cmd.arg("-3");
        }
        cmd.arg("-c")
            .arg(include_str!("../tools/lsp.py"))
            .arg(&current)
            .status()
    };
    if let Some(python) = env::var_os("LUAR_PYTHON") {
        return run(&python, false)
            .map(|s| s.code().unwrap_or(1))
            .map_err(|e| {
                format!(
                    "cannot start LUAR_PYTHON ({}): {e}",
                    python.to_string_lossy()
                )
            });
    }
    let choices: &[(&str, bool)] = if cfg!(windows) {
        &[("py", true), ("python", false)]
    } else {
        &[("python3", false)]
    };
    for (python, launcher) in choices {
        match run(python.as_ref(), *launcher) {
            Ok(s) => return Ok(s.code().unwrap_or(1)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("cannot start {python}: {e}; set LUAR_PYTHON")),
        }
    }
    Err(
        "cannot find Python 3; install Python 3.8 or newer or set LUAR_PYTHON to its executable"
            .into(),
    )
}

const MARKER: &str = "LuaR build outputs\n";
fn is_link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Includes filesystem junctions, not just symlinks.
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.file_type().is_symlink()
}
fn marked_directory(p: &Path, m: &fs::Metadata) -> bool {
    let marker = p.join(".luar-owned");
    m.is_dir()
        && !is_link(m)
        && fs::symlink_metadata(&marker)
            .is_ok_and(|m| m.is_file() && !is_link(&m) && m.len() == MARKER.len() as u64)
        && fs::read_to_string(marker).as_deref().ok() == Some(MARKER)
}
pub fn clean() -> Result<(), String> {
    let dir = Path::new(".luar-build");
    match fs::symlink_metadata(dir) {
        Ok(m) if marked_directory(dir, &m) => fs::remove_dir_all(dir).map_err(|e| e.to_string()),
        Ok(_) => Err("refusing to remove an unmarked or linked build directory".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
pub fn build_directory(release: bool) -> Result<PathBuf, String> {
    let dir = Path::new(".luar-build");
    match fs::create_dir(dir) {
        Ok(()) => fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(".luar-owned"))
            .and_then(|mut f| io::Write::write_all(&mut f, MARKER.as_bytes()))
            .map_err(|e| e.to_string())?,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let m = fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
            if !marked_directory(dir, &m) {
                return Err(
                    "refusing to use an unmarked or linked build directory; specify -o".into(),
                );
            }
        }
        Err(e) => return Err(e.to_string()),
    };
    let profile = dir.join(if release { "release" } else { "debug" });
    match fs::create_dir(&profile) {
        Ok(()) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let m = fs::symlink_metadata(&profile).map_err(|e| e.to_string())?;
            if !m.is_dir() || is_link(&m) {
                return Err(
                    "refusing to write into a linked or invalid build profile directory".into(),
                );
            }
        }
        Err(e) => return Err(e.to_string()),
    }
    Ok(profile)
}
pub fn output(artifact: &Path, path: &Path) -> Result<(), String> {
    if path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("luar"))
    {
        return Err("output may not overwrite a .luar source file".into());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut tmp = None;
    for _ in 0..128 {
        let name = parent.join(format!(
            ".luar-publish-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&name)
        {
            Ok(file) => {
                tmp = Some((name, file));
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    let (name, mut f) = tmp.ok_or("could not reserve output file")?;
    let result = (|| -> io::Result<()> {
        io::copy(&mut fs::File::open(artifact)?, &mut f)?;
        f.set_permissions(fs::metadata(artifact)?.permissions())?;
        drop(f);
        fs::rename(&name, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(name);
    }
    result.map_err(|e| format!("{}: {e}", path.display()))
}
