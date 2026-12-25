//! A part of a Vector, `xs[2..5]`. It is a place inside `xs`, so nothing is
//! copied until something needs a Vector of its own.

use super::*;

/// The same part as a Vector of its own. Its items can be copied.
pub(super) fn copied(part: Expr) -> Expr {
    let Kind::Std(name, xs) = part.kind else { unreachable!() };
    let name = if name == "vector.part" { "vector.slice" } else { "vector.slice_from" };
    Expr { kind: Kind::Std(name, xs), ..part }
}

/// A part that is lent as a Vector needs a header, which only lasts until the
/// end of the statement. What is borrowed from its items can last longer, if
/// the header itself can't be in there.
fn lend_items(e: &mut Expr) {
    let Kind::Ref(p) = &e.kind else { return };
    if !is_part(p) {
        return;
    }
    let Kind::Std(name, xs) = p.kind.clone() else { unreachable!() };
    e.kind = Kind::Std(if name == "vector.part" { "vector.lent" } else { "vector.lent_from" }, xs);
}

impl Lowerer<'_> {
    /// `xs[2..5]`, or `xs[2..]`. Of a Vector that nothing else has, the rest is
    /// dropped.
    pub(super) fn part_of(&mut self, vector: Expr, places: Expr, to_the_end: bool, span: &Span) -> Expr {
        let ty = vector.ty.clone();
        let (vector, names) = if is_place(&vector) {
            (self.borrow_items(vector), ["vector.part", "vector.part_from"])
        } else {
            (vector, ["vector.cut", "vector.cut_from"])
        };
        ex(Kind::Std(names[to_the_end as usize], vec![vector, places]), ty, span)
    }

    /// A borrow of a Vector that only its items are read from.
    pub(super) fn borrow_items(&mut self, vector: Expr) -> Expr {
        let mut borrow = self.borrow(vector);
        lend_items(&mut borrow);
        borrow
    }

    /// Can something of this type have a borrow of a `vector` in it?
    pub(super) fn keeps(&mut self, t: &Ty, vector: &Ty, seen: &mut Vec<Ty>) -> bool {
        match t {
            Ty::Ref(t) | Ty::RefMut(t) if **t == *vector => true,
            Ty::Ref(t) | Ty::RefMut(t) | Ty::Vector(t) | Ty::Option(t) | Ty::Ptr(t, _) => self.keeps(t, vector, seen),
            Ty::Map(a, b) | Ty::Result(a, b) => self.keeps(a, vector, seen) || self.keeps(b, vector, seen),
            Ty::Tuple(ts) => ts.iter().any(|t| self.keeps(t, vector, seen)),
            Ty::Fn(..) => true,
            Ty::Named(n, _) if is_rust(t) || is_dyn(n) => true,
            Ty::Named(..) if !seen.contains(t) => {
                seen.push(t.clone());
                let fields: Vec<Ty> = self.variants(t).into_iter().flat_map(|v| v.fields).map(|f| f.ty).collect();
                fields.iter().any(|t| self.keeps(t, vector, seen))
            }
            _ => false,
        }
    }

    /// The arguments of a call whose result can't have the header of a part.
    pub(super) fn lend_parts(&mut self, args: &mut [Expr], result: &Ty) {
        for i in 0..args.len() {
            if !matches!(&args[i].kind, Kind::Ref(p) if is_part(p)) {
                continue;
            }
            let vector = args[i].ty.strip().clone();
            let others: Vec<Ty> =
                args.iter().filter(|a| !matches!(a.ty, Ty::Ref(_))).map(|a| a.ty.strip().clone()).collect();
            if !others.iter().chain([result]).any(|t| self.keeps(t, &vector, &mut Vec::new())) {
                lend_items(&mut args[i]);
            }
        }
    }
}
