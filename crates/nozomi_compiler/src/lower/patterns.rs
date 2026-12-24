//! Patterns and the arms of a `match`.

use super::*;

impl<'a> Lowerer<'a> {
    /// Lower a pattern against a value of type `ty` and declare its names.
    pub(super) fn pat(&mut self, p: &APat, ty: &Ty) -> Pat {
        // What a part of the value looks like through the same reference.
        let (base, through): (&Ty, fn(Ty) -> Ty) = match ty {
            Ty::Ref(t) if matches!(**t, Ty::Ref(_)) => return Pat::Deref(false, bx(self.pat(p, t))),
            Ty::Ref(t) => (t, |t| t.by_ref()),
            Ty::RefMut(t) if matches!(**t, Ty::Ref(_)) => return Pat::Deref(false, bx(self.pat(p, t))),
            Ty::RefMut(t) => (t, |t| Ty::RefMut(Box::new(t))),
            t => (t, |t| t),
        };
        match &p.kind {
            PatKind::Wild | PatKind::Unit => Pat::Wild,
            PatKind::Bind { name, mutable } => self.bind(name, *mutable, ty),
            PatKind::Lit(e) => match &e.kind {
                ExprKind::Int(n) => Pat::Int(*n),
                ExprKind::Unary(UnOp::Neg, x) if matches!(x.kind, ExprKind::Int(_)) => {
                    let ExprKind::Int(n) = x.kind else { unreachable!() };
                    Pat::Int(-n)
                }
                ExprKind::Bool(b) => Pat::Bool(*b),
                ExprKind::Char(c) => Pat::Char(*c),
                ExprKind::Str(parts) => match parts.as_slice() {
                    [] => Pat::Str(String::new()),
                    [StrPart::Text(s)] => Pat::Str(s.clone()),
                    _ => {
                        self.unsupported(&p.span, "a pattern with holes");
                        Pat::Wild
                    }
                },
                _ => {
                    self.unsupported(&p.span, "this pattern");
                    Pat::Wild
                }
            },
            PatKind::Tuple(items) => {
                let Ty::Tuple(ts) = base.clone() else { return Pat::Wild };
                Pat::Tuple(items.iter().zip(ts).map(|(i, t)| self.part(i, t, through)).collect())
            }
            PatKind::Struct { fields, .. } => self.struct_pat(fields, base, through),
            PatKind::Variant { name, args, record } => {
                let vs = self.variants(base);
                let is_struct = matches!(base, Ty::Named(n, _) if self.structs.contains_key(n));
                if let (true, Some((fields, _))) = (is_struct, record) {
                    return self.struct_pat(fields, base, through);
                }
                let Some(v) = vs.into_iter().find(|v| &v.name == name) else { return Pat::Wild };
                let subs = match record {
                    Some((fields, _)) => v
                        .fields
                        .iter()
                        .map(|f| match fields.iter().find(|(n, _)| *n == f.name) {
                            Some((_, fp)) => self.part(fp, f.ty.clone(), through),
                            None => Pat::Wild,
                        })
                        .collect(),
                    None => args.iter().zip(&v.fields).map(|(a, f)| self.part(a, f.ty.clone(), through)).collect(),
                };
                Pat::Variant(base.clone(), v, subs)
            }
            PatKind::Slice { before, rest, after } => {
                let Ty::Vector(t) = base.clone() else { return Pat::Wild };
                if matches!(ty, Ty::RefMut(_)) {
                    self.unsupported(&p.span, "a slice pattern on a `&mut` borrow");
                }
                let before = before.iter().map(|i| self.part(i, (*t).clone(), through)).collect();
                let named = match rest {
                    Some(Some(n)) => {
                        if matches!(ty, Ty::Ref(_)) {
                            self.unsupported(&p.span, "a named rest (`rest @ ..`) of a borrowed Vector");
                        }
                        Some(bx(self.bind(n, false, base)))
                    }
                    _ => None,
                };
                let after = after.iter().map(|i| self.part(i, (*t).clone(), through)).collect();
                Pat::Slice { before, rest: named, open: rest.is_some(), after }
            }
            PatKind::As(inner, name) => {
                let i = self.pat(inner, ty);
                if !matches!(ty, Ty::Ref(_))
                    && !self.is_copy(ty)
                    && !matches!(inner.kind, PatKind::Wild | PatKind::Lit(_))
                {
                    self.unsupported(&p.span, "`as` on a value that is moved");
                }
                let b = self.bind(name, false, ty);
                Pat::As(bx(i), bx(b))
            }
            PatKind::Or(alts) => {
                // Arms with alternatives are split before they get here.
                if alts.iter().any(binds_names) {
                    self.unsupported(&p.span, "alternatives that bind names here");
                }
                self.unsupported(&p.span, "alternatives inside this pattern");
                Pat::Wild
            }
        }
    }
    pub(super) fn part(&mut self, p: &APat, field: Ty, through: fn(Ty) -> Ty) -> Pat {
        match &field {
            Ty::Ref(_) => Pat::Deref(false, bx(self.pat(p, &field))),
            Ty::RefMut(_) => Pat::Deref(true, bx(self.pat(p, &field))),
            _ => self.pat(p, &through(field)),
        }
    }
    pub(super) fn struct_pat(&mut self, fields: &[(String, APat)], base: &Ty, through: fn(Ty) -> Ty) -> Pat {
        let Some(def) = self.variants(base).into_iter().next() else { return Pat::Wild };
        let mut out = Vec::new();
        for (n, fp) in fields {
            if let Some(f) = def.fields.iter().find(|f| f.name == *n) {
                let sub = self.part(fp, f.ty.clone(), through);
                out.push((f.clone(), sub));
            }
        }
        Pat::Struct(base.clone(), out)
    }
    pub(super) fn bind(&mut self, name: &str, mutable: bool, ty: &Ty) -> Pat {
        // A `Copy` value seen through a shared borrow is copied (D276).
        let (ty, copy) = match ty {
            Ty::Ref(t) if self.is_copy(t) => ((**t).clone(), true),
            t => (t.clone(), false),
        };
        let core = self.declare(name, ty.clone(), mutable, None);
        Pat::Bind(core, ty, copy)
    }

    pub(super) fn arms(&mut self, subject: Expr, arms: &'a [Arm], want: &Ty, span: &Span) -> Expr {
        let mut out = Vec::new();
        for arm in arms {
            for p in alternatives(&arm.pat) {
                let sty = subject.ty.clone();
                let guard = arm.guard.as_ref().map(|g| {
                    self.scoped(|l| {
                        let by_ref = match &sty {
                            Ty::Ref(_) => sty.clone(),
                            t => t.strip().clone().by_ref(),
                        };
                        let pat = l.pat(&p, &by_ref);
                        (pat, l.scalar(g))
                    })
                });
                let arm = self.scoped(|l| {
                    let pat = l.pat(&p, &sty);
                    crate::core::Arm { pat, guard, body: l.tail(&arm.body, want) }
                });
                out.push(arm);
            }
        }
        ex(Kind::Match(bx(subject), out), want.clone(), span)
    }
}
