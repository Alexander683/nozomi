//! A crate with every kind of signature `use Rust.…` should understand. The
//! tests use it, because crates from crates.io would need the network.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

mod hidden;
pub use hidden::{Hidden, twice as double};

pub mod text {
    pub fn shout(text: &str) -> String {
        text.to_uppercase()
    }
    pub fn first_word(text: &str) -> &str {
        text.split(' ').next().unwrap_or("")
    }
    pub fn own(text: String) -> usize {
        text.capacity().min(text.len())
    }
    pub fn any(text: impl Into<String>, more: impl AsRef<str>) -> String {
        text.into() + more.as_ref()
    }
    pub fn add(text: &mut String, more: Option<&str>) {
        text.push_str(more.unwrap_or("?"));
    }
}

pub fn tidy(text: &str) -> Cow<'_, str> {
    if text.contains(' ') { Cow::Owned(text.replace(' ', "_")) } else { Cow::Borrowed(text) }
}
pub fn name_of(path: &Path) -> Option<PathBuf> {
    path.file_name().map(PathBuf::from)
}

pub fn sum(items: &[u32]) -> u32 {
    items.iter().sum()
}
pub fn join(items: &[&str], with: char) -> String {
    items.join(&with.to_string())
}
pub fn split(text: &str) -> Vec<&str> {
    text.split(',').collect()
}
pub fn doubled(items: Vec<i64>) -> Vec<i64> {
    items.into_iter().map(|x| x * 2).collect()
}
pub fn grow(items: &mut Vec<u8>, count: usize) {
    items.resize(count, 7);
}
pub fn sort(items: &mut [i32]) {
    items.sort();
}
pub fn lengths(items: impl IntoIterator<Item = String>) -> impl Iterator<Item = usize> {
    items.into_iter().map(|s| s.len())
}
pub fn corners(size: [f64; 2]) -> [(f64, f64); 2] {
    [(0.0, 0.0), (size[0], size[1])]
}
pub fn apply<T, U>(items: &[T], f: impl Fn(&T) -> U) -> Vec<U> {
    items.iter().map(f).collect()
}
pub fn rename(names: Vec<String>, f: impl Fn(&str, usize) -> String) -> Vec<String> {
    names.iter().enumerate().map(|(i, n)| f(n, i)).collect()
}
pub fn largest<T: PartialOrd + Copy>(items: &[T]) -> Option<T> {
    items.iter().copied().reduce(|a, b| if a > b { a } else { b })
}
/// # Safety
/// `i` is less than the number of items.
pub unsafe fn unchecked(items: &[u32], i: usize) -> u32 {
    unsafe { *items.get_unchecked(i) }
}
pub fn whole(text: &str) -> std::result::Result<i32, std::num::ParseIntError> {
    text.parse()
}
pub fn dynamic(ok: bool) -> std::result::Result<(), Box<dyn std::error::Error>> {
    if ok { Ok(()) } else { Err("it isn't ok".into()) }
}

pub fn counts(text: &str) -> HashMap<char, usize> {
    text.chars().map(|c| (c, 1)).collect()
}
pub async fn later() {}

pub type Result<T> = std::result::Result<T, ShapeError>;

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ShapeError {
    Empty,
    Unknown(String),
    TooBig(f64, u8),
    Detail { line: u32 },
}
impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShapeError::Empty => write!(f, "the shape is empty"),
            ShapeError::Unknown(name) => write!(f, "`{name}` isn't a shape"),
            ShapeError::TooBig(size, _) => write!(f, "{size} is too big"),
            ShapeError::Detail { line } => write!(f, "line {line}"),
        }
    }
}
impl std::error::Error for ShapeError {}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Dot,
    Circle(f64),
    Named(String, Box<Shape>),
    Group(Vec<Shape>),
}
impl Shape {
    pub fn parse(text: &str) -> Result<Shape> {
        match text.split_once(' ') {
            _ if text.is_empty() => Err(ShapeError::Empty),
            Some(("circle", r)) => match r.parse() {
                Ok(r) if r > 100.0 => Err(ShapeError::TooBig(r, 100)),
                Ok(r) => Ok(Shape::Circle(r)),
                Err(_) => Err(ShapeError::Unknown(r.into())),
            },
            _ if text == "dot" => Ok(Shape::Dot),
            _ => Err(ShapeError::Unknown(text.into())),
        }
    }
    pub fn parts(&self) -> &[Shape] {
        if let Shape::Group(parts) = self { parts } else { std::slice::from_ref(self) }
    }
}
impl FromStr for Shape {
    type Err = ShapeError;
    fn from_str(s: &str) -> Result<Shape> {
        Shape::parse(s)
    }
}

