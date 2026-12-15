#[derive(Clone, Debug, PartialEq)]
pub enum K {
    Word(String),
    Num(String),
    Str(String),
    Char(char),
    Sym(&'static str),
    Eof,
}
#[derive(Clone, Debug)]
pub struct Token {
    pub k: K,
    pub line: usize,
    pub col: usize,
    pub end_col: usize,
}
#[derive(Debug)]
pub struct Error(pub usize, pub usize, pub String);
pub type R<T> = Result<T, Error>;

pub fn lex(src: &str) -> R<(bool, Vec<Token>)> {
    let mut chars = src.chars().peekable();
    let mut line = 1;
    let mut col = 1;
    let mut mode = None;
    let mut out = Vec::new();
    while let Some(c) = chars.next() {
        let start = col;
        col += 1;
        if c == '\n' {
            line += 1;
            col = 1;
            continue;
        }
        if c.is_whitespace() {
            continue;
        }
        let err = |s: &str| Error(line, start, s.into());
        let k = if c == '-' && chars.peek() == Some(&'-') {
            chars.next();
            col += 1;
            let mut text = String::new();
            while let Some(&d) = chars.peek() {
                if d == '\n' {
                    break;
                }
                text.push(chars.next().unwrap());
                col += 1;
            }
            if let Some(directive) = text.strip_prefix('!') {
                let m = match directive.trim() {
                    "strict" => false,
                    "nonstrict" => true,
                    _ => return Err(err("unknown compiler directive")),
                };
                if !out.is_empty() || mode.is_some_and(|old| old != m) {
                    return Err(err("misplaced or conflicting typing directive"));
                }
                mode = Some(m);
            }
            continue;
        } else if c == '"' || c == '\'' {
            let mut text = String::new();
            loop {
                let d = chars.next().ok_or_else(|| err("unterminated string"))?;
                col += 1;
                if d == c {
                    break;
                }
                if d == '\n' || d == '\r' {
                    return Err(err("unterminated string"));
                }
                text.push(if d == '\\' {
                    col += 1;
                    match chars.next() {
                        Some('n') => '\n',
                        Some('r') => '\r',
                        Some('t') => '\t',
                        Some('0') => '\0',
                        Some('"') => '"',
                        Some('\'') => '\'',
                        Some('\\') => '\\',
                        _ => return Err(err("invalid string escape")),
                    }
                } else {
                    d
                });
            }
            if c == '\'' && text.chars().count() == 1 {
                K::Char(text.chars().next().unwrap())
            } else {
                K::Str(text)
            }
        } else if c.is_ascii_digit() {
            let mut text = c.to_string();
            while chars.peek().is_some_and(|x| x.is_ascii_digit()) {
                text.push(chars.next().unwrap());
                col += 1;
            }
            if chars.peek() == Some(&'.')
                && chars.clone().nth(1).is_some_and(|x| x.is_ascii_digit())
            {
                text.push(chars.next().unwrap());
                col += 1;
                while chars.peek().is_some_and(|x| x.is_ascii_digit()) {
                    text.push(chars.next().unwrap());
                    col += 1;
                }
            }
            if chars.peek().is_some_and(|x| *x == 'e' || *x == 'E') {
                text.push(chars.next().unwrap());
                col += 1;
                if chars.peek().is_some_and(|x| *x == '-' || *x == '+') {
                    text.push(chars.next().unwrap());
                    col += 1;
                }
                if !chars.peek().is_some_and(|x| x.is_ascii_digit()) {
                    return Err(err("invalid numeric exponent"));
                }
                while chars.peek().is_some_and(|x| x.is_ascii_digit()) {
                    text.push(chars.next().unwrap());
                    col += 1;
                }
            }
            K::Num(text)
        } else if c.is_ascii_alphabetic() || c == '_' {
            let mut text = c.to_string();
            while chars
                .peek()
                .is_some_and(|d| d.is_ascii_alphanumeric() || *d == '_')
            {
                text.push(chars.next().unwrap());
                col += 1;
            }
            K::Word(text)
        } else {
            let double = match (c, chars.peek().copied()) {
                ('=', Some('=')) => "==",
                ('~' | '!', Some('=')) => "!=",
                ('<', Some('=')) => "<=",
                ('>', Some('=')) => ">=",
                ('-', Some('>')) => "->",
                ('=', Some('>')) => "=>",
                ('.', Some('.')) => "..",
                _ => "",
            };
            if !double.is_empty() {
                chars.next();
                col += 1;
                K::Sym(double)
            } else {
                K::Sym(match c {
                    '+' => "+",
                    '-' => "-",
                    '*' => "*",
                    '/' => "/",
                    '%' => "%",
                    '=' => "=",
                    '<' => "<",
                    '>' => ">",
                    '(' => "(",
                    ')' => ")",
                    '[' => "[",
                    ']' => "]",
                    '{' => "{",
                    '}' => "}",
                    '.' => ".",
                    ',' => ",",
                    ':' => ":",
                    ';' => ";",
                    '&' => "&",
                    '|' => "|",
                    '!' => "!",
                    _ => return Err(err("invalid character")),
                })
            }
        };
        out.push(Token {
            k,
            line,
            col: start,
            end_col: col,
        });
    }
    out.push(Token {
        k: K::Eof,
        line,
        col,
        end_col: col,
    });
    Ok((mode.unwrap_or_default(), out))
}
