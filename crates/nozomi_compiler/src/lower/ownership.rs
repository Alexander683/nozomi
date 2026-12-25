//! Copies, moves and borrows.

use super::borrows::without_borrows;
use super::*;

impl<'a> Lowerer<'a> {
    pub(super) fn upgrade(&mut self, var: &str, mode: Mode) -> bool {
        let Some(Var { param: Some((i, _)), .. }) = self.cx.vars.get(var) else { return false };
        let i = *i;
        let Some(key) = self.cx.key.clone() else { return false };
        let modes = self.modes.get_mut(&key).unwrap();
        if modes[i] < mode {
            modes[i] = mode;
            self.changed = true;
        }
        true
    }

    /// A `move fun` takes the variables it uses, or copies them (D79).
    pub(super) fn take_captures(&mut self, closure: &'a crate::ast::Expr) {
        let mut names = Vec::new();
        check::names_in(closure, &mut names);
        for n in names {
            let Some(Entry::Var(core)) = self.lookup(&n) else { continue };
            let var = self.cx.vars[&core].clone();
            if !self.is_copy(var.ty.strip()) {
                self.upgrade(&core, Mode::Own);
            } else if var.mutable {
                self.cx.copied.insert(core);
            }
        }
    }

    /// Check that a place can be moved out of.
    pub(super) fn need_own(&mut self, place: &Expr) {
        if let Some(n) = root(place).filter(|n| self.cx.shared.contains(*n)) {
            let name = source_name(n).to_string();
            let e =
                self.error("use-after-move", &place.span, format!("every item of this `par for` would move `{name}`"));
            e.help = Some("copy it with `.clone`".into());
            e.fix = Fix::insert(Applies::Maybe, place.span.end, ".clone");
            return;
        }
        let mut e = place;
        loop {
            match &e.kind {
                Kind::Local(_) => return,
                Kind::Field(b, ..) => e = b,
                Kind::Deref(b) => {
                    if let Kind::Local(n) = &b.kind {
                        if self.upgrade(n, Mode::Own) {
                            return;
                        }
                    }
                    break;
                }
                _ => break,
            }
        }
        let in_vector = matches!(e.kind, Kind::Index(..)) || is_part(e);
        let has_name = root(place).is_some();
        let name = root(place).map(source_name).unwrap_or("this").to_string();
        let is_dyn_value = matches!(&place.ty, Ty::Named(n, _) if is_dyn(n));
        // Neither an `Atomic` nor a `&mut` has a `.clone` of its own value.
        let has_clone = !matches!(place.ty, Ty::Atomic(_)) && self.cloneable(&place.ty, &mut HashSet::new());
        let lent_from = root(place).and_then(|n| self.bound.get(n)).and_then(|at| self.lent_from.get(at)).cloned();
        let err = self.error(
            "move-out-of-borrow",
            &place.span,
            if in_vector {
                let what = if is_part(e) { "a part" } else { "an element" };
                format!("this would move {what} out of `{name}`")
            } else {
                format!("`{name}` is borrowed here, so its value can't be moved")
            },
        );
        err.label = Some("an owned value is needed here".into());
        if let Some(from) = &lent_from {
            err.notes.push((from.clone(), format!("`{name}` is borrowed from here")));
        }
        if is_dyn_value {
            err.help = Some("a `dyn` is only ever a borrow: take it as `&x`".into());
            return;
        }
        if !has_clone {
            err.help = Some("it can't be copied: borrow it with `&`".into());
            return;
        }
        err.fix = Fix::insert(Applies::Maybe, place.span.end, ".clone").filter(|_| has_name);
        err.help = Some(if in_vector {
            "borrow it with `&` where a borrow is enough, or copy it with `.clone`".into()
        } else if lent_from.is_some() {
            "copy it with `.clone`, or take the value with `move` in the `match` or `for` that borrows it".into()
        } else {
            "copy it with `.clone`".into()
        });
    }

