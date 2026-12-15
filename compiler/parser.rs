use crate::{
    ast::*,
    lexer::{Error, Token, K, R},
};
const KW: &[&str] = &[
    "local", "constant", "fn", "end", "if", "elseif", "else", "then", "while", "do", "for", "in",
    "break", "continue", "return", "struct", "enum", "match", "from", "import", "true", "false",
    "and", "or", "not", "mut", "unsafe", "move",
];
pub fn parse(tokens: Vec<Token>) -> R<Block> {
    parse_all(tokens).map_err(|errors| errors.into_iter().next().unwrap())
}
pub fn parse_all(tokens: Vec<Token>) -> Result<Block, Vec<Error>> {
    let mut p = Parser {
        tokens,
        i: 0,
        depth: 0,
        errors: Vec::new(),
    };
    let mut block = Vec::new();
    // Recover only at top-level statement boundaries. Nested structure after
    // an error is unreliable; do not lower any partial result.
    p.depth = 1;
    while p.t().k != K::Eof && p.errors.len() < 12 {
        if p.take(";") {
            continue;
        }
        let start = p.i;
        match p.stmt() {
            Ok(s) => block.push(s),
            Err(error) => {
                p.errors.push(error);
                if p.i == start {
                    p.next();
                }
                let line = p.tokens[start].line;
                while p.t().k != K::Eof {
                    if p.take(";") {
                        break;
                    }
                    if p.t().line > line
                        && ["local", "fn", "struct", "enum", "import", "from"]
                            .iter()
                            .any(|s| p.at(s))
                    {
                        break;
                    }
                    p.next();
                }
            }
        }
    }
    if p.errors.is_empty() {
        Ok(block)
    } else {
        Err(p.errors)
    }
}
struct Parser {
    tokens: Vec<Token>,
    i: usize,
    depth: usize,
    errors: Vec<Error>,
}
impl Parser {
    fn t(&self) -> &Token {
        &self.tokens[self.i]
    }
    fn next(&mut self) -> K {
        let t = self.t().k.clone();
        if t != K::Eof {
            self.i += 1;
        }
        t
    }
    fn at(&self, s: &str) -> bool {
        match &self.t().k {
            K::Word(w) => w == s,
            K::Sym(w) => *w == s,
            _ => false,
        }
    }
    fn take(&mut self, s: &str) -> bool {
        if self.at(s) {
            self.next();
            true
        } else {
            false
        }
    }
    fn error(&self, s: impl Into<String>) -> Error {
        Error(self.t().line, self.t().col, s.into())
    }
    fn need(&mut self, s: &str) -> R<()> {
        if self.take(s) {
            Ok(())
        } else {
            Err(self.error(format!("expected `{s}`")))
        }
    }
    fn name(&mut self) -> R<String> {
        match self.t().k.clone() {
            K::Word(w) if !KW.contains(&w.as_str()) => {
                self.next();
                Ok(w)
            }
            _ => Err(self.error("expected identifier")),
        }
    }
    fn string(&mut self) -> R<String> {
        match self.t().k.clone() {
            K::Str(w) => {
                self.next();
                Ok(w)
            }
            K::Char(w) => {
                self.next();
                Ok(w.to_string())
            }
            _ => Err(self.error("expected module string")),
        }
    }
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        if self.depth >= 96 {
            return Err(self.error("syntax nesting limit exceeded"));
        }
        self.depth += 1;
        let r = f(self);
        self.depth -= 1;
        r
    }
    fn list<T>(&mut self, end: &str, mut read: impl FnMut(&mut Self) -> R<T>) -> R<Vec<T>> {
        let mut v = Vec::new();
        if !self.take(end) {
            loop {
                v.push(read(self)?);
                if self.take(end) {
                    break;
                }
                self.need(",")?;
                if self.take(end) {
                    break;
                }
            }
        }
        Ok(v)
    }
    fn ty(&mut self) -> R<Ty> {
        self.nested(Self::ty_inner)
    }
    fn ty_inner(&mut self) -> R<Ty> {
        if self.take("&") {
            let lifetime = if self.take("[") {
                let n = self.name()?;
                self.need("]")?;
                Some(n)
            } else {
                None
            };
            let m = self.take("mut");
            return Ok(Ty::Ref(lifetime, m, Box::new(self.ty()?)));
        }
        if self.take("fn") {
            self.need("(")?;
            let args = self.list(")", Self::ty)?;
            self.need("->")?;
            return Ok(Ty::Function(args, Box::new(self.ty()?)));
        }
        if self.take("[") {
            let t = self.ty()?;
            let n = if self.take(";") {
                match &self.t().k {
                    K::Num(s) if s.bytes().all(|b| b.is_ascii_digit()) => {
                        let n = s.clone();
                        self.next();
                        Some(n)
                    }
                    _ => return Err(self.error("expected integer array length")),
                }
            } else {
                None
            };
            self.need("]")?;
            return Ok(Ty::Array(Box::new(t), n));
        }
        if self.take("(") {
            return Ok(Ty::Tuple(self.list(")", Self::ty)?));
        }
        let name = self.name()?;
        let args = if self.take("<") {
            self.list(">", Self::ty)?
        } else {
            vec![]
        };
        Ok(Ty::Name(name, args))
    }
    fn generics(&mut self) -> R<Vec<String>> {
        if self.take("<") {
            self.list(">", Self::name)
        } else {
            Ok(vec![])
        }
    }
    fn block(&mut self, ends: &[&str]) -> R<Block> {
        self.nested(|p| {
            let mut v = Vec::new();
            while p.t().k != K::Eof && !ends.iter().any(|e| p.at(e)) {
                if !p.take(";") {
                    v.push(p.stmt()?);
                }
            }
            Ok(v)
        })
    }
    fn arms(&mut self) -> R<Vec<(String, Vec<String>, Block)>> {
        let mut arms = Vec::new();
        while self.t().k != K::Eof && !self.at("end") {
            let mut tag = self.name()?;
            while self.take(".") {
                tag.push('.');
                tag.push_str(&self.name()?);
            }
            let bindings = if self.take("(") {
                self.list(")", Self::name)?
            } else {
                vec![]
            };
            self.need("=>")?;
            let mut body = Vec::new();
            while self.t().k != K::Eof && !self.at("end") && !self.arm_start() {
                if !self.take(";") {
                    body.push(self.stmt()?);
                }
            }
            arms.push((tag, bindings, body));
        }
        Ok(arms)
    }
    fn arm_start(&self) -> bool {
        if !matches!(&self.t().k,K::Word(w) if !KW.contains(&w.as_str())) {
            return false;
        }
        let mut j = self.i + 1;
        while matches!(self.tokens.get(j).map(|t| &t.k), Some(K::Sym(".")))
            && matches!(self.tokens.get(j + 1).map(|t| &t.k), Some(K::Word(w)) if !KW.contains(&w.as_str()))
        {
            j += 2;
        }
        if matches!(self.tokens.get(j).map(|t| &t.k), Some(K::Sym("("))) {
            j += 1;
            while matches!(
                self.tokens.get(j).map(|t| &t.k),
                Some(K::Word(_) | K::Sym(","))
            ) {
                j += 1;
            }
            if !matches!(self.tokens.get(j).map(|t| &t.k), Some(K::Sym(")"))) {
                return false;
            }
            j += 1;
        }
        matches!(self.tokens.get(j).map(|t| &t.k), Some(K::Sym("=>")))
    }
    fn stmt(&mut self) -> R<Stmt> {
        let pos = (self.t().line, self.t().col);
        let s = if self.take("local") {
            let c = self.take("constant");
            let function_token = self.i;
            let n = self.name()?;
            if !c && n == "function" && matches!(&self.t().k, K::Word(_)) {
                let n = self.name()?;
                let kind = self.closure(false)?;
                S::Local(n, false, None, self.spanned(function_token, kind))
            } else {
                let t = if self.take(":") {
                    Some(self.ty()?)
                } else {
                    None
                };
                self.need("=")?;
                S::Local(n, c, t, self.expr(0)?)
            }
        } else if self.take("fn") {
            let n = self.name()?;
            let g = self.generics()?;
            self.need("(")?;
            let p = self.list(")", |p| {
                let n = p.name()?;
                let t = if p.take(":") { Some(p.ty()?) } else { None };
                Ok((n, t))
            })?;
            let t = if self.take("->") {
                Some(self.ty()?)
            } else {
                None
            };
            let b = self.block(&["end"])?;
            self.need("end")?;
            S::Fn(n, g, p, t, b)
        } else if self.take("if") {
            let mut a = vec![];
            loop {
                let e = self.expr(0)?;
                self.need("then")?;
                a.push((e, self.block(&["elseif", "else", "end"])?));
                if !self.take("elseif") {
                    break;
                }
            }
            let b = if self.take("else") {
                self.block(&["end"])?
            } else {
                vec![]
            };
            self.need("end")?;
            S::If(a, b)
        } else if self.take("while") {
            let e = self.expr(0)?;
            self.need("do")?;
            let b = self.block(&["end"])?;
            self.need("end")?;
            S::While(e, b)
        } else if self.take("for") {
            let n = self.name()?;
            let range = self.take("=");
            if !range {
                self.need("in")?;
            }
            let a = self.expr(0)?;
            let z = if range {
                self.need(",")?;
                Some(self.expr(0)?)
            } else {
                None
            };
            self.need("do")?;
            let b = self.block(&["end"])?;
            self.need("end")?;
            S::For(n, a, z, b)
        } else if self.take("break") {
            S::Break
        } else if self.take("continue") {
            S::Continue
        } else if self.take("return") {
            let e = if self.t().line != pos.0
                || self.t().k == K::Eof
                || [";", "end", "elseif", "else"].iter().any(|x| self.at(x))
                || self.arm_start()
            {
                None
            } else {
                Some(self.expr(0)?)
            };
            S::Return(e)
        } else if self.take("struct") {
            let n = self.name()?;
            let g = self.generics()?;
            let mut f = vec![];
            while !self.take("end") {
                let key = self.name()?;
                self.need(":")?;
                f.push((key, self.ty()?));
                self.take(",");
            }
            S::Struct(n, g, f)
        } else if self.take("enum") {
            let n = self.name()?;
            let g = self.generics()?;
            let mut v = vec![];
            while !self.take("end") {
                let key = self.name()?;
                let args = if self.take("(") {
                    self.list(")", Self::ty)?
                } else {
                    vec![]
                };
                v.push((key, args));
                self.take(",");
            }
            S::Enum(n, g, v)
        } else if self.take("match") {
            let e = self.expr(0)?;
            self.need("do")?;
            let a = self.nested(Self::arms)?;
            self.need("end")?;
            S::Match(e, a)
        } else if self.take("import") {
            if self.depth != 1 {
                return Err(Error(
                    pos.0,
                    pos.1,
                    "imports must be at module scope".into(),
                ));
            }
            S::Import(self.string()?, None)
        } else if self.take("from") {
            if self.depth != 1 {
                return Err(Error(
                    pos.0,
                    pos.1,
                    "imports must be at module scope".into(),
                ));
            }
            let m = self.string()?;
            self.need("import")?;
            S::Import(m, Some(self.name()?))
        } else {
            let e = self.expr(0)?;
            if self.take("=") {
                if !matches!(e.kind, E::Var(_) | E::Field(..) | E::Index(_, _))
                    && !matches!(&e.kind, E::Unary(op, _) if op == "*")
                {
                    return Err(Error(pos.0, pos.1, "invalid assignment target".into()));
                }
                S::Assign(e, self.expr(0)?)
            } else if matches!(e.kind, E::Call(_, _)) {
                S::Expr(e)
            } else {
                return Err(self.error("expected assignment or function call"));
            }
        };
        Ok(Stmt(pos, s))
    }
    fn expr(&mut self, min: u8) -> R<Expr> {
        self.nested(|p| p.expr_inner(min))
    }
    fn span_since(&self, start: usize) -> Span {
        let first = &self.tokens[start];
        let last = &self.tokens[self.i - 1];
        Span {
            start: (first.line, first.col),
            end: (last.line, last.end_col),
        }
    }
    fn spanned(&self, start: usize, kind: E) -> Expr {
        Expr {
            kind,
            span: self.span_since(start),
        }
    }
    fn closure(&mut self, move_capture: bool) -> R<E> {
        self.need("(")?;
        let p = self.list(")", |p| {
            let n = p.name()?;
            let t = if p.take(":") { Some(p.ty()?) } else { None };
            Ok((n, t))
        })?;
        let r = if self.take("->") {
            Some(self.ty()?)
        } else {
            None
        };
        let b = self.block(&["end"])?;
        self.need("end")?;
        Ok(E::Closure(move_capture, p, r, b))
    }
    fn expr_inner(&mut self, min: u8) -> R<Expr> {
        let pos = (self.t().line, self.t().col);
        let token = self.i;
        let mut group = None;
        let kind = match self.next() {
            K::Num(n) => E::Num(n),
            K::Str(s) => E::Str(s),
            K::Char(c) => E::Char(c),
            K::Word(w) if w == "fn" => {
                let move_capture = self.take("move");
                self.closure(move_capture)?
            }
            K::Word(w) if w == "true" || w == "false" => E::Bool(w == "true"),
            K::Sym("(") => {
                if self.take(")") {
                    E::Tuple(vec![])
                } else {
                    let first = self.expr(0)?;
                    if self.take(",") {
                        let mut a = vec![first];
                        a.extend(self.list(")", |p| p.expr(0))?);
                        E::Tuple(a)
                    } else {
                        self.need(")")?;
                        // Parentheses do not change lowering or name resolution.
                        // Keep the inner span for diagnostics on the grouped value.
                        group = Some(first.span);
                        first.kind
                    }
                }
            }
            K::Sym("[") => E::Array(self.list("]", |p| p.expr(0))?),
            K::Sym("{") => E::Record(None, self.fields()?),
            K::Sym(s @ ("-" | "!" | "&" | "*")) => {
                let mut s = s.to_string();
                if s == "&" && self.take("mut") {
                    s = "&mut ".into();
                }
                E::Unary(s, Box::new(self.expr(8)?))
            }
            K::Word(w) if w == "not" => E::Unary("!".into(), Box::new(self.expr(8)?)),
            K::Word(w) if !KW.contains(&w.as_str()) => {
                if self.take("{") {
                    E::Record(Some(w), self.fields()?)
                } else {
                    E::Var(w)
                }
            }
            _ => {
                self.i = token;
                return Err(Error(pos.0, pos.1, "expected expression".into()));
            }
        };
        let mut e = self.spanned(token, kind);
        if let Some(span) = group {
            e.span = span;
        }
        let mut chain = 0;
        loop {
            if chain >= 96 {
                return Err(self.error("expression chain limit exceeded"));
            }
            chain += 1;
            if self.take(".") {
                let member_token = self.i;
                let name = self.name()?;
                e = self.spanned(
                    token,
                    E::Field(Box::new(e), name, self.span_since(member_token)),
                );
                continue;
            }
            if self.take("[") {
                let index = self.expr(0)?;
                self.need("]")?;
                e = self.spanned(token, E::Index(Box::new(e), Box::new(index)));
                continue;
            }
            if self.take("(") {
                let args = self.list(")", |p| p.expr(0))?;
                e = self.spanned(token, E::Call(Box::new(e), args));
                continue;
            }
            let op = match &self.t().k {
                K::Word(w) => w.as_str(),
                K::Sym(s) => s,
                _ => break,
            };
            let prec = match op {
                "or" => 1,
                "and" => 2,
                "==" | "!=" | "<" | ">" | "<=" | ">=" => 3,
                ".." => 4,
                "+" | "-" => 5,
                "*" | "/" | "%" => 6,
                _ => break,
            };
            if prec < min {
                break;
            }
            let op = op.to_owned();
            self.next();
            let rhs = self.expr(prec + 1)?;
            e = self.spanned(token, E::Binary(op, Box::new(e), Box::new(rhs)));
        }
        Ok(e)
    }
    fn fields(&mut self) -> R<Vec<(String, Expr)>> {
        self.list("}", |p| {
            let n = p.name()?;
            p.need("=")?;
            Ok((n, p.expr(0)?))
        })
    }
}
