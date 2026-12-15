#[derive(Debug, PartialEq)]
enum LrValue {
    Int(i128),
    UInt(u128),
    Float(f64),
    Text(String),
    Bool(bool),
    Char(char),
}
impl From<u128> for LrValue {
    fn from(v: u128) -> Self {
        Self::UInt(v)
    }
}
impl From<char> for LrValue {
    fn from(v: char) -> Self {
        Self::Char(v)
    }
}
macro_rules! lr_int { ($($t:ty),*) => { $(impl From<$t> for LrValue { fn from(v:$t)->Self { Self::Int(v as i128) } })* }; }
lr_int!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, usize);
impl From<f32> for LrValue {
    fn from(v: f32) -> Self {
        Self::Float(v.into())
    }
}
impl From<f64> for LrValue {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}
impl From<String> for LrValue {
    fn from(v: String) -> Self {
        Self::Text(v)
    }
}
impl From<bool> for LrValue {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}
trait LrTaggedEq {
    fn lr_eq(&self, value: &LrValue) -> bool;
}
impl LrTaggedEq for LrValue {
    fn lr_eq(&self, value: &LrValue) -> bool {
        self == value
    }
}
impl LrTaggedEq for String {
    fn lr_eq(&self, value: &LrValue) -> bool {
        matches!(value, LrValue::Text(other) if self == other)
    }
}
macro_rules! lr_copy_eq { ($($t:ty),*) => { $(impl LrTaggedEq for $t {
    fn lr_eq(&self, value: &LrValue) -> bool { LrValue::from(*self) == *value }
})* }; }
lr_copy_eq!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64, bool, char);
fn lr_eq_left(a: &LrValue, b: &impl LrTaggedEq) -> bool {
    b.lr_eq(a)
}
fn lr_eq_right(a: &impl LrTaggedEq, b: &LrValue) -> bool {
    a.lr_eq(b)
}
impl std::fmt::Display for LrValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Int(v) => v.fmt(f),
            Self::Float(v) => v.fmt(f),
            Self::Text(v) => v.fmt(f),
            Self::Bool(v) => v.fmt(f),
            Self::UInt(v) => v.fmt(f),
            Self::Char(v) => v.fmt(f),
        }
    }
}
macro_rules! lr_arith { ($tr:ident,$m:ident,$op:tt) => { impl std::ops::$tr for &LrValue {
    type Output=LrValue;
    fn $m(self,rhs:Self)->LrValue{match (self,rhs) {
        (LrValue::Int(a),LrValue::Int(b))=>LrValue::Int(a $op b),
        (LrValue::UInt(a),LrValue::UInt(b))=>LrValue::UInt(a $op b),
        (LrValue::Float(a),LrValue::Float(b))=>LrValue::Float(a $op b),
        _=>panic!("LuaR: arithmetic on incompatible adaptive values"),
    }}
}}; }
lr_arith!(Add,add,+);
lr_arith!(Sub,sub,-);
lr_arith!(Mul,mul,*);
lr_arith!(Div,div,/);
lr_arith!(Rem,rem,%);
macro_rules! lr_print { ($($x:expr),* $(,)?) => {{
    let mut fields = Vec::<String>::new(); $(fields.push(format!("{}", $x));)*
    println!("{}",fields.join("\t"));
}}; }
mod lr_core {
    pub(super) fn lr_to_string(v: impl std::fmt::Display) -> String {
        v.to_string()
    }
    pub(super) fn lr_box<T>(v: T) -> Box<T> {
        Box::new(v)
    }
    pub(super) fn lr_drop<T>(v: T) {
        drop(v);
    }
    pub(super) fn lr_parse_int(s: &String) -> Result<i64, String> {
        s.parse::<i64>().map_err(|e| e.to_string())
    }
}
mod lr_math {
    pub(super) const lr_PI: f64 = std::f64::consts::PI;
    pub(super) fn lr_sqrt(x: f64) -> f64 {
        x.sqrt()
    }
    pub(super) fn lr_sin(x: f64) -> f64 {
        x.sin()
    }
    pub(super) fn lr_cos(x: f64) -> f64 {
        x.cos()
    }
    pub(super) fn lr_tan(x: f64) -> f64 {
        x.tan()
    }
    pub(super) fn lr_floor(x: f64) -> f64 {
        x.floor()
    }
    pub(super) fn lr_ceil(x: f64) -> f64 {
        x.ceil()
    }
    pub(super) fn lr_round(x: f64) -> f64 {
        x.round()
    }
    pub(super) fn lr_abs(x: f64) -> f64 {
        x.abs()
    }
    pub(super) fn lr_pow(x: f64, y: f64) -> f64 {
        x.powf(y)
    }
}
mod lr_string {
    pub(super) fn lr_len(s: &String) -> usize {
        s.chars().count()
    }
    pub(super) fn lr_contains(s: &String, p: &String) -> bool {
        s.contains(p.as_str())
    }
    // Like len, positions count Unicode scalar values, not bytes or graphemes.
    pub(super) fn lr_find(s: &str, needle: &str) -> Option<usize> {
        s.find(needle).map(|byte| s[..byte].chars().count())
    }
    pub(super) fn lr_slice(s: &str, start: usize, end: usize) -> Option<String> {
        let count = end.checked_sub(start)?;
        let mut boundaries = s.char_indices().map(|(i, _)| i).chain(std::iter::once(s.len()));
        let first = boundaries.nth(start)?;
        let last = if count == 0 { first } else { boundaries.nth(count - 1)? };
        Some(s[first..last].to_owned())
    }
    pub(super) fn lr_upper(s: &String) -> String {
        s.to_uppercase()
    }
    pub(super) fn lr_lower(s: &String) -> String {
        s.to_lowercase()
    }
    pub(super) fn lr_replace(s: &String, key: &String, value: &String) -> String {
        s.replace(key.as_str(), value.as_str())
    }
}
mod lr_collections {
    use std::collections::{BTreeMap, BTreeSet};
    pub(super) fn lr_map<K: Ord, V>() -> BTreeMap<K, V> {
        BTreeMap::new()
    }
    pub(super) fn lr_map_insert<K: Ord, V>(m: &mut BTreeMap<K, V>, k: K, v: V) -> Option<V> {
        m.insert(k, v)
    }
    pub(super) fn lr_map_get<'a, K: Ord, V>(m: &'a BTreeMap<K, V>, k: &K) -> Option<&'a V> {
        m.get(k)
    }
    pub(super) fn lr_set<T: Ord>() -> BTreeSet<T> {
        BTreeSet::new()
    }
    pub(super) fn lr_set_insert<T: Ord>(m: &mut BTreeSet<T>, v: T) -> bool {
        m.insert(v)
    }
    pub(super) fn lr_set_contains<T: Ord>(m: &BTreeSet<T>, v: &T) -> bool {
        m.contains(v)
    }
    pub(super) fn lr_vec<T>() -> Vec<T> {
        Vec::new()
    }
    pub(super) fn lr_push<T>(v: &mut Vec<T>, value: T) {
        v.push(value);
    }
    pub(super) fn lr_pop<T>(v: &mut Vec<T>) -> Option<T> {
        v.pop()
    }
    pub(super) fn lr_len<T>(v: &[T]) -> usize {
        v.len()
    }
}
mod lr_io {
    pub(super) fn lr_read_file(path: &String) -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| e.to_string())
    }
    pub(super) fn lr_write_file(path: &String, s: &String) -> Result<(), String> {
        std::fs::write(path, s).map_err(|e| e.to_string())
    }
    pub(super) fn lr_read_line() -> Result<String, String> {
        let mut s = String::new();
        std::io::stdin()
            .read_line(&mut s)
            .map(|_| s)
            .map_err(|e| e.to_string())
    }
}