    /// Check that a place can be changed.
    pub(super) fn need_mut(&mut self, place: &Expr) {
        if let Some(n) = root(place).filter(|n| self.cx.shared.contains(*n)) {
            let name = source_name(n).to_string();
            let e = self.error(
                "data-race",
                &place.span,
                format!("`{name}` is shared by every thread of this `par for`, so it can't be changed here"),
            );
            e.help = Some(check::RACE_HELP.into());
            return;
        }
        if let Some(n) = root(place).filter(|n| self.cx.copied.contains(*n)) {
            let name = source_name(n).to_string();
            let e = self.error(
                "changed-copy",
                &place.span,
                format!("this `move fun` has its own copy of `{name}`, so a change wouldn't be seen outside"),
            );
            e.help = Some("return the new value, or share it in an `Atomic`".into());
            return;
        }
        match &place.kind {
            Kind::Local(n) => {
                let v = self.cx.vars[n].clone();
                if v.mutable {
                    self.changed_names.extend(self.bound.get(n));
                    return;
                }
                if matches!(v.param, Some((_, true))) && self.upgrade(n, Mode::Mut) {
                    return;
                }
                let name = source_name(n).to_string();
                let bound = self.bound.get(n).copied();
                let is_copied_part = bound.is_some_and(|at| self.copied_parts.contains(&at));
                let e = self.error("not-mutable", &place.span, format!("`{name}` can't be changed"));
                if is_copied_part {
                    e.help = Some(
                        "it is a copy, so the value it comes from wouldn't change: use `match &mut` or `for mut`"
                            .into(),
                    );
                    return;
                }
                e.help = Some(format!("bind it with `let mut {name}`"));
                e.fix = bound.and_then(|at| Fix::insert(Applies::Machine, at, "mut "));
            }
            Kind::Field(b, ..) | Kind::Index(b, _) => self.need_mut(b),
            _ if is_part(place) || matches!(&place.kind, Kind::Deref(b) if is_lent_part(b)) => {
                let e = self.error("not-mutable", &place.span, "a part of a Vector can only be read");
                e.help = Some("change the items one by one, as in `for i in 2..5` with `xs[i] = …`".into());
            }
            Kind::Deref(b) => {
                if matches!(b.ty, Ty::RefMut(_)) {
                    // A `&mut` that is itself behind a `&` can't change anything.
                    if let Some(shared) = behind_shared(b) {
                        self.need_mut(shared);
                    }
                    return;
                }
                if let Kind::Local(n) = &b.kind {
                    if self.upgrade(n, Mode::Mut) {
                        return;
                    }
                }
                let name = root(place).map(source_name).unwrap_or("this").to_string();
                let e = self.error(
                    "not-mutable",
                    &place.span,
                    format!("`{name}` is a read-only borrow, so it can't be changed"),
                );
                e.help = Some("borrow it mutably: `for mut`, `match &mut` or a `&mut` parameter".into());
            }
            _ => {}
        }
    }

    /// The value itself: a copy, a move, or what the expression made. A
    /// reference stays a reference.
    pub(super) fn take(&mut self, e: Expr) -> Expr {
        if !is_place(&e) {
            return e;
        }
        if self.is_part(&e) {
            let span = e.span.clone();
            let text = self.borrow(e);
            return self.core_string("clone", vec![text], Ty::Str, &span);
        }
        let (ty, span) = (e.ty.clone(), e.span.clone());
        if self.is_copy(&ty) {
            return ex(Kind::Copy(bx(e)), ty, &span);
        }
        if matches!(ty, Ty::RefMut(_)) {
            return self.take(deref(e));
        }
        if matches!(&ty, Ty::Vector(t) if is_part(&e) && self.is_copy(t)) {
            return copied(e);
        }
        self.need_own(&e);
        ex(Kind::Move(bx(e)), ty, &span)
    }

    /// Is this a word of the text that a loop goes through?
    fn is_part(&self, e: &Expr) -> bool {
        match &e.kind {
            Kind::Local(n) => self.cx.parts.contains(n),
            Kind::Deref(b) => self.is_part(b),
            _ => false,
        }
    }

