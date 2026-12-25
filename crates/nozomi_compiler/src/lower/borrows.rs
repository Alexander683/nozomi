//! Borrows inside other values: `(&K, &V)?` and a struct with a `&T` field.
//!
//! The checker's types say nothing about borrows, so what is written puts
//! them back.

use super::*;

impl<'a> Lowerer<'a> {
    /// The type `ty`, with a borrow wherever `written` has one. A borrow of a
    /// `Copy` value is the value.
    pub(super) fn with_borrows(&mut self, written: &Type, ty: Ty) -> Ty {
        match (written, ty) {
            (Type::Ref { mutable: true, inner }, t) => Ty::RefMut(bx(self.with_borrows(inner, t))),
            (Type::Ref { inner, .. }, t) => {
                let t = self.with_borrows(inner, t);
                self.lent_or_none(t, inner)
            }
            (Type::Option(t), Ty::Option(ty)) => Ty::Option(bx(self.with_borrows(t, *ty))),
            (Type::Array { elem, .. } | Type::Slice(elem), Ty::Vector(ty)) => {
                Ty::Vector(bx(self.with_borrows(elem, *ty)))
            }
            (Type::Tuple(ts), Ty::Tuple(tys)) => {
                Ty::Tuple(ts.iter().zip(tys).map(|(t, ty)| self.with_borrows(t, ty)).collect())
            }
            (Type::Path { args, .. }, ty) if args.iter().any(has_borrow) => match (args.as_slice(), ty) {
                ([t], Ty::Vector(ty)) => Ty::Vector(bx(self.with_borrows(t, *ty))),
                ([t], Ty::Option(ty)) => Ty::Option(bx(self.with_borrows(t, *ty))),
                ([a, b], Ty::Result(x, y)) => Ty::Result(bx(self.with_borrows(a, *x)), bx(self.with_borrows(b, *y))),
                (args, Ty::Map(k, v)) => {
                    let tys = args.iter().zip([*k, *v]).map(|(t, ty)| self.with_borrows(t, ty)).collect();
                    self.named("Map", tys)
                }
                (args, Ty::Named(n, tys)) if !n.starts_with("Rust.") => {
                    let tys = args.iter().zip(tys).map(|(t, ty)| self.with_borrows(t, ty)).collect();
                    self.named(&n, tys)
                }
                (_, ty) => ty,
            },
            (_, ty) => ty,
        }
    }
    /// `&Entry?` is a borrow, or `None`.
    pub(super) fn lent_or_none(&self, t: Ty, written: &Type) -> Ty {
        match t {
            Ty::Option(t) if matches!(written, Type::Option(_)) => Ty::Option(bx(self.lent(*t))),
            t => self.lent(t),
        }
    }
    fn lent(&self, t: Ty) -> Ty {
        if self.is_copy(&t) {
            t
        } else {
            t.by_ref()
        }
    }

    /// The type wanted here, if it only adds borrows to the checker's.
    pub(super) fn wanted(&mut self, e: E<'a>, want: Option<&Ty>) -> Option<Ty> {
        let want = want?.strip();
        if matches!(want, Ty::Fn(..)) || without_borrows(want) == *want {
            return None;
        }
        (without_borrows(want) == self.type_of(e)).then(|| want.clone())
    }

    /// Does a value of this type have a borrow in it?
    pub(super) fn holds(&mut self, t: &Ty) -> bool {
        self.holds_in(t, &mut Vec::new())
    }
    fn holds_in(&mut self, t: &Ty, seen: &mut Vec<Ty>) -> bool {
        match t {
            Ty::Ref(_) | Ty::RefMut(_) => true,
            Ty::Vector(t) | Ty::Option(t) => self.holds_in(t, seen),
            Ty::Map(a, b) | Ty::Result(a, b) => self.holds_in(a, seen) || self.holds_in(b, seen),
            Ty::Tuple(ts) => ts.iter().any(|t| self.holds_in(t, seen)),
            Ty::Named(n, _) if !is_rust(t) && !is_dyn(n) && !seen.contains(t) => {
                seen.push(t.clone());
                let fields = self.variants(t).into_iter().flat_map(|v| v.fields);
                fields.collect::<Vec<_>>().iter().any(|f| self.holds_in(&f.ty, seen))
            }
            _ => false,
        }
    }
}

pub(super) fn without_borrows(t: &Ty) -> Ty {
    let one = |t: &Ty| bx(without_borrows(t));
    let all = |ts: &[Ty]| ts.iter().map(without_borrows).collect();
    match t {
        Ty::Ref(t) | Ty::RefMut(t) => without_borrows(t),
        Ty::Vector(t) => Ty::Vector(one(t)),
        Ty::Option(t) => Ty::Option(one(t)),
        Ty::Map(k, v) => Ty::Map(one(k), one(v)),
        Ty::Result(a, b) => Ty::Result(one(a), one(b)),
        Ty::Tuple(ts) => Ty::Tuple(all(ts)),
        Ty::Named(n, ts) => Ty::Named(n.clone(), all(ts)),
        t => t.clone(),
    }
}

/// Where the borrows in a type are, without the names in it.
pub(super) fn borrows_in(t: &Ty) -> Type {
    let one = |t: &Ty| bx(borrows_in(t));
    let path = |ts: &[&Ty]| Type::Path { segments: vec![], args: ts.iter().map(|t| borrows_in(t)).collect() };
    match t {
        Ty::Ref(t) => Type::Ref { mutable: false, inner: one(t) },
        Ty::RefMut(t) => Type::Ref { mutable: true, inner: one(t) },
        Ty::Option(t) => Type::Option(one(t)),
        Ty::Vector(t) => path(&[t]),
        Ty::Map(a, b) | Ty::Result(a, b) => path(&[a, b]),
        Ty::Tuple(ts) => Type::Tuple(ts.iter().map(borrows_in).collect()),
        Ty::Named(_, ts) => path(&ts.iter().collect::<Vec<_>>()),
        _ => Type::Infer,
    }
}

pub(super) fn has_borrow(t: &Type) -> bool {
    match t {
        Type::Ref { .. } => true,
        Type::Option(t) | Type::Slice(t) => has_borrow(t),
        Type::Array { elem, .. } => has_borrow(elem),
        Type::Tuple(ts) => ts.iter().any(has_borrow),
        Type::Path { args, .. } => args.iter().any(has_borrow),
        _ => false,
    }
}
