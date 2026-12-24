//! Nozomi's compiler: source to AST (`parse`), and the tree-walking
//! interpreter (`eval`) that runs programs while the checker and the
//! backends are built (roadmap M1–M3).

pub mod ast;
pub mod build;
pub mod builtins;
pub mod check;
pub mod core;
pub mod eval;
mod json;
pub mod link;
pub mod lower;
pub mod parse;
pub mod print;
pub mod rust;
pub mod value;

/// 1-based line and column of byte `offset` in `source`.
pub fn line_col(source: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(source.len());
    let before = &source[..offset];
    let line = before.matches('\n').count() + 1;
    let col = before.rfind('\n').map(|p| offset - p).unwrap_or(offset + 1);
    (line, col)
}
