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

    /// The type that `Deref` leads to.
    pub(super) fn rust_target(&mut self, t: &Ty, span: &Span) -> Option<Ty> {
        let t = self.resolve(t);
        let Ty::Con(n, _) = &t else { return None };
        let id = self.methods.get(n)?.iter().find(|(m, _)| m == "deref" && n.starts_with("Rust."))?.1;
        let Ty::Fn(params, ret) = self.node_scheme_ty(id, span) else { return None };
        self.expect(&params[0].ty, &t, span);
        Some(*ret)
    }
}
