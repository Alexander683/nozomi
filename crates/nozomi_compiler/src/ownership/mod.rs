//! Nozomi's own ownership checker (D341): no value is used after it was
//! moved, and nothing is changed, moved or gone while it is borrowed.
//!
//! `graph.rs` writes a function of the typed core down as small steps
//! (`Act`), with arrows to the steps that can come next. `flow.rs` follows the
//! arrows until it knows, for each step, what was moved before it and which
//! borrows are used after it, and reports each step that doesn't fit.
//!
//! `lending.rs` finds out what each function does with the borrows it is given.
//!
//! The checker finds what `rustc` finds in the generated code, with two exceptions
//! that `nozomi build` leaves to `rustc`: what a Rust crate lends, and a
//! borrow that comes out of a closure.

mod flow;
mod graph;
mod lending;

pub use lending::find as find_lending;

use crate::ast::Span;
use crate::check::CheckError;
use crate::core::Program;

fn graphs<'a>(p: &'a Program, library: &'a [Span]) -> impl Iterator<Item = graph::Graph> + 'a {
    let own = p.fns.iter().filter(|f| !library.iter().any(|l| l.contains(&f.span.start)));
    own.map(|f| graph::build(p, f))
}

/// Does the program keep a `&mut` in a variable?
pub fn keeps_mut_borrow(p: &Program, library: &[Span]) -> bool {
    graphs(p, library).any(|g| g.keeps_mut_borrow)
}

/// The copies that a move could replace.
pub fn warnings(p: &Program, library: &[Span]) -> Vec<CheckError> {
    graphs(p, library).flat_map(|g| flow::needless_clones(&g)).collect()
}

/// The errors in the functions that aren't part of the library.
pub fn check(p: &Program, library: &[Span]) -> Vec<CheckError> {
    let mut errors: Vec<CheckError> = graphs(p, library).flat_map(|g| [flow::errors(&g), g.errors].concat()).collect();
    errors.sort_by_key(|e| (e.span.start, e.span.end));
    // A generic function is here once for each type.
    errors.dedup_by(|a, b| a.span == b.span && a.code == b.code);
    errors
}