pub trait Area {
    fn area(&self) -> f64;
    fn is_flat(&self) -> bool {
        self.area() == 0.0
    }
    fn bigger_than(&self, other: &Self) -> bool {
        self.area() > other.area()
    }
}
impl Area for Shape {
    fn area(&self) -> f64 {
        match self {
            Shape::Dot => 0.0,
            Shape::Circle(r) => 3.0 * r * r,
            Shape::Named(_, s) => s.area(),
            Shape::Group(parts) => parts.iter().map(Area::area).sum(),
        }
    }
}

/// It counts down, and can't be copied.
#[derive(Debug)]
pub struct Countdown {
    pub left: u32,
    pub label: String,
}
impl Countdown {
    pub fn new(left: u32) -> Self {
        Countdown { left, label: "T-".into() }
    }
    pub fn skip_to(&mut self, left: u32) -> &mut Self {
        self.left = left;
        self
    }
    pub fn into_label(self) -> String {
        self.label
    }
}
impl Iterator for Countdown {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        self.left = self.left.checked_sub(1)?;
        Some(self.left)
    }
}

/// It never ends.
pub struct Numbers(u64);
pub fn numbers() -> Numbers {
    Numbers(0)
}
impl Iterator for Numbers {
    type Item = u64;
    fn next(&mut self) -> Option<u64> {
        self.0 += 1;
        Some(self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Id(u32);
impl Id {
    pub fn number(self) -> u32 {
        self.0
    }
}
impl From<u32> for Id {
    fn from(n: u32) -> Id {
        Id(n)
    }
}
impl From<&str> for Id {
    fn from(text: &str) -> Id {
        Id(text.len() as u32)
    }
}

/// Words that borrow from a text.
#[derive(Debug, Clone)]
pub struct Words<'t> {
    text: &'t str,
    at: usize,
}
pub struct Word<'t> {
    text: &'t str,
}
impl<'t> Words<'t> {
    pub fn of(text: &'t str) -> Words<'t> {
        Words { text, at: 0 }
    }
}
impl<'t> Iterator for Words<'t> {
    type Item = Word<'t>;
    fn next(&mut self) -> Option<Word<'t>> {
        let text = self.text.split(' ').nth(self.at)?;
        self.at += 1;
        Some(Word { text })
    }
}
impl<'t> Word<'t> {
    pub fn text(&self) -> &'t str {
        self.text
    }
}

/// A table, generic in its keys and values.
#[derive(Debug, Clone, Default)]
pub struct Table<K, V> {
    rows: Vec<(K, V)>,
}
impl<K: PartialEq, V> Table<K, V> {
    pub fn new() -> Self {
        Table { rows: Vec::new() }
    }
    pub fn put(&mut self, key: K, value: V) -> Option<V> {
        match self.rows.iter_mut().find(|r| r.0 == key) {
            Some(row) => Some(std::mem::replace(&mut row.1, value)),
            None => {
                self.rows.push((key, value));
                None
            }
        }
    }
    pub fn find<Q: ?Sized + PartialEq>(&self, key: &Q) -> Option<&V>
    where
        K: std::borrow::Borrow<Q>,
    {
        self.rows.iter().find(|r| r.0.borrow() == key).map(|r| &r.1)
    }
    pub fn rows(&self) -> impl Iterator<Item = (&K, &V)> {
        self.rows.iter().map(|r| (&r.0, &r.1))
    }
}
