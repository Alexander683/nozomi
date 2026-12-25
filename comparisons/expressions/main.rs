//! Works out a sum, and shows it as text.

use std::fmt;

enum Expr {
    Number(i64),
    Add(Box<Expr>, Box<Expr>),
    Times(Box<Expr>, Box<Expr>),
    Minus(Box<Expr>),
}

use Expr::*;

impl Expr {
    fn value(&self) -> i64 {
        match self {
            Number(n) => *n,
            Add(a, b) => a.value() + b.value(),
            Times(a, b) => a.value() * b.value(),
            Minus(a) => -a.value(),
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Number(n) => write!(f, "{n}"),
            Add(a, b) => write!(f, "({a} + {b})"),
            Times(a, b) => write!(f, "{a} * {b}"),
            Minus(a) => write!(f, "-{a}"),
        }
    }
}

fn main() {
    let sum = Add(Box::new(Number(2)), Box::new(Number(5)));
    let expr = Times(Box::new(sum), Box::new(Minus(Box::new(Number(6)))));
    println!("{expr} = {}", expr.value());
}
