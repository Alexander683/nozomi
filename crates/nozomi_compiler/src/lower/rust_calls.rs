//! Calls of Rust functions, and values of Rust types.
//!
//! An argument has the Nozomi type that fits the Rust parameter best: a
//! borrowed String for a `&str`, a Vector for a `Vec<T>`. `rust/convert.rs`
//! prints the conversions.

use super::*;
use crate::rust_crates::{narrow, Path, RustFn, Text, TextAs, INDEX, INDEX_MUT};

pub(super) fn is_rust(t: &Ty) -> bool {
    matches!(t, Ty::Named(n, _) if n.starts_with("Rust."))
}

impl<'a> Lowerer<'a> {
    /// The Nozomi type for a Rust one, without borrows.
    fn plain(&mut self, t: &RustTy, span: &Span) -> Ty {
        match t {
            RustTy::Unit => Ty::Unit,
            RustTy::Prim(n) => self.named(n, vec![]),
            RustTy::Wide(p) => Ty::Int(narrow(p)),
            RustTy::Text(_) => Ty::Str,
            RustTy::Vec(t) | RustTy::Slice(t) | RustTy::Array(t, _) | RustTy::Iter(t) => vector(self.plain(t, span)),
            RustTy::Option(t) => option(self.plain(t, span)),
            RustTy::Result(a, b) => Ty::Result(bx(self.plain(a, span)), bx(self.plain(b, span))),
            RustTy::Map(k, v) => {
                let (k, v) = (self.plain(k, span), self.plain(v, span));
                self.filled_map(k, v)
            }
            RustTy::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| self.plain(t, span)).collect()),
            RustTy::Box(t) | RustTy::Ref(_, t) => self.plain(t, span),
            RustTy::Range(t) | RustTy::AnyRange(t) => Ty::Range(bx(self.plain(t, span))),
            RustTy::Fn(ps, r) => {
                let ps = ps.iter().map(|p| self.taken(p, span)).collect();
                Ty::Fn(ps, bx(self.plain(r, span)))
            }
            RustTy::Error => Ty::Error,
            RustTy::Named(n, args) => {
                let args = args.iter().map(|t| self.plain(t, span)).collect();
                self.named(n, args)
            }
            RustTy::Core(t) => t.clone(),
            RustTy::Param(p) => {
                let e = self.error("annotation-needed", span, format!("the type `{p}` of this Rust call isn't known"));
                e.help = Some("annotate the binding its result goes into".into());
                Ty::Unit
            }
        }
    }

    /// A Map that a `HashMap` turns into: the backend fills it with `insert`.
    fn filled_map(&mut self, k: Ty, v: Ty) -> Ty {
        let core = crate::link::CORE_MAP;
        let ty = self.named("Map", vec![k.clone(), v.clone()]);
        let of = Ty::Named(core.into(), vec![k.clone(), v.clone()]);
        if !self.filled.contains_key(&of) {
            let def =
                self.t.methods[core].iter().find(|(d, _)| d.name == "insert").expect("a method of the core Map").0;
            let (insert, ..) = self.instance(def, Some(core.into()), None, vec![of.clone(), k, v], None);
            self.filled.insert(of, insert);
        }
        ty
    }

    /// The type of a value that comes from Rust. Text and lists are copied out
    /// of a borrow; other values stay borrowed.
    pub(super) fn taken(&mut self, t: &RustTy, span: &Span) -> Ty {
        match t {
            RustTy::Ref(m, t) => match RustTy::behind(*m, t) {
                RustTy::Ref(m, t) => match &*t {
                    RustTy::Vec(t) | RustTy::Slice(t) | RustTy::Array(t, _) => {
                        vector(self.taken(&RustTy::Ref(false, t.clone()), span))
                    }
                    RustTy::Box(t) => self.taken(&RustTy::Ref(m, t.clone()), span),
                    t @ (RustTy::Named(..) | RustTy::Core(_)) => {
                        let t = self.plain(t, span);
                        if m {
                            Ty::RefMut(bx(t))
                        } else {
                            t.by_ref()
                        }
                    }
                    RustTy::Map(k, v) => {
                        let one = |s: &mut Self, t: &RustTy| s.taken(&RustTy::Ref(false, t.clone().boxed()), span);
                        let (k, v) = (one(self, k), one(self, v));
                        if matches!(k, Ty::Ref(_)) || matches!(v, Ty::Ref(_)) {
                            self.unsupported(span, "a borrowed `HashMap` with Rust values in it");
                        }
                        self.filled_map(k, v)
                    }
                    t @ RustTy::Prim(_) if m => Ty::RefMut(bx(self.plain(t, span))),
                    t => self.plain(t, span),
                },
                t => self.taken(&t, span),
            },
            RustTy::Vec(t) | RustTy::Slice(t) | RustTy::Array(t, _) | RustTy::Iter(t) => vector(self.taken(t, span)),
            RustTy::Option(t) => option(self.taken(t, span)),
            RustTy::Result(a, b) => Ty::Result(bx(self.taken(a, span)), bx(self.taken(b, span))),
            RustTy::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| self.taken(t, span)).collect()),
            RustTy::Box(t) => self.taken(t, span),
            RustTy::Fn(..) => {
                self.unsupported(span, "a Rust function that returns a function");
                Ty::Unit
            }
            t => self.plain(t, span),
        }
    }

    /// An argument for a parameter of this type.
    fn given(&mut self, a: &Arg<'a>, t: &RustTy, span: &Span) -> Expr {
        match t {
            RustTy::Ref(true, t) => {
                if let RustTy::Map(..) = &**t {
                    self.unsupported(span, "a Rust function that changes a `HashMap`");
                }
                let x = self.arg(a, None);
                if !matches!(x.kind, Kind::RefMut(_)) && !matches!(x.ty, Ty::RefMut(_)) {
                    let e = self.error("missing-mut-borrow", &x.span, "this Rust function changes this argument");
                    e.help = Some("say so at the call: write `&mut` before it (D256)".into());
                }
                x
            }
            RustTy::Fn(_, ret) => {
                if ret.holds_borrow() {
                    self.unsupported(span, "a function that returns a borrow to Rust");
                }
                let want = self.plain(t, span);
                self.arg(a, Some(&want))
            }
            t if t.holds_borrow() => {
                let want = self.plain(t, span);
                let x = self.arg(a, Some(&want));
                // A list of borrowed values is lent as it is.
                let x = self.borrow(x);
                if x.ty.strip() != &want && t.is_same() {
                    return self.own_as(x, &want.by_ref());
                }
                x
            }
            t => {
                let want = self.plain(t, span);
                self.arg_as(a, &want)
            }
        }
    }

    pub(super) fn call_rust(
        &mut self,
        def: &'a FnDef,
        self_name: Option<String>,
        recv: Option<Expr>,
        args: Args<'a>,
        hint: Option<Ty>,
        span: &Span,
    ) -> Expr {
        let full = self_name.map_or(def.name.clone(), |n| format!("{n}.{}", def.name));
        let all = &self.crates.fns[&full];
        // What the type parameters are.
        let check::Ty::Fn(ps, r) = self.t.fns[&(def as *const _)].clone() else { unreachable!() };
        let mut actual: Vec<Ty> = recv.iter().map(|r| r.ty.strip().clone()).collect();
        for (_, a) in &args {
            actual.push(self.arg_type(a));
        }
        let mut subst = Subst::default();
        for (p, a) in ps.iter().zip(&actual) {
            self.learn(&p.ty, a, &mut subst);
        }
        if let Some(h) = &hint {
            self.learn(&r, h, &mut subst);
        }
        let known: Vec<(String, Ty)> =
            subst.params.iter().map(|(id, t)| (self.t.params[*id as usize].0.clone(), t.clone())).collect();
        let f = match all.as_slice() {
            [one] => one,
            many => {
                // The one whose parameter takes this argument.
                let given = actual.first().cloned().unwrap_or(Ty::Unit);
                let fits = many.iter().find(|f| self.plain(&f.params[0], span) == given);
                let Some(f) = fits else {
                    self.error("missing-impl", span, format!("`{full}` has no version for this argument"));
                    return unit(span);
                };
                f
            }
        };
        let types: HashMap<String, RustTy> = known
            .iter()
            .map(|(name, t)| {
                let own = f.generics.iter().find(|g| g.name == *name);
                let t = match (own.map(|g| g.text), RustTy::inside(t)) {
                    (Some(TextAs::Borrowed), RustTy::Text(_)) => RustTy::Ref(false, RustTy::Text(Text::Str).boxed()),
                    (Some(TextAs::Unsized), RustTy::Text(_)) => RustTy::Text(Text::Str),
                    (Some(TextAs::Unsized), RustTy::Vec(t)) => RustTy::Slice(t),
                    (_, t) => t,
                };
                (name.clone(), t)
            })
            .collect();
        let path = match &f.path {
            Path::Method(of, tr, name) => {
                let tr = tr.as_ref().map(|(p, ts)| (p.clone(), ts.iter().map(|t| t.with(&types)).collect()));
                Path::Method(of.with(&types), tr, name.clone())
            }
            p => p.clone(),
        };
        let params: Vec<RustTy> = f.params.iter().map(|t| t.with(&types)).collect();
        let ret = f.ret.with(&types);
        let mut xs = Vec::new();
        let mut rest = params.iter();
        if let Some(recv) = recv {
            let t = rest.next().expect("a method has a receiver");
            xs.push(match def.receiver {
                Some(Receiver::RefMut) => self.borrow_mut(recv),
                Some(Receiver::Ref) => self.borrow(recv),
                _ => {
                    let t = self.plain(t, span);
                    self.own_as(recv, &t)
                }
            });
        }
        for ((_, a), t) in args.iter().zip(rest) {
            if let RustTy::Core(Ty::Fn(..)) = t {
                self.unsupported(span, "a function for this Rust parameter, whose type Rust leaves open");
                return unit(span);
            }
            xs.push(self.given(a, t, span));
        }
        let ty = self.taken(&ret, span);
        let call = RustFn { path, params, ret, generics: f.generics.clone(), is_unsafe: f.is_unsafe };
        ex(Kind::Rust(bx(call), xs), ty, span)
    }

    // ------------------------------------------------------------- operators

    /// Is there an impl of this operator for these values?
    pub(super) fn has_operator(&mut self, key: &str, args: &[&Expr], span: &Span) -> bool {
        self.rust_impl(key, args, span).is_some()
    }

    /// The impl that takes these values. Rust often has four: `a * b`,
    /// `&a * b`, `a * &b` and `&a * &b`. A variable is lent if one allows it.
    fn rust_impl(&mut self, key: &str, args: &[&Expr], span: &Span) -> Option<&'a FnDef> {
        let mut best: Option<(usize, &'a FnDef)> = None;
        for i in 0.. {
            let Some(def) = self.t.free_fns.get(&format!("Rust.{key}.{i}")).copied() else { break };
            let f = &self.crates.fns[&def.name][0];
            let check::Ty::Fn(ps, _) = self.t.fns[&(def as *const _)].clone() else { continue };
            let mut subst = Subst::default();
            for (p, a) in ps.iter().zip(args) {
                self.learn(&p.ty, &a.ty, &mut subst);
            }
            let types = subst.params.iter();
            let types = types.map(|(id, t)| (self.t.params[*id as usize].0.clone(), RustTy::inside(t))).collect();
            let params: Vec<RustTy> = f.params.iter().map(|p| p.with(&types)).collect();
            let known = |t: &RustTy| !t.any(&|t| matches!(t, RustTy::Param(_)));
            let fits = params.iter().zip(args).all(|(p, a)| known(p) && self.plain(p, span) == *a.ty.strip());
            if !fits || params.len() != args.len() {
                continue;
            }
            let wrong = params.iter().zip(args).filter(|(p, a)| {
                let lent = !self.is_copy(a.ty.strip()) && (matches!(a.ty, Ty::Ref(_) | Ty::RefMut(_)) || is_place(a));
                lent != matches!(p, RustTy::Ref(..))
            });
            let wrong = wrong.count();
            if best.is_none_or(|b| wrong < b.0) {
                best = Some((wrong, def));
            }
        }
        best.map(|b| b.1)
    }

    pub(super) fn rust_operator(&mut self, key: &str, args: Vec<Expr>, span: &Span) -> Expr {
        let Some(def) = self.rust_impl(key, &args.iter().collect::<Vec<_>>(), span) else {
            self.unsupported(span, "this operator on a Rust type");
            return unit(span);
        };
        let args = args.into_iter().map(|a| (None, Arg::Core(a))).collect();
        self.call_rust(def, None, None, args, None, span)
    }

    /// `x[i]` on a Rust value, or the place it names when it will change.
    pub(super) fn rust_index(&mut self, x: Expr, i: Expr, changes: bool, span: &Span) -> Expr {
        if changes {
            let x = self.borrow_mut(x);
            if !self.has_operator(INDEX_MUT, &[&x, &i], span) {
                self.unsupported(span, "a change through this index");
                return unit(span);
            }
            let place = self.rust_operator(INDEX_MUT, vec![x, i], span);
            if !matches!(place.ty, Ty::RefMut(_)) {
                self.unsupported(span, "a change of text or a list inside a Rust value");
            }
            return deref_all(place);
        }
        if !self.has_operator(INDEX, &[&x, &i], span) {
            // The list a `Deref` leads to.
            if let Some(list) = self.rust_target(&x, false, span) {
                if let Ty::Vector(t) = list.ty.clone() {
                    let i = self.own_as(i, &Ty::Int("usize"));
                    return ex(Kind::Std("vector.remove", vec![self.temp_mut(list), i]), *t, span);
                }
            }
        }
        self.rust_operator(INDEX, vec![x, i], span)
    }

    /// An expression whose value will change: `v["a"]` is then a place in `v`.
    pub(super) fn changing(&mut self, e: E<'a>) -> Expr {
        match &e.kind {
            ExprKind::Index(base, i) if is_rust(self.type_of(base).strip()) => {
                let (x, i) = (self.changing(base), self.expr(i, None));
                self.rust_index(x, i, true, &e.span)
            }
            ExprKind::Unary(UnOp::Deref, x) if is_rust(self.type_of(x).strip()) => {
                let x = self.changing(x);
                self.rust_target(&x, true, &e.span).map_or(x, deref_all)
            }
            ExprKind::Field(base, name) if matches!(self.type_of(base).strip(), Ty::Named(..)) => {
                let mut x = self.changing(base);
                let own = self.variants(&x.ty.strip().clone()).iter().any(|v| v.fields.iter().any(|f| f.name == *name));
                if !own {
                    x = self.rust_target(&x, true, &e.span).unwrap_or(x);
                }
                self.member(x, name, e, vec![], None, e, None)
            }
            _ => self.expr(e, None),
        }
    }

    /// What `Deref` makes of a Rust value.
    pub(super) fn rust_target(&mut self, x: &Expr, changes: bool, span: &Span) -> Option<Expr> {
        let Ty::Named(n, _) = x.ty.strip().clone() else { return None };
        let name = if changes { "deref_mut" } else { "deref" };
        let def = self.t.methods.get(&n)?.iter().find(|(d, _)| is_rust(x.ty.strip()) && d.name == name)?.0;
        Some(self.call_rust(def, Some(n), Some(x.clone()), vec![], None, span))
    }

    pub(super) fn rust_method_changes(&self, t: &Ty, name: &str) -> bool {
        let Ty::Named(n, _) = t.strip() else { return false };
        let ms = self.t.methods.get(n).filter(|_| is_rust(t.strip()));
        ms.is_some_and(|ms| ms.iter().any(|(d, _)| d.name == name && matches!(d.receiver, Some(Receiver::RefMut))))
    }

    /// `x.name` where `name` belongs to the type that `x` derefs to.
    pub(super) fn rust_deref(&mut self, x: &Expr, name: &str, span: &Span) -> Option<Expr> {
        let target = self.rust_target(x, false, span)?;
        let changes = match target.ty.strip() {
            t @ Ty::Named(..) => self.rust_method_changes(t, name),
            _ => {
                if check::changes_in_place(name) {
                    self.unsupported(span, "a change of text or a list inside a Rust value");
                }
                false
            }
        };
        if changes {
            self.rust_target(x, true, span)
        } else {
            Some(target)
        }
    }

    // ------------------------------------------------------------- types

    /// The type of a field, or of a part of a variant (`Array.0`).
    fn rust_field_type(&self, of: &Ty, key: &str) -> Option<RustTy> {
        let Ty::Named(n, args) = of else { return None };
        let generics = match (self.structs.get(n), self.enums.get(n)) {
            (Some(s), _) => &s.generics,
            (_, Some(e)) => &e.generics,
            _ => return None,
        };
        let types = generics.iter().cloned().zip(args.iter().map(RustTy::inside)).collect();
        Some(self.crates.types.get(n)?.fields.get(key)?.with(&types))
    }

    pub(super) fn rust_variants(&mut self, t: &Ty) -> Vec<Variant> {
        let Ty::Named(n, _) = t else { return vec![] };
        let shapes: Vec<(String, bool, Vec<String>)> = match (self.structs.get(n), self.enums.get(n)) {
            (Some(s), _) => vec![(n.clone(), true, s.fields.iter().map(|f| f.0.clone()).collect())],
            (_, Some(e)) => e
                .variants
                .iter()
                .map(|v| {
                    let count = if let VariantPayload::Tuple(ts) = &v.payload { ts.len() } else { 0 };
                    (v.name.clone(), false, (0..count).map(|i| i.to_string()).collect())
                })
                .collect(),
            _ => vec![],
        };
        let mut out = Vec::new();
        for (name, record, fields) in shapes {
            let mut all = Vec::new();
            for f in fields {
                let key = if record { f.clone() } else { format!("{name}.{f}") };
                let ty = match self.rust_field_type(t, &key) {
                    Some(ty) => self.plain(&ty, &(0..0)),
                    None => Ty::Unit,
                };
                all.push(Field { name: f, ty, boxed: false });
            }
            out.push(Variant { name, record, fields: all });
        }
        out
    }

    pub(super) fn rust_field(&mut self, recv: Expr, name: &str, ty: Ty, span: &Span) -> Expr {
        let of = recv.ty.strip().clone();
        let place = ex(Kind::Field(bx(deref_all(recv)), name.to_string(), false), ty, span);
        match self.rust_field_type(&of, name) {
            Some(t) if !t.is_same() || t.holds_borrow() => {
                let t = RustTy::Ref(false, t.boxed());
                let ty = self.taken(&t, span);
                let place = self.borrow(place);
                ex(Kind::FromRust(t, bx(place)), ty, span)
            }
            _ => place,
        }
    }

    pub(super) fn rust_variant(&mut self, name: &str, args: Args<'a>, ty: Ty, span: &Span) -> Expr {
        let Ty::Named(n, _) = &ty else { return unit(span) };
        let path = Path::Variant(RustTy::inside(&ty), name.to_string());
        if !self.crates.types.contains_key(n) {
            return unit(span);
        }
        let mut params = Vec::new();
        let mut xs = Vec::new();
        for (i, (_, a)) in args.iter().enumerate() {
            let t = self.rust_field_type(&ty, &format!("{name}.{i}")).unwrap_or(RustTy::Unit);
            xs.push(self.given(a, &t, span));
            params.push(t);
        }
        let ret = RustTy::inside(&ty);
        ex(Kind::Rust(bx(RustFn { path, params, ret, generics: vec![], is_unsafe: false }), xs), ty, span)
    }

    /// A pattern for a part of a Rust value that is seen as `seen`.
    pub(super) fn rust_part(
        &mut self,
        p: &APat,
        of: &Ty,
        key: &str,
        f: &Field,
        seen: &Ty,
        through: fn(Ty) -> Ty,
    ) -> Pat {
        let Some(t) = self.rust_field_type(of, key) else { return Pat::Wild };
        if t.is_same() && !t.holds_borrow() {
            return self.part(p, f.ty.clone(), through);
        }
        // A pattern that looks inside works on a copy.
        let owned = matches!(p.kind, PatKind::Bind { .. }) && !matches!(seen, Ty::Ref(_) | Ty::RefMut(_));
        let t = if owned { t } else { RustTy::Ref(false, t.boxed()) };
        let ty = self.taken(&t, &p.span);
        let inner = self.pat(p, &ty);
        Pat::Rust(t, bx(inner))
    }

    /// The items of a Rust iterator.
    pub(super) fn rust_item(&self, t: &Ty) -> Option<RustTy> {
        let Ty::Named(n, args) = t else { return None };
        let next = self.crates.fns.get(&format!("{n}.next"))?.first()?;
        let Path::Method(of @ RustTy::Named(_, names), Some((tr, _)), _) = &next.path else { return None };
        let RustTy::Option(item) = &next.ret else { return None };
        if tr != "::std::iter::Iterator" || of.parts().len() != args.len() {
            return None;
        }
        let types = names
            .iter()
            .zip(args)
            .filter_map(|(n, t)| if let RustTy::Param(p) = n { Some((p.clone(), RustTy::inside(t))) } else { None })
            .collect();
        Some(item.with(&types))
    }

    /// Can a value of this type be copied with `.clone`? Only a Rust type can
    /// be without it.
    pub(super) fn cloneable(&mut self, t: &Ty, seen: &mut HashSet<Ty>) -> bool {
        match t {
            Ty::Named(n, _) if is_rust(t) => self.crates.types.get(n).is_some_and(|t| t.clone),
            Ty::Named(..) => {
                if !seen.insert(t.clone()) {
                    return true;
                }
                let fields: Vec<Ty> = self.variants(t).into_iter().flat_map(|v| v.fields).map(|f| f.ty).collect();
                fields.iter().all(|f| self.cloneable(f, seen))
            }
            Ty::Vector(t) | Ty::Option(t) => self.cloneable(t, seen),
            Ty::Map(a, b) | Ty::Result(a, b) => self.cloneable(a, seen) && self.cloneable(b, seen),
            Ty::Tuple(ts) => ts.iter().all(|t| self.cloneable(t, seen)),
            _ => true,
        }
    }
}
