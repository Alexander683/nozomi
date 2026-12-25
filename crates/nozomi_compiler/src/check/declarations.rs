//! What can be said about declarations before any type is known: nothing is
//! declared twice, and the methods of an `impl` are those of its trait.

use super::*;

/// The language's own traits that a program implements by hand, with the
/// method each needs: `impl Drop for File` with `let drop &mut self = …`.
const BY_HAND: [(&str, &str, Receiver, &str); 4] = [
    ("Clone", "clone", Receiver::Ref, "Self"),
    ("Display", "fmt", Receiver::Ref, "String"),
    ("Drop", "drop", Receiver::RefMut, "()"),
    ("Iterator", "next", Receiver::RefMut, ""),
];

fn written(r: Option<Receiver>) -> &'static str {
    match r {
        Some(Receiver::Ref) => "`&self`",
        Some(Receiver::RefMut) => "`&mut self`",
        Some(Receiver::Value) => "`self`",
        None => "no `self`",
    }
}

fn functions(items: &[Stmt]) -> impl Iterator<Item = &FnDef> {
    items.iter().filter_map(|i| if let Stmt::Fns { fns, .. } = i { Some(fns) } else { None }).flatten()
}

impl<'a> Checker<'a> {
    pub(super) fn check_declared_once(&mut self, items: &'a [Stmt]) {
        let types = items.iter().filter_map(|i| match i {
            Stmt::Struct(s) => Some((&s.name, &s.span)),
            Stmt::Enum(e) => Some((&e.name, &e.span)),
            Stmt::Trait(t) => Some((&t.name, &t.span)),
            _ => None,
        });
        self.once("in this file", types);
        self.once("in this file", functions(items).filter(|f| !f.name.starts_with('(')).map(|f| (&f.name, &f.span)));
        functions(items).for_each(|f| self.no_self(f));
        let mut methods = Vec::new();
        for item in items {
            match item {
                Stmt::Struct(s) => {
                    self.once("in this type", s.generics.iter().map(|g| (g, &s.span)));
                    self.once("in this type", s.fields.iter().map(|f| (&f.0, &s.span)));
                }
                Stmt::Enum(e) => {
                    self.once("in this type", e.generics.iter().map(|g| (g, &e.span)));
                    self.once("in this type", e.variants.iter().map(|v| (&v.name, &e.span)));
                    for v in &e.variants {
                        if let VariantPayload::Record(fields) = &v.payload {
                            self.once("in this variant", fields.iter().map(|f| (&f.0, &e.span)));
                        }
                    }
                }
                Stmt::Trait(t) => {
                    let vals = t.items.iter().filter_map(|i| if let Stmt::Val(v) = i { Some(v) } else { None });
                    self.once("in this trait", vals.map(|v| (&v.name, &v.span)));
                    self.once("in this trait", functions(&t.items).map(|f| (&f.name, &f.span)));
                    self.check_trait(t);
                }
                Stmt::Impl(i) => {
                    let of = format!("{:?} {:?}", i.trait_name, i.ty);
                    methods.extend(functions(&i.items).map(|f| (format!("{of} {}", f.name), f)));
                }
                _ => {}
            }
        }
        let mut seen: HashMap<String, &FnDef> = HashMap::new();
        for (key, f) in methods {
            match seen.get(&key) {
                Some(first) => self.twice(&f.name, "for this type", &f.span, &first.span),
                None => drop(seen.insert(key, f)),
            }
        }
    }

