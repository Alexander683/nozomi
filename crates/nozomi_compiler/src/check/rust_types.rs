//! Operators and `Deref` on the types of Rust crates.

use super::*;

impl<'a> Checker<'a> {
    pub(super) fn is_rust(&self, t: &Ty) -> bool {
        matches!(self.resolve(t), Ty::Con(n, _) if n.starts_with("Rust."))
    }

    pub(super) fn is_open(&self, t: &Ty) -> bool {
        matches!(self.resolve(t), Ty::Var(_))
    }

    /// Could these be the same type, once everything is known?
    pub(super) fn could_be(&self, a: &Ty, b: &Ty) -> bool {
        match (self.resolve(a), self.resolve(b)) {
            (Ty::Error, _) | (_, Ty::Error) => true,
            (Ty::Var(x), Ty::Var(y)) => {
                Self::join_kinds(self.vars[x as usize].kind, self.vars[y as usize].kind).is_some()
            }
            (Ty::Var(x), t) | (t, Ty::Var(x)) => Self::kind_accepts(self.vars[x as usize].kind, &t),
            (Ty::Con(n, xs), Ty::Con(m, ys)) => {
                n == m && xs.len() == ys.len() && xs.iter().zip(&ys).all(|(x, y)| self.could_be(x, y))
            }
            (Ty::Tuple(xs), Ty::Tuple(ys)) => {
                xs.len() == ys.len() && xs.iter().zip(&ys).all(|(x, y)| self.could_be(x, y))
            }
            (a, b) => a == b,
        }
    }

    /// The impls of an operator that take these values: what each takes, and
    /// what it returns. Those that only differ in what they borrow are one.
    pub(super) fn rust_impls(&mut self, key: &str, given: &[Ty], span: &Span) -> Vec<(Vec<Ty>, Ty)> {
        let mut out: Vec<(Vec<Ty>, Ty)> = Vec::new();
        for id in self.operators.get(key).cloned().unwrap_or_default() {
            let Ty::Fn(params, ret) = self.node_scheme_ty(id, span) else { continue };
            let takes: Vec<Ty> = params.into_iter().map(|p| p.ty).collect();
            let fits = takes.len() == given.len() && takes.iter().zip(given).all(|(a, b)| self.could_be(a, b));
            let shown = |c: &Self, ts: &[Ty]| ts.iter().map(|t| c.show(t)).collect::<Vec<_>>();
            if fits && !out.iter().any(|o| shown(self, &o.0) == shown(self, &takes)) {
                out.push((takes, *ret));
            }
        }
        out
    }

    /// The type of an operator on Rust values: the impl for them says.
    pub(super) fn rust_operator(&mut self, key: &str, given: &[Ty], span: &Span) -> Ty {
        if given.iter().any(|t| self.is_open(t)) {
            self.solve(false);
        }
        let fits = self.rust_impls(key, given, span);
        // A generic impl comes after one for exactly this type.
        let exact = fits.iter().position(|f| !f.0.iter().any(|t| self.is_open(t))).unwrap_or(0);
        let open = given.iter().any(|t| self.is_open(t));
        let Some((takes, ret)) = fits.get(exact).cloned().filter(|_| !open || fits.len() == 1) else {
            let shown = |ts: &[Ty], i: usize| ts.get(i).map(|t| format!("`{}`", self.show(t))).unwrap_or_default();
            let op = if key == INDEX { "[…]" } else { key.trim_end_matches('x') };
            let (code, message, help) = if fits.is_empty() {
                let values = if given.len() == 1 {
                    format!("a {}", shown(given, 0))
                } else {
                    format!("a {} and a {}", shown(given, 0), shown(given, 1))
                };
                ("type-mismatch", format!("Rust has no `{op}` for {values}"), None)
            } else {
                let i = given.iter().position(|t| self.is_open(t)).unwrap_or(0);
                let mut types: Vec<String> = fits.iter().map(|f| shown(&f.0, i)).collect();
                types.sort();
                (
                    "annotation-needed",
                    format!("the type of one side of this `{op}` isn't known"),
                    Some(format!("it can be {}: annotate the binding it comes from", types.join(", "))),
                )
            };
            self.error(code, span, message).help = help;
            for t in given {
                self.expect(&Ty::Error, t, span);
            }
            return Ty::Error;
        };
        for (a, b) in takes.iter().zip(given) {
            self.expect(a, b, span);
        }
        ret
    }

