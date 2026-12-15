use crate::{
    ast::*,
    inference::{self, Dynamic, Env},
    project::{diagnostic, Project, Unit, BUILTINS},
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug)]
pub struct Source {
    pub text: String,
    units: Vec<String>,
    // Per generated line, sorted transitions in the most specific LuaR origin.
    map: Vec<Vec<(usize, Option<Origin>)>>,
}
#[derive(Clone, Copy, Debug)]
struct Origin(usize, Span);

// Internal fragment delimiters only: Rust Debug formatting escapes these
// control characters in source literals; neither delimiter is sent to rustc.
const MARK: char = '\u{1e}';
const END: char = '\u{1f}';
fn marked(text: &str, unit: usize, span: Span) -> String {
    let Span {
        start: (l, c),
        end: (el, ec),
    } = span;
    format!("{MARK}{unit}:{l}:{c}:{el}:{ec}{END}{text}{MARK}{END}")
}
impl Source {
    fn finish(generated: &str, units: Vec<String>) -> Self {
        let mut out = Self {
            text: String::with_capacity(generated.len()),
            units,
            map: vec![vec![], vec![]],
        };
        let mut stack: Vec<Origin> = Vec::new();
        let mut col = 1;
        let mut chars = generated.chars();
        while let Some(ch) = chars.next() {
            if ch == MARK {
                let tag: String = chars.by_ref().take_while(|&c| c != END).collect();
                if tag.is_empty() {
                    stack.pop().expect("balanced source map");
                } else {
                    let mut parts = tag
                        .split(':')
                        .map(|n| n.parse::<usize>().expect("internal source map tag"));
                    let unit = parts.next().unwrap();
                    let start = (parts.next().unwrap(), parts.next().unwrap());
                    let end = (parts.next().unwrap(), parts.next().unwrap());
                    stack.push(Origin(unit, Span { start, end }));
                }
                out.map
                    .last_mut()
                    .unwrap()
                    .push((col, stack.last().copied()));
            } else {
                out.text.push(ch);
                if ch == '\n' {
                    col = 1;
                    out.map.push(
                        stack
                            .last()
                            .copied()
                            .map(|origin| vec![(col, Some(origin))])
                            .unwrap_or_default(),
                    );
                } else {
                    col += 1;
                }
            }
        }
        debug_assert!(stack.is_empty());
        out
    }
    pub fn location(&self, line: usize, col: usize) -> Option<(&str, Span)> {
        let entries = self.map.get(line)?;
        let i = entries
            .partition_point(|(start, _)| *start <= col)
            .checked_sub(1)?;
        let Origin(unit, span) = entries[i].1?;
        Some((&self.units[unit], span))
    }
}
fn id(s: &str) -> String {
    format!("lr_{s}")
}
fn generic(v: Vec<String>) -> String {
    if v.is_empty() {
        String::new()
    } else {
        format!("<{}>", v.join(","))
    }
}
pub fn display_ty(t: &Ty) -> String {
    ty(t).replace("lr_", "").replace("String", "string")
}
fn ty(t: &Ty) -> String {
    match t {
        Ty::Name(n, args) => {
            let n = match n.as_str() {
                "void" => "()".into(),
                "string" => "String".into(),
                "Optional" => "Option".into(),
                "Map" => "std::collections::BTreeMap".into(),
                "Set" => "std::collections::BTreeSet".into(),
                "Box" => "Box".into(),
                "Vec" | "Option" | "Result" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize"
                | "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "f32" | "f64" | "bool"
                | "char" => n.clone(),
                _ => id(n),
            };
            format!("{n}{}", generic(args.iter().map(ty).collect()))
        }
        Ty::Ref(l, m, t) => format!(
            "&{}{}{}",
            l.as_ref()
                .map(|x| format!("'{} ", id(x)))
                .unwrap_or_default(),
            if *m { "mut " } else { "" },
            ty(t)
        ),
        Ty::Function(a, r) => format!(
            "fn({})->{}",
            a.iter().map(ty).collect::<Vec<_>>().join(","),
            ty(r)
        ),
        Ty::Array(t, n) => match n {
            Some(n) => format!("[{};{n}]", ty(t)),
            None => format!("[{}]", ty(t)),
        },
        Ty::Tuple(ts) => format!(
            "({})",
            ts.iter().map(|t| format!("{},", ty(t))).collect::<String>()
        ),
    }
}
fn lifetimes(t: &Ty, out: &mut BTreeSet<String>) {
    match t {
        Ty::Ref(l, _, t) => {
            if let Some(l) = l {
                out.insert(format!("'{}", id(l)));
            }
            lifetimes(t, out);
        }
        Ty::Name(_, ts) | Ty::Tuple(ts) => {
            for t in ts {
                lifetimes(t, out);
            }
        }
        Ty::Function(ts, r) => {
            for t in ts {
                lifetimes(t, out);
            }
            lifetimes(r, out);
        }
        Ty::Array(t, _) => lifetimes(t, out),
    }
}
#[derive(Default, Clone)]
struct Scope {
    dynamic: Dynamic,
    types: Env,
    locals: BTreeSet<String>,
}
struct Lower<'a> {
    unit: &'a Unit,
    key: &'a str,
    src: &'a mut String,
    unit_index: usize,
    records: &'a mut BTreeMap<Vec<String>, usize>,
    variants: BTreeMap<String, Option<String>>,
    enums: BTreeSet<String>,
    modules: BTreeSet<String>,
    returns: Env,
    pos: Pos,
}
impl Lower<'_> {
    fn emit(&mut self, s: impl AsRef<str>) {
        self.src
            .push_str(&self.mark(s.as_ref(), Span::point(self.pos)));
        self.src.push('\n');
    }
    fn mark(&self, text: &str, span: Span) -> String {
        marked(text, self.unit_index, span)
    }
    fn fail_at<T>(&self, span: Span, msg: &str) -> Result<T, String> {
        Err(crate::project::diagnostic_span(
            &self.unit.path,
            &self.unit.src,
            span,
            &format!("error[lowering]: {msg}"),
        ))
    }
    fn fail<T>(&self, msg: &str) -> Result<T, String> {
        Err(diagnostic(
            &self.unit.path,
            &self.unit.src,
            self.pos.0,
            self.pos.1,
            &format!("error[lowering]: {msg}"),
        ))
    }
    fn variant(&self, n: &str) -> Option<String> {
        match n {
            "Some" | "None" | "Ok" | "Err" => Some(n.into()),
            _ => self.variants.get(n).and_then(Clone::clone),
        }
    }
    fn namespace_path(&self, e: &Expr, sk: &Scope) -> Option<String> {
        match &e.kind {
            E::Var(n)
                if !sk.locals.contains(n)
                    && (self.enums.contains(n)
                        || self.modules.contains(n)
                        || BUILTINS.contains(&n.as_str())) =>
            {
                Some(self.mark(&id(n), e.span))
            }
            E::Field(a, n, span) => Some(format!(
                "{}::{}",
                self.namespace_path(a, sk)?,
                self.mark(&id(n), *span)
            )),
            _ => None,
        }
    }
    fn is_dynamic(e: &Expr, sk: &Scope) -> bool {
        match &e.kind {
            E::Var(n) => sk.dynamic.contains(n),
            E::Binary(op, a, b) if ["+", "-", "*", "/", "%"].contains(&op.as_str()) => {
                Self::is_dynamic(a, sk) || Self::is_dynamic(b, sk)
            }
            _ => false,
        }
    }
    fn as_dynamic(&mut self, e: &Expr, sk: &Scope) -> Result<String, String> {
        let out = self.expr(e, sk)?;
        if Self::is_dynamic(e, sk) {
            Ok(out)
        } else {
            Ok(format!("LrValue::from({out})"))
        }
    }
    fn as_dynamic_ref(&mut self, e: &Expr, sk: &Scope) -> Result<String, String> {
        if let E::Var(n) = &e.kind {
            if sk.dynamic.contains(n) {
                return Ok(self.mark(&format!("&{}", id(n)), e.span));
            }
        }
        Ok(format!("&({})", self.as_dynamic(e, sk)?))
    }
    fn expr(&mut self, e: &Expr, sk: &Scope) -> Result<String, String> {
        let lowered = self.expr_inner(e, sk)?;
        Ok(self.mark(&lowered, e.span))
    }
    fn expr_inner(&mut self, e: &Expr, sk: &Scope) -> Result<String, String> {
        Ok(match &e.kind {
            E::Var(n) => {
                if sk.locals.contains(n) {
                    id(n)
                } else {
                    self.variant(n).unwrap_or_else(|| id(n))
                }
            }
            E::Num(n) => n.clone(),
            E::Str(s) => format!("String::from({s:?})"),
            E::Char(s) => format!("{s:?}"),
            E::Closure(m, p, r, b) => {
                let mut inner = sk.clone();
                let mut args = vec![];
                for (n, t) in p {
                    inner.dynamic.remove(n);
                    inner.locals.insert(n.clone());
                    inner.types.remove(n);
                    if let Some(t) = t {
                        inner.types.insert(n.clone(), t.clone());
                    }
                    args.push(format!(
                        "mut {}{}",
                        id(n),
                        t.as_ref()
                            .map(|t| format!(":{}", ty(t)))
                            .unwrap_or_default()
                    ));
                }
                let mut out = String::new();
                let mut cx = Lower {
                    unit: self.unit,
                    key: self.key,
                    src: &mut out,
                    unit_index: self.unit_index,
                    records: self.records,
                    variants: self.variants.clone(),
                    enums: self.enums.clone(),
                    modules: self.modules.clone(),
                    returns: self.returns.clone(),
                    pos: self.pos,
                };
                cx.block(b, inner, false, false)?;
                format!(
                    "({}|{}|{} {{ {} }})",
                    if *m { "move " } else { "" },
                    args.join(","),
                    r.as_ref()
                        .map(|t| format!(" -> {}", ty(t)))
                        .unwrap_or_default(),
                    out
                )
            }
            E::Bool(b) => b.to_string(),
            E::Array(es) => format!("[{}]", self.exprs(es, sk)?.join(",")),
            E::Tuple(es) => format!(
                "({})",
                self.exprs(es, sk)?
                    .iter()
                    .map(|s| format!("{s},"))
                    .collect::<String>()
            ),
            E::Record(n, fields) => {
                let mut keys: Vec<_> = fields.iter().map(|(n, _)| n.clone()).collect();
                keys.sort();
                if keys.windows(2).any(|p| p[0] == p[1]) {
                    return self.fail_at(e.span, "duplicate record field");
                }
                let name = if let Some(n) = n {
                    id(n)
                } else {
                    let len = self.records.len();
                    format!("crate::LrRecord{}", self.records.entry(keys).or_insert(len))
                };
                let mut out = Vec::new();
                for (n, v) in fields {
                    out.push(format!("{}:{}", id(n), self.expr(v, sk)?));
                }
                format!("{name}{{{}}}", out.join(","))
            }
            E::Field(a, n, span) => {
                if let Some(path) = self.namespace_path(e, sk) {
                    path
                } else {
                    format!("({}).{}", self.expr(a, sk)?, self.mark(&id(n), *span))
                }
            }
            E::Index(a, b) => format!(
                "({})[usize::try_from({}).expect(\"LuaR: invalid index\")]",
                self.expr(a, sk)?,
                self.expr(b, sk)?
            ),
            E::Call(f, args) => {
                let a = self.exprs(args, sk)?.join(",");
                if let E::Var(n) = &f.kind {
                    match n.as_str() {
                        "print" if !sk.locals.contains(n) => format!("lr_print!({a})"),
                        "assert" if !sk.locals.contains(n) => format!("assert!({a})"),
                        "panic" if args.len() == 1 && !sk.locals.contains(n) => {
                            format!("panic!(\"{{}}\",{a})")
                        }
                        _ => format!("{}({a})", self.expr(f, sk)?),
                    }
                } else if matches!(&f.kind, E::Field(..)) {
                    let Some(path) = self.namespace_path(f, sk) else {
                        return self.fail_at(
                            f.span,
                            "expected an imported module or enum; method calls are not implemented",
                        );
                    };
                    format!("{path}({a})")
                } else {
                    format!("({})({a})", self.expr(f, sk)?)
                }
            }
            E::Unary(op, a) => format!("({op}{})", self.expr(a, sk)?),
            E::Binary(op, a, b) => {
                let op = match op.as_str() {
                    "and" => "&&",
                    "or" => "||",
                    x => x,
                };
                if op == ".." {
                    format!(
                        "format!(\"{{}}{{}}\",{},{})",
                        self.expr(a, sk)?,
                        self.expr(b, sk)?
                    )
                } else if Self::is_dynamic(a, sk) || Self::is_dynamic(b, sk) {
                    if ["==", "!="].contains(&op) {
                        let a_dynamic = Self::is_dynamic(a, sk);
                        let (a_ref, b_ref) = (self.expr(a, sk)?, self.expr(b, sk)?);
                        let direction = if a_dynamic {
                            "lr_eq_left"
                        } else {
                            "lr_eq_right"
                        };
                        let not = if op == "!=" { "!" } else { "" };
                        return Ok(format!("{not}{direction}(&({a_ref}),&({b_ref}))"));
                    }
                    if !["+", "-", "*", "/", "%"].contains(&op) {
                        return self.fail_at(e.span, "operator not supported for adaptive values");
                    }
                    format!(
                        "({} {op} {})",
                        self.as_dynamic_ref(a, sk)?,
                        self.as_dynamic_ref(b, sk)?
                    )
                } else {
                    format!("({} {op} {})", self.expr(a, sk)?, self.expr(b, sk)?)
                }
            }
        })
    }
    fn exprs(&mut self, e: &[Expr], sk: &Scope) -> Result<Vec<String>, String> {
        e.iter().map(|e| self.expr(e, sk)).collect()
    }
    fn imports(&mut self, n: &str, name: &Option<String>) {
        let target = if BUILTINS.contains(&n) {
            id(n)
        } else {
            format!("lr_module_{n}")
        };
        match name {
            None if self.key == "@entry" && BUILTINS.contains(&n) => {}
            None => self.emit(format!("use crate::{target} as {};", id(n))),
            Some(name) => self.emit(format!("use crate::{target}::{};", id(name))),
        }
    }
    fn block(
        &mut self,
        block: &Block,
        mut sk: Scope,
        imports_done: bool,
        items_done: bool,
    ) -> Result<(), String> {
        let sigs = inference::signatures(block);
        for (i, Stmt(pos, s)) in block.iter().enumerate() {
            self.pos = *pos;
            match s {
                S::Local(n, c, t, e) => {
                    let inferred = t
                        .clone()
                        .or_else(|| inference::expr(e, &sk.types, &self.returns, &sk.locals));
                    let dyn_type = self.unit.adaptive
                        && t.is_none()
                        && !*c
                        && (Self::is_dynamic(e, &sk)
                            || inference::adapts(
                                &block[i + 1..],
                                n,
                                inferred.as_ref(),
                                &sk.types,
                                &self.returns,
                                &sk.locals,
                            ));
                    let e = if dyn_type {
                        self.as_dynamic(e, &sk)?
                    } else {
                        self.expr(e, &sk)?
                    };
                    let a = t
                        .as_ref()
                        .map(|t| format!(":{}", ty(t)))
                        .unwrap_or_default();
                    self.emit(format!(
                        "let {}{}{a} = {e};",
                        if *c { "" } else { "mut " },
                        id(n)
                    ));
                    if dyn_type {
                        sk.dynamic.insert(n.clone());
                    } else {
                        sk.dynamic.remove(n);
                    }
                    if let Some(t) = inferred {
                        sk.types.insert(n.clone(), t);
                    } else {
                        sk.types.remove(n);
                    }
                    sk.locals.insert(n.clone());
                }
                S::Assign(a, b) => {
                    let value = if matches!(&a.kind,E::Var(n) if sk.dynamic.contains(n)) {
                        self.as_dynamic(b, &sk)?
                    } else {
                        self.expr(b, &sk)?
                    };
                    let a = self.expr(a, &sk)?;
                    self.emit(format!("{a} = {value};"));
                }
                S::Expr(e) => {
                    let e = self.expr(e, &sk)?;
                    self.emit(format!("{e};"));
                }
                S::Return(e) => {
                    let e = if let Some(e) = e {
                        self.expr(e, &sk)?
                    } else {
                        "()".into()
                    };
                    self.emit(format!("return {e};"));
                }
                S::If(arms, b) => {
                    for (idx, (e, body)) in arms.iter().enumerate() {
                        self.pos = *pos;
                        let condition = self.expr(e, &sk)?;
                        self.emit(format!(
                            "{} {condition} {{",
                            if idx == 0 { "if" } else { "else if" }
                        ));
                        self.block(body, sk.clone(), false, false)?;
                        self.emit("}");
                    }
                    if !b.is_empty() {
                        self.emit("else {");
                        self.block(b, sk.clone(), false, false)?;
                        self.emit("}");
                    }
                }
                S::While(e, b) => {
                    let e = self.expr(e, &sk)?;
                    self.emit(format!("while {e} {{"));
                    self.block(b, sk.clone(), false, false)?;
                    self.emit("}");
                }
                S::For(n, a, z, b) => {
                    let a = self.expr(a, &sk)?;
                    let iter = if let Some(z) = z {
                        format!("{a}..={}", self.expr(z, &sk)?)
                    } else {
                        a
                    };
                    self.emit(format!("for mut {} in {iter} {{", id(n)));
                    let mut inner = sk.clone();
                    inner.dynamic.remove(n);
                    inner.types.remove(n);
                    inner.locals.insert(n.clone());
                    self.block(b, inner, false, false)?;
                    self.emit("}");
                }
                S::Break => self.emit("break;"),
                S::Continue => self.emit("continue;"),
                S::Import(n, m) if !imports_done => self.imports(n, m),
                S::Fn(..) | S::Struct(..) | S::Enum(..) if !items_done => self.item(s, &sigs)?,
                S::Match(e, arms) => {
                    let e = self.expr(e, &sk)?;
                    self.emit(format!("match {e} {{"));
                    for (n, vars, b) in arms {
                        self.pos = *pos;
                        let pat = if n == "_" {
                            if !vars.is_empty() {
                                return self.fail("wildcard cannot bind arguments");
                            }
                            "_".into()
                        } else {
                            let tag = if n.contains('.') {
                                n.split('.').map(id).collect::<Vec<_>>().join("::")
                            } else {
                                let Some(tag) = self.variant(n) else {
                                    return self.fail("unknown or ambiguous variant in pattern; qualify it with its enum name");
                                };
                                tag
                            };
                            if vars.is_empty() {
                                tag
                            } else {
                                format!(
                                    "{tag}({})",
                                    vars.iter()
                                        .map(|n| if n == "_" { n.clone() } else { id(n) })
                                        .collect::<Vec<_>>()
                                        .join(",")
                                )
                            }
                        };
                        self.emit(format!("{pat} => {{"));
                        let mut inner = sk.clone();
                        for n in vars {
                            inner.dynamic.remove(n);
                            inner.types.remove(n);
                            inner.locals.insert(n.clone());
                        }
                        self.block(b, inner, false, false)?;
                        self.emit("},");
                    }
                    self.emit("}");
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn item(&mut self, s: &S, sigs: &BTreeMap<String, inference::Signature>) -> Result<(), String> {
        match s {
            S::Fn(n, g, p, _, b) => {
                let sig = &sigs[n];
                let mut args = vec![];
                let mut sk = Scope::default();
                for ((n, _), t) in p.iter().zip(&sig.args) {
                    let Some(t) = t else {
                        return self.fail(&format!("parameter `{n}` needs a type annotation"));
                    };
                    args.push(format!("mut {}:{}", id(n), ty(t)));
                    sk.locals.insert(n.clone());
                    sk.types.insert(n.clone(), t.clone());
                }
                let Some(ref r) = sig.ret else {
                    return self.fail("return type unresolved; add `-> type`");
                };
                let mut ls = BTreeSet::new();
                for t in sig.args.iter().flatten() {
                    lifetimes(t, &mut ls);
                }
                lifetimes(r, &mut ls);
                self.emit(format!(
                    "pub(crate) fn {}{}({})->{} {{",
                    id(n),
                    generic(ls.into_iter().chain(g.iter().map(|n| id(n))).collect()),
                    args.join(","),
                    ty(r)
                ));
                self.block(b, sk, false, false)?;
                self.emit("}");
            }
            S::Struct(n, g, fields) => {
                let fields = fields
                    .iter()
                    .map(|(n, t)| format!("pub(crate) {}:{},", id(n), ty(t)))
                    .collect::<String>();
                self.emit(format!(
                    "pub(crate) struct {}{}{{{fields}}}",
                    id(n),
                    generic(g.iter().map(|n| id(n)).collect())
                ));
            }
            S::Enum(n, g, variants) => {
                let variants = variants
                    .iter()
                    .map(|(n, ts)| {
                        if ts.is_empty() {
                            format!("{},", id(n))
                        } else {
                            format!(
                                "{}({}),",
                                id(n),
                                ts.iter().map(ty).collect::<Vec<_>>().join(",")
                            )
                        }
                    })
                    .collect::<String>();
                self.emit(format!(
                    "pub(crate) enum {}{}{{{variants}}}",
                    id(n),
                    generic(g.iter().map(|n| id(n)).collect())
                ));
            }
            _ => {}
        }
        Ok(())
    }
}
pub fn lower(project: &Project) -> Result<Source, String> {
    let mut src = String::new();
    let prelude = include_str!("../runtime/prelude.rs");
    src.push_str("#![forbid(unsafe_code)]\n#![allow(dead_code,unused_mut,unused_parens,non_snake_case,non_camel_case_types,non_upper_case_globals,unused_imports,unused_macros)]\n");
    src.push_str(prelude);
    let mut records = BTreeMap::new();
    for (unit_index, (key, unit)) in project.units.iter().enumerate() {
        let entry = key == &project.entry;
        let mut variants = BTreeMap::new();
        let mut enums = BTreeSet::new();
        let mut modules = BTreeSet::new();
        for Stmt(_, s) in &unit.ast {
            if let S::Import(module, symbol) = s {
                if let Some(symbol) = symbol {
                    if project.units.get(module).is_some_and(|unit| {
                        unit.ast
                            .iter()
                            .any(|Stmt(_, s)| matches!(s, S::Enum(n, _, _) if n == symbol))
                    }) {
                        enums.insert(symbol.clone());
                    }
                } else {
                    modules.insert(module.clone());
                }
            }
            if let S::Enum(n, _, v) = s {
                enums.insert(n.clone());
                for (a, _) in v {
                    variants
                        .entry(a.clone())
                        .and_modify(|p| *p = None)
                        .or_insert_with(|| Some(format!("{}::{}", id(n), id(a))));
                }
            }
        }
        let mut ctx = Lower {
            unit,
            key,
            src: &mut src,
            unit_index,
            records: &mut records,
            variants,
            enums,
            modules,
            returns: inference::signatures(&unit.ast)
                .into_iter()
                .filter_map(|(n, sig)| sig.ret.map(|t| (n, t)))
                .collect(),
            pos: (1, 1),
        };
        if !entry {
            ctx.emit(format!("mod lr_module_{key} {{"));
            ctx.emit("use crate::{LrValue, lr_eq_left, lr_eq_right};");
        }
        let sigs = inference::signatures(&unit.ast);
        for Stmt(p, s) in &unit.ast {
            ctx.pos = *p;
            match s {
                S::Import(n, m) => ctx.imports(n, m),
                S::Fn(..) | S::Struct(..) | S::Enum(..) => ctx.item(s, &sigs)?,
                _ if !entry => {
                    return ctx
                        .fail("library modules may only contain imports and named declarations")
                }
                _ => {}
            }
        }
        if entry {
            ctx.pos = (1, 1);
            ctx.emit("fn main() {");
            ctx.block(&unit.ast, Scope::default(), true, true)?;
            ctx.emit("}");
        } else {
            ctx.emit("}");
        }
    }
    for (fields, i) in records {
        let t = (0..fields.len()).map(|i| format!("T{i}")).collect();
        let f = fields
            .iter()
            .enumerate()
            .map(|(i, n)| format!("{}:T{i},", id(n)))
            .collect::<String>();
        src.push_str(&format!("struct LrRecord{i}{}{{{f}}}\n", generic(t)));
    }
    Ok(Source::finish(
        &src,
        project.units.keys().cloned().collect(),
    ))
}