    fn once<'b>(&mut self, place: &str, names: impl Iterator<Item = (&'b String, &'b Span)>) {
        let mut seen: HashMap<&String, &Span> = HashMap::new();
        for (name, span) in names {
            match seen.get(name) {
                Some(first) => self.twice(name, place, span, first),
                None => drop(seen.insert(name, span)),
            }
        }
    }

    /// `let drop &mut self = …` outside an `impl`.
    pub(super) fn no_self(&mut self, f: &FnDef) {
        if f.receiver.is_some() {
            let message = format!("only a method has a `self`, and `{}` isn't in an `impl` or a `trait`", f.name);
            self.error("type-mismatch", &f.span, message);
        }
    }

    /// `Point { x: 1, x: 2 }`
    pub(super) fn given_once(&mut self, fields: &[(String, Expr)]) {
        for (i, (name, value)) in fields.iter().enumerate() {
            if fields[..i].iter().any(|f| f.0 == *name) {
                self.error("duplicate-name", &value.span, format!("the field `{name}` is given twice"));
            }
        }
    }

    fn twice(&mut self, name: &str, place: &str, span: &Span, first: &Span) {
        let e = self.error("duplicate-name", span, format!("`{name}` is declared twice {place}"));
        if span != first {
            e.notes.push((first.clone(), "it is already declared here".into()));
        }
    }

    fn check_trait(&mut self, t: &'a TraitDef) {
        for s in &t.supers {
            if !STD_TRAITS.contains(&s.as_str()) && !self.traits.contains_key(s) {
                self.error("unknown-name", &t.span, format!("no trait named `{s}`"));
            }
        }
        let supers = self.with_supers(&t.supers);
        if supers.contains(&t.name) {
            self.error("type-mismatch", &t.span, format!("the trait `{}` builds on itself", t.name));
        }
        for f in functions(&t.items) {
            if self.trait_val(&t.name, &f.name).is_none() {
                let e =
                    self.error("annotation-needed", &f.span, format!("`{}` has no `val` line in its trait", f.name));
                e.help = Some(format!("write its type above it, as in `default val {} : &self -> String`", f.name));
            }
        }
    }

    pub(super) fn check_impls(&mut self) {
        for imp in self.impl_defs.clone() {
            let Some(tr) = imp.trait_name.as_ref().and_then(crate::eval::type_last_name) else { continue };
            let given: Vec<&FnDef> = functions(&imp.items).collect();
            if let Some(by_hand) = BY_HAND.iter().find(|b| b.0 == tr) {
                self.check_methods(imp, &tr, &given, &[(by_hand.1.to_string(), Some(by_hand.2), true)]);
                continue;
            }
            let Some(info) = self.traits.get(&tr) else {
                if !STD_TRAITS.contains(&tr.as_str()) {
                    self.error("unknown-name", &imp.span, format!("no trait named `{tr}`"));
                }
                continue;
            };
            let of = crate::eval::type_last_name(&imp.ty).unwrap_or_default();
            for s in info.supers.to_vec() {
                if self.implements(&Ty::Con(of.clone(), vec![]), &s) == Some(false) {
                    let add = if self.traits.contains_key(&s) || BY_HAND.iter().any(|b| b.0 == s && s != "Clone") {
                        format!("write `impl {s} for {of}` too")
                    } else {
                        format!("add `deriving {s}` to `{of}`")
                    };
                    let e = self.error("missing-impl", &imp.span, format!("`{of}` must be a `{s}` to be a `{tr}`"));
                    e.help = Some(format!("the trait is `{tr}: {s}`, so {add}"));
                }
            }
            let info = &self.traits[&tr];
            let has_body = |name: &String| info.bodies.iter().any(|b| b.name == *name);
            let vals = info.vals.iter().map(|v| (v.name.clone(), v.receiver, !v.default && !has_body(&v.name)));
            let is_val = |name: &String| info.vals.iter().any(|v| v.name == *name);
            let bodies = info.bodies.iter().filter(|b| !is_val(&b.name)).map(|b| (b.name.clone(), b.receiver, false));
            let methods: Vec<_> = vals.chain(bodies).collect();
            self.check_methods(imp, &tr, &given, &methods);
        }
    }

    /// `methods` are the trait's, with how they take `self` and whether an
    /// `impl` needs them.
    fn check_methods(
        &mut self,
        imp: &ImplDef,
        tr: &str,
        given: &[&FnDef],
        methods: &[(String, Option<Receiver>, bool)],
    ) {
        let tname = crate::eval::type_last_name(&imp.ty).unwrap_or_default();
        for (m, _, _) in methods.iter().filter(|m| m.2 && !given.iter().any(|f| f.name == m.0)) {
            let e = self.error("missing-method", &imp.span, format!("`impl {tr} for {tname}` is missing `{m}`"));
            e.help = Some(format!("`{tr}` requires `{m}`; add `let {m} …` to the impl"));
        }
        for f in given {
            let Some((_, receiver, _)) = methods.iter().find(|m| m.0 == f.name) else {
                self.error("unknown-name", &f.span, format!("`{}` isn't a method of `{tr}`", f.name));
                continue;
            };
            if *receiver != f.receiver {
                let (is, needed) = (written(f.receiver), written(*receiver));
                let e = self.error("type-mismatch", &f.span, format!("`{}` takes {is} here", f.name));
                e.help = Some(format!("in the trait `{tr}` it takes {needed}, so write that here too"));
            }
        }
    }

    /// The type that the language gives a method of one of its own traits.
    pub(super) fn agree_with_language(&mut self, tr: &str, t: &Ty, self_ty: &Ty, def: &FnDef) {
        let Some((_, name, _, ret)) = BY_HAND.iter().find(|b| b.0 == tr && b.1 == def.name) else { return };
        let Ty::Fn(params, given) = t else { return };
        if params.len() > 1 || def.receiver.is_none() && !params.is_empty() {
            self.error("type-mismatch", &def.span, format!("`{name}` of `{tr}` takes nothing but `self`"));
            return;
        }
        let ret = match *ret {
            "Self" => self_ty.clone(),
            "()" => Ty::Tuple(vec![]),
            "" => Ty::Con("Option".into(), vec![self.fresh(Kind::Any, &def.span)]),
            name => Ty::Con(name.into(), vec![]),
        };
        self.expect(&ret, given, &def.span);
    }
}