    /// Which version of a method does this type have, and what is its type? `of`
    /// is `None` if nothing says what is in the brackets of the type.
    pub(super) fn rust_version(&mut self, name: &str, of: Option<&Ty>, tn: &str, span: &Span) -> Option<(NodeId, Ty)> {
        let ms = self.methods.get(tn)?.iter().filter(|(m, _)| is_version_of(m, name));
        let ids: Vec<NodeId> = ms.map(|m| m.1).collect();
        if let ([one], None) = (&ids[..], of) {
            return Some((*one, self.node_scheme_ty(*one, span)));
        }
        if of.is_some_and(|t| self.has_open(t)) {
            self.solve(false);
        }
        let mut fits: Vec<(NodeId, Ty, Ty)> = Vec::new();
        for id in ids {
            let (is_for, t) = self.with_self(id, span);
            if of.is_none_or(|of| self.could_be(&is_for, of)) {
                fits.push((id, is_for, t));
            }
        }
        let rivals = fits.iter().skip(1).filter(|f| !self.could_be(&f.1, &fits[0].1)).count();
        if rivals > 0 {
            let (kinds, first) = (self.kinds_with(tn, name), &self.impl_of(fits[0].0).ty);
            let mut letters = Vec::new();
            collect_letters(first, &mut |l| letters.push(l.to_string()));
            let letters = if letters.is_empty() { String::new() } else { format!("<{}>", letters.join(", ")) };
            let help = match of {
                Some(_) => "annotate the binding the value comes from".into(),
                None => format!(
                    "give the one you mean a name, as in `type One{letters} = {}`, and call `One.{name}`",
                    crate::print::ty(first)
                ),
            };
            let message = format!("which `{name}` this is isn't known: {kinds} have their own");
            self.error("annotation-needed", span, message).help = Some(help);
        }
        let (id, is_for, t) = fits.into_iter().next()?;
        if let Some(of) = of {
            self.expect(&is_for, of, span);
        }
        Some((id, t))
    }

    /// The same for a call in the program, which the backend has to know about.
    pub(super) fn rust_method(&mut self, name: &str, of: Option<&Ty>, tn: &str, span: &Span) -> Option<(NodeId, Ty)> {
        let found = self.rust_version(name, of, tn, span)?;
        let version = &self.node_def(found.0).name;
        if version != name {
            self.versions.insert(span.clone(), version.clone());
        }
        Some(found)
    }

    fn impl_of(&self, id: NodeId) -> &'a ImplDef {
        let NodeId::Method(i) = id else { unreachable!("it is a method") };
        self.method_impls[i]
    }
    /// The kinds of a Rust type that have this method.
    pub(super) fn kinds_with(&self, tn: &str, name: &str) -> String {
        let ms = self.methods.get(tn).into_iter().flatten().filter(|(m, _)| is_version_of(m, name));
        let kinds: Vec<String> = ms.map(|m| format!("`{}`", crate::print::ty(&self.impl_of(m.1).ty))).collect();
        match kinds.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => kinds.concat(),
        }
    }

    /// The type of a method, and the type it is for.
    fn with_self(&mut self, id: NodeId, span: &Span) -> (Ty, Ty) {
        let is_for = self.node_self_ty(id, span);
        let both = Ty::Tuple(vec![is_for, self.node_ty[&id].ty.clone()]);
        let both = self.generalize(&both);
        let Ty::Tuple(mut both) = self.instantiate(&both, span) else { unreachable!() };
        let t = both.pop().expect("there are two");
        (both.pop().expect("there are two"), t)
    }

    pub(super) fn has_open(&self, t: &Ty) -> bool {
        let mut open = Vec::new();
        self.free_vars(t, &mut open);
        !open.is_empty()
    }

    /// The type that `Deref` leads to.
    pub(super) fn rust_target(&mut self, t: &Ty, span: &Span) -> Option<Ty> {
        let t = self.resolve(t);
        let Ty::Con(n, _) = &t else { return None };
        let n = Some(n).filter(|n| n.starts_with("Rust."))?;
        let Ty::Fn(params, ret) = self.rust_version("deref", Some(&t), n, span)?.1 else { return None };
        self.expect(&params[0].ty, &t, span);
        Some(*ret)
    }
}
