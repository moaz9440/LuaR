pub type Block = Vec<Stmt>;
pub type Pos = (usize, usize);
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Name(String, Vec<Ty>),
    Ref(Option<String>, bool, Box<Ty>),
    Function(Vec<Ty>, Box<Ty>),
    Array(Box<Ty>, Option<String>),
    Tuple(Vec<Ty>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: Pos,
    pub end: Pos,
}
impl Span {
    pub fn point(start: Pos) -> Self {
        Self {
            start,
            end: (start.0, start.1 + 1),
        }
    }
}
#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: E,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub enum E {
    Var(String),
    Num(String),
    Str(String),
    Char(char),
    Closure(bool, Vec<(String, Option<Ty>)>, Option<Ty>, Block),
    Bool(bool),
    Array(Vec<Expr>),
    Tuple(Vec<Expr>),
    Record(Option<String>, Vec<(String, Expr)>),
    Field(Box<Expr>, String, Span),
    Index(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
}
#[derive(Clone, Debug)]
pub struct Stmt(pub Pos, pub S);
#[derive(Clone, Debug)]
pub enum S {
    Local(String, bool, Option<Ty>, Expr),
    Assign(Expr, Expr),
    Expr(Expr),
    Return(Option<Expr>),
    If(Vec<(Expr, Block)>, Block),
    While(Expr, Block),
    For(String, Expr, Option<Expr>, Block),
    Break,
    Continue,
    Fn(
        String,
        Vec<String>,
        Vec<(String, Option<Ty>)>,
        Option<Ty>,
        Block,
    ),
    Struct(String, Vec<String>, Vec<(String, Ty)>),
    Enum(String, Vec<String>, Vec<(String, Vec<Ty>)>),
    Match(Expr, Vec<(String, Vec<String>, Block)>),
    Import(String, Option<String>),
}