    /// A value of exactly type `want`.
    pub(super) fn own_as(&mut self, e: Expr, want: &Ty) -> Expr {
        if matches!(want, Ty::Ref(_)) && self.is_part(&e) {
            return self.borrow(e);
        }
        if matches!(want, Ty::RefMut(_)) && is_place(&e) {
            let e = self.borrow_mut(e);
            return self.same_borrows(e, want);
        }
        if &e.ty == want || diverges(&e) {
            return self.take(e);
        }
        // An item of a `Vector<&String>`, for a method that takes any `&T`.
        if let Ty::Ref(item) = want {
            if matches!(**item, Ty::Ref(_)) {
                let (e, span) = (self.own_as(e.clone(), item), e.span);
                return ex(Kind::Ref(bx(e)), want.clone(), &span);
            }
        }
        if let Ty::Ref(_) | Ty::RefMut(_) = want {
            let e = if let Ty::Ref(_) = want { self.borrow(e) } else { self.borrow_mut(e) };
            return self.same_borrows(e, want);
        }
        if matches!(e.ty, Ty::Ref(_) | Ty::RefMut(_)) {
            return self.own_as(deref(e), want);
        }
        // `&String?` is a borrow, or `None`.
        if let (Ty::Option(t), Ty::Option(lent)) = (&e.ty, want) {
            if matches!(&**lent, Ty::Ref(l) if l == t) {
                let span = e.span.clone();
                let e = self.borrow(e);
                return ex(Kind::Std("option.lent", vec![e]), want.clone(), &span);
            }
        }
        // A deliberate `Range` where a Vector is wanted.
        if let (Ty::Range(_), Ty::Vector(_)) = (&e.ty, want) {
            let span = e.span.clone();
            let r = self.borrow(e);
            return ex(Kind::Std("range.to_vector", vec![r]), want.clone(), &span);
        }
        // What stands for an expression that already has an error.
        if matches!(e.kind, Kind::Unit) {
            return e;
        }
        let label = format!("this is a `{}`", e.ty);
        let err =
            self.error("move-out-of-borrow", &e.span, "this holds borrowed values, but owned ones are needed here");
        err.label = Some(label);
        err.help = Some("copy them first, as in `.map (fun x -> x.clone)`".into());
        e
    }

    /// `e` is a borrow, and what is in it must be borrowed as in `want`.
    pub(super) fn same_borrows(&mut self, e: Expr, want: &Ty) -> Expr {
        let (is, needed) = (e.ty.strip(), want.strip());
        if is != needed && without_borrows(is) == without_borrows(needed) {
            let message = format!("expected `{needed}`, found `{is}`");
            self.error("type-mismatch", &e.span, message).help =
                Some("a `&` inside a type counts too: copy what is in it, as in `.map (fun x -> x.clone)`, or write the same type in both places".into());
        }
        e
    }

    pub(super) fn borrow(&mut self, e: Expr) -> Expr {
        let e = deref_all(e);
        let (ty, span) = (e.ty.clone().by_ref(), e.span.clone());
        ex(Kind::Ref(bx(e)), ty, &span)
    }
    pub(super) fn borrow_mut(&mut self, e: Expr) -> Expr {
        // A place can hold a borrow, and get another one.
        let e = match (&e.kind, &e.ty) {
            (Kind::Field(..) | Kind::Index(..), Ty::Ref(_)) => e,
            (_, Ty::RefMut(t)) if matches!(**t, Ty::Ref(_)) => deref(e),
            _ => deref_all(e),
        };
        if matches!(e.kind, Kind::FromRust(..)) {
            self.unsupported(&e.span, "a name for the `&mut` of text or a list inside a Rust value");
        }
        self.need_mut(&e);
        let (ty, span) = (Ty::RefMut(bx(e.ty.clone())), e.span.clone());
        ex(Kind::RefMut(bx(e)), ty, &span)
    }
    /// What `match` and `for` do with a place (D275): borrow it, or copy a
    /// `Copy` value.
    pub(super) fn borrow_place(&mut self, e: Expr) -> Expr {
        if !is_place(&e) {
            return e;
        }
        let e = deref_all(e);
        if self.is_copy(&e.ty) {
            self.take(e)
        } else {
            self.borrow(e)
        }
    }
}

/// The nearest place under `e` that a `&` leads to.
fn behind_shared(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        Kind::Field(b, ..) | Kind::Index(b, _) => behind_shared(b),
        Kind::Deref(b) if matches!(b.ty, Ty::Ref(_)) => Some(e),
        Kind::Deref(b) => behind_shared(b),
        _ => None,
    }
}
