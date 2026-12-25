//! Which borrows a function returns, and which ones it keeps in something
//! that a borrowed parameter leads to.
//!
//! The steps of the function tell. The ones that work with pointers don't, such
//! as those of `std/core`, so a rule about their types does.

use super::{flow, graph};
use crate::ast::Span;
use crate::core::*;
use crate::lower::source_name;

/// Fills in `Function::lending`.
pub fn find(p: &mut Program, library: &[Span]) {
    let mut open = Vec::new();
    for i in 0..p.fns.len() {
        let f = &p.fns[i];
        let returns = p.holds(&f.ret);
        let can_keep = |t: &Ty| match t {
            Ty::RefMut(t) => p.holds(t),
            Ty::Ref(t) => p.holds(t) && points(p, t),
            _ => false,
        };
        if !returns && !f.params.iter().any(|(_, t)| can_keep(t)) {
            continue;
        }
        if is_core(f, library) {
            p.fns[i].lending = of_core(p, f);
        } else {
            open.push(i);
        }
    }
    // A function lends what the ones it calls lend.
    loop {
        let mut is_done = true;
        for &i in &open {
            let mut found = flow::lending(&graph::build_open(p, &p.fns[i]));
            found.kept.extend(kept_behind_pointer(p, &p.fns[i]));
            if p.fns[i].lending != found {
                p.fns[i].lending = found;
                is_done = false;
            }
        }
        if is_done {
            break;
        }
    }
    for i in open {
        let f = &p.fns[i];
        if p.holds(&f.ret) && f.lending.returned.is_empty() {
            // It comes out of a closure or a method of a `dyn`.
            let all = holding(p, f);
            let is_method =
                matches!(f.params.first(), Some((n, Ty::Ref(_) | Ty::RefMut(_))) if source_name(n) == Some("self"));
            let returned = all.into_iter().filter(|(i, _)| *i == 0 || !is_method).collect();
            p.fns[i].lending.returned = returned;
        }
    }
}

/// Does a `t` keep things behind a pointer, where a shared borrow can change
/// them?
fn points(p: &Program, t: &Ty) -> bool {
    let kind = p.types.iter().find(|d| d.ty == *t).map(|d| &d.kind);
    matches!(kind, Some(TypeKind::Struct(fields)) if fields.iter().any(|f| matches!(&f.ty, Ty::Ptr(t, _) if p.holds(t))))
}

/// `jobs.try_send job` keeps the job, though it only borrows the channel.
fn kept_behind_pointer(p: &Program, f: &Function) -> Vec<(usize, usize, bool)> {
    let Some((this, Ty::Ref(of))) = f.params.first() else { return Vec::new() };
    let Ty::Named(_, stored) = &**of else { return Vec::new() };
    if source_name(this) != Some("self") || !points(p, of) {
        return Vec::new();
    }
    let is_kept = |t: &Ty| p.holds(t) && stored.contains(t);
    let all = f.params.iter().enumerate().skip(1).filter(|(_, (_, t))| is_kept(t));
    all.map(|(i, (_, t))| (0, i, !matches!(t, Ty::Ref(_)))).collect()
}

/// The parameters with a borrow, and whether it is inside a value.
fn holding(p: &Program, f: &Function) -> Vec<(usize, bool)> {
    let all = f.params.iter().enumerate().filter(|(_, (_, t))| p.holds(t));
    all.map(|(i, (_, t))| (i, !matches!(t, Ty::Ref(_) | Ty::RefMut(_)))).collect()
}

pub fn is_core(f: &Function, library: &[Span]) -> bool {
    if !library.iter().any(|l| l.contains(&f.span.start)) {
        return false;
    }
    let of = |t: &Ty| match t.strip() {
        Ty::Named(n, _) => n.starts_with("Nozomi.Core.") || crate::link::BLOCK.contains(&n.as_str()),
        Ty::Map(..) => true,
        _ => false,
    };
    !f.generics.is_empty() || of(&f.ret) || f.params.first().is_some_and(|(_, t)| of(t))
}

fn of_core(p: &Program, f: &Function) -> Lending {
    let mut lending = Lending::default();
    let first = f.params.first().map(|(_, t)| t);
    if p.holds(&f.ret) {
        lending.returned = match first {
            // `remove` gives a value back, and `at_mut` lends it.
            Some(Ty::RefMut(of)) => [(0, p.holds(of) && !has_mut(&f.ret))].into(),
            // `clone` makes a new value, and `get` lends one.
            Some(Ty::Ref(_)) => [(0, !matches!(f.ret, Ty::Ref(_) | Ty::Option(_)))].into(),
            _ => holding(p, f).into_iter().collect(),
        };
    }
    let Some(Ty::RefMut(of)) = first.filter(|_| f.generics.is_empty()) else { return lending };
    let Ty::Named(_, stored) = &**of else { return lending };
    for (i, (_, t)) in f.params.iter().enumerate().skip(1) {
        // `insert` keeps a key that is a borrow. `remove` only looks at one.
        let is_kept = !matches!(t, Ty::Ref(_)) || stored.contains(t);
        if p.holds(of) && p.holds(t) && is_kept {
            lending.kept.insert((0, i, !matches!(t, Ty::Ref(_))));
        }
    }
    lending
}

fn has_mut(t: &Ty) -> bool {
    match t {
        Ty::RefMut(_) => true,
        Ty::Option(t) => has_mut(t),
        _ => false,
    }
}
