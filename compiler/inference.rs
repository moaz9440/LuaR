use crate::ast::*;
use std::collections::{BTreeMap, BTreeSet};
pub type Env = BTreeMap<String, Ty>;
pub type Locals = BTreeSet<String>;
type Calls<'a> = dyn FnMut(&str, &[Expr], &Env, &Locals) + 'a;
fn simple(n: &str) -> Ty {
    Ty::Name(n.into(), vec![])
}
pub fn literal(e: &Expr) -> Option<Ty> {
    Some(match &e.kind {
        E::Num(n) => simple(if n.contains(['.', 'e', 'E']) {
            "f64"
        } else {
            "i32"
        }),
        E::Bool(_) => simple("bool"),
        E::Str(_) => simple("string"),
        E::Char(_) => simple("char"),
        E::Record(Some(n), _) => simple(n),
        _ => return None,
    })
}
pub fn expr(e: &Expr, env: &Env, ret: &Env, locals: &Locals) -> Option<Ty> {
    if let Some(t) = literal(e) {
        return Some(t);
    }
    match &e.kind {
        E::Var(n) => env.get(n).cloned(),
        E::Closure(_, params, Some(result), _) => Some(Ty::Function(
            params
                .iter()
                .map(|(_, t)| t.clone())
                .collect::<Option<_>>()?,
            Box::new(result.clone()),
        )),
        E::Call(f, _) => {
            if let E::Var(n) = &f.kind {
                if locals.contains(n) {
                    match env.get(n)? {
                        Ty::Function(_, t) => Some((**t).clone()),
                        _ => None,
                    }
                } else {
                    ret.get(n).cloned()
                }
            } else {
                None
            }
        }
        E::Unary(op, e) if op.starts_with('&') => Some(Ty::Ref(
            None,
            op != "&",
            Box::new(expr(e, env, ret, locals)?),
        )),
        E::Unary(op, e) if op == "*" => {
            if let Ty::Ref(_, _, t) = expr(e, env, ret, locals)? {
                Some(*t)
            } else {
                None
            }
        }
        E::Unary(op, _) if op == "!" => Some(simple("bool")),
        E::Unary(_, e) => expr(e, env, ret, locals),
        E::Binary(op, _, _)
            if ["and", "or", "==", "!=", "<", ">", "<=", ">="].contains(&op.as_str()) =>
        {
            Some(simple("bool"))
        }
        E::Binary(op, _, _) if op == ".." => Some(simple("string")),
        E::Binary(_, a, b) => {
            if literal(a).is_some() {
                expr(b, env, ret, locals).or_else(|| expr(a, env, ret, locals))
            } else {
                expr(a, env, ret, locals).or_else(|| expr(b, env, ret, locals))
            }
        }
        E::Tuple(es) => Some(Ty::Tuple(
            es.iter()
                .map(|e| expr(e, env, ret, locals))
                .collect::<Option<_>>()?,
        )),
        E::Array(es) => Some(Ty::Array(
            Box::new(expr(es.first()?, env, ret, locals)?),
            Some(es.len().to_string()),
        )),
        _ => None,
    }
}
fn visit(e: &Expr, cb: &mut impl FnMut(&str, &[Expr])) {
    match &e.kind {
        E::Call(f, args) => {
            if let E::Var(n) = &f.kind {
                cb(n, args);
            }
            visit(f, cb);
            for a in args {
                visit(a, cb);
            }
        }
        E::Array(a) | E::Tuple(a) => {
            for e in a {
                visit(e, cb)
            }
        }
        E::Record(_, a) => {
            for (_, e) in a {
                visit(e, cb)
            }
        }
        E::Field(e, _, _) | E::Unary(_, e) => visit(e, cb),
        E::Index(a, b) | E::Binary(_, a, b) => {
            visit(a, cb);
            visit(b, cb);
        }
        _ => {}
    }
}
fn walk(
    block: &Block,
    initial: &Env,
    visible: &Locals,
    ret: &Env,
    cb: &mut Calls<'_>,
    outputs: &mut Vec<Option<Ty>>,
) {
    let mut env = initial.clone();
    let mut locals = visible.clone();
    for Stmt(_, s) in block {
        let inspect = |e: &Expr, cb: &mut Calls<'_>| {
            visit(e, &mut |n, a| {
                if !locals.contains(n) {
                    cb(n, a, &env, &locals);
                }
            });
        };
        match s {
            S::Local(n, _, t, e) => {
                inspect(e, cb);
                if let Some(t) = t.clone().or_else(|| expr(e, &env, ret, &locals)) {
                    env.insert(n.clone(), t);
                } else {
                    env.remove(n);
                }
                locals.insert(n.clone());
            }
            S::Assign(a, b) => {
                inspect(a, cb);
                inspect(b, cb);
            }
            S::Expr(e) => inspect(e, cb),
            S::Return(e) => match e {
                Some(e) => {
                    inspect(e, cb);
                    outputs.push(expr(e, &env, ret, &locals));
                }
                None => outputs.push(Some(simple("void"))),
            },
            S::While(e, b) => {
                inspect(e, cb);
                walk(b, &env, &locals, ret, cb, outputs);
            }
            S::For(n, e, z, b) => {
                inspect(e, cb);
                let mut inner = env.clone();
                inner.remove(n);
                if let Some(z) = z {
                    inspect(z, cb);
                    if let Some(t) = expr(e, &env, ret, &locals) {
                        inner.insert(n.clone(), t);
                    }
                }
                let mut visible = locals.clone();
                visible.insert(n.clone());
                walk(b, &inner, &visible, ret, cb, outputs);
            }
            S::If(arms, b) => {
                for (e, a) in arms {
                    inspect(e, cb);
                    walk(a, &env, &locals, ret, cb, outputs);
                }
                walk(b, &env, &locals, ret, cb, outputs);
            }
            S::Match(e, arms) => {
                inspect(e, cb);
                for (_, bindings, a) in arms {
                    let mut visible = locals.clone();
                    let mut inner = env.clone();
                    for n in bindings.iter().filter(|n| n.as_str() != "_") {
                        inner.remove(n);
                        visible.insert(n.clone());
                    }
                    walk(a, &inner, &visible, ret, cb, outputs);
                }
            }
            _ => {}
        }
    }
}
pub struct Signature {
    pub args: Vec<Option<Ty>>,
    pub ret: Option<Ty>,
}
pub fn signatures(b: &Block) -> BTreeMap<String, Signature> {
    let fs = b
        .iter()
        .filter_map(|Stmt(_, s)| {
            if let S::Fn(n, _, p, r, b) = s {
                Some((n, p, r, b))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let mut sigs = BTreeMap::new();
    for (n, p, r, _) in &fs {
        sigs.insert(
            (*n).clone(),
            Signature {
                args: p.iter().map(|(_, t)| t.clone()).collect(),
                ret: (*r).clone(),
            },
        );
    }
    let mut ret = Env::new();
    for (n, s) in &sigs {
        if let Some(t) = &s.ret {
            ret.insert(n.clone(), t.clone());
        }
    }
    for _ in 0..=fs.len().min(32) {
        let mut seen = BTreeMap::<(String, usize), Vec<Ty>>::new();
        let mut inferred = Env::new();
        let mut collect = |n: &str, args: &[Expr], env: &Env, locals: &Locals| {
            if sigs.contains_key(n) {
                for (i, a) in args.iter().enumerate() {
                    if let Some(t) = expr(a, env, &ret, locals) {
                        seen.entry((n.into(), i)).or_default().push(t);
                    }
                }
            }
        };
        walk(
            b,
            &Env::new(),
            &Locals::new(),
            &ret,
            &mut collect,
            &mut vec![],
        );
        for (n, p, r, b) in &fs {
            let env = p
                .iter()
                .zip(&sigs[*n].args)
                .filter_map(|((n, _), t)| t.clone().map(|t| (n.clone(), t)))
                .collect();
            let mut outs = vec![];
            let locals = p.iter().map(|(n, _)| n.clone()).collect();
            walk(b, &env, &locals, &ret, &mut collect, &mut outs);
            if r.is_none() {
                let ts = outs.iter().flatten().collect::<Vec<_>>();
                if outs.is_empty() {
                    inferred.insert((*n).clone(), simple("void"));
                } else if let Some(first) = ts.first() {
                    if ts.iter().all(|t| t == first) {
                        inferred.insert((*n).clone(), (**first).clone());
                    }
                }
            }
        }
        let mut change = false;
        for (n, p, _, _) in &fs {
            let s = sigs.get_mut(*n).unwrap();
            for (i, (_, ann)) in p.iter().enumerate() {
                if ann.is_none() {
                    if let Some(ts) = seen.get(&((*n).clone(), i)) {
                        let new = if ts.iter().all(|t| t == &ts[0]) {
                            Some(ts[0].clone())
                        } else {
                            None
                        };
                        change |= s.args[i] != new;
                        s.args[i] = new;
                    }
                }
            }
        }
        for (n, t) in inferred {
            let s = sigs.get_mut(&n).unwrap();
            if s.ret.as_ref() != Some(&t) {
                s.ret = Some(t.clone());
                ret.insert(n, t);
                change = true;
            }
        }
        if !change {
            break;
        }
    }
    sigs
}
fn category(t: &Ty) -> Option<&str> {
    if let Ty::Name(n, _) = t {
        Some(match n.as_str() {
            "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64"
            | "u128" | "usize" => "int",
            "f32" | "f64" => "float",
            n => n,
        })
    } else {
        None
    }
}
pub fn adapts(
    block: &[Stmt],
    name: &str,
    start: Option<&Ty>,
    env: &Env,
    ret: &Env,
    outer: &Locals,
) -> bool {
    let kind = start.and_then(category);
    fn visit(
        b: &[Stmt],
        name: &str,
        kind: Option<&str>,
        env: &Env,
        ret: &Env,
        outer: &Locals,
    ) -> bool {
        let mut env = env.clone();
        let mut locals = outer.clone();
        for Stmt(_, s) in b {
            match s {
                S::Local(n, _, _, _) if n == name => break,
                S::Local(n, _, t, e) => {
                    if let Some(t) = t.clone().or_else(|| expr(e, &env, ret, &locals)) {
                        env.insert(n.clone(), t);
                    } else {
                        env.remove(n);
                    }
                    locals.insert(n.clone());
                }
                S::Assign(
                    Expr {
                        kind: E::Var(n), ..
                    },
                    e,
                ) if n == name => {
                    if expr(e, &env, ret, &locals)
                        .as_ref()
                        .and_then(category)
                        .is_some_and(|k| Some(k) != kind)
                    {
                        return true;
                    }
                }
                S::While(_, b) => {
                    if visit(b, name, kind, &env, ret, &locals) {
                        return true;
                    }
                }
                S::For(n, _, _, b) if n != name => {
                    let mut inner = env.clone();
                    inner.remove(n);
                    let mut visible = locals.clone();
                    visible.insert(n.clone());
                    if visit(b, name, kind, &inner, ret, &visible) {
                        return true;
                    }
                }
                S::If(a, b) => {
                    if a.iter()
                        .any(|(_, b)| visit(b, name, kind, &env, ret, &locals))
                        || visit(b, name, kind, &env, ret, &locals)
                    {
                        return true;
                    }
                }
                S::Match(_, a) => {
                    if a.iter().any(|(_, v, b)| {
                        if v.iter().any(|n| n == name) {
                            return false;
                        }
                        let mut inner = env.clone();
                        let mut visible = locals.clone();
                        for binding in v.iter().filter(|n| n.as_str() != "_") {
                            inner.remove(binding);
                            visible.insert(binding.clone());
                        }
                        visit(b, name, kind, &inner, ret, &visible)
                    }) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }
    let mut locals = outer.clone();
    locals.insert(name.into());
    let mut env = env.clone();
    env.remove(name);
    if let Some(t) = start {
        env.insert(name.into(), t.clone());
    }
    visit(block, name, kind, &env, ret, &locals)
}
pub type Dynamic = BTreeSet<String>;
